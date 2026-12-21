//! A Google Chat for the tests, on this machine only: the same HTTP, one
//! account ("me"), and checks of what the real one would check (the cookies,
//! the token, the channel's session).

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard};

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use prost::Message;
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use url::Url;

use crate::pblite::{piece, Pblite};
use crate::web::Hosts;
use crate::wire::{self, GroupId, MessageId, UserId};

pub const ME: &str = "me";
pub const TOKEN: &str = "token:1";

#[derive(Default)]
struct World {
    logged_in: bool,
    chats: Vec<wire::WorldItem>,
    messages: Vec<wire::Message>,
    /// Topics that are threads.
    threads: HashSet<String>,
    files: HashMap<String, Vec<u8>>,
    /// Requests, by endpoint.
    asked: Vec<(String, Vec<u8>)>,
    sessions: usize,
    pinged: bool,
    arrays: usize,
    channel: Option<mpsc::UnboundedSender<Option<String>>>,
    clock: i64,
    /// Refuses this many calls as an old token.
    stale: usize,
    /// A message's copy comes on the channel before its answer.
    copy_first: bool,
}

#[derive(Clone)]
pub struct Fake {
    world: Arc<Mutex<World>>,
    pub address: String,
}

pub fn group(name: &str) -> GroupId {
    GroupId::named(name).unwrap()
}

pub fn chat(name: &str, members: &[&str]) -> wire::WorldItem {
    wire::WorldItem {
        group: Some(group(name)),
        revision: Some(wire::Revision { at: 1 }),
        sorted: 1_000_000,
        reading: Some(wire::Reading {
            membership: wire::JOINED,
            ..Default::default()
        }),
        dm: Some(wire::DmMembers {
            members: members.iter().map(|id| UserId::person(id)).collect(),
        }),
        ..Default::default()
    }
}

/// A message of `who` at second `at`, in `topic` (its own when empty).
pub fn said(chat: &str, topic: &str, id: &str, who: &str, at: i64, text: &str) -> wire::Message {
    let topic = if topic.is_empty() { id } else { topic };
    wire::Message {
        id: Some(MessageId::new(&group(chat), topic, id)),
        creator: Some(wire::User {
            id: Some(UserId::person(who)),
            ..Default::default()
        }),
        at: at * 1_000_000,
        text: text.to_owned(),
        ..Default::default()
    }
}

fn topic_of(message: &wire::Message) -> &str {
    &message.id.as_ref().unwrap().topic().unwrap().id
}

fn id_of(message: &wire::Message) -> &str {
    &message.id.as_ref().unwrap().id
}

fn chat_of(message: &wire::Message) -> &GroupId {
    let topic = message.id.as_ref().unwrap().topic().unwrap();
    topic.group.as_ref().unwrap()
}

fn user(id: &str) -> wire::User {
    wire::User {
        id: Some(UserId::person(id)),
        name: match id {
            "me" => "Me Myself".to_owned(),
            other => format!("{}{}", other[..1].to_uppercase(), &other[1..]),
        },
        email: format!("{id}@example.com"),
        avatar: format!("//lh3.example/{id}=s64"),
    }
}

struct Ask {
    method: String,
    url: Url,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

impl Ask {
    fn query(&self, name: &str) -> Option<String> {
        let mut pairs = self.url.query_pairs();
        pairs.find(|(key, _)| key == name).map(|(_, v)| v.into())
    }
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
    let url = Url::parse(&format!("http://fake{}", first.next()?)).ok()?;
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
        url,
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

impl Fake {
    pub async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let fake = Self {
            address: format!("http://{}", listener.local_addr().unwrap()),
            world: Arc::new(Mutex::new(World {
                logged_in: true,
                clock: 1000,
                ..World::default()
            })),
        };
        let server = fake.clone();
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let server = server.clone();
                tokio::spawn(async move {
                    if let Some(ask) = read(&mut stream).await {
                        server.serve(&mut stream, ask).await;
                    }
                });
            }
        });
        fake
    }

    pub fn hosts(&self) -> Hosts {
        Hosts {
            chat: self.address.clone(),
            accounts: self.address.clone(),
        }
    }

    fn world(&self) -> MutexGuard<'_, World> {
        self.world.lock().unwrap()
    }

    // The test's hand on the service.

    pub fn have(&self, chat: wire::WorldItem) {
        self.world().chats.push(chat);
    }

    /// A message that is just there.
    pub fn had(&self, message: wire::Message) {
        let mut world = self.world();
        let id = chat_of(&message).clone();
        for chat in &mut world.chats {
            if chat.group.as_ref() == Some(&id) {
                chat.sorted = chat.sorted.max(message.at);
                chat.revision = Some(wire::Revision { at: message.at });
            }
        }
        world.messages.push(message);
    }

    pub fn thread(&self, topic: &str) {
        self.world().threads.insert(topic.to_owned());
    }

    pub fn has_file(&self, token: &str, bytes: &[u8]) {
        self.world().files.insert(token.to_owned(), bytes.to_vec());
    }

    /// A message someone posts now.
    pub fn post(&self, message: wire::Message) {
        self.had(message.clone());
        self.event(wire::Body {
            posted: Some(wire::Posted {
                message: Some(message),
            }),
            ..Default::default()
        });
    }

    pub fn event(&self, body: wire::Body) {
        self.events(vec![body]);
    }

    /// One event with several bodies.
    pub fn events(&self, mut bodies: Vec<wire::Body>) {
        let heard = wire::Heard {
            event: Some(wire::Event {
                group: None,
                body: Some(bodies.remove(0)),
                more: bodies,
            }),
        };
        let mut world = self.world();
        world.arrays += 1;
        let array = json!([[world.arrays, [heard.write()]]]);
        if let Some(channel) = &world.channel {
            let _ = channel.send(Some(array.to_string()));
        }
    }

    /// Ends the long answer; `forget` also the channel's session.
    pub fn hang_up(&self, forget: bool) {
        let mut world = self.world();
        if forget {
            world.sessions += 1;
        }
        if let Some(channel) = world.channel.take() {
            let _ = channel.send(None);
        }
    }

    pub fn end_login(&self) {
        self.world().logged_in = false;
        self.hang_up(true);
    }

    pub fn logged_in(&self) -> bool {
        self.world().logged_in
    }

    pub fn stale_token(&self) {
        self.world().stale = 1;
    }

    pub fn copy_first(&self) {
        self.world().copy_first = true;
    }

    pub fn asked<A: Message + Default>(&self, endpoint: &str) -> Vec<A> {
        let world = self.world();
        let all = world.asked.iter().filter(|(name, _)| name == endpoint);
        all.map(|(_, body)| A::decode(&body[..]).unwrap()).collect()
    }

    // The service.

    async fn serve(&self, stream: &mut TcpStream, ask: Ask) {
        let path = ask.url.path().to_owned();
        if path == "/Logout" {
            self.world().logged_in = false;
            return answer(stream, 302, "location: /\r\n", b"").await;
        }
        if path == "/elsewhere" {
            // Another site gets no cookies; here it is the same one.
            let token = ask.query("t").unwrap();
            let file = self.world().files.get(&token).cloned();
            return answer(stream, 200, "", &file.unwrap_or_default()).await;
        }
        assert!(
            ask.headers["cookie"].contains("SID=sid"),
            "{path} with the cookies"
        );
        if path == "/u/0/mole/world" {
            let at = if self.logged_in() {
                "DynamiteWebUi"
            } else {
                "AccountsSignInUi"
            };
            let page = format!(
                "<script>window.WIZ_global_data = {{\"qwAQke\":\"{at}\",\"SMqcke\":\"{TOKEN}\"}};</script>"
            );
            let fresh = "set-cookie: SIDCC=fresh; Path=/\r\n";
            return answer(stream, 200, fresh, page.as_bytes()).await;
        }
        if !self.logged_in() {
            return answer(stream, 401, "", b"").await;
        }
        if let Some(endpoint) = path.strip_prefix("/u/0/api/") {
            return self.call(stream, endpoint, &ask).await;
        }
        match path.as_str() {
            "/u/0/webchannel/register" => answer(stream, 200, "", b"").await,
            "/u/0/webchannel/events" if ask.method == "POST" => {
                let form: HashMap<String, String> = url::form_urlencoded::parse(&ask.body)
                    .into_owned()
                    .collect();
                assert_eq!(form["req0_data"], "[null,[1,null,1,null,1,true]]");
                assert_eq!((form["count"].as_str(), form["ofs"].as_str()), ("1", "0"));
                self.world().pinged = true;
                answer(stream, 200, "", b"").await;
            }
            "/u/0/webchannel/events" => self.poll(stream, &ask).await,
            "/uploads" => self.upload(stream, &ask).await,
            "/api/get_attachment_url" => {
                let to = format!(
                    "location: /elsewhere?t={}\r\n",
                    ask.query("attachment_token").unwrap()
                );
                answer(stream, 302, &to, b"").await;
            }
            _ => answer(stream, 404, "", b"").await,
        }
    }

    async fn poll(&self, stream: &mut TcpStream, ask: &Ask) {
        let session = ask.query("SID").unwrap();
        let (sender, mut receiver) = mpsc::unbounded_channel();
        let head = 'head: {
            let mut world = self.world();
            if session == "null" {
                assert_eq!(
                    ask.query("$req").as_deref(),
                    Some("count=1&ofs=0&req0_data=%5B%5D")
                );
                world.pinged = false;
            } else if session != format!("s{}", world.sessions) {
                break 'head None;
            } else {
                assert!(world.pinged, "events come once someone is there");
            }
            world.channel = Some(sender);
            Some(format!(
                "x-http-initial-response: [[0,[\"c\",\"s{}\",\"\",8]]]\r\n",
                world.sessions
            ))
        };
        let Some(head) = head else {
            return answer(stream, 400, "", b"Unknown SID").await;
        };
        let head = format!("HTTP/1.1 200 OK\r\nconnection: close\r\n{head}\r\n");
        let _ = stream.write_all(head.as_bytes()).await;
        let _ = stream.write_all(&piece(r#"[[1,["noop"]]]"#)).await;
        while let Some(Some(array)) = receiver.recv().await {
            let _ = stream.write_all(&piece(&array)).await;
        }
        let _ = stream.shutdown().await;
    }

    async fn upload(&self, stream: &mut TcpStream, ask: &Ask) {
        if ask.headers["x-goog-upload-command"] == "start" {
            assert!(ask.query("group_id").is_some());
            let url = format!("x-goog-upload-url: {}/uploads?id=1\r\n", self.address);
            return answer(stream, 200, &url, b"").await;
        }
        assert_eq!(ask.method, "PUT");
        let token = {
            let mut world = self.world();
            let token = format!("up{}", world.files.len());
            world.files.insert(token.clone(), ask.body.clone());
            token
        };
        let made = wire::Upload {
            token,
            size: Some(vec![8, 40, 16, 30]),
            ..Default::default()
        };
        let body = BASE64.encode(made.encode_to_vec());
        answer(stream, 200, "", body.as_bytes()).await;
    }

    async fn call(&self, stream: &mut TcpStream, endpoint: &str, ask: &Ask) {
        assert_eq!(ask.headers["x-framework-xsrf-token"], TOKEN);
        assert_eq!(ask.query("alt").as_deref(), Some("proto"));
        let stale = {
            let mut world = self.world();
            let stale = world.stale > 0;
            world.stale = world.stale.saturating_sub(1);
            stale
        };
        if stale {
            return answer(stream, 403, "", b"").await;
        }
        self.world()
            .asked
            .push((endpoint.to_owned(), ask.body.clone()));
        let body = self.answer_to(endpoint, &ask.body);
        answer(stream, 200, "", BASE64.encode(body).as_bytes()).await;
    }

    fn answer_to(&self, endpoint: &str, body: &[u8]) -> Vec<u8> {
        match endpoint {
            "get_self_user_status" => wire::StatusAnswer {
                status: Some(wire::Status {
                    user: Some(UserId::person(ME)),
                }),
            }
            .encode_to_vec(),
            "get_members" => {
                let ask = wire::GetMembers::decode(body).unwrap();
                let ids = ask.ids.into_iter().map(|id| id.user.unwrap().id);
                wire::Members {
                    members: ids
                        .map(|id| wire::Member {
                            user: Some(user(&id)),
                        })
                        .collect(),
                }
                .encode_to_vec()
            }
            "paginated_world" => wire::Worlds {
                items: self.world().chats.clone(),
            }
            .encode_to_vec(),
            "list_topics" => self.topics(&wire::ListTopics::decode(body).unwrap()),
            "list_messages" => {
                let ask = wire::ListMessages::decode(body).unwrap();
                let topic = ask.parent.unwrap().topic.unwrap().id;
                let world = self.world();
                let messages = world.messages.iter().filter(|m| topic_of(m) == topic);
                wire::Messages {
                    messages: messages.cloned().collect(),
                }
                .encode_to_vec()
            }
            "create_topic" => {
                let ask = wire::CreateTopic::decode(body).unwrap();
                let made = self.make(
                    ask.group.unwrap(),
                    None,
                    ask.text,
                    ask.annotations,
                    ask.local,
                );
                wire::CreatedTopic {
                    topic: Some(wire::Topic {
                        messages: vec![made],
                        ..Default::default()
                    }),
                }
                .encode_to_vec()
            }
            "create_message" => {
                let ask = wire::CreateMessage::decode(body).unwrap();
                let topic = ask.parent.unwrap().topic.unwrap();
                let group = topic.group.unwrap();
                let made = self.make(group, Some(topic.id), ask.text, ask.annotations, ask.local);
                wire::CreatedMessage {
                    message: Some(made),
                }
                .encode_to_vec()
            }
            _ => Vec::new(),
        }
    }

    fn topics(&self, ask: &wire::ListTopics) -> Vec<u8> {
        let world = self.world();
        let mut topics: Vec<wire::Topic> = Vec::new();
        let here = world.messages.iter();
        for message in here.filter(|m| Some(chat_of(m)) == ask.group.as_ref()) {
            let id = topic_of(message);
            let known = |topic: &&mut wire::Topic| topic.id.as_ref().unwrap().id == id;
            if let Some(topic) = topics.iter_mut().find(known) {
                topic.sorted = message.at;
                continue;
            }
            topics.push(wire::Topic {
                id: message.id.as_ref().unwrap().topic().cloned(),
                sorted: message.at,
                messages: vec![message.clone()],
                reading: Some(wire::TopicReading {
                    thread_since: i64::from(world.threads.contains(id)),
                }),
            });
        }
        topics.sort_by_key(|topic| std::cmp::Reverse(topic.sorted));
        let most = usize::try_from(ask.count).unwrap();
        let first = topics.len() <= most;
        topics.truncate(most);
        wire::Topics {
            topics,
            first,
            receipts: None,
        }
        .encode_to_vec()
    }

    fn make(
        &self,
        group: GroupId,
        topic: Option<String>,
        text: String,
        annotations: Vec<wire::Annotation>,
        local: String,
    ) -> wire::Message {
        let (made, copy_first) = {
            let mut world = self.world();
            world.clock += 1;
            let id = format!("made{}", world.clock);
            let topic = topic.unwrap_or_else(|| id.clone());
            let name = group.name().unwrap();
            let mut made = said(&name, &topic, &id, ME, world.clock, &text);
            made.annotations = annotations;
            made.local = local;
            (made, world.copy_first)
        };
        if copy_first {
            self.post(made.clone());
        } else {
            self.had(made.clone());
        }
        made
    }

    pub fn last(&self) -> wire::Message {
        self.world().messages.last().unwrap().clone()
    }

    pub fn id_of_last(&self) -> String {
        id_of(&self.last()).to_owned()
    }
}
