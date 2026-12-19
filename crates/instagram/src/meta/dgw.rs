//! Meta's gateway ("DGW") WebSocket: `wss://gateway.instagram.com/ws/<service>`
//! (and `gateway.facebook.com` for Messenger). Read from the frames
//! www.instagram.com exchanges with it.
//!
//! A WebSocket message carries one or more frames:
//!
//! ```text
//! [kind u8][stream u16 LE][length u24 LE][payload; length bytes]
//! ```
//!
//! except a ping (`09`) and a pong (`0a`), which are one byte. Kinds seen:
//! `0f` opens a stream (the client sends `{}`, the server answers
//! `{"code":200}`), `0d` carries data, `0c` acknowledges data. A data
//! payload starts with a u16 LE sequence number per direction and stream;
//! its top bit asks for an acknowledgement, which is an `0c` frame whose
//! payload is that number. The browser pings every ten seconds.
//!
//! Shared with Messenger.

use std::sync::Arc;

use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio_rustls::client::TlsStream;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::tungstenite::Message as WsMessage;
use tokio_tungstenite::WebSocketStream;
use url::Url;

use super::http::{websocket_tls_config, Http};
use crate::Error;

const PING: u8 = 0x09;
const PONG: u8 = 0x0a;
const ACK: u8 = 0x0c;
const DATA: u8 = 0x0d;
const OPEN: u8 = 0x0f;
const ACK_WANTED: u16 = 0x8000;

/// One gateway frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Frame {
    Ping,
    Pong,
    /// Opens (client) or confirms (server) a stream; the payload is JSON.
    Open {
        stream: u16,
        payload: Vec<u8>,
    },
    Data {
        stream: u16,
        seq: u16,
        ack_wanted: bool,
        payload: Vec<u8>,
    },
    Ack {
        stream: u16,
        seq: u16,
    },
    /// A kind this client does not know.
    Other {
        kind: u8,
        stream: u16,
        payload: Vec<u8>,
    },
}

fn header(out: &mut Vec<u8>, kind: u8, stream: u16, length: usize) {
    out.push(kind);
    out.extend_from_slice(&stream.to_le_bytes());
    out.extend_from_slice(&(length as u32).to_le_bytes()[..3]);
}

impl Frame {
    pub fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Frame::Ping => out.push(PING),
            Frame::Pong => out.push(PONG),
            Frame::Open { stream, payload } => {
                header(out, OPEN, *stream, payload.len());
                out.extend_from_slice(payload);
            }
            Frame::Data {
                stream,
                seq,
                ack_wanted,
                payload,
            } => {
                header(out, DATA, *stream, payload.len() + 2);
                let seq = seq | if *ack_wanted { ACK_WANTED } else { 0 };
                out.extend_from_slice(&seq.to_le_bytes());
                out.extend_from_slice(payload);
            }
            Frame::Ack { stream, seq } => {
                header(out, ACK, *stream, 2);
                out.extend_from_slice(&seq.to_le_bytes());
            }
            Frame::Other {
                kind,
                stream,
                payload,
            } => {
                header(out, *kind, *stream, payload.len());
                out.extend_from_slice(payload);
            }
        }
    }

    /// Several frames as one WebSocket message.
    pub fn encode_all(frames: &[Frame]) -> Vec<u8> {
        let mut out = Vec::new();
        for frame in frames {
            frame.encode(&mut out);
        }
        out
    }

    /// The frames of one WebSocket message.
    pub fn decode_all(mut bytes: &[u8]) -> Result<Vec<Frame>, Error> {
        let mut frames = Vec::new();
        if bytes == [PING] {
            return Ok(vec![Frame::Ping]);
        }
        if bytes == [PONG] {
            return Ok(vec![Frame::Pong]);
        }
        while !bytes.is_empty() {
            if bytes.len() < 6 {
                return Err(Error::Protocol(format!(
                    "gateway frame of {} bytes has no header",
                    bytes.len()
                )));
            }
            let kind = bytes[0];
            let stream = u16::from_le_bytes([bytes[1], bytes[2]]);
            let length = u32::from_le_bytes([bytes[3], bytes[4], bytes[5], 0]) as usize;
            let Some(payload) = bytes.get(6..6 + length) else {
                return Err(Error::Protocol(format!(
                    "gateway frame says {length} bytes, has {}",
                    bytes.len() - 6
                )));
            };
            let frame = match kind {
                OPEN => Frame::Open {
                    stream,
                    payload: payload.to_vec(),
                },
                DATA if payload.len() >= 2 => {
                    let seq = u16::from_le_bytes([payload[0], payload[1]]);
                    Frame::Data {
                        stream,
                        seq: seq & !ACK_WANTED,
                        ack_wanted: seq & ACK_WANTED != 0,
                        payload: payload[2..].to_vec(),
                    }
                }
                ACK if payload.len() >= 2 => Frame::Ack {
                    stream,
                    seq: u16::from_le_bytes([payload[0], payload[1]]) & !ACK_WANTED,
                },
                _ => Frame::Other {
                    kind,
                    stream,
                    payload: payload.to_vec(),
                },
            };
            frames.push(frame);
            bytes = &bytes[6 + length..];
        }
        Ok(frames)
    }
}

/// One gateway connection.
pub struct Socket {
    ws: WebSocketStream<TlsStream<TcpStream>>,
}

impl Socket {
    /// Opens `url` as the page does: the account's cookies, the browser's
    /// user agent and language, and the site as `Origin`.
    pub async fn connect(url: &Url, http: &Http) -> Result<Self, Error> {
        let host = url
            .host_str()
            .ok_or_else(|| Error::Http(format!("{url}: no host")))?
            .to_owned();
        let port = url.port().unwrap_or(443);
        let tcp = TcpStream::connect((host.as_str(), port))
            .await
            .map_err(|e| Error::Http(format!("{host}: {e}")))?;
        let name = rustls::pki_types::ServerName::try_from(host.clone())
            .map_err(|e| Error::Http(format!("{host}: {e}")))?;
        let tls = tokio_rustls::TlsConnector::from(Arc::clone(&websocket_tls_config()))
            .connect(name, tcp)
            .await
            .map_err(|e| Error::Http(format!("{host}: TLS: {e}")))?;
        let mut request = url
            .as_str()
            .into_client_request()
            .map_err(|e| Error::Http(format!("{url}: {e}")))?;
        let headers = request.headers_mut();
        let mut put = |name: &'static str, value: &str| {
            if let Ok(value) = HeaderValue::from_str(value) {
                headers.insert(name, value);
            }
        };
        put("origin", http.origin().as_str().trim_end_matches('/'));
        put("user-agent", &http.identity().user_agent);
        put("accept-language", &http.identity().accept_language);
        put("cache-control", "no-cache");
        put("pragma", "no-cache");
        if let Some(cookie) = http.cookie_header(url) {
            put("cookie", &cookie);
        }
        let (ws, response) = tokio_tungstenite::client_async(request, tls)
            .await
            .map_err(|e| Error::Http(format!("{url}: {e}")))?;
        tracing::debug!(status = %response.status(), "gateway connected");
        Ok(Self { ws })
    }

    pub async fn send(&mut self, frames: &[Frame]) -> Result<(), Error> {
        self.ws
            .send(WsMessage::binary(Frame::encode_all(frames)))
            .await
            .map_err(|e| Error::Http(format!("gateway: {e}")))
    }

    /// The next message's frames; `None` once the gateway closed.
    pub async fn receive(&mut self) -> Result<Option<Vec<Frame>>, Error> {
        loop {
            match self.ws.next().await {
                Some(Ok(WsMessage::Binary(bytes))) => return Frame::decode_all(&bytes).map(Some),
                Some(Ok(WsMessage::Close(frame))) => {
                    tracing::debug!(?frame, "gateway closed");
                    return Ok(None);
                }
                Some(Ok(_)) => continue,
                Some(Err(e)) => return Err(Error::Http(format!("gateway: {e}"))),
                None => return Ok(None),
            }
        }
    }

    pub async fn close(mut self) {
        let _ = self.ws.close(None).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(text: &str) -> Vec<u8> {
        text.split_whitespace()
            .map(|b| u8::from_str_radix(b, 16).unwrap())
            .collect()
    }

    /// The browser's first message on `/ws/lightspeed`: open stream 0 with
    /// `{}`, then data with sequence 0 asking for an acknowledgement.
    #[test]
    fn decodes_open_and_data_in_one_message() {
        let mut bytes = hex("0f 00 00 02 00 00 7b 7d 0d 00 00 04 00 00 00 80 7b 7d");
        let frames = Frame::decode_all(&bytes).unwrap();
        assert_eq!(
            frames,
            vec![
                Frame::Open {
                    stream: 0,
                    payload: b"{}".to_vec()
                },
                Frame::Data {
                    stream: 0,
                    seq: 0,
                    ack_wanted: true,
                    payload: b"{}".to_vec()
                }
            ]
        );
        assert_eq!(Frame::encode_all(&frames), bytes);
        bytes.truncate(10);
        assert!(Frame::decode_all(&bytes).is_err());
    }

    #[test]
    fn decodes_acks_pings_and_streams() {
        assert_eq!(
            Frame::decode_all(&hex("0c 00 00 02 00 00 12 00")).unwrap(),
            vec![Frame::Ack {
                stream: 0,
                seq: 0x12
            }]
        );
        assert_eq!(Frame::decode_all(&[0x09]).unwrap(), vec![Frame::Ping]);
        assert_eq!(Frame::decode_all(&[0x0a]).unwrap(), vec![Frame::Pong]);
        // The server's answer on stream 1 of /ws/streamcontroller.
        let frames = Frame::decode_all(&hex("0d 01 00 04 00 00 04 80 7b 7d")).unwrap();
        assert_eq!(
            frames,
            vec![Frame::Data {
                stream: 1,
                seq: 4,
                ack_wanted: true,
                payload: b"{}".to_vec()
            }]
        );
        assert_eq!(
            Frame::encode_all(&[Frame::Ack { stream: 1, seq: 4 }]),
            hex("0c 01 00 02 00 00 04 00")
        );
    }

    #[test]
    fn lengths_are_three_bytes() {
        let payload = vec![b'x'; 70_000];
        let bytes = Frame::encode_all(&[Frame::Open {
            stream: 0,
            payload: payload.clone(),
        }]);
        assert_eq!(&bytes[3..6], &[0x70, 0x11, 0x01]);
        assert_eq!(
            Frame::decode_all(&bytes).unwrap(),
            vec![Frame::Open { stream: 0, payload }]
        );
    }
}
