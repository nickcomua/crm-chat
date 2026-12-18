//! Meta's gateway ("DGW") socket: a WebSocket to `gateway.facebook.com`
//! (or `gateway.instagram.com`) that carries many streams at once.
//!
//! Framing, as the web client's traffic shows it (version 5, "big ids"):
//!
//! | type | name          | layout after the type byte                         |
//! |------|---------------|----------------------------------------------------|
//! | 0x09 | ping          | –                                                  |
//! | 0x0a | pong          | –                                                  |
//! | 0x0c | ack           | stream u16 LE, length u24 LE (2), ack id u16 LE    |
//! | 0x0d | data          | stream u16 LE, length u24 LE, ack word u16 LE, data |
//! | 0x0e | end of data   | stream u16 LE                                      |
//! | 0x0f | open stream   | stream u16 LE, length u24 LE, parameters           |
//!
//! A data frame's ack word has bit 15 set when the sender wants an ack; the
//! low bits are the ack id, counted per stream. The client opens a stream
//! with parameters (`{}` for Lightspeed) and the server answers on the same
//! stream with `{"code":200}`. Shared with Instagram.

use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::tungstenite::Message as WsMessage;
use url::Url;

use crate::Error;

const PING: u8 = 0x09;
const PONG: u8 = 0x0a;
const DRAIN: u8 = 0x03;
const DEAUTH: u8 = 0x04;
const EMPTY: u8 = 0x02;
const ACK: u8 = 0x0c;
const DATA: u8 = 0x0d;
const END: u8 = 0x0e;
const OPEN: u8 = 0x0f;

/// The web client's ack ids wrap at 128.
const MAX_ACK_ID: u16 = 128;
/// The web client pings every 30 seconds.
const PING_EVERY: Duration = Duration::from_secs(30);

/// One frame on the gateway socket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Frame {
    Ping,
    Pong,
    Empty,
    /// The server is shutting the connection down; reconnect.
    Drain(u8),
    /// The server no longer accepts the login.
    Deauth,
    Open {
        stream: u16,
        params: Vec<u8>,
    },
    Data {
        stream: u16,
        /// The ack id, when the sender wants this frame acked.
        ack: Option<u16>,
        data: Vec<u8>,
    },
    Ack {
        stream: u16,
        id: u16,
    },
    End {
        stream: u16,
    },
}

fn put_header(out: &mut Vec<u8>, kind: u8, stream: u16, length: usize) {
    out.push(kind);
    out.extend_from_slice(&stream.to_le_bytes());
    out.extend_from_slice(&(length as u32).to_le_bytes()[..3]);
}

impl Frame {
    pub fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Frame::Ping => out.push(PING),
            Frame::Pong => out.push(PONG),
            Frame::Empty => out.push(EMPTY),
            Frame::Drain(reason) => out.extend_from_slice(&[DRAIN, *reason]),
            Frame::Deauth => out.push(DEAUTH),
            Frame::Open { stream, params } => {
                put_header(out, OPEN, *stream, params.len());
                out.extend_from_slice(params);
            }
            Frame::Data { stream, ack, data } => {
                put_header(out, DATA, *stream, data.len() + 2);
                let word = ack.map_or(0, |id| 0x8000 | id);
                out.extend_from_slice(&word.to_le_bytes());
                out.extend_from_slice(data);
            }
            Frame::Ack { stream, id } => {
                put_header(out, ACK, *stream, 2);
                out.extend_from_slice(&id.to_le_bytes());
            }
            Frame::End { stream } => {
                out.push(END);
                out.extend_from_slice(&stream.to_le_bytes());
            }
        }
    }

    /// Decodes every frame in one WebSocket message.
    pub fn decode_all(mut bytes: &[u8]) -> Result<Vec<Frame>, Error> {
        let short = || Error::Protocol("gateway frame cut short".to_owned());
        let mut frames = Vec::new();
        while let Some((&kind, rest)) = bytes.split_first() {
            bytes = rest;
            let frame = match kind {
                PING => Frame::Ping,
                PONG => Frame::Pong,
                EMPTY => Frame::Empty,
                DEAUTH => Frame::Deauth,
                DRAIN => {
                    let (&reason, rest) = bytes.split_first().ok_or_else(short)?;
                    bytes = rest;
                    Frame::Drain(reason)
                }
                END => {
                    let id = bytes.get(..2).ok_or_else(short)?;
                    let stream = u16::from_le_bytes([id[0], id[1]]);
                    bytes = &bytes[2..];
                    Frame::End { stream }
                }
                OPEN | DATA | ACK => {
                    let header = bytes.get(..5).ok_or_else(short)?;
                    let stream = u16::from_le_bytes([header[0], header[1]]);
                    let length = u32::from_le_bytes([header[2], header[3], header[4], 0]) as usize;
                    let payload = bytes.get(5..5 + length).ok_or_else(short)?;
                    bytes = &bytes[5 + length..];
                    match kind {
                        OPEN => Frame::Open {
                            stream,
                            params: payload.to_vec(),
                        },
                        ACK => {
                            let id = payload.get(..2).ok_or_else(short)?;
                            Frame::Ack {
                                stream,
                                id: u16::from_le_bytes([id[0], id[1]]),
                            }
                        }
                        _ => {
                            let word = payload.get(..2).ok_or_else(short)?;
                            let word = u16::from_le_bytes([word[0], word[1]]);
                            Frame::Data {
                                stream,
                                ack: (word & 0x8000 != 0).then_some(word & 0x7fff),
                                data: payload[2..].to_vec(),
                            }
                        }
                    }
                }
                other => {
                    return Err(Error::Protocol(format!(
                        "unknown gateway frame type {other:#04x}"
                    )))
                }
            };
            frames.push(frame);
        }
        Ok(frames)
    }
}

/// What the gateway socket reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DgwEvent {
    /// The server accepted (or refused) a stream: its answer to `open`.
    Opened { stream: u16, params: Vec<u8> },
    /// Data on a stream (already acked).
    Data { stream: u16, data: Vec<u8> },
    /// The server ended a stream.
    Ended { stream: u16 },
    /// The connection is gone; `deauth` when the server refused the login.
    Closed { reason: String, deauth: bool },
}

enum Command {
    Open { stream: u16, params: Vec<u8> },
    Send { stream: u16, data: Vec<u8> },
    End { stream: u16 },
    Close,
}

/// A connected gateway socket. Cheap to clone.
#[derive(Clone)]
pub struct Dgw {
    commands: mpsc::UnboundedSender<Command>,
    next_stream: Arc<std::sync::atomic::AtomicU32>,
}

/// The query of a gateway URL, as the web client builds it.
#[derive(Debug, Clone)]
pub struct DgwParams {
    /// `wss://gateway.facebook.com/ws/lightspeed`
    pub endpoint: Url,
    pub app_id: String,
    pub user_id: String,
    /// `1:0`: cookie login on the web.
    pub auth_type: String,
    pub device_id: String,
    pub region_hint: Option<String>,
}

impl DgwParams {
    pub fn url(&self) -> Url {
        let mut url = self.endpoint.clone();
        {
            let mut query = url.query_pairs_mut();
            query
                .append_pair("x-dgw-appid", &self.app_id)
                .append_pair("x-dgw-appversion", "0")
                .append_pair("x-dgw-authtype", &self.auth_type)
                .append_pair("x-dgw-version", "5")
                .append_pair("x-dgw-uuid", &self.user_id)
                .append_pair("x-dgw-tier", "prod")
                .append_pair("x-dgw-loggingid", &uuid::Uuid::new_v4().to_string());
            if let Some(region) = &self.region_hint {
                query.append_pair("x-dgw-regionhint", region);
            }
            query.append_pair("x-dgw-deviceid", &self.device_id);
        }
        // The web client leaves `:` in `authtype` unescaped.
        Url::parse(&url.as_str().replace("%3A", ":")).unwrap_or(url)
    }
}

impl Dgw {
    /// Opens the socket with the browser's headers (`Cookie`, `Origin`,
    /// `User-Agent`, …) and starts its task.
    pub async fn connect(
        url: &Url,
        headers: &[(String, String)],
    ) -> Result<(Dgw, mpsc::UnboundedReceiver<DgwEvent>), Error> {
        let mut request = url
            .as_str()
            .into_client_request()
            .map_err(|e| Error::Http(format!("gateway request: {e}")))?;
        for (name, value) in headers {
            if let (Ok(name), Ok(value)) = (
                tokio_tungstenite::tungstenite::http::HeaderName::from_bytes(name.as_bytes()),
                HeaderValue::from_str(value),
            ) {
                request.headers_mut().insert(name, value);
            }
        }
        let connector =
            tokio_tungstenite::Connector::Rustls(Arc::new(super::http::tls_config_http1()));
        let (socket, response) =
            tokio_tungstenite::connect_async_tls_with_config(request, None, true, Some(connector))
                .await
                .map_err(|e| match e {
                    tokio_tungstenite::tungstenite::Error::Http(response) => Error::Http(format!(
                        "gateway refused the socket: HTTP {}",
                        response.status()
                    )),
                    other => Error::Http(format!("gateway: {other}")),
                })?;
        tracing::debug!(status = %response.status(), "gateway socket open");
        let (commands, receiver) = mpsc::unbounded_channel();
        let (events, events_receiver) = mpsc::unbounded_channel();
        tokio::spawn(run(socket, receiver, events));
        Ok((
            Dgw {
                commands,
                next_stream: Arc::new(std::sync::atomic::AtomicU32::new(0)),
            },
            events_receiver,
        ))
    }

    /// Opens a new stream with `params` and returns its id.
    pub fn open(&self, params: Vec<u8>) -> u16 {
        let stream = (self
            .next_stream
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            % u32::from(u16::MAX)) as u16;
        let _ = self.commands.send(Command::Open { stream, params });
        stream
    }

    /// Sends data on a stream, asking for an ack.
    pub fn send(&self, stream: u16, data: Vec<u8>) {
        let _ = self.commands.send(Command::Send { stream, data });
    }

    pub fn end(&self, stream: u16) {
        let _ = self.commands.send(Command::End { stream });
    }

    pub fn close(&self) {
        let _ = self.commands.send(Command::Close);
    }

    pub fn is_closed(&self) -> bool {
        self.commands.is_closed()
    }
}

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn run(
    socket: Socket,
    mut commands: mpsc::UnboundedReceiver<Command>,
    events: mpsc::UnboundedSender<DgwEvent>,
) {
    let (mut sink, mut stream) = socket.split();
    let mut ack_ids: std::collections::HashMap<u16, u16> = std::collections::HashMap::new();
    let mut ping = tokio::time::interval(PING_EVERY);
    ping.tick().await;
    let reason = loop {
        tokio::select! {
            command = commands.recv() => {
                let frame = match command {
                    Some(Command::Open { stream, params }) => Frame::Open { stream, params },
                    Some(Command::Send { stream, data }) => {
                        let id = ack_ids.entry(stream).or_insert(0);
                        let ack = *id;
                        *id = (*id + 1) % MAX_ACK_ID;
                        Frame::Data { stream, ack: Some(ack), data }
                    }
                    Some(Command::End { stream }) => {
                        ack_ids.remove(&stream);
                        Frame::End { stream }
                    }
                    Some(Command::Close) | None => {
                        let _ = sink.send(WsMessage::Close(None)).await;
                        break ("closed by the client".to_owned(), false);
                    }
                };
                let mut bytes = Vec::new();
                frame.encode(&mut bytes);
                if let Err(e) = sink.send(WsMessage::binary(bytes)).await {
                    break (format!("gateway send: {e}"), false);
                }
            }
            _ = ping.tick() => {
                if let Err(e) = sink.send(WsMessage::binary(vec![PING])).await {
                    break (format!("gateway ping: {e}"), false);
                }
            }
            message = stream.next() => {
                let bytes = match message {
                    Some(Ok(WsMessage::Binary(bytes))) => bytes,
                    Some(Ok(WsMessage::Close(close))) => {
                        let deauth = close.as_ref().is_some_and(|c| u16::from(c.code) == 4003);
                        break (format!("gateway closed: {close:?}"), deauth);
                    }
                    Some(Ok(_)) => continue,
                    Some(Err(e)) => break (format!("gateway: {e}"), false),
                    None => break ("gateway closed".to_owned(), false),
                };
                let frames = match Frame::decode_all(&bytes) {
                    Ok(frames) => frames,
                    Err(e) => {
                        tracing::warn!("{e}");
                        continue;
                    }
                };
                let mut deauth = None;
                for frame in frames {
                    match frame {
                        Frame::Data { stream, ack, data } => {
                            if let Some(id) = ack {
                                let mut bytes = Vec::new();
                                Frame::Ack { stream, id }.encode(&mut bytes);
                                let _ = sink.send(WsMessage::binary(bytes)).await;
                            }
                            let _ = events.send(DgwEvent::Data { stream, data });
                        }
                        Frame::Open { stream, params } => {
                            let _ = events.send(DgwEvent::Opened { stream, params });
                        }
                        Frame::End { stream } => {
                            // Answer the server's end with ours, as the web client does.
                            if ack_ids.remove(&stream).is_some() {
                                let mut bytes = Vec::new();
                                Frame::End { stream }.encode(&mut bytes);
                                let _ = sink.send(WsMessage::binary(bytes)).await;
                            }
                            let _ = events.send(DgwEvent::Ended { stream });
                        }
                        Frame::Ping => {
                            let _ = sink.send(WsMessage::binary(vec![PONG])).await;
                        }
                        Frame::Deauth => deauth = Some(("the gateway refused the login".to_owned(), true)),
                        Frame::Drain(reason) => deauth = Some((format!("the gateway is draining (reason {reason})"), false)),
                        Frame::Pong | Frame::Ack { .. } | Frame::Empty => {}
                    }
                }
                if let Some(reason) = deauth {
                    break reason;
                }
            }
        }
    };
    let _ = events.send(DgwEvent::Closed {
        reason: reason.0,
        deauth: reason.1,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(text: &str) -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn decodes_the_web_clients_frames() {
        // Open stream 0 with `{}`, then data on stream 0 asking for ack 0.
        let bytes = hex("0f00000200007b7d0d00000500000080616263");
        assert_eq!(
            Frame::decode_all(&bytes).unwrap(),
            vec![
                Frame::Open {
                    stream: 0,
                    params: b"{}".to_vec()
                },
                Frame::Data {
                    stream: 0,
                    ack: Some(0),
                    data: b"abc".to_vec()
                }
            ]
        );
        assert_eq!(
            Frame::decode_all(&hex("0c02000200000000")).unwrap(),
            vec![Frame::Ack { stream: 2, id: 0 }]
        );
        assert_eq!(
            Frame::decode_all(&hex("0e0200")).unwrap(),
            vec![Frame::End { stream: 2 }]
        );
        assert_eq!(Frame::decode_all(&hex("0a")).unwrap(), vec![Frame::Pong]);
    }

    #[test]
    fn encodes_what_it_decodes() {
        let frames = vec![
            Frame::Open {
                stream: 7,
                params: b"{}".to_vec(),
            },
            Frame::Data {
                stream: 7,
                ack: Some(3),
                data: b"{\"x\":1}".to_vec(),
            },
            Frame::Ack { stream: 7, id: 3 },
            Frame::End { stream: 7 },
            Frame::Ping,
        ];
        let mut bytes = Vec::new();
        for frame in &frames {
            frame.encode(&mut bytes);
        }
        assert_eq!(Frame::decode_all(&bytes).unwrap(), frames);
        let mut data = Vec::new();
        Frame::Data {
            stream: 0,
            ack: Some(0),
            data: vec![],
        }
        .encode(&mut data);
        assert_eq!(
            data,
            hex("0d0000020000")
                .into_iter()
                .chain([0x00, 0x80])
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn builds_the_web_clients_url() {
        let params = DgwParams {
            endpoint: Url::parse("wss://gateway.facebook.com/ws/lightspeed").unwrap(),
            app_id: "2220391788200892".into(),
            user_id: "100".into(),
            auth_type: "1:0".into(),
            device_id: "d".into(),
            region_hint: Some("ATN".into()),
        };
        let url = params.url().to_string();
        assert!(url.starts_with("wss://gateway.facebook.com/ws/lightspeed?x-dgw-appid=2220391788200892&x-dgw-appversion=0&x-dgw-authtype=1:0&x-dgw-version=5&x-dgw-uuid=100&x-dgw-tier=prod&x-dgw-loggingid="));
        assert!(url.ends_with("&x-dgw-regionhint=ATN&x-dgw-deviceid=d"));
    }
}
