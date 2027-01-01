//! A stand-in for Instagram on this machine: the inbox page, the chat-list
//! and thread queries, and the gateway's stream of changes, over plain
//! HTTP and a plain WebSocket. It counts what it is asked, so the tests say
//! how many requests a connect costs.

pub mod chats;
mod needed;
mod notes;
mod themes;
mod typing;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine;
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{broadcast, watch};
use tokio_tungstenite::tungstenite::Message as WsMessage;
use tokio_tungstenite::WebSocketStream;
use url::Url;

use crate::meta::dgw::Frame;
use crate::{Client, CookieJar, Error, Session};

/// The account's Instagram user id and the id messages know it by.
pub const ME: &str = "1001";
const MY_INTEROP: &str = "18000000000000001";
const PAGE: usize = 50;

/// The client's end of a plain WebSocket, in place of the gateway's.
pub struct Plain(WebSocketStream<TcpStream>);

impl Plain {
    pub async fn connect(url: &Url) -> Result<Self, Error> {
        let http = |e: String| Error::Http(e);
        let host = format!(
            "{}:{}",
            url.host_str().unwrap_or_default(),
            url.port().unwrap_or(80)
        );
        let tcp = TcpStream::connect(host)
            .await
            .map_err(|e| http(e.to_string()))?;
        let (ws, _) = tokio_tungstenite::client_async(url.as_str(), tcp)
            .await
            .map_err(|e| http(e.to_string()))?;
        Ok(Self(ws))
    }

    pub async fn send(&mut self, frames: &[Frame]) -> Result<(), Error> {
        self.0
            .send(WsMessage::binary(Frame::encode_all(frames)))
            .await
            .map_err(|e| Error::Http(e.to_string()))
    }

    pub async fn receive(&mut self) -> Result<Option<Vec<Frame>>, Error> {
        match self.0.next().await {
            Some(Ok(WsMessage::Binary(bytes))) => Frame::decode_all(&bytes).map(Some),
            Some(Ok(_)) | None => Ok(None),
            Some(Err(e)) => Err(Error::Http(e.to_string())),
        }
    }
}

#[derive(Clone)]
struct Line {
    id: String,
    text: String,
    at_ms: i64,
    mine: bool,
    /// Other fields of the message, or in place of the usual ones.
    more: Value,
}

#[derive(Clone)]
struct Thread {
    id: String,
    group: Option<chats::Group>,
    /// The pinned messages, the last one pinned first.
    pinned: Vec<String>,
    /// Up to when this account has read, in milliseconds.
    read_ms: i64,
    lines: Vec<Line>,
}

impl Thread {
    fn at_ms(&self) -> i64 {
        self.lines.last().map_or(0, |line| line.at_ms)
    }

    fn message(&self, line: &Line) -> Value {
        let (sender, igid, name) = if line.mine {
            (MY_INTEROP.to_owned(), ME.to_owned(), "ann".to_owned())
        } else {
            (
                format!("7{}", self.id),
                format!("5{}", self.id),
                self.name(),
            )
        };
        let mut message = json!({
            "message_id": line.id, "id": line.id, "thread_fbid": self.id,
            "sender_fbid": sender, "text_body": line.text,
            "timestamp_ms": line.at_ms.to_string(), "content_type": "TEXT",
            "sender": {"id": sender, "igid": igid, "user_dict": {
                "id": igid, "username": name,
                "interop_messaging_user_fbid": sender}},
        });
        for (name, value) in line.more.as_object().into_iter().flatten() {
            message[name] = value.clone();
        }
        message
    }

    fn name(&self) -> String {
        format!("person {}", self.id)
    }

    /// The thread as a query answers it, with its newest `lines`.
    fn node(&self, lines: usize) -> Value {
        self.node_in(lines, "INBOX")
    }

    /// A page of `count` messages, newest first, after `skipped` newer ones.
    fn slide(&self, skipped: usize, count: usize) -> Value {
        let lines = self.lines.iter().rev().skip(skipped).take(count);
        let edges: Vec<Value> = lines
            .map(|line| json!({"node": self.message(line)}))
            .collect();
        let end = skipped + edges.len();
        json!({"edges": edges, "page_info": {
            "has_next_page": end < self.lines.len(), "end_cursor": end.to_string()}})
    }

    /// The thread as a query answers it, in `folder`.
    fn node_in(&self, lines: usize, folder: &str) -> Value {
        let mut node = json!({"as_ig_direct_thread": {
            "thread_fbid": self.id, "thread_id": format!("legacy-{}", self.id),
            "last_activity_timestamp_ms": self.at_ms().to_string(),
            "system_folder": folder,
            "users": [{"id": format!("5{}", self.id), "username": self.name(),
                "full_name": self.name(),
                "interop_messaging_user_fbid": format!("7{}", self.id)}],
            "viewer": {"id": ME, "interop_messaging_user_fbid": MY_INTEROP},
            "slide_messages": self.slide(0, lines),
            "slide_read_receipts": [{"participant_fbid": MY_INTEROP,
                "watermark_timestamp_ms": self.read_ms.to_string()}],
        }});
        self.enrich(&mut node);
        node
    }
}

/// What Instagram answers a page load or a query with instead.
#[derive(Clone, Debug, PartialEq)]
pub enum Instead {
    /// A redirect to this path.
    Redirect(&'static str),
    /// This status and body.
    Status(u16, &'static str),
}

struct World {
    threads: Vec<Thread>,
    seq: i64,
    /// Every change, with its place in the stream.
    changes: Vec<(i64, Value)>,
    /// Changes up to here are no longer kept: a session from before cannot
    /// continue.
    forgotten: i64,
    clock_ms: i64,
    page: Option<Instead>,
    query: Option<Instead>,
    /// The gateway refuses the login.
    refuse_gateway: bool,
    /// Until the page is asked for: with a fresh one it takes the login.
    page_mends_login: bool,
    asked: Vec<String>,
    /// Whom this account follows, of the made-up people.
    follows: std::collections::BTreeSet<String>,
    /// Whom it blocked.
    blocked: std::collections::BTreeSet<String>,
    /// Message requests: threads of the `PENDING` folder.
    requests: Vec<Thread>,
    /// Every other query and mutation, with its variables.
    calls: Vec<(String, Value)>,
    /// What this account told of its typing.
    typed: Vec<Value>,
    /// The account's activity status is off.
    activity_off: bool,
    /// The next change of that setting is not taken.
    refuse_activity: bool,
    /// The notes of today, by user id.
    notes: std::collections::BTreeMap<String, String>,
    /// What taking a note away does and answers, where not the usual.
    note_deletion: Option<notes::Deletion>,
    /// The chats' themes, by chat; the usual one for any other.
    themes: std::collections::HashMap<String, String>,
    /// What the stream of who is active was asked for: its first request,
    /// then each change.
    activity: Vec<Value>,
}

/// The stand-in. Dropping it leaves its tasks to the test's runtime.
#[derive(Clone)]
pub struct Instagram {
    world: Arc<Mutex<World>>,
    wake: broadcast::Sender<Option<(i64, Value)>>,
    /// Others' typing, for those who listen: chat, user id and whether.
    typing: broadcast::Sender<(String, String, bool)>,
    /// What those who listen are told of who is active.
    active: broadcast::Sender<Value>,
    /// While true, every answer over HTTP stays on its way.
    pub slow: watch::Sender<bool>,
    port: u16,
}

fn varint(mut value: u64, out: &mut Vec<u8>) {
    while value >= 0x80 {
        out.push((value & 0x7f) as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn field(number: u64, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    varint(number << 3 | 2, &mut out);
    varint(body.len() as u64, &mut out);
    out.extend_from_slice(body);
    out
}

fn number(number: u64, value: i64) -> Vec<u8> {
    let mut out = Vec::new();
    varint(number << 3, &mut out);
    varint(value as u64, &mut out);
    out
}

fn delta(change: &Value) -> Vec<u8> {
    let text = json!([{"data": {"slide_delta_processor": [change]}}]).to_string();
    field(2, &field(3, &field(2, text.as_bytes())))
}

fn data(seq: u16, operations: &[u8]) -> WsMessage {
    let payload = base64::engine::general_purpose::STANDARD.encode(operations);
    WsMessage::binary(Frame::encode_all(&[Frame::Data {
        stream: 0,
        seq,
        ack_wanted: false,
        payload: json!({"request_id": 4, "payload": payload})
            .to_string()
            .into_bytes(),
    }]))
}

const HTML: &str = r#"<script type="application/json">
["DTSGInitialData",[],{"token":"NAf:1:2"},258]
["LSD",[],{"token":"lsd"},323]
["SiteData",[],{"server_revision":1,"client_revision":1,"push_phase":"C3","haste_session":"h","hsi":"1","comet_env":7,"__spin_r":1,"__spin_b":"trunk","__spin_t":1},317]
["RelayAPIConfigDefaults",[],{"actorID":"0","customHeaders":{"X-IG-App-ID":"936619743392459","X-IG-D":"www"}},926]
["CurrentUserInitialData",[],{"ACCOUNT_ID":"0","USER_ID":"0","NAME":"","NON_FACEBOOK_USER_ID":"17841400000000001"},270]
["PolarisViewer",[],{"data":{"id":"1001","username":"ann","full_name":"Ann"}},1]
["DGWWebConfig",[],{"appId":"9"},1]
["IGDMqttWebDeviceID",[],{"clientId":"device"},1]
</script>"#;

impl Instagram {
    /// An account with `chats` chats, one read message in each, the last
    /// one the newest.
    pub async fn with_chats(chats: usize) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
        let port = listener.local_addr().expect("an address").port();
        let clock_ms = 1_700_000_000_000 + chats as i64 * 60_000;
        let threads = (0..chats)
            .map(|at| {
                let at_ms = 1_700_000_000_000 + at as i64 * 60_000;
                Thread {
                    id: (1000 + at).to_string(),
                    group: None,
                    pinned: Vec::new(),
                    read_ms: at_ms,
                    lines: vec![Line {
                        id: format!("mid.{at}"),
                        text: "hello".into(),
                        at_ms,
                        mine: false,
                        more: Value::Null,
                    }],
                }
            })
            .collect();
        let server = Self {
            world: Arc::new(Mutex::new(World {
                threads,
                seq: 100,
                changes: Vec::new(),
                forgotten: 0,
                clock_ms,
                page: None,
                query: None,
                refuse_gateway: false,
                page_mends_login: false,
                asked: Vec::new(),
                requests: Vec::new(),
                calls: Vec::new(),
                typed: Vec::new(),
                activity_off: false,
                refuse_activity: false,
                notes: std::collections::BTreeMap::new(),
                note_deletion: None,
                themes: std::collections::HashMap::new(),
                activity: Vec::new(),
                follows: std::collections::BTreeSet::new(),
                blocked: std::collections::BTreeSet::new(),
            })),
            wake: broadcast::channel(256).0,
            typing: broadcast::channel(256).0,
            active: broadcast::channel(256).0,
            slow: watch::Sender::new(false),
            port,
        };
        let serving = server.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let server = serving.clone();
                tokio::spawn(async move { server.serve(stream).await });
            }
        });
        server
    }

    fn world(&self) -> std::sync::MutexGuard<'_, World> {
        self.world.lock().expect("world lock")
    }

    /// The client of the login in `dir`, going to this server.
    pub fn client(&self, dir: &std::path::Path) -> Result<Client, Error> {
        let session = Session::load(dir)?.ok_or_else(|| Error::Session("none".into()))?;
        let at = |scheme: &str, path: &str| {
            Url::parse(&format!("{scheme}://127.0.0.1:{}{path}", self.port)).expect("a URL")
        };
        Client::at(dir, session, at("http", "/"), at("ws", "/ws/lightspeed"))
    }

    pub fn cookies() -> CookieJar {
        CookieJar::import(
            r#"{"sessionid":"s","csrftoken":"c","ds_user_id":"1001"}"#,
            ".instagram.com",
        )
        .expect("cookies")
    }

    /// What was asked since the last call: `page`, `socket`, and each
    /// query by its name.
    pub fn asked(&self) -> Vec<String> {
        std::mem::take(&mut self.world().asked)
    }

    /// How many of what was asked since the last call are `what`, and the
    /// whole number.
    pub fn counts(&self) -> std::collections::BTreeMap<String, usize> {
        let mut counts = std::collections::BTreeMap::new();
        for what in self.asked() {
            *counts.entry(what).or_default() += 1;
        }
        counts
    }

    fn change(world: &mut World, mut change: Value) -> (i64, Value) {
        world.seq += 1;
        change["uq_seq_id"] = json!(world.seq.to_string());
        world.changes.push((world.seq, change.clone()));
        (world.seq, change)
    }

    /// The person of `chat` writes (or this account does, elsewhere). A
    /// chat Instagram has not had is new.
    pub fn say(&self, chat: &str, text: &str, mine: bool) {
        let change = {
            let mut world = self.world();
            world.clock_ms += 1_000;
            let at_ms = world.clock_ms;
            let line = Line {
                id: format!("mid.{}", world.seq + 1),
                text: text.to_owned(),
                at_ms,
                mine,
                more: Value::Null,
            };
            if !world.threads.iter().any(|thread| thread.id == chat) {
                world.threads.push(Thread {
                    id: chat.to_owned(),
                    group: None,
                    pinned: Vec::new(),
                    read_ms: 1,
                    lines: Vec::new(),
                });
            }
            let thread = world
                .threads
                .iter_mut()
                .find(|thread| thread.id == chat)
                .expect("the chat");
            thread.lines.push(line.clone());
            if mine {
                thread.read_ms = at_ms;
            }
            let message = thread.message(&line);
            Self::change(
                &mut world,
                json!({"__typename": "SlideUQPPNewMessage", "thread_fbid": chat,
                    "message": message}),
            )
        };
        let _ = self.wake.send(Some(change));
    }

    /// This account reads `chat` on another device: the two changes
    /// Instagram then sends the others.
    pub fn read(&self, chat: &str) {
        let read = {
            let mut world = self.world();
            let thread = world
                .threads
                .iter_mut()
                .find(|thread| thread.id == chat)
                .expect("the chat");
            thread.read_ms = thread.at_ms();
            let read_ms = thread.read_ms.to_string();
            Self::change(
                &mut world,
                json!({"__typename": "SlideUQPPMarkRead", "thread_fbid": chat,
                    "read_timestamp_ms": read_ms}),
            )
        };
        let _ = self.wake.send(Some(read));
        self.mark_unread(chat, false);
    }

    /// This account marks `chat` unread on another device, or takes the
    /// mark away.
    pub fn mark_unread(&self, chat: &str, unread: bool) {
        let change = Self::change(
            &mut self.world(),
            json!({"__typename": "SlideUQPPIGMarkThreadUnread", "thread_fbid": chat,
                "marked_as_unread": unread}),
        );
        let _ = self.wake.send(Some(change));
    }

    /// Reactions to a message of `chat`.
    pub fn react(&self, chat: &str, times: usize) {
        for _ in 0..times {
            let change = Self::change(
                &mut self.world(),
                json!({"__typename": "SlideUQPPCreateReaction", "thread_fbid": chat,
                    "message_id": "mid.0"}),
            );
            let _ = self.wake.send(Some(change));
        }
    }

    /// Closes every socket.
    pub fn hang_up(&self) {
        let _ = self.wake.send(None);
    }

    /// What is said from now on is said now, by this machine's clock.
    pub fn now(&self) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("after 1970")
            .as_millis() as i64;
        self.world().clock_ms = now;
    }

    /// A stranger's message request, thread `chat`, waiting.
    pub fn request(&self, chat: &str, text: &str) {
        let mut world = self.world();
        world.clock_ms += 1_000;
        let at_ms = world.clock_ms;
        world.requests.push(Thread {
            id: chat.to_owned(),
            group: None,
            pinned: Vec::new(),
            read_ms: 0,
            lines: vec![Line {
                id: format!("mid.request.{chat}"),
                text: text.to_owned(),
                at_ms,
                mine: false,
                more: Value::Null,
            }],
        });
    }

    /// The other queries and mutations asked since the last call, with
    /// their variables.
    pub fn calls(&self) -> Vec<(String, Value)> {
        std::mem::take(&mut self.world().calls)
    }

    /// The thread's messages' texts, oldest first.
    pub fn texts(&self, chat: &str) -> Vec<String> {
        self.world()
            .threads
            .iter()
            .find(|thread| thread.id == chat)
            .map(|thread| thread.lines.iter().map(|line| line.text.clone()).collect())
            .unwrap_or_default()
    }

    /// Changes until now are no longer kept.
    pub fn forget_changes(&self) {
        let mut world = self.world();
        world.forgotten = world.seq;
        world.changes.clear();
    }

    pub fn answer_page(&self, instead: Option<Instead>) {
        self.world().page = instead;
    }

    pub fn answer_queries(&self, instead: Option<Instead>) {
        self.world().query = instead;
    }

    pub fn refuse_gateway(&self, refuse: bool) {
        self.world().refuse_gateway = refuse;
    }

    /// The gateway refuses the login until the page is loaded anew.
    pub fn refuse_gateway_until_page(&self) {
        let mut world = self.world();
        world.refuse_gateway = true;
        world.page_mends_login = true;
    }

    async fn serve(&self, mut stream: TcpStream) {
        let mut start = [0u8; 16];
        while stream.peek(&mut start).await.unwrap_or(0) < start.len() {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        match &start[..] {
            b"GET /ws/streamco" => return self.typing_out(stream).await,
            b"GET /ws/mqttbypa" => return self.typing_in(stream).await,
            start if start.starts_with(b"GET /ws/") => return self.gateway(stream).await,
            _ => {}
        }
        let (head, body) = request(&mut stream).await;
        let (status, extra, body) = self.answer(&head, &body);
        let answer = format!(
            "HTTP/1.1 {status} X\r\ncontent-length: {}\r\n{extra}connection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = self.slow.subscribe().wait_for(|slow| !slow).await;
        let _ = stream.write_all(answer.as_bytes()).await;
        let _ = stream.shutdown().await;
    }

    fn answer(&self, head: &str, body: &str) -> (u16, String, String) {
        let mut world = self.world();
        let instead = |instead: &Instead| match instead {
            Instead::Redirect(to) => (302, format!("location: {to}\r\n"), String::new()),
            Instead::Status(status, body) => (*status, String::new(), (*body).to_owned()),
        };
        let path = head.split(' ').nth(1).unwrap_or_default();
        if path == "/direct/inbox/" {
            world.asked.push("page".into());
            if std::mem::take(&mut world.page_mends_login) {
                world.refuse_gateway = false;
            }
            return match &world.page {
                Some(other) => instead(other),
                None => (200, String::new(), HTML.to_owned()),
            };
        }
        if path != "/graphql/query" {
            return (200, String::new(), "<html>Confirm it is you</html>".into());
        }
        let form: std::collections::HashMap<String, String> =
            url::form_urlencoded::parse(body.as_bytes())
                .into_owned()
                .collect();
        let name = form["fb_api_req_friendly_name"].clone();
        let variables: Value = serde_json::from_str(&form["variables"]).expect("variables");
        world.asked.push(name.clone());
        if let Some(other) = &world.query {
            return instead(other);
        }
        if let Some(refused) = needed::refusal(&name, &form["doc_id"], &variables) {
            return (200, String::new(), refused.to_string());
        }
        let list = |after: Option<i64>| {
            let mut threads: Vec<&Thread> = world.threads.iter().collect();
            threads.sort_by_key(|thread| std::cmp::Reverse(thread.at_ms()));
            let rest: Vec<&Thread> = threads
                .into_iter()
                .filter(|thread| after.is_none_or(|after| thread.at_ms() < after))
                .collect();
            let edges: Vec<Value> = rest
                .iter()
                .take(PAGE)
                .map(|thread| json!({"node": thread.node(1)}))
                .collect();
            let end = rest.get(PAGE.min(rest.len()).saturating_sub(1));
            json!({"edges": edges, "page_info": {
                "has_next_page": rest.len() > PAGE,
                "end_cursor": end.map(|thread| thread.at_ms().to_string())}})
        };
        let data = if name == crate::api::INBOX.name {
            json!({"get_slide_mailbox_for_iris_subscription": {
                "id": MY_INTEROP,
                "iris_inactive_subscription_uq_seq_id": world.seq.to_string(),
                "threads_by_folder": list(None)}})
        } else if name == crate::api::INBOX_PAGE.name && variables["folder"] == "PENDING" {
            let edges: Vec<Value> = world
                .requests
                .iter()
                .map(|thread| json!({"node": thread.node_in(1, "PENDING")}))
                .collect();
            json!({"fetch__SlideMailbox": {"threads_by_folder": {
                "edges": edges, "page_info": {"has_next_page": false}}}})
        } else if name == crate::api::INBOX_PAGE.name {
            let after = variables["cursor"].as_str().and_then(|c| c.parse().ok());
            json!({"fetch__SlideMailbox": {"threads_by_folder": list(after)}})
        } else if name == crate::api::MESSAGES.name {
            let chat = variables["id"].as_str().unwrap_or_default();
            let after = variables["after"].as_str().and_then(|c| c.parse().ok());
            let first = variables["first"].as_u64().unwrap_or(1) as usize;
            let thread = world.threads.iter().find(|thread| thread.id == chat);
            let lines = thread.map(|thread| thread.slide(after.unwrap_or(0), first));
            json!({"fetch__SlideThread": {"as_ig_direct_thread": {"slide_messages": lines}}})
        } else if name != crate::api::THREAD.name {
            world.calls.push((name.clone(), variables.clone()));
            let answer = world.theme_call(&name, &variables);
            if let Some(data) = answer.or_else(|| world.note_call(&name, &variables)) {
                return (200, String::new(), json!({ "data": data }).to_string());
            }
            let thread = |key: &str| variables[key].as_str().unwrap_or_default().to_owned();
            match name.as_str() {
                n if n == crate::api::SEND_TEXT.name => {
                    // One text per id of the sender's, however often it asks.
                    let id = format!("mid.{}", thread("offline_threading_id"));
                    let chat = thread("ig_thread_igid");
                    let text = variables["text"]["sensitive_string_value"].clone();
                    world.clock_ms += 1_000;
                    let line = Line {
                        id: id.clone(),
                        text: text.as_str().unwrap_or_default().to_owned(),
                        at_ms: world.clock_ms,
                        mine: true,
                        more: chats::sent_with(&variables),
                    };
                    if let Some(kept) = world.threads.iter_mut().find(|t| t.id == chat) {
                        if !kept.lines.iter().any(|kept| kept.id == id) {
                            kept.lines.push(line);
                        }
                    }
                    let data = json!({"xig_direct_text_send_with_slide_messaging_response":
                        {"message_id": id, "timestamp_ms": world.clock_ms.to_string()}});
                    return (200, String::new(), json!({ "data": data }).to_string());
                }
                n if n == crate::api::chats::FORWARD_MEDIA.name => {
                    // It must be in the message that is named.
                    let named = variables["forwarded_from_thread_item_id"].as_str();
                    let file = &variables["attachment_fbid"];
                    let mut lines = world.threads.iter().flat_map(|thread| &thread.lines);
                    let there = lines.any(|line| {
                        let content = &line.more["content"];
                        let photo = &content["attachments"][0]["attachment_fbid"];
                        named == Some(line.id.as_str()) && photo == file
                    });
                    let sent = if there {
                        world.send_file(&variables)
                    } else {
                        Value::Null
                    };
                    let data = json!({"xig_direct_media_send_with_slide_messaging_response": sent});
                    return (200, String::new(), json!({ "data": data }).to_string());
                }
                n if n == crate::api::SEND_MEDIA.name => {
                    let data = json!({"xig_direct_media_send_with_slide_messaging_response":
                        world.send_file(&variables)});
                    return (200, String::new(), json!({ "data": data }).to_string());
                }
                n if n == crate::presence::DISABLED.name => {
                    let data = json!({"xdt_api__v1__get__presence__disabled":
                        {"disabled": world.activity_off}});
                    return (200, String::new(), json!({ "data": data }).to_string());
                }
                n if n == crate::presence::SET_DISABLED.name => {
                    let data = json!({ "xig_set_presence_disabled":
                        world.set_activity_off(&variables) });
                    return (200, String::new(), json!({ "data": data }).to_string());
                }
                n if n == crate::api::chats::TRANSLATE.name => {
                    let data = json!({"igd_detect_and_translate_text_content_query":
                        [chats::translated(&variables)]});
                    return (200, String::new(), json!({ "data": data }).to_string());
                }
                n if n == crate::api::stickers::TRAY.name => {
                    let data = json!({ "xig_igd_stickers_query": chats::tray() });
                    return (200, String::new(), json!({ "data": data }).to_string());
                }
                n if n == crate::api::stickers::GIFS.name => {
                    let data = json!({ "xig_igd_stickers_query": chats::gifs(&variables) });
                    return (200, String::new(), json!({ "data": data }).to_string());
                }
                n if n == crate::api::stickers::SEND_GIF.name => {
                    let data = json!({"direct_animated_media_send": world.send_gif(&variables)});
                    return (200, String::new(), json!({ "data": data }).to_string());
                }
                n if n == crate::api::stickers::SEND.name => {
                    let data = json!({"direct_store_sticker_send_with_slide_response":
                        world.send_sticker(&variables)});
                    return (200, String::new(), json!({ "data": data }).to_string());
                }
                _ if world.chat_call(&name, &variables) => {}
                n if n == crate::api::HIDE_THREAD.name => {
                    let gone = thread("thread_fbid");
                    world.threads.retain(|kept| kept.id != gone);
                }
                n if n == crate::api::ACCEPT_REQUEST.name => {
                    let accepted = thread("thread_fbid");
                    if let Some(at) = world.requests.iter().position(|r| r.id == accepted) {
                        let moved = world.requests.remove(at);
                        world.threads.push(moved);
                    }
                }
                n if n == crate::api::DELETE_REQUESTS.name => {
                    let gone = variables["thread_fbids"].to_string();
                    world
                        .requests
                        .retain(|kept| !gone.contains(&format!("\"{}\"", kept.id)));
                }
                n if n == crate::api::EDIT_MESSAGE.name => {
                    let (message, text) = (
                        thread("target_message_id"),
                        variables["body"]["sensitive_string_value"].clone(),
                    );
                    for line in world.threads.iter_mut().flat_map(|t| &mut t.lines) {
                        if line.id == message {
                            line.text = text.as_str().unwrap_or_default().to_owned();
                        }
                    }
                }
                n if n == crate::api::UNSEND_MESSAGE.name => {
                    let message = thread("message_id");
                    for kept in &mut world.threads {
                        kept.lines.retain(|line| line.id != message);
                    }
                }
                _ => {}
            }
            people_data(&mut world, &name, &variables)
        } else {
            let asked = variables.to_string();
            let thread = world
                .threads
                .iter()
                .find(|thread| asked.contains(&format!("\"{}\"", thread.id)));
            json!({"get_slide_thread_nullable": thread.map(|t| t.node(40))})
        };
        (200, String::new(), json!({ "data": data }).to_string())
    }

    async fn gateway(&self, stream: TcpStream) {
        let Ok(mut ws) = tokio_tungstenite::accept_async(stream).await else {
            return;
        };
        let mut news = self.wake.subscribe();
        self.world().asked.push("socket".into());
        let Some(Ok(WsMessage::Binary(bytes))) = ws.next().await else {
            return;
        };
        let request = Frame::decode_all(&bytes)
            .expect("frames")
            .into_iter()
            .find_map(|frame| match frame {
                Frame::Data { payload, .. } => serde_json::from_slice::<Value>(&payload).ok(),
                _ => None,
            })
            .expect("a resume request");
        let payload: Value =
            serde_json::from_str(request["payload"].as_str().expect("a payload")).expect("JSON");
        let cursor: Value =
            serde_json::from_str(payload["last_applied_cursor"].as_str().expect("a cursor"))
                .expect("JSON");
        let from = cursor["seq_id"].as_i64().expect("a point");
        let (first, refused) = {
            let world = self.world();
            let mut answer = Vec::new();
            if from < world.forgotten {
                answer.extend(field(
                    2,
                    &field(2, &[field(2, b"too old"), number(3, 1)].concat()),
                ));
            } else {
                answer.extend(field(
                    2,
                    &field(1, &[number(2, from), number(3, world.seq)].concat()),
                ));
                for (_, change) in world.changes.iter().filter(|(seq, _)| *seq > from) {
                    answer.extend(delta(change));
                }
            }
            (answer, world.refuse_gateway)
        };
        if refused {
            // Frame kind 4: the login is refused.
            let _ = ws.send(WsMessage::binary(vec![4u8, 0, 0, 0, 0, 0])).await;
            // What the client sent is read first: closing over it resets the
            // connection, which can take the refusal with it.
            let _ = ws.close(None).await;
            while let Some(Ok(_)) = ws.next().await {}
            return;
        }
        if ws.send(data(0, &first)).await.is_err() {
            return;
        }
        let mut seq = 1;
        loop {
            tokio::select! {
                news = news.recv() => match news {
                    Ok(Some((_, change))) => {
                        if ws.send(data(seq, &delta(&change))).await.is_err() {
                            return;
                        }
                        seq = (seq + 1) % 128;
                    }
                    _ => {
                        let _ = ws.close(None).await;
                        return;
                    }
                },
                heard = ws.next() => if !matches!(heard, Some(Ok(_))) {
                    return;
                },
            }
        }
    }
}

/// One HTTP request: its head, and its body as `content-length` says.
async fn request(stream: &mut TcpStream) -> (String, String) {
    let mut bytes = Vec::new();
    let mut piece = [0u8; 4096];
    loop {
        let read = stream.read(&mut piece).await.unwrap_or(0);
        bytes.extend_from_slice(&piece[..read]);
        let text = String::from_utf8_lossy(&bytes).into_owned();
        if let Some((head, body)) = text.split_once("\r\n\r\n") {
            let length = head
                .lines()
                .find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("content-length")
                        .then(|| value.trim().parse::<usize>().ok())?
                })
                .unwrap_or(0);
            if body.len() >= length || read == 0 {
                return (head.to_owned(), body.to_owned());
            }
        }
        if read == 0 {
            return (text, String::new());
        }
    }
}

/// Made-up people: Carol (`5000`, public, with stories and posts) and Dan
/// (`5001`, who asked to follow this account).
fn made_up_user(pk: &str, follows: &std::collections::BTreeSet<String>) -> Value {
    let (username, name) = match pk {
        "5000" => ("carol_test", "Carol"),
        "5001" => ("dan_test", "Dan"),
        _ => ("someone", ""),
    };
    json!({"pk": pk, "id": pk, "username": username, "full_name": name,
        "profile_pic_url": format!("https://cdn.example/{pk}.jpg?sig=1"),
        "hd_profile_pic_url_info": {"url": format!("https://cdn.example/{pk}-hd.jpg?sig=1")},
        "is_private": false,
        "friendship_status": {"following": follows.contains(pk), "followed_by": false,
            "outgoing_request": false, "incoming_request": pk == "5001",
            "blocking": false}})
}

fn photo(pk: &str, at: i64) -> Value {
    json!({"pk": pk, "id": format!("{pk}_5000"), "code": format!("C{pk}"), "media_type": 1,
        "taken_at": at, "original_width": 1080, "original_height": 1350,
        "image_versions2": {"candidates": [
            {"url": format!("https://cdn.example/{pk}.jpg?sig=2"), "width": 1080, "height": 1350},
            {"url": format!("https://cdn.example/{pk}-s.jpg?sig=2"), "width": 320, "height": 400}]}})
}

fn video(pk: &str, at: i64) -> Value {
    let mut video = photo(pk, at);
    video["media_type"] = json!(2);
    video["video_duration"] = json!(4.6);
    video["video_versions"] =
        json!([{"type": 101, "url": format!("https://cdn.example/{pk}.mp4")}]);
    video
}

/// What the people, stories and posts queries answer, and what follows do.
fn people_data(world: &mut World, name: &str, variables: &Value) -> Value {
    use crate::api;
    let target = variables["target_user_id"].as_str().unwrap_or_default();
    match name {
        n if n == api::TOPSEARCH.name => {
            let query = variables["data"]["query"].as_str().unwrap_or_default();
            let users: Vec<Value> = ["5000", "5001"]
                .iter()
                .map(|pk| made_up_user(pk, &world.follows))
                .filter(|user| user["username"].as_str().unwrap_or("").contains(query))
                .map(|user| json!({"position": 0, "user": user}))
                .collect();
            json!({"xdt_api__v1__fbsearch__topsearch_connection": {"users": users,
                "places": [], "hashtags": []}})
        }
        n if n == api::HOVER_CARD.name => {
            let pk = variables["userID"].as_str().unwrap_or_default();
            let mut user = made_up_user(pk, &world.follows);
            user["friendship_status"]["blocking"] = json!(world.blocked.contains(pk));
            json!({"xig_user_by_igid_v2": {"id": pk, "user_dict": user}})
        }
        n if n == api::BLOCK.name => {
            // Who is blocked is not followed any more.
            world.follows.remove(target);
            world.blocked.insert(target.to_owned());
            json!({"xdt_block_v2": {"friendship_status": {"blocking": true}}})
        }
        n if n == api::UNBLOCK.name => {
            world.blocked.remove(target);
            json!({"xdt_unblock": {"friendship_status": {"blocking": false}}})
        }
        n if n == api::PROFILE_PAGE.name => {
            let bio = match variables["id"] == "5000" {
                true => "Grows tomatoes\nand basil",
                false => "",
            };
            json!({"user": {"id": variables["id"], "biography": bio}})
        }
        n if n == api::FOLLOW.name => {
            world.follows.insert(target.to_owned());
            json!({"xdt_create_friendship": {"friendship_status": {"following": true}}})
        }
        n if n == api::UNFOLLOW.name => {
            world.follows.remove(target);
            json!({"xdt_destroy_friendship": {"friendship_status": {"following": false}}})
        }
        n if n == api::FOLLOW_REQUESTS.name => {
            let mut dan = made_up_user("5001", &world.follows);
            dan.as_object_mut()
                .expect("a user")
                .remove("friendship_status");
            json!({"xdt_friendships_pending_users": {"users": {
                "edges": [{"node": dan}], "page_info": {"has_next_page": false}}}})
        }
        n if n == api::STORY_TRAY.name => {
            json!({"xdt_api__v1__feed__reels_tray": {"broadcasts": [], "tray": [
                {"__typename": "XDTReelDict", "id": "5000", "reel_type": "user_reel",
                 "latest_reel_media": 1_797_000_600, "seen": 0,
                 "user": made_up_user("5000", &world.follows)}]}})
        }
        n if n == api::STORIES.name => {
            let wanted = variables["reel_ids_arr"][0].as_str().unwrap_or_default();
            let reels: Vec<Value> = (wanted == "5000")
                .then(|| {
                    let mut later = video("801", 1_797_000_600);
                    later["expiring_at"] = json!(1_797_087_000);
                    let mut first = photo("800", 1_797_000_000);
                    first["expiring_at"] = json!(1_797_086_400);
                    json!({"id": "5000", "reel_type": "user_reel",
                        "user": {"pk": "5000", "id": "5000", "username": "carol_test"},
                        "items": [later, first]})
                })
                .into_iter()
                .collect();
            json!({"xdt_api__v1__feed__reels_media": {"reels_media": reels,
                "unviewable_authors_infos": []}})
        }
        n if n == api::STORY_REPLY.name => {
            json!({"direct_story_share_reply_with_slide_message_response": {
                "message_id": "mid.$story-reply", "timestamp_ms": "1797000900000"}})
        }
        n if n == api::PROFILE_POSTS.name => {
            let first_page = variables["after"].is_null();
            let edges: Vec<Value> = if first_page && variables["username"] == "carol_test" {
                let mut album = photo("900", 1_796_000_000);
                album["media_type"] = json!(8);
                album["caption"] = json!({"text": "A day out", "pk": "1"});
                album["carousel_media"] = json!([photo("901", 0), video("902", 0)]);
                vec![
                    json!({"node": album, "cursor": null}),
                    json!({"node": photo("903", 1_795_000_000), "cursor": null}),
                ]
            } else {
                Vec::new()
            };
            json!({"xdt_api__v1__feed__user_timeline_graphql_connection": {"edges": edges,
                "page_info": {"has_next_page": first_page, "end_cursor": "c1"}}})
        }
        _ => json!({}),
    }
}
