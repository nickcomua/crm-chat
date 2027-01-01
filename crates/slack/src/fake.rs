//! A Slack for the tests, on this machine only: the Web API's answers as
//! its documentation gives them, Socket Mode, and one person ("ME") with
//! their two tokens.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::handshake::derive_accept_key;
use tokio_tungstenite::tungstenite::protocol::Role;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::WebSocketStream;
use url::form_urlencoded;

pub const ME: &str = "ME";
pub const PERSON: &str = "xoxp-1-test";
pub const APP: &str = "xapp-1-test";

pub type Fields = HashMap<String, String>;

#[derive(Default)]
struct World {
    over: bool,
    chats: Vec<Value>,
    messages: Vec<(String, Value)>,
    files: HashMap<String, Vec<u8>>,
    calls: Vec<(String, Fields)>,
    acknowledged: Vec<String>,
    /// Refusals to give next, by method.
    refuse: HashMap<String, Vec<&'static str>>,
    /// Methods that answer 429 once.
    tired: Vec<String>,
    sockets: usize,
    /// What `hello` says of other connections.
    others: u64,
    socket: Option<mpsc::UnboundedSender<Value>>,
    clock: u64,
    /// The message of a shared file is told by `files.info` only.
    silent_files: bool,
    /// A sent message's event comes before the call's answer.
    event_first: bool,
    /// The workspace's members, as `users.list` gives them.
    people: Vec<Value>,
}

#[derive(Clone)]
pub struct Fake {
    world: Arc<Mutex<World>>,
    pub address: String,
}

pub fn direct(id: &str, with: &str) -> Value {
    json!({ "id": id, "is_im": true, "user": with, "is_archived": false })
}

pub fn channel(id: &str, name: &str) -> Value {
    json!({ "id": id, "name": name, "is_channel": true, "is_archived": false })
}

/// A message of `who` at second `at`.
pub fn said(who: &str, at: u64, text: &str) -> Value {
    json!({ "type": "message", "user": who, "ts": ts(at), "text": text })
}

pub fn ts(at: u64) -> String {
    format!("{at}.000100")
}

struct Ask {
    path: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

async fn read(stream: &mut TcpStream) -> Option<Ask> {
    let mut held = Vec::new();
    let end = loop {
        if let Some(end) = held.windows(4).position(|w| w == b"\r\n\r\n") {
            break end;
        }
        if stream.read_buf(&mut held).await.ok()? == 0 {
            return None;
        }
    };
    let head = String::from_utf8(held[..end].to_vec()).ok()?;
    let mut body = held.split_off(end + 4);
    let mut lines = head.lines();
    let path = lines.next()?.split(' ').nth(1)?.to_owned();
    let headers: HashMap<String, String> = lines
        .filter_map(|line| line.split_once(": "))
        .map(|(name, value)| (name.to_lowercase(), value.to_owned()))
        .collect();
    let length = headers
        .get("content-length")
        .and_then(|length| length.parse().ok())
        .unwrap_or(0);
    while body.len() < length {
        if stream.read_buf(&mut body).await.ok()? == 0 {
            return None;
        }
    }
    Some(Ask {
        path,
        headers,
        body,
    })
}

async fn answer(stream: &mut TcpStream, status: u16, headers: &str, body: &[u8]) {
    let head = format!(
        "HTTP/1.1 {status} X\r\nconnection: close\r\ncontent-length: {}\r\n{headers}\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes()).await;
    let _ = stream.write_all(body).await;
    let _ = stream.shutdown().await;
}

fn number(ts: &str) -> f64 {
    ts.parse().unwrap_or(0.0)
}

impl Fake {
    pub async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let fake = Self {
            address: listener.local_addr().unwrap().to_string(),
            world: Arc::new(Mutex::new(World {
                clock: 5000,
                ..World::default()
            })),
        };
        let server = fake.clone();
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let server = server.clone();
                tokio::spawn(async move {
                    if let Some(ask) = read(&mut stream).await {
                        server.serve(stream, ask).await;
                    }
                });
            }
        });
        fake
    }

    pub fn base(&self) -> String {
        format!("http://{}/api/", self.address)
    }

    fn world(&self) -> MutexGuard<'_, World> {
        self.world.lock().unwrap()
    }

    // The test's hand on the service.

    /// A member of the workspace.
    pub fn member(&self, user: Value) {
        self.world().people.push(user);
    }

    pub fn have(&self, chat: Value) {
        self.world().chats.push(chat);
    }

    /// Takes a conversation out of the list.
    pub fn lose(&self, chat: &str) {
        self.world().chats.retain(|one| one["id"] != chat);
    }

    pub fn read_elsewhere(&self, chat: &str, at: u64) {
        for one in &mut self.world().chats {
            if one["id"] == chat {
                one["last_read"] = json!(ts(at));
            }
        }
    }

    /// A message that is just there; a reply also counts for its parent.
    pub fn had(&self, chat: &str, message: Value) {
        let mut world = self.world();
        if let Some(parent) = message["thread_ts"].as_str() {
            for (_, one) in &mut world.messages {
                if one["ts"] == parent {
                    one["thread_ts"] = json!(parent);
                    one["reply_count"] = json!(one["reply_count"].as_u64().unwrap_or(0) + 1);
                    one["latest_reply"] = message["ts"].clone();
                }
            }
        }
        world.messages.push((chat.to_owned(), message));
    }

    /// A message somebody writes now.
    pub fn post(&self, chat: &str, message: Value) {
        self.had(chat, message.clone());
        let mut event = message;
        event["channel"] = json!(chat);
        self.event(event);
    }

    pub fn event(&self, event: Value) {
        let mut world = self.world();
        world.clock += 1;
        let envelope = format!("e{}", world.clock);
        let frame = json!({
            "envelope_id": envelope, "type": "events_api", "accepts_response_payload": false,
            "payload": { "type": "event_callback", "event": event },
        });
        if let Some(socket) = &world.socket {
            let _ = socket.send(frame);
        }
    }

    /// Says something of the connection itself.
    pub fn say(&self, frame: Value) {
        if let Some(socket) = &self.world().socket {
            let _ = socket.send(frame);
        }
    }

    /// Breaks the connection.
    pub fn hang_up(&self) {
        self.world().socket = None;
    }

    pub fn end_login(&self) {
        self.world().over = true;
        self.hang_up();
    }

    pub fn shared_with(&self, others: u64) {
        self.world().others = others;
    }

    pub fn has_file(&self, path: &str, bytes: &[u8]) -> String {
        self.world().files.insert(path.to_owned(), bytes.to_vec());
        format!("http://{}{path}", self.address)
    }

    pub fn file(&self, path: &str) -> Option<Vec<u8>> {
        self.world().files.get(path).cloned()
    }

    pub fn refuse(&self, method: &str, code: &'static str) {
        let mut world = self.world();
        world
            .refuse
            .entry(method.to_owned())
            .or_default()
            .push(code);
    }

    pub fn tire(&self, method: &str) {
        self.world().tired.push(method.to_owned());
    }

    pub fn silent_files(&self) {
        self.world().silent_files = true;
    }

    pub fn event_first(&self) {
        self.world().event_first = true;
    }

    pub fn calls(&self, method: &str) -> Vec<Fields> {
        let world = self.world();
        let all = world.calls.iter().filter(|(name, _)| name == method);
        all.map(|(_, fields)| fields.clone()).collect()
    }

    pub fn acknowledged(&self) -> usize {
        self.world().acknowledged.len()
    }

    pub fn sockets(&self) -> usize {
        self.world().sockets
    }

    // The service.

    async fn serve(&self, mut stream: TcpStream, ask: Ask) {
        if ask.path == "/socket" {
            return self.socket(stream, &ask).await;
        }
        let bearer = ask.headers.get("authorization").cloned();
        assert!(ask.headers["user-agent"].starts_with("crm-chat/"));
        if let Some(method) = ask.path.strip_prefix("/api/") {
            let fields: Fields = form_urlencoded::parse(&ask.body).into_owned().collect();
            let tired = {
                let mut world = self.world();
                let at = world.tired.iter().position(|one| one == method);
                at.map(|at| world.tired.remove(at)).is_some()
            };
            if tired {
                return answer(&mut stream, 429, "retry-after: 0\r\n", b"").await;
            }
            let said = self.call(method, &fields, bearer.as_deref());
            let body = match said {
                Ok(mut said) => {
                    said["ok"] = json!(true);
                    said
                }
                Err(code) => json!({ "ok": false, "error": code }),
            };
            return answer(&mut stream, 200, "", body.to_string().as_bytes()).await;
        }
        if ask.path.starts_with("/upload/") {
            assert!(bearer.is_none(), "an upload address needs no token");
            self.world().files.insert(ask.path, ask.body);
            return answer(&mut stream, 200, "", b"OK").await;
        }
        assert_eq!(
            bearer.as_deref(),
            Some("Bearer xoxp-1-test"),
            "{}",
            ask.path
        );
        match self.file(&ask.path) {
            Some(bytes) => answer(&mut stream, 200, "", &bytes).await,
            None => answer(&mut stream, 404, "", b"").await,
        }
    }

    async fn socket(&self, mut stream: TcpStream, ask: &Ask) {
        let accept = derive_accept_key(ask.headers["sec-websocket-key"].as_bytes());
        let head = format!(
            "HTTP/1.1 101 X\r\nupgrade: websocket\r\nconnection: Upgrade\r\nsec-websocket-accept: {accept}\r\n\r\n"
        );
        stream.write_all(head.as_bytes()).await.unwrap();
        let mut socket = WebSocketStream::from_raw_socket(stream, Role::Server, None).await;
        let (tell, mut told) = mpsc::unbounded_channel();
        let hello = {
            let mut world = self.world();
            world.sockets += 1;
            world.socket = Some(tell);
            json!({ "type": "hello", "num_connections": 1 + world.others })
        };
        let _ = socket.send(Message::Text(hello.to_string().into())).await;
        loop {
            tokio::select! {
                frame = told.recv() => match frame {
                    Some(frame) => {
                        let _ = socket.send(Message::Text(frame.to_string().into())).await;
                    }
                    None => {
                        let _ = socket.close(None).await;
                        return;
                    }
                },
                heard = socket.next() => match heard {
                    Some(Ok(Message::Text(text))) => {
                        let said: Value = serde_json::from_str(&text).unwrap();
                        let envelope = said["envelope_id"].as_str().unwrap().to_owned();
                        self.world().acknowledged.push(envelope);
                    }
                    Some(Ok(_)) => {}
                    _ => return,
                },
            }
        }
    }

    fn call(
        &self,
        method: &str,
        with: &Fields,
        bearer: Option<&str>,
    ) -> Result<Value, &'static str> {
        let token = if method == "apps.connections.open" {
            APP
        } else {
            PERSON
        };
        let field = |key: &str| with.get(key).cloned().unwrap_or_default();
        {
            let mut world = self.world();
            if world.over || bearer != Some(&format!("Bearer {token}")) {
                return Err("invalid_auth");
            }
            world.calls.push((method.to_owned(), with.clone()));
            if let Some(code) = world.refuse.get_mut(method).and_then(Vec::pop) {
                return Err(code);
            }
        }
        Ok(match method {
            "auth.test" => {
                json!({ "user_id": ME, "user": "me", "team": "Garden Club", "team_id": "T1" })
            }
            "apps.connections.open" => json!({ "url": format!("ws://{}/socket", self.address) }),
            "users.info" => match field("user").as_str() {
                "stranger" => return Err("user_not_found"),
                id if self.world().people.iter().any(|one| one["id"] == id) => {
                    let world = self.world();
                    let found = world.people.iter().find(|one| one["id"] == id);
                    json!({ "user": found.cloned() })
                }
                id => json!({ "user": {
                    "id": id,
                    "profile": { "display_name": "", "real_name": format!("Name of {id}") },
                }}),
            },
            "users.profile.set" => {
                let new: Value = serde_json::from_str(&field("profile")).unwrap_or_default();
                let mut world = self.world();
                let me = world.people.iter_mut().find(|one| one["id"] == ME);
                if let (Some(me), Some(new)) = (me, new.as_object()) {
                    for (key, value) in new {
                        me["profile"][key] = value.clone();
                    }
                }
                json!({ "profile": new })
            }
            "users.list" => json!({ "members": self.world().people }),
            "conversations.create" => {
                let id = format!("G{}", self.tick());
                let made = json!({
                    "id": id, "name": field("name"), "is_channel": true,
                    "is_private": true, "is_archived": false,
                });
                self.have(made.clone());
                json!({ "channel": made })
            }
            "conversations.leave" => {
                let mut world = self.world();
                let found = world
                    .chats
                    .iter()
                    .position(|one| one["id"] == field("channel"));
                let found = found.ok_or("channel_not_found")?;
                if world.chats[found]["is_mpim"] == true {
                    return Err("method_not_supported_for_channel_type");
                }
                world.chats.remove(found);
                json!({})
            }
            "conversations.open" => {
                let user = field("users");
                let id = format!("D-{user}");
                let made = direct(&id, &user);
                if !self
                    .world()
                    .chats
                    .iter()
                    .any(|one| one["id"] == id.as_str())
                {
                    self.have(made.clone());
                }
                json!({ "channel": made })
            }
            "users.conversations" => json!({ "channels": self.world().chats }),
            "conversations.info" => {
                let world = self.world();
                let found = world.chats.iter().find(|one| one["id"] == field("channel"));
                json!({ "channel": found.ok_or("channel_not_found")? })
            }
            "conversations.members" => {
                let world = self.world();
                let found = world.chats.iter().find(|one| one["id"] == field("channel"));
                let people = found.ok_or("channel_not_found")?["people"].clone();
                let from: usize = field("cursor").parse().unwrap_or(0);
                let all = people.as_array().cloned().unwrap_or_default();
                let next = if from + 2 < all.len() {
                    (from + 2).to_string()
                } else {
                    String::new()
                };
                let some: Vec<Value> = all.into_iter().skip(from).take(2).collect();
                json!({ "members": some, "response_metadata": { "next_cursor": next } })
            }
            "conversations.history" => self.history(with),
            "conversations.replies" => {
                let parent = field("ts");
                let messages: Vec<Value> = self
                    .in_chat(&field("channel"))
                    .into_iter()
                    .filter(|one| one["ts"] == parent || one["thread_ts"] == parent)
                    .collect();
                json!({ "messages": messages })
            }
            "chat.postMessage" => {
                let mut message = said(ME, self.tick(), &field("text"));
                message["blocks"] = serde_json::from_str(&field("blocks")).unwrap_or(Value::Null);
                if with.contains_key("thread_ts") {
                    message["thread_ts"] = json!(field("thread_ts"));
                }
                let ts = message["ts"].clone();
                if self.world().event_first {
                    self.post(&field("channel"), message);
                    std::thread::sleep(std::time::Duration::from_millis(100));
                } else {
                    self.had(&field("channel"), message);
                }
                json!({ "ts": ts, "channel": field("channel") })
            }
            "files.getUploadURLExternal" => {
                let id = format!("F{}", self.tick());
                let url = format!("http://{}/upload/{id}", self.address);
                json!({ "upload_url": url, "file_id": id })
            }
            "files.completeUploadExternal" => {
                let files: Value = serde_json::from_str(&field("files")).unwrap();
                let mut message = said(ME, self.tick(), "");
                message["subtype"] = json!("file_share");
                message["blocks"] = serde_json::from_str(&field("blocks")).unwrap_or(Value::Null);
                message["files"] = json!([{
                    "id": files[0]["id"], "name": files[0]["title"], "mimetype": "image/png",
                    "url_private": format!("http://{}/f/{}", self.address, files[0]["id"]),
                }]);
                if self.world().silent_files {
                    self.had(&field("channel_id"), message);
                } else {
                    self.post(&field("channel_id"), message);
                }
                json!({ "files": files })
            }
            "files.info" => {
                let world = self.world();
                let found = world
                    .messages
                    .iter()
                    .find(|(_, one)| one["files"][0]["id"] == field("file"));
                let (chat, message) = found.ok_or("file_not_found")?;
                json!({ "file": { "shares": { "private": { chat: [{ "ts": message["ts"] }] } } } })
            }
            _ => json!({}),
        })
    }

    fn tick(&self) -> u64 {
        let mut world = self.world();
        world.clock += 1;
        world.clock
    }

    fn in_chat(&self, chat: &str) -> Vec<Value> {
        let world = self.world();
        let mut all: Vec<Value> = world
            .messages
            .iter()
            .filter(|(id, _)| id == chat)
            .map(|(_, one)| one.clone())
            .collect();
        all.sort_by(|a, b| {
            let at = |one: &Value| number(one["ts"].as_str().unwrap());
            at(b).total_cmp(&at(a))
        });
        all
    }

    /// The newest first, without replies, between `oldest` and `latest`.
    fn history(&self, with: &Fields) -> Value {
        let bound = |key: &str, none: f64| with.get(key).map_or(none, |ts| number(ts));
        let (oldest, latest) = (bound("oldest", 0.0), bound("latest", f64::MAX));
        let skip: usize = with
            .get("cursor")
            .and_then(|cursor| cursor.parse().ok())
            .unwrap_or(0);
        let limit: usize = with["limit"].parse().unwrap();
        let mut all = self.in_chat(&with["channel"]);
        all.retain(|one| {
            let at = number(one["ts"].as_str().unwrap());
            let reply = one["thread_ts"].is_string() && one["thread_ts"] != one["ts"];
            at > oldest && at < latest && !reply
        });
        let more = all.len() > skip + limit;
        let next = if more {
            (skip + limit).to_string()
        } else {
            String::new()
        };
        let page: Vec<Value> = all.into_iter().skip(skip).take(limit).collect();
        json!({
            "messages": page, "has_more": more,
            "response_metadata": { "next_cursor": next },
        })
    }
}
