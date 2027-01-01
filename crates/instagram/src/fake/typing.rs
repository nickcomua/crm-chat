//! The stand-in's two further gateway services: others' typing and who is
//! active, and this account's typing.

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value as Json};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message as WsMessage;
use tokio_tungstenite::WebSocketStream;

use super::Instagram;
use crate::meta::dgw::Frame;
use crate::thrift::{Struct, Value};

type Socket = WebSocketStream<TcpStream>;

async fn frames(ws: &mut Socket) -> Option<Vec<Frame>> {
    match ws.next().await {
        Some(Ok(WsMessage::Binary(bytes))) => Frame::decode_all(&bytes).ok(),
        _ => None,
    }
}

async fn send(ws: &mut Socket, frames: &[Frame]) -> Option<()> {
    let sent = ws.send(WsMessage::binary(Frame::encode_all(frames)));
    sent.await.ok()
}

fn opened() -> Frame {
    Frame::Open {
        stream: 0,
        payload: br#"{"code":200}"#.to_vec(),
    }
}

fn payload(frames: Vec<Frame>) -> Option<Struct> {
    let mut found = frames.into_iter().filter_map(|frame| match frame {
        Frame::Data { payload, .. } => Struct::decode(&payload).ok(),
        _ => None,
    });
    found.next()
}

/// Who types in a chat, as the subscription brings it.
fn event(chat: &str, user: &str, typing: bool) -> Vec<u8> {
    let indicator = json!({"timestamp": "1", "sender_id": user.parse::<i64>().unwrap_or(0),
        "ttl": 10_000, "activity_status": i32::from(typing)});
    // The thread as its legacy id; the stand-in's are no numbers.
    let patch = json!({"op": "add", "value": indicator.to_string(),
        "path": format!("/direct_v2/threads/legacy-{chat}/activity_indicator_id/1")});
    let event = json!({"data": {"xdt_direct_realtime_event": {"event": "patch",
        "data": [patch]}}});
    crate::stream::message(&event.to_string())
}

fn stream_data(payload: Vec<u8>) -> Frame {
    Frame::Data {
        stream: 0,
        seq: 0,
        ack_wanted: false,
        payload,
    }
}

impl super::World {
    /// The settings page's switch, which sends 0 or 1.
    pub(super) fn set_activity_off(&mut self, variables: &Json) -> Json {
        if std::mem::take(&mut self.refuse_activity) {
            return Json::Null;
        }
        self.activity_off = match variables["disabled"].as_u64() {
            Some(0) => false,
            Some(1) => true,
            _ => panic!("disabled is a number, 0 or 1: {variables}"),
        };
        json!({"status": "ok"})
    }
}

impl Instagram {
    /// The next change of the activity status setting is not taken.
    pub fn refuse_activity_setting(&self) {
        self.world().refuse_activity = true;
    }

    /// Someone types in `chat`, or stops. False while nobody listens.
    pub fn types(&self, chat: &str, user: &str, typing: bool) -> bool {
        let told = (chat.to_owned(), user.to_owned(), typing);
        self.typing.send(told).is_ok()
    }

    /// What this account told of its typing since the last call.
    pub fn typed(&self) -> Vec<Json> {
        std::mem::take(&mut self.world().typed)
    }

    /// The account's activity status is off from now on.
    pub fn turn_activity_off(&self) {
        self.world().activity_off = true;
    }

    /// Tells those who listen who is active: id for messages, whether, and
    /// when last. False while nobody listens.
    pub fn is_active(&self, people: &[(&str, bool, i64)], all: bool) -> bool {
        let updates = people.iter().map(|(user, active, last)| {
            json!({"userId": user, "presenceStatus": if *active { 2 } else { 0 },
                "lastActiveTimeSeconds": last.to_string()})
        });
        let updates: Vec<Json> = updates.collect();
        let publish = json!({"publishType": if all { 1 } else { 2 }, "presenceUpdates": updates});
        self.active.send(publish).is_ok()
    }

    /// What the stream of who is active was asked for since the last call.
    pub fn activity(&self) -> Vec<Json> {
        std::mem::take(&mut self.world().activity)
    }

    pub(super) async fn typing_out(&self, stream: TcpStream) {
        let _ = self.serve_stream(stream).await;
    }

    /// A stream of `streamcontroller`, by the method its headers name.
    async fn serve_stream(&self, stream: TcpStream) -> Option<()> {
        let mut ws = tokio_tungstenite::accept_async(stream).await.ok()?;
        let headers = frames(&mut ws).await?.into_iter().next()?;
        let Frame::Open { payload: named, .. } = headers else {
            return None;
        };
        let named: Json = serde_json::from_slice(&named).ok()?;
        send(&mut ws, &[opened()]).await?;
        let asked = payload(frames(&mut ws).await?)?;
        let asked: Json = serde_json::from_slice(asked.inner(2)?.bytes(1)?).ok()?;
        match named["x-dgw-app-XRSS-method"].as_str()? {
            "PresenceUnifiedJSON" => self.serve_activity(ws, asked).await,
            _ => self.serve_typing(ws, &asked).await,
        }
    }

    async fn serve_activity(&self, mut ws: Socket, asked: Json) -> Option<()> {
        self.world().activity.push(asked);
        let mut active = self.active.subscribe();
        let started = Struct(vec![(1, Value::Int(2))]);
        let response = Struct(vec![(2, Value::List(vec![Value::Struct(started)]))]);
        let started = Struct(vec![(5, Value::Struct(response))]).encode();
        send(&mut ws, &[stream_data(started)]).await?;
        loop {
            tokio::select! {
                publish = active.recv() => {
                    let publish = publish.ok()?.to_string();
                    send(&mut ws, &[stream_data(crate::stream::message(&publish))]).await?;
                }
                heard = frames(&mut ws) => {
                    let Some(change) = payload(heard?) else {
                        continue;
                    };
                    let change = change.inner(3)?;
                    let ack = Struct(vec![(1, Value::Int(change.int(1)?))]);
                    let change = serde_json::from_slice(change.bytes(2)?).ok()?;
                    self.world().activity.push(change);
                    let ack = Struct(vec![(6, Value::Struct(ack))]);
                    let ack = Struct(vec![(2, Value::List(vec![Value::Struct(ack)]))]);
                    let ack = Struct(vec![(5, Value::Struct(ack))]).encode();
                    send(&mut ws, &[stream_data(ack)]).await?;
                }
            }
        }
    }

    async fn serve_typing(&self, mut ws: Socket, asked: &Json) -> Option<()> {
        assert_eq!(asked["input_data"]["user_id"], super::ME);
        let mut typing = self.typing.subscribe();
        send(&mut ws, &[Frame::Ack { stream: 0, seq: 0 }]).await?;
        loop {
            tokio::select! {
                typed = typing.recv() => {
                    let (chat, user, typing) = typed.ok()?;
                    send(&mut ws, &[stream_data(event(&chat, &user, typing))]).await?;
                }
                heard = ws.next() => {
                    heard?.ok()?;
                }
            }
        }
    }

    pub(super) async fn typing_in(&self, stream: TcpStream) {
        let _ = self.hear_typing(stream).await;
    }

    async fn hear_typing(&self, stream: TcpStream) -> Option<()> {
        let mut ws = tokio_tungstenite::accept_async(stream).await.ok()?;
        let hello = payload(frames(&mut ws).await?)?;
        assert_eq!(hello.inner(1)?.bytes(4), Some(&b"device"[..]));
        send(&mut ws, &[opened(), Frame::Ack { stream: 0, seq: 0 }]).await?;
        loop {
            let Some(told) = payload(frames(&mut ws).await?) else {
                continue;
            };
            let told = told.inner(2)?;
            assert_eq!(told.bytes(2), Some(&b"/ig_send_message"[..]));
            let told = serde_json::from_slice(told.bytes(1)?).ok()?;
            self.world().typed.push(told);
        }
    }
}
