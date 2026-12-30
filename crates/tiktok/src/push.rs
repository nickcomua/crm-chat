//! The `im-ws` push socket: new messages, reactions and read marks as they
//! happen. Frames are protobuf `Frame`s holding the same `Response` the HTTP
//! requests answer with. Nothing is sent on it but the page's `hi` heartbeat.

use crate::error::{Error, Result};
use crate::im::{md5_hex, Im, Message};
use crate::proto as pb;
use crate::web::query_string;
use futures_util::{SinkExt, StreamExt};
use prost::Message as _;
use std::collections::BTreeMap;
use std::time::Duration;
use tokio::time::{Instant, Interval, MissedTickBehavior};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::tungstenite::Message as WsMessage;

/// What the page's IM SDK is configured with (public, in its JavaScript).
const APP_ID: &str = "1459";
const APP_KEY: &str = "e1bd35ec9db7b8d846de66ed140b1ad9";
const ACCESS_SALT: &str = "f8a69f1719916z";
const FP_ID: &str = "9";
/// `Frame.service` of IM frames; others are dropped, as the page does.
const SERVICE: i32 = 5;

const HEARTBEAT: Duration = Duration::from_secs(15);
/// The page calls a socket idle after 1.5 heartbeats plus this long without
/// hearing anything.
const IDLE: Duration = Duration::from_millis(30_000 + 22_500);
const CONNECT: Duration = Duration::from_secs(20);

const NEW_MESSAGE: i32 = 500;
const MARK_READ: i32 = 501;
const INPUT_STATUS: i32 = 510;

/// `message_type` of a push that carries a message's new reactions.
const TYPE_PROPERTY_UPDATE: i32 = 70_002;
/// From here up, message types are commands to the client, not messages.
const TYPE_COMMANDS: i32 = 50_000;

/// One thing the socket reported.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// A message arrived, sent by anyone, this account's other clients too.
    Message(Box<Message>),
    /// A message's reactions changed; `reactions` is the whole new set.
    Reactions {
        conversation_id: String,
        client_id: String,
        server_id: i64,
        reactions: BTreeMap<String, Vec<i64>>,
    },
    /// `user_id` has read the chat up to `index`.
    Read {
        conversation_id: String,
        user_id: i64,
        index: i64,
    },
    /// Someone is typing.
    Typing { conversation_id: String },
    /// A push this client has no use for: its command and message type.
    Other { cmd: i32, message_type: Option<i32> },
}

pub struct Push {
    ws: tokio_tungstenite::WebSocketStream<crm_chat_chrome_net::wreq::Upgraded>,
    heartbeat: Interval,
    heard: Instant,
}

impl Push {
    /// Opens the socket as the page does.
    pub async fn connect(im: &Im) -> Result<Push> {
        tokio::time::timeout(CONNECT, Self::open(im))
            .await
            .map_err(|_| Error::WebSocket("connecting took too long".into()))?
    }

    async fn open(im: &Im) -> Result<Push> {
        let web = im.web();
        let browser = web.browser();
        let url = format!("{}?{}", im.domains().im_frontier, url_query(im));
        // The URL carries the session's tokens: errors name the host only.
        let parsed =
            url::Url::parse(&url).map_err(|e| Error::WebSocket(format!("bad address: {e}")))?;
        let host = parsed.host_str().unwrap_or_default().to_owned();
        let fail = |e: &dyn std::fmt::Display| Error::WebSocket(format!("{host}: {e}"));
        let mut request = url.as_str().into_client_request().map_err(|e| fail(&e))?;
        let headers = request.headers_mut();
        let mut put = |name: &'static str, value: &str| {
            if let Ok(value) = HeaderValue::from_str(value) {
                headers.insert(name, value);
            }
        };
        put("origin", "https://www.tiktok.com");
        put("user-agent", &browser.user_agent);
        put(
            "accept-language",
            if browser.accept_language.is_empty() {
                "en-US,en;q=0.9"
            } else {
                &browser.accept_language
            },
        );
        put("cache-control", "no-cache");
        put("pragma", "no-cache");
        put("sec-websocket-protocol", "binary, base64, pbbp2");
        put("cookie", &web.jar().header(&host));
        // TLS as the browser's Chrome (`crm-chat-chrome-net`), offering only
        // http/1.1, as Chrome does for a WebSocket.
        let client = crm_chat_chrome_net::websocket_client(&browser.user_agent);
        let upgraded = crm_chat_chrome_net::websocket_request(&client, request)
            .await
            .map_err(|e| fail(&e))?;
        let ws = tokio_tungstenite::WebSocketStream::from_raw_socket(
            upgraded.stream,
            tokio_tungstenite::tungstenite::protocol::Role::Client,
            None,
        )
        .await;
        let mut heartbeat = tokio::time::interval(HEARTBEAT);
        heartbeat.set_missed_tick_behavior(MissedTickBehavior::Delay);
        Ok(Push {
            ws,
            heartbeat,
            heard: Instant::now(),
        })
    }

    /// The next event; `None` once TikTok closed the socket. An error means
    /// the socket is dead: connect again and read what was missed from the
    /// history.
    ///
    /// Cancel-safe: dropping the future loses no event.
    pub async fn next(&mut self) -> Result<Option<Event>> {
        loop {
            let idle = self.heard + IDLE;
            let received = tokio::select! {
                received = self.ws.next() => received,
                _ = self.heartbeat.tick() => {
                    self.ws.send(WsMessage::text("hi")).await.map_err(|e| Error::WebSocket(e.to_string()))?;
                    continue;
                }
                () = tokio::time::sleep_until(idle) => return Err(Error::WebSocket("nothing heard for too long".into())),
            };
            self.heard = Instant::now();
            match received {
                Some(Ok(WsMessage::Binary(bytes))) => {
                    if let Some(event) = decode(&bytes)? {
                        return Ok(Some(event));
                    }
                }
                Some(Ok(WsMessage::Close(_))) | None => return Ok(None),
                // Heartbeat answers and control frames.
                Some(Ok(_)) => {}
                Some(Err(e)) => return Err(Error::WebSocket(e.to_string())),
            }
        }
    }
}

/// The socket address's query; empty values are left out, as the page does.
fn url_query(im: &Im) -> String {
    let web = im.web();
    let device_id = web.browser().device_id;
    let access_key = md5_hex(format!("{FP_ID}{APP_KEY}{device_id}{ACCESS_SALT}").as_bytes());
    let ms_token = web.cookie("msToken").unwrap_or_default();
    let pairs: Vec<(&str, &str)> = [
        ("aid", APP_ID),
        ("fpid", FP_ID),
        ("device_id", &device_id),
        ("access_key", &access_key),
        ("device_platform", "web"),
        ("version_code", "1.0.0"),
        ("Web-Sdk-Ms-Token", &ms_token),
    ]
    .into_iter()
    .filter(|(_, value)| !value.is_empty())
    .collect();
    let mut text = query_string(&pairs);
    // The cookie's value is percent-encoded already.
    if let Some(ttwid) = web.cookie("ttwid") {
        text.push_str(&format!("&ttwid={ttwid}"));
    }
    text
}

/// Reads one frame; `None` when it is not an IM push.
fn decode(bytes: &[u8]) -> Result<Option<Event>> {
    // The page treats a `hi` as a heartbeat answer, whatever its type.
    if bytes == b"hi" {
        return Ok(None);
    }
    let frame = pb::Frame::decode(bytes)?;
    let Some(payload) = frame.payload.filter(|_| frame.service == SERVICE) else {
        return Ok(None);
    };
    let payload = match frame.payload_encoding.as_deref() {
        Some("__lz4") => {
            lz4_block(&payload).ok_or_else(|| Error::Protocol("push: bad LZ4 block".into()))?
        }
        _ => payload,
    };
    Ok(Some(event(pb::Response::decode(payload.as_slice())?)))
}

fn event(response: pb::Response) -> Event {
    let cmd = response.cmd.unwrap_or_default();
    let body = response.body.unwrap_or_default();
    match cmd {
        NEW_MESSAGE => {
            let Some(raw) = body.has_new_message_notify.and_then(|n| n.message) else {
                return Event::Other {
                    cmd,
                    message_type: None,
                };
            };
            let message = Message::from_body(&raw);
            match message.kind {
                TYPE_PROPERTY_UPDATE => Event::Reactions {
                    conversation_id: message.conversation_id,
                    client_id: message.client_id,
                    server_id: message.server_id,
                    reactions: message.reactions,
                },
                kind if kind >= TYPE_COMMANDS => Event::Other {
                    cmd,
                    message_type: Some(kind),
                },
                _ => Event::Message(Box::new(message)),
            }
        }
        MARK_READ => match body.mark_conversation_read_notify {
            Some(read) => Event::Read {
                conversation_id: read.conversation_id.unwrap_or_default(),
                user_id: read.user_id.unwrap_or_default(),
                index: read.read_index.unwrap_or_default(),
            },
            None => Event::Other {
                cmd,
                message_type: None,
            },
        },
        INPUT_STATUS => Event::Typing {
            conversation_id: body
                .input_status_notify
                .and_then(|n| n.conversation_id)
                .unwrap_or_default(),
        },
        _ => Event::Other {
            cmd,
            message_type: None,
        },
    }
}

/// The most a push may unpack to, against a corrupt or hostile block.
const MAX_UNPACKED: usize = 16 * 1024 * 1024;

/// Unpacks one raw LZ4 block (no frame header, no stored length).
fn lz4_block(input: &[u8]) -> Option<Vec<u8>> {
    fn length(input: &[u8], at: &mut usize, nibble: u8) -> Option<usize> {
        let mut total = usize::from(nibble);
        if nibble == 15 {
            loop {
                let byte = *input.get(*at)?;
                *at += 1;
                total = total.checked_add(usize::from(byte))?;
                if byte != 255 {
                    break;
                }
            }
        }
        Some(total)
    }
    let mut out = Vec::with_capacity(input.len().saturating_mul(3).min(MAX_UNPACKED));
    let mut at = 0;
    while at < input.len() {
        let token = input[at];
        at += 1;
        let literals = length(input, &mut at, token >> 4)?;
        let end = at.checked_add(literals)?;
        out.extend_from_slice(input.get(at..end)?);
        at = end;
        // The last sequence has literals only.
        if at == input.len() {
            break;
        }
        let offset = usize::from(u16::from_le_bytes([*input.get(at)?, *input.get(at + 1)?]));
        at += 2;
        let matched = length(input, &mut at, token & 15)?.checked_add(4)?;
        let from = out.len().checked_sub(offset).filter(|_| offset > 0)?;
        if out.len().checked_add(matched)? > MAX_UNPACKED {
            return None;
        }
        // Byte by byte: a match may overlap what it is writing.
        for i in 0..matched {
            out.push(out[from + i]);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(payload: Vec<u8>, encoding: Option<&str>, service: i32) -> Vec<u8> {
        pb::Frame {
            service,
            method: 1,
            payload: Some(payload),
            payload_encoding: encoding.map(str::to_owned),
            ..Default::default()
        }
        .encode_to_vec()
    }

    fn response(cmd: i32, body: pb::ResponseBody) -> Vec<u8> {
        pb::Response {
            cmd: Some(cmd),
            body: Some(body),
            ..Default::default()
        }
        .encode_to_vec()
    }

    fn new_message(message: pb::MessageBody) -> Vec<u8> {
        response(
            NEW_MESSAGE,
            pb::ResponseBody {
                has_new_message_notify: Some(pb::NewMessageNotify {
                    message: Some(message),
                    ..Default::default()
                }),
                ..Default::default()
            },
        )
    }

    #[test]
    fn unpacks_lz4_blocks() {
        assert_eq!(
            lz4_block(&[0x50, b'h', b'e', b'l', b'l', b'o']).unwrap(),
            b"hello"
        );
        // "ab", then 8 bytes copied from 2 back (overlapping), then "!".
        assert_eq!(
            lz4_block(&[0x24, b'a', b'b', 2, 0, 0x10, b'!']).unwrap(),
            b"ababababab!"
        );
        // 15 + 5 literals need a length byte.
        let mut long = vec![0xf0, 5];
        long.extend([b'x'; 20]);
        assert_eq!(lz4_block(&long).unwrap(), [b'x'; 20]);
    }

    #[test]
    fn refuses_broken_lz4_blocks() {
        for bad in [
            &[0x50, b'h'][..],
            &[0x14, b'a', 2, 0],
            &[0x14, b'a', 0, 0],
            &[0xf0],
            &[0x10, b'a', 1],
        ] {
            assert_eq!(lz4_block(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn reads_a_pushed_message() {
        let message = pb::MessageBody {
            conversation_id: Some("0:1:1:2".into()),
            message_type: Some(7),
            sender: Some(2),
            content: Some(r#"{"aweType":0,"text":"hey"}"#.into()),
            ..Default::default()
        };
        let Some(Event::Message(m)) = decode(&frame(new_message(message), None, SERVICE)).unwrap()
        else {
            panic!("not a message");
        };
        assert_eq!((m.text.as_deref(), m.sender), (Some("hey"), 2));
    }

    #[test]
    fn reads_a_pushed_read_mark() {
        let notify = pb::MarkConversationReadNotify {
            conversation_id: Some("0:1:1:2".into()),
            user_id: Some(2),
            read_index: Some(9),
            ..Default::default()
        };
        let body = pb::ResponseBody {
            mark_conversation_read_notify: Some(notify),
            ..Default::default()
        };
        assert_eq!(
            decode(&frame(response(MARK_READ, body), None, SERVICE)).unwrap(),
            Some(Event::Read {
                conversation_id: "0:1:1:2".into(),
                user_id: 2,
                index: 9
            })
        );
    }

    #[test]
    fn ignores_heartbeats_and_other_services() {
        assert_eq!(decode(b"hi").unwrap(), None);
        assert_eq!(decode(&frame(vec![1], None, 1)).unwrap(), None);
    }
}
