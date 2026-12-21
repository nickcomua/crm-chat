//! A relay and a phone for the tests, on this machine only: it speaks the
//! same HTTP, keeps conversations, and checks what a real one would (the
//! token, the keys from the code, the renewal's signature).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use p256::ecdsa::signature::Verifier;
use p256::ecdsa::{Signature, VerifyingKey};
use p256::pkcs8::DecodePublicKey;
use prost::Message;
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;

use crate::crypto::Keys;
use crate::pblite::{self, at, message};
use crate::relay::Hosts;
use crate::wire::{self, Action};

#[derive(Default)]
struct World {
    token: Vec<u8>,
    tokens: u8,
    codes: u8,
    /// How long a token is given for, in microseconds.
    life: i64,
    renewal: Option<VerifyingKey>,
    keys: Option<Keys>,
    paired: bool,
    /// The open long poll.
    poll: Option<mpsc::UnboundedSender<Option<String>>>,
    /// Sent and not acknowledged.
    held: Vec<(String, String)>,
    count: usize,
    /// The id updates go under.
    updates: String,
    conversations: Vec<wire::Conversation>,
    texts: Vec<wire::Text>,
    files: HashMap<String, Vec<u8>>,
    asked: Vec<(i32, Vec<u8>)>,
    asleep: bool,
    refuse: bool,
    /// Answers a sent message only after its copy went out.
    copy_first: bool,
}

#[derive(Clone)]
pub struct Fake {
    world: Arc<Mutex<World>>,
    pub address: String,
}

fn device(source: &str) -> wire::Device {
    wire::Device {
        user: 1,
        source: source.to_owned(),
        network: "Bugle".to_owned(),
    }
}

pub fn text(id: &str, conversation: &str, sender: &str, at: i64, words: &str) -> wire::Text {
    wire::Text {
        id: id.to_owned(),
        conversation: conversation.to_owned(),
        sender: sender.to_owned(),
        at: at * 1000,
        kind: 4,
        status: Some(wire::Status {
            status: if sender == "1" { 1 } else { 100 },
            ..Default::default()
        }),
        parts: vec![wire::Part {
            words: Some(wire::Words {
                text: words.to_owned(),
            }),
            ..Default::default()
        }],
        ..Default::default()
    }
}

pub fn person(id: &str, name: &str, number: &str, is_me: bool) -> wire::Person {
    wire::Person {
        id: Some(wire::PersonId {
            number: number.to_owned(),
            id: id.to_owned(),
        }),
        full_name: name.to_owned(),
        is_me,
        sim: is_me.then_some(wire::Sim { kind: 2, number: 1 }),
        ..Default::default()
    }
}

/// A conversation of this account (person 1) with Ann (person 2).
pub fn with_ann(id: &str) -> wire::Conversation {
    wire::Conversation {
        id: id.to_owned(),
        name: "Ann".to_owned(),
        me: "1".to_owned(),
        folder: 1,
        kind: 2,
        people: vec![
            person("1", "Me", "+15550100", true),
            person("2", "Ann", "+15550101", false),
        ],
        ..Default::default()
    }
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

impl Fake {
    pub async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let fake = Self {
            address: format!("http://{}", listener.local_addr().unwrap()),
            world: Arc::new(Mutex::new(World {
                life: 86_400_000_000,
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
            pairing: self.address.clone(),
            messaging: self.address.clone(),
            site: self.address.clone(),
        }
    }

    fn world(&self) -> MutexGuard<'_, World> {
        self.world.lock().unwrap()
    }

    // The test's hand on the phone.

    pub fn have(&self, conversation: wire::Conversation) {
        self.world().conversations.push(conversation);
    }

    pub fn had(&self, text: wire::Text) {
        self.world().texts.push(text);
    }

    pub fn has_file(&self, id: &str, sealed: Vec<u8>) {
        self.world().files.insert(id.to_owned(), sealed);
    }

    pub fn file(&self, id: &str) -> Vec<u8> {
        self.world().files[id].clone()
    }

    pub fn short_tokens(&self) {
        self.world().life = 1_000_000;
    }

    pub fn tokens_given(&self) -> u8 {
        self.world().tokens
    }

    pub fn sleep(&self, asleep: bool) {
        self.world().asleep = asleep;
    }

    pub fn refuse(&self, refuse: bool) {
        self.world().refuse = refuse;
    }

    pub fn copy_first(&self) {
        self.world().copy_first = true;
    }

    /// The phone's camera on the QR code.
    pub fn scan(&self, link: &str) {
        let code = link.split("#?c=").nth(1).expect("a pairing link");
        let code = wire::Code::decode(&BASE64.decode(code).unwrap()[..]).unwrap();
        let mut world = self.world();
        assert_eq!(code.pairing, [world.codes], "the newest code");
        world.keys = Some(Keys {
            aes: code.aes.try_into().unwrap(),
            hmac: code.hmac.try_into().unwrap(),
        });
        world.paired = true;
        world.tokens += 1;
        world.token = vec![world.tokens; 8];
        let paired = wire::PairEvent {
            paired: Some(wire::Paired {
                phone: Some(device("phone")),
                browser: Some(device("browser")),
                token: Some(wire::Token {
                    token: world.token.clone(),
                    life: world.life,
                }),
            }),
            revoked: None,
        };
        world.push(14, paired.encode_to_vec());
    }

    /// The person removes this computer on the phone.
    pub fn unpair(&self) {
        let mut world = self.world();
        world.paired = false;
        let event = wire::PairEvent {
            revoked: Some(wire::Empty {}),
            paired: None,
        };
        world.push(14, event.encode_to_vec());
    }

    pub fn paired(&self) -> bool {
        self.world().paired
    }

    pub fn update(&self, update: wire::Update) {
        self.world().update(&update);
    }

    /// A message arrives at, or changes on, the phone.
    pub fn text(&self, text: wire::Text) {
        let mut world = self.world();
        world.texts.retain(|known| known.id != text.id);
        world.texts.push(text.clone());
        world.update(&wire::Update {
            messages: Some(wire::Messages {
                messages: vec![text],
            }),
            ..Default::default()
        });
    }

    pub fn texts(&self) -> Vec<wire::Text> {
        self.world().texts.clone()
    }

    /// The bodies the phone was asked `action` with.
    pub fn asked<M: Message + Default>(&self, action: Action) -> Vec<M> {
        let world = self.world();
        let asked = world.asked.iter().filter(|(a, _)| *a == action as i32);
        asked
            .map(|(_, body)| M::decode(&body[..]).unwrap())
            .collect()
    }

    pub fn drop_poll(&self) {
        self.world().poll = None;
    }

    /// The long poll ends, and the next one begins with `text` as it once was.
    pub fn replay(&self, text: wire::Text) {
        let mut world = self.world();
        world.poll = None;
        world.update(&wire::Update {
            messages: Some(wire::Messages {
                messages: vec![text],
            }),
            ..Default::default()
        });
    }

    pub fn held(&self) -> usize {
        self.world().held.len()
    }

    // The relay.

    async fn serve(&self, stream: &mut TcpStream, ask: Ask) {
        let method = ask.path.rsplit('/').next().unwrap_or_default();
        if ask.path == "/web/config" {
            let config = json!(["messages.web.frontend-20270103.08_p0"]).to_string();
            return answer(stream, 200, "", config.as_bytes()).await;
        }
        if ask.path.starts_with("/upload") {
            return self.files(stream, &ask).await;
        }
        assert!(ask.headers["user-agent"].contains("Chrome/"));
        assert_eq!(ask.headers["origin"], "https://messages.google.com");
        if method == "ReceiveMessages" {
            return self.poll(stream, &ask).await;
        }
        let (status, body) = match method {
            "RegisterPhoneRelay" => (200, self.register(&ask.body)),
            "RefreshPhoneRelay" => (200, self.new_code(&ask.body)),
            "RevokeRelayPairing" => {
                self.world().paired = false;
                (200, Vec::new())
            }
            _ => self.json(method, &ask.body),
        };
        answer(stream, status, "", &body).await;
    }

    fn register(&self, body: &[u8]) -> Vec<u8> {
        let ask = wire::Register::decode(body).unwrap();
        let version = ask.auth.unwrap().version.unwrap();
        assert_eq!((version.year, version.month, version.day), (2027, 1, 3));
        let key = ask.keys.unwrap().renewal.unwrap().key;
        let mut world = self.world();
        world.renewal = Some(VerifyingKey::from_public_key_der(&key).unwrap());
        world.tokens += 1;
        world.token = vec![world.tokens; 8];
        world.codes += 1;
        wire::Registered {
            browser: Some(device("browser")),
            pairing: vec![world.codes],
            valid_for: 60_000_000,
            token: Some(wire::Token {
                token: world.token.clone(),
                life: world.life,
            }),
        }
        .encode_to_vec()
    }

    fn new_code(&self, body: &[u8]) -> Vec<u8> {
        let ask = wire::Register::decode(body).unwrap();
        let mut world = self.world();
        assert_eq!(ask.auth.unwrap().token, world.token);
        world.codes += 1;
        wire::NewCode {
            pairing: vec![world.codes],
            valid_for: 60_000_000,
        }
        .encode_to_vec()
    }

    fn json(&self, method: &str, body: &[u8]) -> (u16, Vec<u8>) {
        let ask: Value = serde_json::from_slice(body).unwrap();
        let mut world = self.world();
        let auth = if method == "SendMessage" { 3 } else { 1 };
        let token = pblite::read_bytes(at(&ask, &[auth, 6]));
        if !world.paired {
            return (401, Vec::new());
        }
        assert_eq!(token, world.token, "{method} with the current token");
        match method {
            "RegisterRefresh" => {
                let id = pblite::read_text(at(&ask, &[1, 1]));
                let time = pblite::read_text(at(&ask, &[3]));
                let signature = pblite::read_bytes(at(&ask, &[4]));
                let signature = Signature::from_der(&signature).unwrap();
                let key = world.renewal.unwrap();
                key.verify(format!("{id}:{time}").as_bytes(), &signature)
                    .unwrap();
                world.tokens += 1;
                world.token = vec![world.tokens; 8];
                world.life = 86_400_000_000;
                let token = json!([pblite::bytes(&world.token), world.life.to_string()]);
                let answer = message([(2, token)]);
                (200, answer.to_string().into_bytes())
            }
            "AckMessages" => {
                for taken in at(&ask, &[4]).as_array().unwrap() {
                    let id = pblite::read_text(at(taken, &[1]));
                    world.held.retain(|(held, _)| *held != id);
                }
                (200, b"[]".to_vec())
            }
            "SendMessage" => {
                assert_eq!(at(&ask, &[1, 2]), "phone");
                let data = pblite::read_bytes(at(&ask, &[2, 12]));
                world.asked(&wire::Request::decode(&data[..]).unwrap());
                (200, b"[]".to_vec())
            }
            _ => (404, Vec::new()),
        }
    }

    async fn poll(&self, stream: &mut TcpStream, ask: &Ask) {
        let body: Value = serde_json::from_slice(&ask.body).unwrap();
        let (sender, mut receiver) = mpsc::unbounded_channel();
        let first = {
            let mut world = self.world();
            let token = pblite::read_bytes(at(&body, &[1, 6]));
            // The token from before the pairing still opens the poll that waits
            // for it.
            let before = vec![world.tokens.saturating_sub(1); 8];
            let known = token == world.token || token == before;
            if !known || (world.keys.is_some() && !world.paired) {
                None
            } else {
                world.poll = Some(sender);
                let items: Vec<String> =
                    [json!([null, null, null, [world.held.len()]]).to_string()]
                        .into_iter()
                        .chain(world.held.iter().map(|(_, item)| item.clone()))
                        .collect();
                Some(items.join(","))
            }
        };
        let Some(first) = first else {
            return answer(stream, 401, "", b"").await;
        };
        let head = "HTTP/1.1 200 OK\r\nconnection: close\r\n\r\n[[";
        let _ = stream.write_all(format!("{head}{first}").as_bytes()).await;
        while let Some(Some(item)) = receiver.recv().await {
            let _ = stream.write_all(format!(",{item}").as_bytes()).await;
        }
        let _ = stream.write_all(b"]]").await;
        let _ = stream.shutdown().await;
    }

    async fn files(&self, stream: &mut TcpStream, ask: &Ask) {
        if let Some(wanted) = ask.headers.get("x-goog-download-metadata") {
            let wanted = wire::Download::decode(&BASE64.decode(wanted).unwrap()[..]).unwrap();
            let file = self.world().files.get(&wanted.file.unwrap().id).cloned();
            return match file {
                Some(file) => answer(stream, 200, "", &file).await,
                None => answer(stream, 404, "", b"").await,
            };
        }
        if ask.path == "/upload" {
            let start = wire::StartUpload::decode(&BASE64.decode(&ask.body).unwrap()[..]).unwrap();
            assert_eq!(start.phone.unwrap().source, "phone");
            let url = format!("x-goog-upload-url: {}/upload/1\r\n", self.address);
            return answer(stream, 200, &url, b"").await;
        }
        assert_eq!(ask.headers["x-goog-upload-command"], "upload, finalize");
        let id = {
            let mut world = self.world();
            let id = format!("uploaded-{}", world.files.len());
            world.files.insert(id.clone(), ask.body.clone());
            id
        };
        let done = wire::Uploaded {
            file: Some(wire::UploadedFile { id }),
        };
        let body = BASE64.encode(done.encode_to_vec());
        answer(stream, 200, "", body.as_bytes()).await;
    }
}

impl World {
    fn push(&mut self, route: i64, data: Vec<u8>) {
        self.count += 1;
        let id = format!("item-{}", self.count);
        let incoming = message([
            (1, json!(id)),
            (2, json!(route)),
            (12, pblite::bytes(&data)),
        ]);
        let item = message([(2, incoming)]).to_string();
        self.held.push((id, item.clone()));
        if let Some(poll) = &self.poll {
            let _ = poll.send(Some(item));
        }
    }

    fn respond(&mut self, id: &str, action: i32, body: &[u8]) {
        let sealed = self.keys.as_ref().unwrap().seal(body);
        let response = wire::Response {
            request: id.to_owned(),
            action,
            sealed,
            ..Default::default()
        };
        self.push(19, response.encode_to_vec());
    }

    fn update(&mut self, update: &wire::Update) {
        let id = self.updates.clone();
        self.respond(&id, Action::Updates as i32, &update.encode_to_vec());
    }

    /// What the phone does with a request.
    fn asked(&mut self, request: &wire::Request) {
        if self.asleep {
            return;
        }
        let body = if request.sealed.is_empty() {
            Vec::new()
        } else {
            let keys = self.keys.as_ref().unwrap();
            keys.open(&request.sealed).expect("sealed with our keys")
        };
        self.asked.push((request.action, body.clone()));
        let ok1 = wire::Success1 { success: true }.encode_to_vec();
        let answer = match request.action {
            16 => {
                assert_eq!(request.id, request.session);
                self.updates.clone_from(&request.id);
                return;
            }
            // Typing and reads have no answer that matters.
            10 | 12 => return,
            1 => {
                let ask = wire::ListConversations::decode(&body[..]).unwrap();
                let archive = ask.folder == 2;
                let listed = self.conversations.iter().cloned();
                wire::Conversations {
                    conversations: listed.filter(|c| (c.folder == 2) == archive).collect(),
                    cursor: None,
                }
                .encode_to_vec()
            }
            2 => {
                let ask = wire::ListMessages::decode(&body[..]).unwrap();
                let before = ask.cursor.map_or(i64::MAX, |cursor| cursor.at);
                let mut messages: Vec<wire::Text> = self
                    .texts
                    .iter()
                    .filter(|t| t.conversation == ask.conversation && t.at / 1000 < before)
                    .cloned()
                    .collect();
                messages.sort_by_key(|text| std::cmp::Reverse(text.at));
                messages.truncate(usize::try_from(ask.count).unwrap());
                wire::Messages { messages }.encode_to_vec()
            }
            3 => {
                let ask = wire::SendMessage::decode(&body[..]).unwrap();
                if self.refuse {
                    wire::SendAnswer { status: 4 }.encode_to_vec()
                } else {
                    let payload = ask.payload.unwrap();
                    assert_eq!(payload.sender, "1");
                    let mut copy = text(
                        &format!("sent-{}", self.texts.len()),
                        &ask.conversation,
                        "1",
                        crate::session::now(),
                        "",
                    );
                    copy.parts = payload.parts;
                    copy.temporary = ask.temporary;
                    copy.reply = ask.reply;
                    self.texts.push(copy.clone());
                    let update = wire::Update {
                        messages: Some(wire::Messages {
                            messages: vec![copy],
                        }),
                        ..Default::default()
                    };
                    let answer = wire::SendAnswer { status: 1 }.encode_to_vec();
                    if self.copy_first {
                        self.update(&update);
                        self.respond(&request.id, request.action, &answer);
                    } else {
                        self.respond(&request.id, request.action, &answer);
                        self.update(&update);
                    }
                    return;
                }
            }
            22 => Vec::new(),
            23 => wire::Success2 { success: true }.encode_to_vec(),
            15 | 38 => ok1,
            other => panic!("the phone was asked {other}"),
        };
        self.respond(&request.id, request.action, &answer);
    }
}
