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

use crate::live::{Link, AUTH_TYPE};
use crate::meta::dgw::Frame;
use crate::meta::http::Http;
use crate::thrift::{Struct, Value};
use crate::{Client, Error};

/// The subscription's query (`IGDTypingIndicatorClientSubscription`).
const DOC_ID: &str = "27563068933278040";
const STREAM: u16 = 0;
/// How often the page pings the gateway.
const PING: Duration = Duration::from_secs(10);
/// How long the gateway may take to accept a stream.
const PATIENCE: Duration = Duration::from_secs(5);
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

/// Who opens a socket.
#[derive(Debug, Clone)]
pub(crate) struct Who {
    pub app_id: String,
    pub user_id: String,
    pub device_id: String,
}

/// The address of one of the gateway's other services.
fn address(gateway: &Url, service: &str, who: &Who, last: (&str, &str)) -> Url {
    let mut url = gateway.join(service).expect("a service's name");
    url.query_pairs_mut()
        .append_pair("x-dgw-appid", &who.app_id)
        .append_pair("x-dgw-appversion", "0")
        .append_pair("x-dgw-authtype", AUTH_TYPE)
        .append_pair("x-dgw-version", "5")
        .append_pair("x-dgw-uuid", &who.user_id)
        .append_pair("x-dgw-tier", "prod")
        .append_pair("x-dgw-deviceid", &who.device_id)
        .append_pair(last.0, last.1);
    // As the page leaves it.
    Url::parse(&url.as_str().replace("%3A", ":")).unwrap_or(url)
}

fn data(seq: u16, ack_wanted: bool, message: &Struct) -> Frame {
    Frame::Data {
        stream: STREAM,
        seq,
        ack_wanted,
        payload: message.encode(),
    }
}

fn refused() -> Error {
    Error::LoggedOut("the gateway refused the login".into())
}

/// Reads until `wanted` is there; what comes before it is of no use.
async fn wait_for(link: &mut Link, wanted: impl Fn(&Frame) -> bool) -> Result<(), Error> {
    let wait = async {
        loop {
            let frames = link.receive().await?;
            let frames = frames.ok_or_else(|| Error::Http("the gateway hung up".into()))?;
            for frame in &frames {
                match frame {
                    Frame::Ping => link.send(&[Frame::Pong]).await?,
                    Frame::Other { kind: 4, .. } => return Err(refused()),
                    _ => {}
                }
            }
            if frames.iter().any(&wanted) {
                return Ok(());
            }
        }
    };
    let waited = tokio::time::timeout(PATIENCE, wait).await;
    waited.unwrap_or_else(|_| Err(Error::Http("the gateway does not answer".into())))
}

/// Who is typing, as it happens.
pub(crate) struct Heard {
    link: Link,
}

impl Heard {
    pub async fn connect(http: &Http, gateway: &Url, who: &Who) -> Result<Self, Error> {
        let last = ("x-dgw-app-stream-group", "group1");
        let mut link =
            Link::connect(&address(gateway, "streamcontroller", who, last), http).await?;
        let asked = serde_json::json!({
            "x-dgw-app-XRSS-method": "FBGQLS:XDT_DIRECT_REALTIME_EVENT",
            "x-dgw-app-XRSS-doc_id": DOC_ID,
            "x-dgw-app-XRSS-routing_hint": "IGDTypingIndicatorClientSubscription",
            "x-dgw-app-xrs-body": "true",
            "x-dgw-app-XRS-Accept-Ack": "RSAck",
            "x-dgw-app-XRSS-http_referer": "https://www.instagram.com/direct/",
        });
        link.send(&[Frame::Open {
            stream: STREAM,
            payload: asked.to_string().into_bytes(),
        }])
        .await?;
        wait_for(&mut link, |frame| matches!(frame, Frame::Open { .. })).await?;
        let input = serde_json::json!({
            "input_data": {"user_id": who.user_id},
            "%options": {"useOSSResponseFormat": true, "client_has_ods_usecase_counters": true},
        });
        let body = Struct(vec![(1, Value::Bytes(input.to_string().into_bytes()))]);
        let request = Struct(vec![(2, Value::Struct(body))]);
        link.send(&[data(0, true, &request)]).await?;
        Ok(Self { link })
    }

    /// Who typed or stopped; `None` once the gateway closed.
    pub async fn next(&mut self) -> Result<Option<Vec<Typed>>, Error> {
        loop {
            let frames = match tokio::time::timeout(PING, self.link.receive()).await {
                Err(_) => {
                    self.link.send(&[Frame::Ping]).await?;
                    continue;
                }
                Ok(frames) => frames?,
            };
            let Some(frames) = frames else {
                return Ok(None);
            };
            let mut typed = Vec::new();
            for frame in frames {
                match frame {
                    Frame::Ping => self.link.send(&[Frame::Pong]).await?,
                    Frame::Data {
                        stream,
                        seq,
                        ack_wanted,
                        payload,
                    } => {
                        if ack_wanted {
                            self.link.send(&[Frame::Ack { stream, seq }]).await?;
                        }
                        typed.extend(read(&payload)?);
                    }
                    Frame::Other { kind: 4, .. } => return Err(refused()),
                    // The gateway ends the stream, or asks to come again.
                    Frame::Other {
                        kind: 3 | 14 | 16, ..
                    } => return Ok(None),
                    _ => {}
                }
            }
            if !typed.is_empty() {
                return Ok(Some(typed));
            }
        }
    }
}

/// The typing a message of the subscription tells of.
fn read(payload: &[u8]) -> Result<Vec<Typed>, Error> {
    let message = Struct::decode(payload)?;
    let mut typed = Vec::new();
    let Some(response) = message.inner(5) else {
        return Ok(typed);
    };
    for delta in response.list(2) {
        let Value::Struct(delta) = delta else {
            continue;
        };
        if let Some(ended) = delta.inner(5) {
            let said = String::from_utf8_lossy(ended.bytes(2).unwrap_or_default());
            return Err(Error::Protocol(format!(
                "the typing stream ended: {} {said}",
                ended.int(1).unwrap_or_default()
            )));
        }
        let Some(json) = delta.inner(4).and_then(|data| data.bytes(1)) else {
            continue;
        };
        // Other events of the same subscription are not for this client.
        if let Ok(event) = serde_json::from_slice::<Event>(json) {
            let patches = event.data.event.map(|event| event.data).unwrap_or_default();
            typed.extend(patches.iter().filter_map(Patch::typed));
        }
    }
    Ok(typed)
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
    fn who(&self) -> Result<Who, Error> {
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

    fn event(json: &str) -> Vec<u8> {
        let data = Struct(vec![(1, Value::Bytes(json.as_bytes().to_vec()))]);
        let delta = Struct(vec![(4, Value::Struct(data))]);
        let started = Struct(vec![(1, Value::Int(2))]);
        let deltas = Value::List(vec![Value::Struct(started), Value::Struct(delta)]);
        let response = Struct(vec![(2, deltas)]);
        Struct(vec![(5, Value::Struct(response))]).encode()
    }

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
        assert_eq!(read(&event(&patch(text))).unwrap(), [typed(true)]);
        let object = r#"{"sender_id":"2002","activity_status":0}"#;
        assert_eq!(read(&event(&patch(object))).unwrap(), [typed(false)]);
        assert_eq!(read(&event(r#"{"data":{"other":1}}"#)).unwrap(), []);
        assert_eq!(read(&event("not JSON")).unwrap(), []);
    }

    #[test]
    fn a_stream_that_ends_says_so() {
        let ended = Struct(vec![
            (1, Value::Int(50)),
            (2, Value::Bytes(b"gone".to_vec())),
        ]);
        let delta = Value::Struct(Struct(vec![(5, Value::Struct(ended))]));
        let response = Struct(vec![(2, Value::List(vec![delta]))]);
        let message = Struct(vec![(5, Value::Struct(response))]).encode();
        assert!(read(&message).is_err());
    }

    #[test]
    fn the_services_are_beside_the_changes() {
        let gateway = Url::parse(crate::live::GATEWAY).unwrap();
        let who = Who {
            app_id: "9".into(),
            user_id: "1001".into(),
            device_id: "dev".into(),
        };
        let last = ("x-dgw-app-stream-group", "group1");
        let url = address(&gateway, "streamcontroller", &who, last);
        assert_eq!(
            url.as_str(),
            "wss://gateway.instagram.com/ws/streamcontroller?x-dgw-appid=9&x-dgw-appversion=0&x-dgw-authtype=6:0&x-dgw-version=5&x-dgw-uuid=1001&x-dgw-tier=prod&x-dgw-deviceid=dev&x-dgw-app-stream-group=group1"
        );
    }
}
