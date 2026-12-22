//! An X for the tests, on this machine only: the calls and events the
//! client uses, for one person ("1").

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::{json, Map, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use url::form_urlencoded;

use crate::convert;
use crate::web::Sites;

pub const ME: &str = "1";
pub const ANN: &str = "7";
pub const BOB: &str = "8";
/// The chat with Ann.
pub const CHAT: &str = "1-7";

pub type Fields = HashMap<String, String>;

#[derive(Debug, Clone)]
pub struct Call {
    pub path: String,
    /// The query, and a form's fields.
    pub with: Fields,
    pub body: Value,
}

#[derive(Default)]
struct World {
    /// X's answer to everything, if not the usual one.
    refuse: Option<(u16, i64)>,
    check: bool,
    tired: bool,
    chats: Vec<Value>,
    messages: Vec<Value>,
    /// What happened, in order: the cursor counts these.
    events: Vec<Value>,
    locked: Vec<Value>,
    files: HashMap<String, Vec<u8>>,
    parts: Vec<u8>,
    calls: Vec<Call>,
    stream: Option<mpsc::UnboundedSender<Value>>,
    clock: i64,
}

#[derive(Clone)]
pub struct Fake {
    world: Arc<Mutex<World>>,
    address: String,
}

/// X's id of the event at millisecond `at` after its beginning of time.
pub fn id(at: i64) -> String {
    ((at + 1_000_000) << 22).to_string()
}

pub fn time(at: i64) -> i64 {
    convert::moment(&id(at))
}

pub fn chat(id: &str, others: &[&str]) -> Value {
    let people: Vec<Value> = others
        .iter()
        .chain([&ME])
        .map(|who| json!({ "user_id": who }))
        .collect();
    json!({
        "conversation_id": id,
        "type": if others.len() > 1 { "GROUP_DM" } else { "ONE_TO_ONE" },
        "participants": people, "trusted": true, "low_quality": false,
        "sort_timestamp": time(0).to_string(),
    })
}

pub fn said(chat: &str, at: i64, who: &str, text: &str) -> Value {
    json!({
        "id": id(at), "time": time(at).to_string(), "conversation_id": chat,
        "message_data": { "id": id(at), "sender_id": who, "text": text },
    })
}

struct Ask {
    method: String,
    path: String,
    query: Fields,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

fn fields(of: &[u8]) -> Fields {
    form_urlencoded::parse(of).into_owned().collect()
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
    let mut first = lines.next()?.split(' ');
    let method = first.next()?.to_owned();
    let path = first.next()?;
    let (path, query) = path.split_once('?').unwrap_or((path, ""));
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
        method,
        path: path.to_owned(),
        query: fields(query.as_bytes()),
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

fn users() -> Value {
    let user = |id: &str, name: &str| json!({ "id_str": id, "name": name, "screen_name": name.to_lowercase() });
    json!({ ME: user(ME, "Me"), ANN: user(ANN, "Ann"), BOB: user(BOB, "Bob") })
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

    pub fn site(&self) -> String {
        format!("http://{}", self.address)
    }

    pub fn sites(&self) -> Sites {
        Sites {
            page: self.site(),
            api: self.site(),
            upload: self.site(),
        }
    }

    fn world(&self) -> MutexGuard<'_, World> {
        self.world.lock().unwrap()
    }

    // The test's hand on the service.

    pub fn have(&self, chat: Value) {
        self.world().chats.push(chat);
    }

    pub fn have_locked(&self, item: Value) {
        self.world().locked.push(item);
    }

    /// A message that is just there.
    pub fn had(&self, message: Value) {
        self.world().messages.push(message);
    }

    /// Something that happens now; it waits until X is asked.
    pub fn event(&self, kind: &str, event: Value) {
        let mut world = self.world();
        if kind == "message" {
            world.messages.push(event.clone());
        }
        world.events.push(json!({ kind: event }));
    }

    /// Tells the listening client that there is news.
    pub fn nudge(&self, payload: Value) {
        if let Some(stream) = &self.world().stream {
            let _ = stream.send(json!({ "topic": "t", "payload": payload }));
        }
    }

    pub fn listened_to(&self) -> bool {
        self.world().stream.is_some()
    }

    pub fn refuse(&self, status: u16, code: i64) {
        self.world().refuse = Some((status, code));
    }

    /// Leads every call to X's page for a locked account.
    pub fn check(&self) {
        self.world().check = true;
    }

    /// Answers the next look for news with 429.
    pub fn tire(&self) {
        self.world().tired = true;
    }

    pub fn has_file(&self, path: &str, bytes: &[u8]) -> String {
        self.world().files.insert(path.to_owned(), bytes.to_vec());
        format!("{}{path}", self.site())
    }

    pub fn uploaded(&self) -> Vec<u8> {
        self.world().parts.clone()
    }

    pub fn calls(&self, what: &str) -> Vec<Call> {
        let world = self.world();
        let found = world.calls.iter().filter(|call| call.path.contains(what));
        found.cloned().collect()
    }

    // The service.

    async fn serve(&self, mut stream: TcpStream, ask: Ask) {
        let form = ask
            .headers
            .get("content-type")
            .is_some_and(|kind| kind.contains("urlencoded"));
        let mut with = ask.query.clone();
        if form {
            with.extend(fields(&ask.body));
        }
        let body = serde_json::from_slice(&ask.body).unwrap_or(Value::Null);
        let (refuse, check, tired) = {
            let mut world = self.world();
            world.calls.push(Call {
                path: ask.path.clone(),
                with: with.clone(),
                body: body.clone(),
            });
            let look = ask.path.ends_with("user_updates.json");
            let tired = look && std::mem::take(&mut world.tired);
            (world.refuse, world.check, tired)
        };
        let cookie = ask.headers.get("cookie").cloned().unwrap_or_default();
        if !cookie.contains("auth_token=token") {
            let said = json!({ "errors": [{ "code": 32, "message": "no" }] });
            return answer(&mut stream, 401, "", said.to_string().as_bytes()).await;
        }
        if tired {
            return answer(&mut stream, 429, "retry-after: 1\r\n", b"").await;
        }
        if let Some((status, code)) = refuse {
            let said = json!({ "errors": [{ "code": code, "message": "no" }] });
            return answer(&mut stream, status, "", said.to_string().as_bytes()).await;
        }
        if check {
            let to = "location: /account/access\r\n";
            return answer(&mut stream, 302, to, b"").await;
        }
        let file = self.world().files.get(&ask.path).cloned();
        if let Some(file) = file {
            return answer(&mut stream, 200, "", &file).await;
        }
        if ask.path == "/live_pipeline/events" {
            return self.stream(stream).await;
        }
        assert_eq!(ask.headers["x-csrf-token"], "csrf");
        assert!(ask.headers["authorization"].starts_with("Bearer "));
        assert!(
            !ask.headers.contains_key("x-client-transaction-id"),
            "nothing is made up"
        );
        match self.call(&ask, &with, &body) {
            Some(said) => answer(&mut stream, 200, "", said.to_string().as_bytes()).await,
            None => answer(&mut stream, 404, "", b"").await,
        }
    }

    async fn stream(&self, mut stream: TcpStream) {
        let (tell, mut told) = mpsc::unbounded_channel();
        let head = "HTTP/1.1 200 X\r\nconnection: close\r\ncontent-type: text/event-stream\r\n\r\n";
        let _ = stream.write_all(head.as_bytes()).await;
        let hello = json!({ "topic": "/system/config", "payload": { "config": {
            "session_id": "s", "heartbeat_millis": 25000,
        }}});
        let _ = stream
            .write_all(format!("data:{hello}\n\n").as_bytes())
            .await;
        self.world().stream = Some(tell);
        while let Some(event) = told.recv().await {
            let _ = stream
                .write_all(format!(":\n\ndata:{event}\n\n").as_bytes())
                .await;
        }
        let _ = stream.shutdown().await;
    }

    fn tick(&self) -> i64 {
        let mut world = self.world();
        world.clock += 1;
        world.clock
    }

    fn conversations(chats: &[Value]) -> Value {
        let named = chats.iter().map(|chat| {
            let id = chat["conversation_id"].as_str().unwrap().to_owned();
            (id, chat.clone())
        });
        Value::Object(named.collect::<Map<String, Value>>())
    }

    fn call(&self, ask: &Ask, with: &Fields, body: &Value) -> Option<Value> {
        let path = ask.path.strip_prefix("/i/api/1.1/dm/").unwrap_or(&ask.path);
        if let Some(rest) = path.strip_prefix("conversation/") {
            let done = [
                "/accept.json",
                "/mark_read.json",
                "/delete.json",
                "/disable_notifications.json",
                "/enable_notifications.json",
            ];
            if done.iter().any(|end| rest.ends_with(end)) {
                return Some(Value::Null);
            }
            return Some(self.conversation(rest.strip_suffix(".json")?, with));
        }
        if path.starts_with("/i/api/graphql/") {
            assert_eq!(ask.method, "POST");
            let id = path.split('/').nth(4)?;
            assert_eq!(body["queryId"], id);
            return Some(json!({ "data": { "done": {} } }));
        }
        Some(match path {
            "inbox_initial_state.json" => {
                let world = self.world();
                let shown = &world.chats[..world.chats.len().min(2)];
                let entries: Vec<Value> = world
                    .messages
                    .iter()
                    .filter(|one| {
                        shown
                            .iter()
                            .any(|c| c["conversation_id"] == one["conversation_id"])
                    })
                    .map(|one| json!({ "message": one }))
                    .collect();
                let more = world.chats.len() > 2;
                json!({ "inbox_initial_state": {
                    "cursor": world.events.len().to_string(),
                    "users": users(), "conversations": Self::conversations(shown),
                    "entries": entries,
                    "inbox_timelines": { "trusted": {
                        "status": if more { "HAS_MORE" } else { "AT_END" },
                        "min_entry_id": id(1),
                    }},
                }})
            }
            "inbox_timeline/trusted.json" => {
                let world = self.world();
                json!({ "inbox_timeline": {
                    "status": "AT_END", "min_entry_id": "1", "users": users(),
                    "conversations": Self::conversations(&world.chats[2..]),
                    "entries": [],
                }})
            }
            "user_updates.json" => {
                let world = self.world();
                let since: usize = with["cursor"].parse().unwrap();
                json!({ "user_events": {
                    "cursor": world.events.len().to_string(),
                    "entries": world.events[since..], "users": users(),
                }})
            }
            "new2.json" => {
                let at = self.tick();
                let chat = body["conversation_id"].as_str()?;
                let message = said(chat, at, ME, body["text"].as_str()?);
                self.event("message", message.clone());
                json!({ "entries": [{ "message": message }], "users": users() })
            }
            "/i/media/upload.json" => match with["command"].as_str() {
                "INIT" => json!({ "media_id_string": "55" }),
                "APPEND" => {
                    self.world().parts.extend(&ask.body);
                    Value::Null
                }
                "FINALIZE" => json!({ "media_id_string": "55", "processing_info": {
                    "state": "pending", "check_after_secs": 1,
                }}),
                _ => json!({ "processing_info": { "state": "succeeded" } }),
            },
            "/1.1/live_pipeline/update_subscriptions" | "/1.1/account/logout.json" => json!({}),
            "/i/api/1.1/account/update_profile.json" => {
                let mut me = users()[ME].clone();
                me["description"] = json!(with["description"]);
                me
            }
            "/i/api/1.1/search/typeahead.json" => {
                let mut bob = users()[BOB].clone();
                bob["profile_image_url_https"] = json!("https://pbs.example/bob_normal.jpg");
                bob["protected"] = json!(true);
                json!({ "users": [bob], "num_results": 1 })
            }
            path if path.starts_with("/i/api/1.1/friendships/")
                || path.starts_with("/i/api/1.1/blocks/") =>
            {
                let id = with.get("user_id")?;
                users()[id.as_str()].clone()
            }
            path if path.ends_with("/GetInitialXChatPageQuery") => {
                json!({ "data": { "get_initial_chat_page": { "items": self.world().locked } } })
            }
            _ => return None,
        })
    }

    fn conversation(&self, chat: &str, with: &Fields) -> Value {
        let world = self.world();
        let before = with
            .get("max_id")
            .map_or(u64::MAX, |id| id.parse().unwrap());
        let number = |one: &Value| one["id"].as_str().unwrap().parse::<u64>().unwrap();
        let mut found: Vec<&Value> = world
            .messages
            .iter()
            .filter(|one| one["conversation_id"] == chat && number(one) < before)
            .collect();
        found.sort_by_key(|one| std::cmp::Reverse(number(one)));
        let more = found.len() > 20;
        found.truncate(20);
        let entries: Vec<Value> = found.iter().map(|one| json!({ "message": one })).collect();
        let chats: Vec<Value> = world
            .chats
            .iter()
            .filter(|one| one["conversation_id"] == chat)
            .cloned()
            .collect();
        json!({ "conversation_timeline": {
            "status": if more { "HAS_MORE" } else { "AT_END" },
            "entries": entries, "users": users(),
            "conversations": Self::conversations(&chats),
        }})
    }
}
