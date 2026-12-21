//! A LinkedIn for the tests, on this machine only: the pages, queries and
//! events the client uses, for one person ("me").

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;

use crate::urn;

pub const ME: &str = "me";
pub const CSRF: &str = "ajax:17";

#[derive(Debug, Clone)]
pub struct Call {
    /// The path, and the query as it was sent.
    pub what: String,
    pub body: Value,
}

#[derive(Default)]
struct World {
    over: bool,
    /// Where every call is sent instead.
    check: Option<&'static str>,
    /// Refusals of the event stream only.
    deaf: bool,
    chats: Vec<Value>,
    messages: Vec<Value>,
    gone: Vec<String>,
    files: HashMap<String, Vec<u8>>,
    calls: Vec<Call>,
    stream: Option<mpsc::UnboundedSender<Value>>,
    streams: usize,
    clock: i64,
    changes: usize,
}

#[derive(Clone)]
pub struct Fake {
    world: Arc<Mutex<World>>,
    address: String,
}

pub fn person(id: &str) -> Value {
    json!({
        "entityUrn": urn::participant(id),
        "participantType": { "member": {
            "firstName": { "text": "Name" }, "lastName": { "text": format!("of {id}") },
        }},
    })
}

/// A conversation with `others`.
pub fn chat(id: &str, others: &[&str]) -> Value {
    let people: Vec<Value> = others.iter().chain([&ME]).map(|id| person(id)).collect();
    json!({
        "entityUrn": urn::conversation(ME, id),
        "groupChat": others.len() > 1,
        "conversationParticipants": people,
        "notificationStatus": "ACTIVE",
        "categories": ["INBOX", "PRIMARY_INBOX"],
        "read": false, "lastReadAt": 1, "lastActivityAt": 1,
        "messages": { "elements": [] },
    })
}

pub fn said(chat: &str, id: &str, who: &str, at: i64, text: &str) -> Value {
    json!({
        "entityUrn": urn::message(ME, id),
        "conversation": { "entityUrn": urn::conversation(ME, chat) },
        "sender": person(who),
        "deliveredAt": at,
        "messageBodyRenderFormat": "DEFAULT",
        "body": { "text": text, "attributes": [] },
        "renderContent": [],
    })
}

struct Ask {
    method: String,
    path: String,
    query: String,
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
    let mut first = lines.next()?.split(' ');
    let method = first.next()?.to_owned();
    let (path, query) = {
        let path = first.next()?;
        path.split_once('?').unwrap_or((path, ""))
    };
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
        query: query.to_owned(),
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

/// The value of `name:` inside `variables=(…)`, unquoted.
fn variable(query: &str, name: &str) -> String {
    let start = [format!("({name}:"), format!(",{name}:")]
        .iter()
        .find_map(|key| query.find(key.as_str()).map(|at| at + key.len()));
    let Some(start) = start else {
        return String::new();
    };
    let value = query[start..].split([',', ')']).next().unwrap_or_default();
    unquoted(value)
}

fn unquoted(value: &str) -> String {
    let pair = format!("a={value}");
    url::form_urlencoded::parse(pair.as_bytes())
        .next()
        .map(|(_, value)| value.into_owned())
        .unwrap_or_default()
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

    fn world(&self) -> MutexGuard<'_, World> {
        self.world.lock().unwrap()
    }

    // The test's hand on the service.

    pub fn have(&self, chat: Value) {
        self.world().chats.push(chat);
    }

    pub fn lose(&self, chat: &str) {
        let name = urn::conversation(ME, chat);
        let mut world = self.world();
        world.chats.retain(|one| one["entityUrn"] != name);
        world.gone.push(name);
    }

    /// A message that is just there.
    pub fn had(&self, message: Value) {
        let mut world = self.world();
        for chat in &mut world.chats {
            if chat["entityUrn"] == message["conversation"]["entityUrn"] {
                chat["lastActivityAt"] = message["deliveredAt"].clone();
                chat["messages"]["elements"] = json!([message]);
            }
        }
        let same = |one: &&mut Value| one["entityUrn"] == message["entityUrn"];
        match world.messages.iter_mut().find(same) {
            Some(old) => *old = message,
            None => world.messages.push(message),
        }
    }

    /// A message somebody writes now.
    pub fn post(&self, message: Value) {
        self.had(message.clone());
        self.event("messagesTopic", "Message", message);
    }

    pub fn event(&self, topic: &str, name: &str, result: Value) {
        let key = format!("doDecorate{name}MessengerRealtimeDecoration");
        self.say(json!({ "com.linkedin.realtimefrontend.DecoratedEvent": {
            "topic": format!("urn:li-realtime:{topic}:urn:li-realtime:myself"),
            "payload": { "data": { key: { "result": result } } },
        }}));
    }

    fn say(&self, event: Value) {
        if let Some(stream) = &self.world().stream {
            let _ = stream.send(event);
        }
    }

    /// Ends the answer events come in.
    pub fn hang_up(&self) {
        self.world().stream = None;
    }

    pub fn end_login(&self) {
        self.world().over = true;
        self.hang_up();
    }

    /// Sends every call to a page of LinkedIn's; `None` ends it.
    pub fn check(&self, page: Option<&'static str>) {
        self.world().check = page;
        self.hang_up();
    }

    /// The same, while the event stream stays.
    pub fn check_quietly(&self, page: &'static str) {
        self.world().check = Some(page);
    }

    /// Refuses the event stream as if the login were over, or no longer.
    pub fn deaf(&self, deaf: bool) {
        self.world().deaf = deaf;
        self.hang_up();
    }

    pub fn has_file(&self, path: &str, bytes: &[u8]) -> String {
        self.world().files.insert(path.to_owned(), bytes.to_vec());
        format!("{}{path}", self.site())
    }

    pub fn file(&self, path: &str) -> Option<Vec<u8>> {
        self.world().files.get(path).cloned()
    }

    pub fn loses_file(&self, path: &str) {
        self.world().files.remove(path);
    }

    pub fn calls(&self, what: &str) -> Vec<Call> {
        let world = self.world();
        let found = world.calls.iter().filter(|call| call.what.contains(what));
        found.cloned().collect()
    }

    pub fn streams(&self) -> usize {
        self.world().streams
    }

    // The service.

    async fn serve(&self, mut stream: TcpStream, ask: Ask) {
        let (over, check, deaf) = {
            let mut world = self.world();
            let body = serde_json::from_slice(&ask.body).unwrap_or(Value::Null);
            world.calls.push(Call {
                what: format!("{} {}?{}", ask.method, ask.path, ask.query),
                body,
            });
            (world.over, world.check, world.deaf)
        };
        if ask.path.starts_with("/files/") {
            return match self.file(&ask.path) {
                Some(bytes) => answer(&mut stream, 200, "", &bytes).await,
                None => answer(&mut stream, 403, "", b"").await,
            };
        }
        if ask.path.starts_with("/upload/") {
            assert_eq!(ask.method, "PUT");
            self.world().files.insert(ask.path, ask.body);
            return answer(&mut stream, 201, "", b"").await;
        }
        let cookie = ask.headers.get("cookie").cloned().unwrap_or_default();
        assert!(ask.headers["user-agent"].contains("Safari"));
        let known = cookie.contains("li_at=token") && !over;
        if ask.path == "/messaging/" {
            return match (known, check) {
                (false, _) => answer(&mut stream, 302, "location: /uas/login\r\n", b"").await,
                (true, Some(page)) => {
                    answer(&mut stream, 302, &format!("location: {page}\r\n"), b"").await;
                }
                (true, None) => {
                    let page = br#"<code>{"clientVersion":"1.13.9"}</code>"#;
                    answer(&mut stream, 200, "", page).await;
                }
            };
        }
        if ask.path == "/uas/logout" {
            self.end_login();
            return answer(&mut stream, 303, "location: /\r\n", b"").await;
        }
        if let Some(page) = check {
            return answer(&mut stream, 302, &format!("location: {page}\r\n"), b"").await;
        }
        assert_eq!(ask.headers["csrf-token"], CSRF);
        assert_eq!(ask.headers["x-restli-protocol-version"], "2.0.0");
        if !known {
            return answer(&mut stream, 401, "", br#"{"status":401}"#).await;
        }
        if ask.path == "/realtime/connect" {
            if deaf {
                return answer(&mut stream, 401, "", b"").await;
            }
            assert!(
                ask.headers["x-li-track"].contains("1.13.9"),
                "the page's version"
            );
            assert!(ask.headers["x-li-query-map"].contains("messagesTopic"));
            return self.stream(stream).await;
        }
        let body: Value = serde_json::from_slice(&ask.body).unwrap_or(Value::Null);
        match self.call(&ask, &body) {
            Some(said) => answer(&mut stream, 200, "", said.to_string().as_bytes()).await,
            None => answer(&mut stream, 400, "", br#"{"status":400,"code":"BAD"}"#).await,
        }
    }

    async fn stream(&self, mut stream: TcpStream) {
        let (tell, mut told) = mpsc::unbounded_channel();
        {
            let mut world = self.world();
            world.streams += 1;
            world.stream = Some(tell);
        }
        let head = "HTTP/1.1 200 X\r\nconnection: close\r\ncontent-type: text/event-stream\r\n\r\n";
        let _ = stream.write_all(head.as_bytes()).await;
        let hello = json!({ "com.linkedin.realtimefrontend.ClientConnection": { "id": "c" } });
        let _ = stream
            .write_all(format!("data: {hello}\n\n").as_bytes())
            .await;
        while let Some(event) = told.recv().await {
            // In two pieces, as a network may cut it.
            let line = format!(":\n\ndata: {event}\n\n").into_bytes();
            let (one, other) = line.split_at(line.len() / 2);
            let _ = stream.write_all(one).await;
            let _ = stream.flush().await;
            tokio::time::sleep(std::time::Duration::from_millis(2)).await;
            let _ = stream.write_all(other).await;
        }
        let _ = stream.shutdown().await;
    }

    fn call(&self, ask: &Ask, body: &Value) -> Option<Value> {
        let path = ask.path.strip_prefix("/voyager/api/").unwrap_or(&ask.path);
        Some(match path {
            "me" => json!({ "miniProfile": {
                "firstName": "Name", "lastName": "of me",
                "dashEntityUrn": urn::profile(ME),
            }}),
            "voyagerMessagingGraphQL/graphql" => self.query(&ask.query)?,
            "voyagerVideoDashMediaUploadMetadata" => {
                let at = self.tick();
                json!({ "data": { "value": {
                    "urn": format!("urn:li:digitalmediaAsset:{at}"),
                    "singleUploadUrl": format!("{}/upload/{at}", self.site()),
                }}})
            }
            "voyagerMessagingDashMessengerMessages" if ask.query == "action=createMessage" => {
                let at = self.tick();
                let sent = &body["message"];
                let chat = urn::id(sent["conversationUrn"].as_str()?);
                let words = sent["body"]["text"].as_str()?;
                let message = said(chat, &format!("sent{at}"), ME, at, words);
                self.post(message.clone());
                json!({ "value": message })
            }
            _ => Value::Null,
        })
    }

    fn tick(&self) -> i64 {
        let mut world = self.world();
        world.clock += 1;
        world.clock
    }

    fn query(&self, query: &str) -> Option<Value> {
        let mut world = self.world();
        world.changes += 1;
        let next = format!("token-{}", world.changes);
        let answered = |name: &str, elements: Vec<Value>, about: Value| json!({ "data": { name: { "elements": elements, "metadata": about } } });
        if query.contains("messengerConversations.") {
            assert_eq!(variable(query, "mailboxUrn"), urn::profile(ME));
        }
        Some(if query.contains(".0d5e6781") {
            let first: Vec<Value> = world.chats.iter().take(2).cloned().collect();
            answered(
                "messengerConversationsBySyncToken",
                first,
                json!({ "newSyncToken": next }),
            )
        } else if query.contains(".74c17e85") {
            if variable(query, "syncToken") == "too old" {
                return None;
            }
            let gone: Vec<Value> = world
                .gone
                .iter()
                .map(|name| json!({ "conversation": { "entityUrn": name } }))
                .collect();
            let about = json!({ "newSyncToken": next, "deletedUrns": gone });
            answered(
                "messengerConversationsBySyncToken",
                world.chats.clone(),
                about,
            )
        } else if query.contains(".95010742") {
            let skip = variable(query, "nextCursor").parse().unwrap_or(0);
            let page: Vec<Value> = world.chats.iter().skip(skip).take(2).cloned().collect();
            let more = world.chats.len() > skip + 2;
            let about = if more {
                json!({ "nextCursor": (skip + 2).to_string() })
            } else {
                json!({})
            };
            answered("messengerConversationsByCategoryQuery", page, about)
        } else if query.contains(".d8ea7688") {
            let chat = variable(query, "conversationUrn");
            let before: i64 = variable(query, "deliveredAt").parse().ok()?;
            let count: usize = variable(query, "countBefore").parse().ok()?;
            let mut found: Vec<Value> = world
                .messages
                .iter()
                .filter(|one| one["conversation"]["entityUrn"] == chat.as_str())
                .filter(|one| one["deliveredAt"].as_i64().unwrap() < before)
                .cloned()
                .collect();
            found.sort_by_key(|one| std::cmp::Reverse(one["deliveredAt"].as_i64()));
            found.truncate(count);
            answered("messengerMessagesByAnchorTimestamp", found, json!({}))
        } else {
            return None;
        })
    }
}
