//! The encrypted-chat socket: a WebSocket to `web-chat-e2ee.facebook.com`
//! carrying WhatsApp's Noise frames (XX handshake, then AES-GCM frames) and
//! binary stanzas inside them.

use std::sync::Arc;

use futures_util::{SinkExt, StreamExt};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::tungstenite::Message as WsMessage;
use wacore_binary::consts::WA_CONN_HEADER;
use wacore_binary::Node;
use wacore_noise::framing::{encode_frame, FrameDecoder};
use wacore_noise::{NoiseCipher, XxHandshakeState};

use crate::Error;

pub const ENDPOINT: &str = "wss://web-chat-e2ee.facebook.com/ws/chat";

/// What the socket reports.
#[derive(Debug)]
pub enum SocketEvent {
    Stanza(Node),
    Closed(String),
}

/// A connected, authenticated encrypted-chat socket.
#[derive(Clone)]
pub struct Socket {
    outgoing: mpsc::UnboundedSender<Option<Node>>,
}

type Ws =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn next_frame(ws: &mut Ws, decoder: &mut FrameDecoder) -> Result<Vec<u8>, Error> {
    loop {
        if let Some(frame) = decoder.decode_frame() {
            return Ok(frame.to_vec());
        }
        match ws.next().await {
            Some(Ok(WsMessage::Binary(bytes))) => decoder.feed(&bytes),
            Some(Ok(WsMessage::Close(close))) => {
                return Err(Error::Http(format!("the encrypted-chat socket closed: {close:?}")))
            }
            Some(Ok(_)) => {}
            Some(Err(e)) => return Err(Error::Http(format!("encrypted-chat socket: {e}"))),
            None => return Err(Error::Http("the encrypted-chat socket closed".to_owned())),
        }
    }
}

impl Socket {
    /// Connects, runs the Noise handshake with `client_payload` (the login),
    /// and starts the socket's task.
    pub async fn connect(
        headers: &[(String, String)],
        noise_key: wacore_libsignal::protocol::KeyPair,
        client_payload: Vec<u8>,
    ) -> Result<(Socket, mpsc::UnboundedReceiver<SocketEvent>), Error> {
        let mut request = ENDPOINT
            .into_client_request()
            .map_err(|e| Error::Http(format!("encrypted-chat request: {e}")))?;
        for (name, value) in headers {
            if let (Ok(name), Ok(value)) = (
                tokio_tungstenite::tungstenite::http::HeaderName::from_bytes(name.as_bytes()),
                HeaderValue::from_str(value),
            ) {
                request.headers_mut().insert(name, value);
            }
        }
        let connector = tokio_tungstenite::Connector::Rustls(Arc::new(
            crate::meta::http::tls_config_http1(),
        ));
        let (mut ws, _) =
            tokio_tungstenite::connect_async_tls_with_config(request, None, true, Some(connector))
                .await
                .map_err(|e| Error::Http(format!("encrypted-chat socket: {e}")))?;
        let noise_error = |e: wacore_noise::HandshakeError| Error::Protocol(format!("noise: {e}"));
        let mut handshake = XxHandshakeState::new(noise_key, client_payload, &WA_CONN_HEADER)
            .map_err(noise_error)?;
        let hello = handshake.build_client_hello().map_err(noise_error)?;
        let framed = encode_frame(&hello, Some(&WA_CONN_HEADER))
            .map_err(|e| Error::Protocol(format!("noise frame: {e}")))?;
        ws.send(WsMessage::binary(framed))
            .await
            .map_err(|e| Error::Http(format!("encrypted-chat socket: {e}")))?;
        let mut decoder = FrameDecoder::new();
        let server_hello = next_frame(&mut ws, &mut decoder).await?;
        let finish = handshake
            .read_server_hello_and_build_client_finish(&server_hello)
            .map_err(noise_error)?;
        let framed = encode_frame(&finish, None)
            .map_err(|e| Error::Protocol(format!("noise frame: {e}")))?;
        ws.send(WsMessage::binary(framed))
            .await
            .map_err(|e| Error::Http(format!("encrypted-chat socket: {e}")))?;
        let outcome = handshake.finish().map_err(noise_error)?;
        let (outgoing, outgoing_rx) = mpsc::unbounded_channel();
        let (events, events_rx) = mpsc::unbounded_channel();
        tokio::spawn(run(
            ws,
            decoder,
            outcome.write_cipher,
            outcome.read_cipher,
            outgoing_rx,
            events,
        ));
        Ok((Socket { outgoing }, events_rx))
    }

    pub fn send(&self, node: Node) {
        let _ = self.outgoing.send(Some(node));
    }

    pub fn close(&self) {
        let _ = self.outgoing.send(None);
    }

    pub fn is_closed(&self) -> bool {
        self.outgoing.is_closed()
    }
}

async fn run(
    ws: Ws,
    mut decoder: FrameDecoder,
    write: NoiseCipher,
    read: NoiseCipher,
    mut outgoing: mpsc::UnboundedReceiver<Option<Node>>,
    events: mpsc::UnboundedSender<SocketEvent>,
) {
    let (mut sink, mut stream) = ws.split();
    let mut write_counter: u32 = 0;
    let mut read_counter: u32 = 0;
    let reason = 'outer: loop {
        // Deliver every complete frame already buffered.
        while let Some(frame) = decoder.decode_frame() {
            let mut buffer = frame.to_vec();
            if let Err(e) = read.decrypt_in_place_with_counter(read_counter, &mut buffer) {
                break 'outer format!("noise decrypt: {e}");
            }
            read_counter = read_counter.wrapping_add(1);
            match decode_stanza(&buffer) {
                Ok(node) => {
                    tracing::trace!(stanza = %node_summary(&node), "e2ee in");
                    let _ = events.send(SocketEvent::Stanza(node));
                }
                Err(e) => tracing::warn!("undecodable stanza: {e}"),
            }
        }
        tokio::select! {
            node = outgoing.recv() => {
                let Some(Some(node)) = node else {
                    let _ = sink.send(WsMessage::Close(None)).await;
                    break "closed by the client".to_owned();
                };
                tracing::trace!(stanza = %node_summary(&node), "e2ee out");
                let plain = match wacore_binary::marshal::marshal(&node) {
                    Ok(bytes) => bytes,
                    Err(e) => {
                        tracing::warn!("unencodable stanza: {e}");
                        continue;
                    }
                };
                let cipher = match write.encrypt_with_counter(write_counter, &plain) {
                    Ok(bytes) => bytes,
                    Err(e) => break format!("noise encrypt: {e}"),
                };
                write_counter = write_counter.wrapping_add(1);
                let framed = match encode_frame(&cipher, None) {
                    Ok(bytes) => bytes,
                    Err(e) => break format!("noise frame: {e}"),
                };
                if let Err(e) = sink.send(WsMessage::binary(framed)).await {
                    break format!("encrypted-chat socket: {e}");
                }
            }
            message = stream.next() => match message {
                Some(Ok(WsMessage::Binary(bytes))) => decoder.feed(&bytes),
                Some(Ok(WsMessage::Close(close))) => break format!("closed by the server: {close:?}"),
                Some(Ok(_)) => {}
                Some(Err(e)) => break format!("encrypted-chat socket: {e}"),
                None => break "closed by the server".to_owned(),
            }
        }
    };
    let _ = events.send(SocketEvent::Closed(reason));
}

fn decode_stanza(plain: &[u8]) -> Result<Node, Error> {
    let unpacked = wacore_binary::util::unpack(plain)
        .map_err(|e| Error::Protocol(format!("stanza: {e}")))?;
    let node = wacore_binary::marshal::unmarshal_ref(&unpacked)
        .map_err(|e| Error::Protocol(format!("stanza: {e}")))?;
    Ok(node.to_owned())
}

/// A stanza's tag and attributes, for logs (no contents).
pub fn node_summary(node: &Node) -> String {
    let attrs: Vec<String> = node
        .attrs
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect();
    let children: Vec<String> = match &node.content {
        Some(wacore_binary::NodeContent::Nodes(nodes)) => {
            nodes.iter().map(|n| n.tag.to_string()).collect()
        }
        Some(wacore_binary::NodeContent::Bytes(b)) => vec![format!("{} bytes", b.len())],
        Some(wacore_binary::NodeContent::String(s)) => vec![format!("{:?}", s.as_str())],
        None => Vec::new(),
    };
    format!("<{} {}> [{}]", node.tag, attrs.join(" "), children.join(", "))
}
