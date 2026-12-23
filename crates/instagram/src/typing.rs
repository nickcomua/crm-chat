//! "typing…", both ways, over two further services of the gateway, as the
//! web client has them (known from mautrix-meta's `instameow`, 2026-12;
//! *unverified* here).
//!
//! - Heard over `streamcontroller`: one stream subscribed to
//!   `XDT_DIRECT_REALTIME_EVENT`, whose data are JSON patches with who
//!   types in which chat.
//! - Told over `mqttbypass`: `indicate_activity`, as a message to the
//!   topic `/ig_send_message`. That socket is opened by the first one told
//!   and closed when none was for a while, so nothing is told, and nobody
//!   asked, before the person types.
//!
//! Both name a chat by its long legacy id and carry Thrift.

use std::time::Duration;

use tokio::sync::mpsc;
use url::Url;

use crate::live::Link;
use crate::meta::dgw::Frame;
use crate::meta::http::Http;
use crate::stream::{address, data, wait_for, Stream, Who, PING, STREAM};
use crate::thrift::{Struct, Value};
use crate::{Client, Error};

/// The subscription's query (`IGDTypingIndicatorClientSubscription`), as
/// Instagram's own public page code names it (2026-12-23).
const DOC_ID: &str = "28367799366176340";
/// How long the socket for telling stays open after the last thing told.
const IDLE: Duration = Duration::from_secs(90);

/// Someone began or stopped typing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Typed {
    /// The chat's long legacy id.
    pub thread: String,
    /// By Instagram's user id.
    pub user: String,
    pub typing: bool,
}

/// Who is typing, as it happens.
pub(crate) struct Heard(Stream);

impl Heard {
    async fn connect(http: &Http, gateway: &Url, who: &Who) -> Result<Self, Error> {
        let headers = [
            ("XRSS-method", "FBGQLS:XDT_DIRECT_REALTIME_EVENT"),
            ("XRSS-doc_id", DOC_ID),
            ("XRSS-routing_hint", "IGDTypingIndicatorClientSubscription"),
        ];
        let input = serde_json::json!({
            "input_data": {"user_id": who.user_id},
            "%options": {"useOSSResponseFormat": true, "client_has_ods_usecase_counters": true},
        });
        let stream = Stream::open(http, gateway, who, &headers, &input).await?;
        Ok(Self(stream))
    }

    /// Who typed or stopped; `None` once the gateway closed.
    pub async fn next(&mut self) -> Result<Option<Vec<Typed>>, Error> {
        loop {
            let came = self.0.receive().await?;
            let Some(told) = self.0.take(came).await? else {
                return Ok(None);
            };
            let typed: Vec<Typed> = told.iter().flat_map(|json| read(json)).collect();
            if !typed.is_empty() {
                return Ok(Some(typed));
            }
        }
    }
}

/// The typing an event of the subscription tells of. Its other events are
/// not for this client.
fn read(json: &[u8]) -> Vec<Typed> {
    let Ok(event) = serde_json::from_slice::<Event>(json) else {
        return Vec::new();
    };
    let patches = event.data.event.map(|event| event.data).unwrap_or_default();
    patches.iter().filter_map(Patch::typed).collect()
}

#[derive(serde::Deserialize)]
struct Event {
    data: EventData,
}

#[derive(serde::Deserialize)]
struct EventData {
    #[serde(rename = "xdt_direct_realtime_event")]
    event: Option<Patches>,
}

#[derive(serde::Deserialize)]
struct Patches {
    #[serde(default)]
    data: Vec<Patch>,
}

/// A change to what the web client keeps of the inbox.
#[derive(serde::Deserialize)]
struct Patch {
    #[serde(default)]
    op: String,
    #[serde(default)]
    path: String,
    #[serde(default)]
    value: serde_json::Value,
}

#[derive(serde::Deserialize)]
struct Indicator {
    sender_id: serde_json::Value,
    #[serde(default)]
    activity_status: i64,
}

impl Patch {
    /// `/direct_v2/threads/<thread>/activity_indicator_id/<id>`, with the
    /// indicator as an object or as its JSON in a text.
    fn typed(&self) -> Option<Typed> {
        if self.op != "add" {
            return None;
        }
        let path = self.path.strip_prefix("/direct_v2/threads/")?;
        let (thread, _) = path.split_once("/activity_indicator_id/")?;
        let indicator: Indicator = match &self.value {
            serde_json::Value::String(text) => serde_json::from_str(text).ok()?,
            value => serde_json::from_value(value.clone()).ok()?,
        };
        let user = match indicator.sender_id {
            serde_json::Value::String(id) => id,
            serde_json::Value::Number(id) => id.to_string(),
            _ => return None,
        };
        Some(Typed {
            thread: thread.to_owned(),
            user,
            typing: indicator.activity_status != 0,
        })
    }
}

/// The socket this account's typing is told over, while it is open.
#[derive(Default)]
pub(crate) struct Teller(tokio::sync::Mutex<Option<mpsc::UnboundedSender<Vec<u8>>>>);

impl Teller {
    /// Tells a chat, by its legacy id, that this account types or stopped.
    pub async fn tell(
        &self,
        http: &Http,
        gateway: &Url,
        who: &Who,
        thread: &str,
        typing: bool,
    ) -> Result<(), Error> {
        let message = serde_json::json!({
            "action": "indicate_activity",
            "activity_status": i32::from(typing),
            "client_context": "",
            "thread_id": thread,
        });
        let publish = Struct(vec![
            (1, Value::Bytes(message.to_string().into_bytes())),
            (2, Value::Bytes(b"/ig_send_message".to_vec())),
        ]);
        let message = Struct(vec![(2, Value::Struct(publish))]).encode();
        let mut open = self.0.lock().await;
        if let Some(socket) = open.as_ref() {
            if socket.send(message.clone()).is_ok() {
                return Ok(());
            }
        }
        *open = None;
        // Nothing was told that would have to be taken back.
        if !typing {
            return Ok(());
        }
        let link = connect_teller(http, gateway, who).await?;
        let (socket, told) = mpsc::unbounded_channel();
        tokio::spawn(keep_telling(link, told));
        let _ = socket.send(message);
        *open = Some(socket);
        Ok(())
    }
}

async fn connect_teller(http: &Http, gateway: &Url, who: &Who) -> Result<Link, Error> {
    let logging = uuid::Uuid::new_v4().to_string();
    let last = ("x-dgw-loggingid", logging.as_str());
    let mut link = Link::connect(&address(gateway, "mqttbypass", who, last), http).await?;
    let topics = Struct(vec![(1, Value::Texts(Vec::new()))]);
    let connect = Struct(vec![
        (1, Value::Int(0)),
        (2, Value::Int(0)),
        (3, Value::Bytes(Vec::new())),
        (4, Value::Bytes(who.device_id.clone().into_bytes())),
        (5, Value::Bytes(Vec::new())),
        (6, Value::Struct(topics)),
    ]);
    let hello = Struct(vec![(1, Value::Struct(connect))]);
    link.send(&[
        Frame::Open {
            stream: STREAM,
            payload: Vec::new(),
        },
        data(0, true, &hello),
    ])
    .await?;
    wait_for(&mut link, |frame| matches!(frame, Frame::Ack { .. })).await?;
    Ok(link)
}

/// Sends what is told, until none was for a while, the gateway hangs up or
/// the client is gone.
async fn keep_telling(mut link: Link, mut told: mpsc::UnboundedReceiver<Vec<u8>>) {
    enum Next {
        Tell(Option<Vec<u8>>),
        Heard(Result<Option<Vec<Frame>>, Error>),
        Ping,
    }
    let mut last = tokio::time::Instant::now();
    let mut ping = tokio::time::interval(PING);
    ping.tick().await;
    loop {
        let next = tokio::select! {
            message = told.recv() => Next::Tell(message),
            frames = link.receive() => Next::Heard(frames),
            _ = ping.tick() => Next::Ping,
        };
        let answer = match next {
            Next::Tell(Some(payload)) => {
                last = tokio::time::Instant::now();
                vec![Frame::Data {
                    stream: STREAM,
                    seq: 0,
                    ack_wanted: false,
                    payload,
                }]
            }
            Next::Heard(Ok(Some(frames))) => {
                let over = |frame: &Frame| matches!(frame, Frame::Other { kind, .. } if matches!(kind, 3 | 4 | 14 | 16));
                if frames.iter().any(over) {
                    break;
                }
                let answers = frames.into_iter().filter_map(|frame| match frame {
                    Frame::Ping => Some(Frame::Pong),
                    Frame::Data {
                        stream,
                        seq,
                        ack_wanted: true,
                        ..
                    } => Some(Frame::Ack { stream, seq }),
                    _ => None,
                });
                answers.collect()
            }
            Next::Ping if last.elapsed() < IDLE => vec![Frame::Ping],
            Next::Tell(None) | Next::Heard(_) | Next::Ping => break,
        };
        if !answer.is_empty() && link.send(&answer).await.is_err() {
            break;
        }
    }
    link.close().await;
}

impl Client {
    pub(crate) fn who(&self) -> Result<Who, Error> {
        let (app_id, device_id) = self.gateway_ids();
        if app_id.is_empty() {
            return Err(Error::Protocol("the page names no gateway app id".into()));
        }
        Ok(Who {
            app_id,
            user_id: self.user_id(),
            device_id,
        })
    }

    /// Listens for others typing.
    pub(crate) async fn hear_typing(&self) -> Result<Heard, Error> {
        self.stopped()?;
        let heard = Heard::connect(self.http(), self.gateway(), &self.who()?).await;
        self.heard(heard)
    }

    /// Tells a chat that this account types, or stopped.
    pub async fn tell_typing(&self, chat_id: &str, typing: bool) -> Result<(), Error> {
        self.stopped()?;
        let thread = self.legacy_id(chat_id).await?;
        let who = self.who()?;
        let teller = self.teller();
        let told = teller.tell(self.http(), self.gateway(), &who, &thread, typing);
        told.await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_patch_says_who_types_where() {
        let patch = |value: &str| {
            format!(
                r#"{{"data":{{"xdt_direct_realtime_event":{{"event":"patch","data":[{{"op":"add","path":"/direct_v2/threads/340282/activity_indicator_id/abc","value":{value}}},{{"op":"add","path":"/direct_v2/inbox/threads/340282","value":"{{}}"}}]}}}}}}"#
            )
        };
        let text =
            r#""{\"timestamp\":\"1\",\"sender_id\":2002,\"ttl\":10000,\"activity_status\":1}""#;
        let typed = |typing| Typed {
            thread: "340282".into(),
            user: "2002".into(),
            typing,
        };
        assert_eq!(read(patch(text).as_bytes()), [typed(true)]);
        let object = r#"{"sender_id":"2002","activity_status":0}"#;
        assert_eq!(read(patch(object).as_bytes()), [typed(false)]);
        assert_eq!(read(br#"{"data":{"other":1}}"#), []);
        assert_eq!(read(b"not JSON"), []);
    }
}
