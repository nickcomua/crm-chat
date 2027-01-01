//! Whole accounts against a stand-in for Messenger on this machine: the
//! messages page over plain HTTP and the gateway's mailbox over a plain
//! WebSocket. It counts what it is asked. The encrypted chats' socket is
//! left out: every connection opens one, and the stand-in has none.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crm_chat_core as core;
use crm_chat_network::pace;
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{broadcast, mpsc, watch};
use tokio_tungstenite::tungstenite::Message as WsMessage;

use super::{lock, Accounts, Opener, Source, Start};
use crate::client::Base;
use crate::kept::Kept;
use crate::mailbox::{Mailbox, Remove};
use crate::meta::dgw::Frame;
use crate::meta::http::{Fetch, Http};
use crate::{BrowserIdentity, CookieJar, ReceiptPolicy, Session};

const HTML: &str = concat!(
    r#"["DTSGInitialData",[],{"token":"NAf:10:1"},258],["LSD",[],{"token":"ump"},323],"#,
    r#"["SiteData",[],{"server_revision":1,"haste_session":"h","hsi":"7","__spin_t":1},1],"#,
    r#"["CurrentUserInitialData",[],{"USER_ID":"9","NAME":"Ann"},1],"#,
    r#"["MessengerWebInitData",[],{"appId":2220391788200892,"sessionId":"512"},1],"#,
    r#""requestPayload":"{\"database\":95,\"epoch_id\":0,\"version\":29441062292203199}""#
);

struct World {
    /// Each message, in order: its chat and text.
    said: Vec<(i64, String)>,
    /// Messages before this are gone from what a cursor can go on from.
    forgotten: usize,
    refuse_login: bool,
    /// The page answers with a redirect there.
    redirect: Option<&'static str>,
    asked: Vec<String>,
}

#[derive(Clone)]
struct Messenger {
    world: Arc<Mutex<World>>,
    /// The number of the message that came, or none to hang up.
    wake: broadcast::Sender<Option<usize>>,
    /// While true, the answer for the page stays on its way.
    slow: watch::Sender<bool>,
    port: u16,
}

/// A call of a server program: its name, how many arguments it has, and the
/// ones that are set.
type Call<'a> = (&'a str, usize, Vec<(usize, Value)>);

/// A server program making these calls: a name, how many arguments, and
/// those that are set.
fn program(calls: &[Call]) -> String {
    let calls: Vec<String> = calls
        .iter()
        .map(|(name, len, set)| {
            let mut args = vec!["[9]".to_owned(); *len];
            for (index, value) in set {
                args[*index] = match value {
                    Value::Number(number) => format!(r#"[19,"{number}"]"#),
                    other => other.to_string(),
                };
            }
            format!(r#"[5,"{name}",{}]"#, args.join(","))
        })
        .collect();
    format!(r#"{{"name":null,"step":[1,{}]}}"#, calls.join(","))
}

const START_MS: i64 = 1_700_000_000_000;

/// The answer to a task: a program the client has nothing to do with.
const DONE: &str = r#"{"name":null,"step":[1,[5,"taskExists",[19,"1"]]]}"#;

impl Messenger {
    async fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
        let port = listener.local_addr().expect("an address").port();
        let server = Self {
            world: Arc::new(Mutex::new(World {
                said: vec![(3, "hello".into()), (4, "hi".into())],
                forgotten: 0,
                refuse_login: false,
                redirect: None,
                asked: Vec::new(),
            })),
            wake: broadcast::channel(64).0,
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
        lock(&self.world)
    }

    fn say(&self, chat: i64, text: &str) {
        let at = {
            let mut world = self.world();
            world.said.push((chat, text.to_owned()));
            world.said.len() - 1
        };
        let _ = self.wake.send(Some(at));
    }

    fn hang_up(&self) {
        let _ = self.wake.send(None);
    }

    /// What was asked since the last call, in order.
    fn asked(&self) -> Vec<String> {
        std::mem::take(&mut self.world().asked)
    }

    /// The messages from `from` on, and the cursor after them.
    fn rows(&self, database: i64, from: usize) -> String {
        let world = self.world();
        let mut calls = Vec::new();
        if database == 1 {
            for (at, (chat, text)) in world.said.iter().enumerate().skip(from) {
                let at_ms = START_MS + at as i64 * 1_000;
                calls.push((
                    "deleteThenInsertThread",
                    90,
                    vec![
                        (0, json!(at_ms)),
                        (2, json!(text)),
                        (3, json!(format!("Group {chat}"))),
                        (7, json!(chat)),
                        (9, json!(2)),
                        (10, json!("inbox")),
                    ],
                ));
                calls.push((
                    "upsertMessage",
                    70,
                    vec![
                        (0, json!(text)),
                        (3, json!(chat)),
                        (5, json!(at_ms)),
                        (8, json!(format!("mid.{at}"))),
                        (10, json!(7)),
                    ],
                ));
            }
        }
        if database == 95 && from == 0 {
            // An encrypted dialog with Bob (7): its thread is 500.
            calls.push((
                "updateOrInsertThread",
                113,
                vec![
                    (0, json!(START_MS)),
                    (1, json!(START_MS)),
                    (7, json!(500)),
                    (9, json!(15)),
                    (10, json!("inbox")),
                ],
            ));
            calls.push((
                "verifyHybridThreadExists",
                13,
                vec![(0, json!(500)), (1, json!(7))],
            ));
        }
        calls.push((
            "executeFirstBlockForSyncTransactionV4",
            4,
            vec![
                (0, json!(database)),
                (3, json!(format!("c{}", world.said.len()))),
            ],
        ));
        program(&calls)
    }

    async fn serve(&self, mut stream: TcpStream) {
        let mut start = [0u8; 8];
        while stream.peek(&mut start).await.unwrap_or(0) < start.len() {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        if &start == b"GET /ws/" {
            self.gateway(stream).await;
            return;
        }
        let mut head = Vec::new();
        let mut piece = [0u8; 4096];
        while !head.windows(4).any(|four| four == b"\r\n\r\n") {
            match stream.read(&mut piece).await {
                Ok(read) if read > 0 => head.extend_from_slice(&piece[..read]),
                _ => return,
            }
        }
        let head = String::from_utf8_lossy(&head).into_owned();
        let path = head.split(' ').nth(1).unwrap_or_default();
        let (status, extra, body) = {
            let mut world = self.world();
            if path == "/messages/" {
                world.asked.push("page".into());
                match world.redirect {
                    Some(to) => (302, format!("location: {to}\r\n"), String::new()),
                    None => (200, String::new(), HTML.to_owned()),
                }
            } else {
                (200, String::new(), "<html>Confirm it is you</html>".into())
            }
        };
        let answer = format!(
            "HTTP/1.1 {status} X\r\ncontent-length: {}\r\n{extra}connection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = self.slow.subscribe().wait_for(|slow| !slow).await;
        let _ = stream.write_all(answer.as_bytes()).await;
        let _ = stream.shutdown().await;
    }

    async fn gateway(&self, stream: TcpStream) {
        let Ok(mut ws) = tokio_tungstenite::accept_async(stream).await else {
            return;
        };
        let mut news = self.wake.subscribe();
        let mut pushes_on = None;
        let refuse = {
            let mut world = self.world();
            world.asked.push("socket".into());
            world.refuse_login
        };
        if refuse {
            let _ = ws.send(message(&[Frame::Deauth])).await;
            // What the client sent is read first: closing over it resets the
            // connection, which can take the refusal with it.
            let _ = ws.close(None).await;
            while let Some(Ok(_)) = ws.next().await {}
            return;
        }
        let answer = |stream: u16, request: Option<u64>, payload: String| {
            let data = json!({"request_id": request, "payload": payload, "sp": []});
            Frame::Data {
                stream,
                ack: None,
                data: data.to_string().into_bytes(),
            }
        };
        loop {
            tokio::select! {
                news = news.recv() => match (news, pushes_on) {
                    (Ok(Some(at)), Some(stream)) => {
                        let rows = self.rows(1, at);
                        let _ = ws.send(message(&[answer(stream, None, rows)])).await;
                    }
                    (Ok(Some(_)), None) => {}
                    _ => {
                        let _ = ws.close(None).await;
                        return;
                    }
                },
                heard = ws.next() => {
                    let Some(Ok(WsMessage::Binary(bytes))) = heard else {
                        return;
                    };
                    for frame in Frame::decode_all(&bytes).expect("frames") {
                        let out = match frame {
                            Frame::Open { stream, .. } => Frame::Open {
                                stream,
                                params: br#"{"code":200}"#.to_vec(),
                            },
                            Frame::Data { stream, data, .. } => {
                                if let Some(answer_to) = self.task(&data) {
                                    match answer_to {
                                        Some((request, rows)) => answer(stream, Some(request), rows),
                                        None => continue,
                                    }
                                } else {
                                match self.sync(&data) {
                                    (database, request, Some(rows)) => {
                                        if database == 1 {
                                            pushes_on = Some(stream);
                                        }
                                        answer(stream, Some(request), rows)
                                    }
                                    (database, _, None) => {
                                        if database == 1 {
                                            pushes_on = Some(stream);
                                        }
                                        continue;
                                    }
                                }
                                }
                            }
                            _ => continue,
                        };
                        let _ = ws.send(message(&[out])).await;
                    }
                }
            }
        }
    }

    /// A task request (type 3: its number and the answer) or a
    /// fire-and-forget one (type 4, not answered), noted as asked; `None`
    /// for a sync.
    fn task(&self, data: &[u8]) -> Option<Option<(u64, String)>> {
        let request: Value = serde_json::from_slice(data).expect("a request");
        let number = request["request_id"].as_u64().expect("a number");
        let payload: Value =
            serde_json::from_str(request["payload"].as_str().expect("a payload")).expect("JSON");
        match request["type"].as_u64() {
            Some(3) => {
                let mut rows = DONE.to_owned();
                for task in payload["tasks"].as_array().expect("tasks") {
                    self.world().asked.push(format!(
                        "task {} {} {}",
                        task["label"].as_str().expect("a label"),
                        task["queue_name"].as_str().expect("a queue"),
                        task["payload"].as_str().expect("a payload"),
                    ));
                    if task["label"] == "207" {
                        let contact = vec![(0, json!(77)), (9, json!("Carl"))];
                        rows = program(&[("deleteThenInsertContact", 44, contact)]);
                    }
                    if task["label"] == "228" {
                        // The first message's photo, at a new address each time.
                        let asked = self.world().asked.len();
                        let photo = vec![
                            (3, json!(format!("https://cdn.example/p.jpg?sig={asked}"))),
                            (6, json!("image/jpeg")),
                            (23, json!(0)),
                            (27, json!(3)),
                            (29, json!(2)),
                            (32, json!("mid.0")),
                        ];
                        rows = program(&[("insertBlobAttachment", 40, photo)]);
                    }
                }
                Some(Some((number, rows)))
            }
            Some(4) => {
                self.world().asked.push(format!(
                    "fire {} {} {}",
                    payload["label"].as_str().expect("a label"),
                    payload["payload"].as_str().expect("a payload"),
                    payload["version"].as_str().expect("a version"),
                ));
                Some(None)
            }
            _ => None,
        }
    }

    /// A sync request: its database, its number, and the answer. One that
    /// goes on from a cursor is not answered while there is nothing new.
    fn sync(&self, data: &[u8]) -> (i64, u64, Option<String>) {
        let request: Value = serde_json::from_slice(data).expect("a request");
        let payload = request["payload"].as_str().expect("a payload");
        let payload: Value = serde_json::from_str(payload).expect("JSON");
        let database = payload["database"].as_i64().expect("a database");
        let number = request["request_id"].as_u64().expect("a number");
        let cursor = payload["last_applied_cursor"].as_str();
        let kind = if cursor.is_some() { "go on" } else { "sync" };
        self.world().asked.push(format!("{kind} {database}"));
        let from = cursor.map_or(0, |cursor| cursor[1..].parse::<usize>().expect("a cursor"));
        let (new, from) = {
            let world = self.world();
            (
                cursor.is_none() || from < world.said.len(),
                from.max(world.forgotten),
            )
        };
        (database, number, new.then(|| self.rows(database, from)))
    }

    /// Accounts under `root` that go to this stand-in.
    fn accounts(&self, root: &Path) -> Accounts {
        let url = |scheme: &str, path: &str| {
            url::Url::parse(&format!("{scheme}://127.0.0.1:{}{path}", self.port)).expect("a URL")
        };
        let (origin, gateway) = (url("http", "/"), url("ws", "/ws/lightspeed"));
        let socket = gateway.clone();
        let page = Arc::new(move |dir: PathBuf, start| -> super::Paging {
            let (origin, gateway) = (origin.clone(), gateway.clone());
            Box::pin(async move {
                match start {
                    Start::Kept(now) => Base::kept_at(&dir, origin, gateway, now),
                    Start::Load(now) => Base::load_at(&dir, origin, gateway, now).await.map(Some),
                }
            })
        });
        let connect = Arc::new(move |dir: PathBuf, _, base: Base| -> super::Opening {
            let socket = socket.clone();
            Box::pin(async move {
                let (events, coming) = mpsc::unbounded_channel();
                let (http, page, shelf) = base.parts();
                let mailbox = Mailbox::start(http, page, &socket, "device", shelf, events).await?;
                let mut kept = Kept::open(&dir, "9")?;
                kept.overview.chats = mailbox.chats();
                Ok((Source::Kept(Box::new(kept)), coming))
            })
        });
        Accounts {
            opener: Opener { page, connect },
            ..Accounts::new(root, ReceiptPolicy::None)
        }
    }
}

fn message(frames: &[Frame]) -> WsMessage {
    let mut bytes = Vec::new();
    for frame in frames {
        frame.encode(&mut bytes);
    }
    WsMessage::binary(bytes)
}

/// An account as a login leaves it.
fn logged_in() -> PathBuf {
    let root = std::env::temp_dir().join(format!("crm-chat-ms-server-{}", uuid::Uuid::new_v4()));
    let jar = CookieJar::import("c_user=9; xs=x", ".facebook.com").expect("a jar");
    Session::from_cookies(jar, BrowserIdentity::default())
        .and_then(|session| session.save(&root.join("a")))
        .expect("a session");
    root
}

/// The texts that came until `state` was told.
async fn until(accounts: &Accounts, state: core::Connection) -> Vec<String> {
    let mut texts = Vec::new();
    loop {
        let events = tokio::time::timeout(Duration::from_secs(20), accounts.updates("a", false));
        let events = events.await.unwrap_or_else(|_| panic!("never {state:?}"));
        let events = events.expect("updates");
        let done = events.contains(&core::LiveEvent::Connection { state });
        texts.extend(events.into_iter().filter_map(|event| match event {
            core::LiveEvent::Message { message, .. } => Some(message.text),
            _ => None,
        }));
        if done {
            return texts;
        }
    }
}

async fn next_text(accounts: &Accounts) -> Vec<String> {
    let mut texts = Vec::new();
    while texts.is_empty() {
        let events = tokio::time::timeout(Duration::from_secs(20), accounts.updates("a", false));
        let events = events.await.expect("a message").expect("updates");
        texts.extend(events.into_iter().filter_map(|event| match event {
            core::LiveEvent::Message { message, .. } => Some(message.text),
            _ => None,
        }));
    }
    texts
}

const FIRST: [&str; 4] = ["page", "socket", "sync 1", "sync 95"];

#[tokio::test(flavor = "multi_thread")]
async fn a_drop_costs_a_socket_and_brings_what_came_meanwhile() {
    let (root, server) = (logged_in(), Messenger::new().await);
    let accounts = server.accounts(&root);
    accounts.restore().await.expect("restores");
    until(&accounts, core::Connection::Ready).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    let mut asked = server.asked();
    // The page, and each database's list and then its changes.
    assert_eq!(asked[..4], FIRST);
    asked[4..].sort();
    assert_eq!(asked[4..], ["go on 1", "go on 95"]);

    server.hang_up();
    until(&accounts, core::Connection::WaitingForNetwork).await;
    server.say(3, "missed one");
    server.say(3, "missed two");
    server.say(5, "a new group");
    accounts.network_changed("a").await.expect("told");
    let mut texts = until(&accounts, core::Connection::Ready).await;
    while texts.len() < 3 {
        texts.extend(next_text(&accounts).await);
    }
    assert_eq!(texts, ["missed one", "missed two", "a new group"]);
    assert_eq!(server.asked(), ["socket", "go on 1", "go on 95"]);
    server.say(4, "live again");
    assert_eq!(next_text(&accounts).await, ["live again"]);

    // Nothing new: the server says nothing, and it stands all the same.
    server.hang_up();
    until(&accounts, core::Connection::WaitingForNetwork).await;
    let asked_at = std::time::Instant::now();
    accounts.network_changed("a").await.expect("told");
    until(&accounts, core::Connection::Ready).await;
    assert!(asked_at.elapsed() < Duration::from_secs(5));
    assert_eq!(server.asked(), ["socket", "go on 1", "go on 95"]);
    accounts.close().await;

    // A new start of the app reads the list anew, from the page it kept.
    let accounts = server.accounts(&root);
    accounts.restore().await.expect("restores");
    until(&accounts, core::Connection::Ready).await;
    assert_eq!(server.asked()[..3], FIRST[1..]);
    accounts.close().await;
    std::fs::remove_dir_all(root).expect("cleans up");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_login_is_made_sure_of_with_one_full_reload() {
    let (root, server) = (logged_in(), Messenger::new().await);
    let accounts = server.accounts(&root);
    accounts.restore().await.expect("restores");
    until(&accounts, core::Connection::Ready).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    server.asked();
    server.world().refuse_login = true;
    server.hang_up();
    until(&accounts, core::Connection::WaitingForNetwork).await;
    accounts.network_changed("a").await.expect("told");
    until(&accounts, core::Connection::LoggedOut).await;
    // The kept page's try, and one with a new page.
    assert_eq!(server.asked(), ["socket", "page", "socket"]);
    accounts.close().await;
    std::fs::remove_dir_all(root).expect("cleans up");
}

#[test]
fn the_page_is_kept_for_a_day_and_for_its_user_only() {
    let root = logged_in();
    let dir = root.join("a");
    let now = 1_797_000_000;
    let url = || url::Url::parse("http://127.0.0.1:9/").expect("a URL");
    let kept = |now| Base::kept_at(&dir, url(), url(), now).expect("reads");
    assert!(kept(now).is_none(), "none was loaded");
    let page = crate::bootstrap::PageConfig::parse(HTML).expect("a page");
    Base::made_up(&dir, now, page).expect("keeps");
    let day = i64::try_from(pace::PAGE_LASTS.as_secs()).expect("fits");
    assert!(kept(now + day - 1).is_some());
    assert!(kept(now + day).is_none());
    assert!(kept(now - 1).is_none(), "from a clock set back since");
    let jar = CookieJar::import("c_user=10; xs=x", ".facebook.com").expect("a jar");
    Session::from_cookies(jar, BrowserIdentity::default())
        .and_then(|session| session.save(&dir))
        .expect("another login");
    assert!(kept(now).is_none());
    std::fs::remove_dir_all(root).expect("cleans up");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_checkpoint_stops_every_request_until_it_is_done() {
    let (root, server) = (logged_in(), Messenger::new().await);
    server.world().redirect = Some("/checkpoint/1/?next=x");
    let accounts = server.accounts(&root);
    accounts.restore().await.expect("restores");
    until(&accounts, core::Connection::ActionRequired).await;
    assert_eq!(server.asked(), ["page"]);
    accounts.network_changed("a").await.expect("told");
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(server.asked(), Vec::<String>::new());

    server.world().redirect = None;
    accounts.try_again("a").await.expect("looks");
    until(&accounts, core::Connection::Ready).await;
    // One page and one socket; the two databases go side by side.
    let asked = server.asked();
    assert_eq!(asked[..2], FIRST[..2]);
    assert!(asked[2..]
        .iter()
        .all(|what| what != "page" && what != "socket"));
    accounts.close().await;
    std::fs::remove_dir_all(root).expect("cleans up");
}

/// The person is done while the app is looking, and Facebook's answer is
/// from before: it loads the page once more, instead of leaving them paused
/// until the next look. Once, however often they say so and however long
/// Facebook goes on asking.
#[tokio::test(flavor = "multi_thread")]
async fn who_is_done_during_a_look_is_not_left_waiting() {
    let (root, server) = (logged_in(), Messenger::new().await);
    server.world().redirect = Some("/checkpoint/1/?next=x");
    let accounts = Accounts {
        clock: Arc::new(|| 1_797_000_000),
        ..server.accounts(&root)
    };
    accounts.restore().await.expect("restores");
    let live = accounts.live("a").await.expect("open");
    let looks_in = async |seconds: u64| {
        let mut left = None;
        for _ in 0..1_000 {
            left = live.pacer.look(pace::Pace::look_in);
            if left == Some(Duration::from_secs(seconds)) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("looks in {left:?}, not {seconds} s");
    };
    let loads_the_page = async || {
        for _ in 0..1_000 {
            if !server.world().asked.is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert_eq!(server.asked(), ["page"]);
    };
    looks_in(300).await;
    loads_the_page().await;

    // Still not done.
    server.slow.send_replace(true);
    accounts.try_again("a").await.expect("looks");
    loads_the_page().await;
    for _ in 0..3 {
        accounts.try_again("a").await.expect("looks");
    }
    server.slow.send_replace(false);
    looks_in(1_200).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(server.asked(), ["page"]);

    // Done by then.
    server.slow.send_replace(true);
    accounts.try_again("a").await.expect("looks");
    loads_the_page().await;
    server.world().redirect = None;
    accounts.try_again("a").await.expect("looks");
    server.slow.send_replace(false);
    until(&accounts, core::Connection::Ready).await;
    // One page and one socket; the two databases go side by side.
    let asked = server.asked();
    assert_eq!(asked[..2], FIRST[..2]);
    assert!(asked[2..]
        .iter()
        .all(|what| what != "page" && what != "socket"));
    drop(live);
    accounts.close().await;
    std::fs::remove_dir_all(root).expect("cleans up");
}

/// Someone in no chat the server lists: known by the name this device had,
/// and asked for when it had none.
#[tokio::test(flavor = "multi_thread")]
async fn someone_in_no_listed_chat_has_a_name() {
    let (root, server) = (logged_in(), Messenger::new().await);
    let url = |scheme: &str, path: &str| {
        url::Url::parse(&format!("{scheme}://127.0.0.1:{}{path}", server.port)).expect("a URL")
    };
    let gateway = url("ws", "/ws/lightspeed");
    let base = Base::load_at(&root.join("a"), url("http", "/"), gateway.clone(), 1)
        .await
        .expect("the page");
    let (http, page, shelf) = base.parts();
    shelf.remember_names([("66".to_owned(), "Dora".to_owned())].into());
    let (events, _coming) = mpsc::unbounded_channel();
    let mailbox = Mailbox::start(http, page, &gateway, "device", shelf, events)
        .await
        .expect("a mailbox");
    assert_eq!(mailbox.contact_name("66").as_deref(), Some("Dora"));
    // Kept for the next start too.
    assert_eq!(mailbox.names().get("66").map(String::as_str), Some("Dora"));

    tokio::time::sleep(Duration::from_millis(100)).await;
    server.asked();
    assert_eq!(mailbox.contact_name("77"), None);
    mailbox.ask_contact("77").await.expect("answered");
    // On a busy machine the start's last requests come only now.
    let mut asked = server.asked();
    asked.retain(|what| !what.starts_with("go on"));
    assert_eq!(asked, [r#"task 207 cpq_v2 {"contact_id":77}"#]);
    assert_eq!(mailbox.contact_name("77").as_deref(), Some("Carl"));
    // What the server says counts over what was kept.
    shelf.remember_names([("77".to_owned(), "Old".to_owned())].into());
    assert_eq!(mailbox.contact_name("77").as_deref(), Some("Carl"));
    mailbox.close();
    std::fs::remove_dir_all(root).expect("cleans up");
}

/// What each chat action sends: the web client's tasks, labels, queues and
/// payloads (facebook.com/messages, 2026-12-21), for a mailbox group and an
/// encrypted dialog alike.
#[tokio::test(flavor = "multi_thread")]
async fn chat_actions_are_the_web_clients_tasks() {
    let (root, server) = (logged_in(), Messenger::new().await);
    let dir = root.join("a");
    let url = |scheme: &str, path: &str| {
        url::Url::parse(&format!("{scheme}://127.0.0.1:{}{path}", server.port)).expect("a URL")
    };
    let base = Base::load_at(&dir, url("http", "/"), url("ws", "/ws/lightspeed"), 1)
        .await
        .expect("the page");
    let (http, page, shelf) = base.parts();
    let (events, _coming) = mpsc::unbounded_channel();
    let mailbox = Mailbox::start(
        http,
        page,
        &url("ws", "/ws/lightspeed"),
        "device",
        shelf,
        events,
    )
    .await
    .expect("a mailbox");
    let encrypted = crate::ChatId::encrypted_dialog("7");
    assert_eq!(mailbox.thread_of(&crate::ChatId::mailbox(3)), Some(3));
    assert_eq!(mailbox.thread_of(&encrypted), Some(500));
    assert_eq!(
        mailbox.thread_of(&crate::ChatId::encrypted_dialog("8")),
        None
    );
    tokio::time::sleep(Duration::from_millis(100)).await;
    server.asked();

    // Its file's address expires: each time it is asked for, there is one
    // file, at the newest address.
    for sig in 1..=2 {
        let message = mailbox.asked_anew("mid.0").await.expect("the message");
        let [media] = &message.media[..] else {
            panic!("one file: {:?}", message.media);
        };
        let url = format!("https://cdn.example/p.jpg?sig={sig}");
        assert_eq!(media.source, crate::MediaSource::Url { url });
    }
    assert!(mailbox.asked_anew("mid.none").await.is_none());
    let asked = server.asked();
    assert!(asked.iter().all(|task| task.starts_with("task 228 mrq.3 ")));
    assert_eq!(asked.len(), 2);

    mailbox
        .remove_thread(3, Remove::Archive)
        .await
        .expect("archived");
    let chat = |id: &crate::ChatId| mailbox.chats().into_iter().find(|c| &c.id == id);
    assert!(chat(&crate::ChatId::mailbox(3)).expect("listed").archived);
    mailbox.unarchive(3).await.expect("back");
    mailbox.mute(3, -1).await.expect("muted");
    assert!(chat(&crate::ChatId::mailbox(3)).expect("listed").muted);
    mailbox.mark_unread(3).await.expect("unread");
    assert!(
        chat(&crate::ChatId::mailbox(3))
            .expect("listed")
            .marked_unread
    );
    mailbox.mark_all_read(3).await.expect("read");
    assert!(
        !chat(&crate::ChatId::mailbox(3))
            .expect("listed")
            .marked_unread
    );
    mailbox.typing(3, true).expect("typing");
    mailbox.unsend(3, "mid.0").await.expect("unsent");
    mailbox.mute(500, 0).await.expect("unmuted");
    mailbox
        .remove_thread(500, Remove::Delete)
        .await
        .expect("deleted");
    assert_eq!(mailbox.thread_of(&encrypted), None);
    assert!(chat(&encrypted).is_none());
    // Someone else's message is not this account's to edit.
    assert!(matches!(
        mailbox.edit("mid.0", "new").await,
        Err(crate::Error::Refused(_))
    ));
    tokio::time::sleep(Duration::from_millis(100)).await;
    let version = "29441062292203199";
    assert_eq!(
        server.asked(),
        [
            r#"task 146 3 {"thread_key":3,"remove_type":1,"sync_group":1,"offline_threading_id":""}"#.to_owned(),
            r#"task 242 unarchive_thread {"thread_id":3,"sync_group":1}"#.to_owned(),
            r#"task 144 3 {"thread_key":3,"mailbox_type":0,"mute_expire_time_ms":-1,"sync_group":1}"#.to_owned(),
            format!(
                r#"task 49 3 {{"thread_key":3,"last_read_watermark_timestamp_ms":{},"sync_group":1}}"#,
                START_MS - 1
            ),
            format!(
                r#"task 21 3 {{"thread_id":3,"last_read_watermark_ts":{START_MS},"sync_group":1}}"#
            ),
            format!(
                r#"fire 3 {{"thread_key":3,"is_group_thread":true,"is_typing":true,"attribution":0,"sync_group":1,"thread_type":2}} {version}"#
            ),
            r#"task 33 unsend_message {"message_id":"mid.0","thread_key":3,"sync_group":1}"#.to_owned(),
            r#"task 144 500 {"thread_key":500,"mailbox_type":0,"mute_expire_time_ms":0,"sync_group":95}"#.to_owned(),
            r#"task 146 500 {"thread_key":500,"remove_type":0,"sync_group":95,"offline_threading_id":""}"#.to_owned(),
        ]
    );
    mailbox.close();
    std::fs::remove_dir_all(root).expect("cleans up");
}

/// A file whose answer stays on its way: its address, when it is asked for,
/// and what lets the answer go.
fn slow_file() -> (
    String,
    tokio::sync::oneshot::Receiver<()>,
    std::sync::mpsc::Sender<()>,
) {
    use std::io::{Read as _, Write as _};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
    let address = listener.local_addr().expect("an address");
    let (asked, wait_asked) = tokio::sync::oneshot::channel();
    let (go, wait_go) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("a request");
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            let mut byte = [0];
            stream.read_exact(&mut byte).expect("a request");
            head.push(byte[0]);
        }
        let _ = asked.send(());
        let _ = wait_go.recv();
        let answer = b"HTTP/1.1 200 OK\r\ncontent-length: 5\r\nconnection: close\r\n\r\nphoto";
        let _ = stream.write_all(answer);
    });
    (format!("http://{address}/photo.jpg"), wait_asked, go)
}

/// The download is the client's own request; the stand-in has no whole client
/// (see above), so the test hands it to what keeps the file.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_comes_late_does_not_bring_a_removed_account_back() {
    let (root, server) = (logged_in(), Messenger::new().await);
    let accounts = server.accounts(&root);
    accounts.restore().await.expect("restores");
    until(&accounts, core::Connection::Ready).await;
    let http = Http::new(
        CookieJar::default(),
        BrowserIdentity::default(),
        url::Url::parse(&format!("http://127.0.0.1:{}/", server.port)).expect("a URL"),
    )
    .expect("a client");
    let download = async |url: String| {
        let url = url::Url::parse(&url).expect("a URL");
        let answer = http.get(url, Fetch::Media).await;
        answer
            .map(|answer| answer.body.to_vec())
            .map_err(|error| error.to_string())
    };
    let path = root.join("a").join(super::FILES).join("photo.jpg");
    // While the account is there, the file is kept.
    let (url, _, go) = slow_file();
    go.send(()).expect("goes");
    let kept = accounts.keep_file("a", &path, download(url)).await;
    kept.expect("kept");
    assert_eq!(std::fs::read(&path).expect("a file"), b"photo");

    let (url, asked, go) = slow_file();
    let (kept, ()) = tokio::join!(accounts.keep_file("a", &path, download(url)), async {
        asked.await.expect("asked");
        accounts.logout("a").await.expect("removed");
        assert!(!root.join("a").exists());
        go.send(()).expect("goes");
    });
    assert!(kept.is_err());
    assert!(!root.join("a").exists(), "the account came back");
    std::fs::remove_dir_all(root).expect("cleans up");
}
