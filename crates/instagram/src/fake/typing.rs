//! The stand-in's two further gateway services: others' typing, and this
//! account's.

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
    let data = Struct(vec![(1, Value::Bytes(event.to_string().into_bytes()))]);
    let delta = Struct(vec![(4, Value::Struct(data))]);
    let response = Struct(vec![(2, Value::List(vec![Value::Struct(delta)]))]);
    Struct(vec![(5, Value::Struct(response))]).encode()
}

impl Instagram {
    /// Someone types in `chat`, or stops. False while nobody listens.
    pub fn types(&self, chat: &str, user: &str, typing: bool) -> bool {
        let told = (chat.to_owned(), user.to_owned(), typing);
        self.typing.send(told).is_ok()
    }

    /// What this account told of its typing since the last call.
    pub fn typed(&self) -> Vec<Json> {
        std::mem::take(&mut self.world().typed)
    }

    pub(super) async fn typing_out(&self, stream: TcpStream) {
        let _ = self.serve_typing(stream).await;
    }

    async fn serve_typing(&self, stream: TcpStream) -> Option<()> {
        let mut ws = tokio_tungstenite::accept_async(stream).await.ok()?;
        frames(&mut ws).await?;
        send(&mut ws, &[opened()]).await?;
        let asked = payload(frames(&mut ws).await?)?;
        let asked: Json = serde_json::from_slice(asked.inner(2)?.bytes(1)?).ok()?;
        assert_eq!(asked["input_data"]["user_id"], super::ME);
        let mut typing = self.typing.subscribe();
        send(&mut ws, &[Frame::Ack { stream: 0, seq: 0 }]).await?;
        loop {
            tokio::select! {
                typed = typing.recv() => {
                    let (chat, user, typing) = typed.ok()?;
                    let frame = Frame::Data {
                        stream: 0,
                        seq: 0,
                        ack_wanted: false,
                        payload: event(&chat, &user, typing),
                    };
                    send(&mut ws, &[frame]).await?;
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
