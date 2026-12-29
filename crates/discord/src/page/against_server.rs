//! An account against a stand-in for Discord's Gateway on this machine,
//! over a plain WebSocket: what it does once Discord wants the person to do
//! something first.

use std::sync::atomic::{AtomicBool, AtomicI64};

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{broadcast, watch};
use tokio_tungstenite::tungstenite::Message as WsMessage;

use crate::proto::gateway::IdentifyPresence;

use super::tests::{block_on, saved_account, until, SOON};
use super::*;

mod making;
mod rows;

const PHONE: &str = "REQUIRE_VERIFIED_PHONE";

/// The status, the body, and a dispatch.
type Answer = (&'static str, Value, Option<Value>);

/// A request, its body and where in the site it is made.
#[derive(Debug, Clone, PartialEq)]
struct Asked {
    what: String,
    body: Value,
    place: Value,
}

#[derive(Clone)]
struct Gateway {
    /// What a `READY` says is required, and what the client sent.
    required: Arc<Mutex<Option<&'static str>>>,
    asked: Arc<Mutex<Vec<&'static str>>>,
    /// The statuses the client gave itself, and the REST calls that tell
    /// something of the person: read marks and typing.
    statuses: Arc<Mutex<Vec<String>>>,
    told: Arc<Mutex<Vec<String>>>,
    /// A dispatch for the open connection, or none to hang up.
    say: broadcast::Sender<Option<Value>>,
    /// While true, a `READY` stays on its way.
    slow: watch::Sender<bool>,
    /// The texts posted to chat `5`, and how many more answers get lost.
    posted: Arc<Mutex<Vec<String>>>,
    lose_answers: Arc<AtomicI64>,
    /// Who wrote message `900` of chat `6` and which files it has, and what
    /// was asked to change it.
    filed: Arc<Mutex<(&'static str, Vec<String>)>>,
    changed: Arc<Mutex<Vec<String>>>,
    /// The searches asked for: their request lines and bodies.
    searched: Arc<Mutex<Vec<String>>>,
    /// More of what a `READY` says.
    ready: Arc<Mutex<Value>>,
    /// The codes the client closed its connections with.
    closed: Arc<Mutex<Vec<Option<u16>>>>,
    /// Answers to more requests ("GET /guilds/1/invites"), each with what
    /// the Gateway tells of it; and what was asked of them.
    answers: Arc<Mutex<HashMap<String, Answer>>>,
    requests: Arc<Mutex<Vec<Asked>>>,
    /// While true, REST is refused at the edge; how often it was asked so.
    refuses: Arc<AtomicBool>,
    refused: Arc<AtomicI64>,
    port: u16,
}

async fn answered(stream: &mut TcpStream, status: &str, answer: &Value) {
    let answer = answer.to_string();
    let head = format!(
        "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
        answer.len()
    );
    let _ = stream.write_all((head + &answer).as_bytes()).await;
    let _ = stream.shutdown().await;
}

impl Gateway {
    async fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
        let gateway = Self {
            required: Arc::default(),
            asked: Arc::default(),
            statuses: Arc::default(),
            told: Arc::default(),
            say: broadcast::channel(16).0,
            slow: watch::Sender::new(false),
            posted: Arc::default(),
            lose_answers: Arc::default(),
            filed: Arc::default(),
            changed: Arc::default(),
            searched: Arc::default(),
            ready: Arc::new(Mutex::new(json!({}))),
            closed: Arc::default(),
            answers: Arc::default(),
            requests: Arc::default(),
            refuses: Arc::default(),
            refused: Arc::default(),
            port: listener.local_addr().expect("an address").port(),
        };
        let serving = gateway.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let gateway = serving.clone();
                tokio::spawn(async move { gateway.serve(stream).await });
            }
        });
        gateway
    }

    /// REST: the messages of chat `5`, and nothing else.
    async fn answer(&self, mut stream: TcpStream) {
        let mut held = Vec::new();
        let (head, body) = loop {
            let mut piece = [0u8; 4096];
            let read = stream.read(&mut piece).await.unwrap_or(0);
            held.extend_from_slice(&piece[..read]);
            let text = String::from_utf8_lossy(&held).into_owned();
            if let Some((head, body)) = text.split_once("\r\n\r\n") {
                let length = head.lines().find_map(|line| {
                    let (name, value) = line.split_once(": ")?;
                    let length = name.eq_ignore_ascii_case("content-length");
                    length.then(|| value.parse::<usize>().ok())?
                });
                if body.len() >= length.unwrap_or(0) {
                    break (head.to_owned(), body.to_owned());
                }
            }
            if read == 0 {
                return;
            }
        };
        let line = head.lines().next().unwrap_or_default();
        if line.contains("/ack") || line.contains("/typing") {
            self.told.lock().unwrap().push(line.to_owned());
        }
        let what = line.trim_end_matches(" HTTP/1.1").replace("/api/v9", "");
        let known = self.answers.lock().unwrap().get(&what).cloned();
        if let Some((status, answer, tell)) = known {
            let place = head.lines().find_map(|line| {
                let (name, value) = line.split_once(": ")?;
                let named = name.eq_ignore_ascii_case("x-context-properties");
                named.then(|| STANDARD.decode(value).expect("base64"))
            });
            let json = |bytes: &[u8]| serde_json::from_slice(bytes).unwrap_or_default();
            self.requests.lock().unwrap().push(Asked {
                what,
                body: json(body.as_bytes()),
                place: json(&place.unwrap_or_default()),
            });
            answered(&mut stream, status, &answer).await;
            if let Some(tell) = tell {
                let _ = self.say.send(Some(tell));
            }
            return;
        }
        let message = |at: usize, text: &String| {
            let id = snowflake::parse_id(&snowflake::generate_nonce()).unwrap() + at as u64;
            json!({ "id": id.to_string(), "channel_id": "5", "content": text, "type": 0,
                "timestamp": "2026-12-22T10:00:00.000000+00:00", "edited_timestamp": null,
                "author": { "id": "1", "username": "tester", "discriminator": "0",
                    "global_name": null, "avatar": null },
                "attachments": [], "embeds": [], "mentions": [], "mention_roles": [],
                "mention_everyone": false, "tts": false, "pinned": false })
        };
        let filed = || {
            let (author, files) = self.filed.lock().unwrap().clone();
            let mut message = message(0, &"the lot".to_owned());
            message["id"] = json!("900");
            message["channel_id"] = json!("6");
            message["author"]["id"] = json!(author);
            message["attachments"] = files
                .iter()
                .map(|id| {
                    json!({ "id": id, "filename": format!("{id}.pdf"), "size": 1,
                        "url": format!("https://cdn.discordapp.com/{id}.pdf"),
                        "proxy_url": "https://media.discordapp.net/" })
                })
                .collect();
            message
        };
        let theirs = |id: &str| from_ann("7", id);
        let (status, answer) = if self.refuses.load(Ordering::SeqCst) {
            self.refused.fetch_add(1, Ordering::SeqCst);
            (
                "403 Forbidden",
                json!({ "code": 40_333, "message": "internal network error" }),
            )
        } else if head.starts_with("GET /api/v9/channels/8/messages?") {
            // A full page, and not the end of them.
            let page = (1_001..=1_100).rev();
            let page: Vec<Value> = page.map(|id| from_ann("8", &id.to_string())).collect();
            ("200 OK", json!(page))
        } else if head.starts_with("GET /api/v9/channels/7/messages?") {
            // Message 900 is deleted.
            (
                "200 OK",
                json!([theirs("903"), theirs("902"), theirs("899")]),
            )
        } else if head.starts_with("GET /api/v9/channels/6/messages") {
            ("200 OK", json!([filed()]))
        } else if head.starts_with("PATCH /api/v9/channels/6/messages/900 ") {
            self.changed.lock().unwrap().push(body.clone());
            let body: Value = serde_json::from_str(&body).expect("JSON");
            let keep = body["attachments"].as_array().expect("files");
            let keep = keep.iter().map(|file| file["id"].as_str().expect("an id"));
            let keep = keep.map(ToOwned::to_owned).collect();
            self.filed.lock().unwrap().1 = keep;
            ("200 OK", filed())
        } else if head.starts_with("DELETE /api/v9/channels/6/messages/900 ") {
            self.changed.lock().unwrap().push("all".to_owned());
            ("200 OK", json!({}))
        } else if head.starts_with("POST /api/v9/channels/5/messages ") {
            let body: Value = serde_json::from_str(&body).expect("JSON");
            let text = body["content"].as_str().expect("a text").to_owned();
            self.posted.lock().unwrap().push(text.clone());
            if self.lose_answers.fetch_sub(1, Ordering::SeqCst) > 0 {
                return;
            }
            ("200 OK", message(0, &text))
        } else if head.starts_with("GET /api/v9/channels/5/messages/search?")
            || head.starts_with("POST /api/v9/users/@me/messages/search/tabs ")
        {
            // Not ready the first time, as for a chat not searched lately.
            let line = head.lines().next().unwrap_or_default().to_owned();
            let first = self.searched.lock().unwrap().is_empty();
            self.searched.lock().unwrap().push(format!("{line} {body}"));
            if first {
                let wait = json!({ "message": "Index not yet available. Try again later",
                    "code": 110_000, "documents_indexed": 0, "retry_after": 0.1 });
                ("202 Accepted", wait)
            } else {
                let page = json!({ "total_results": 1,
                    "messages": [[message(0, &"a needle".to_owned())]] });
                let tabs = json!({ "tabs": { "messages": page } });
                ("200 OK", if head.starts_with("POST") { tabs } else { page })
            }
        } else if head.starts_with("GET /api/v9/channels/5/messages") {
            let posted = self.posted.lock().unwrap();
            let page: Vec<Value> = posted
                .iter()
                .enumerate()
                .rev()
                .map(|(at, text)| message(at, text))
                .collect();
            ("200 OK", json!(page))
        } else {
            (
                "404 Not Found",
                json!({ "code": 0, "message": "404: Not Found" }),
            )
        };
        answered(&mut stream, status, &answer).await;
    }

    async fn serve(&self, stream: TcpStream) {
        let mut start = [0u8; 512];
        let read = stream.peek(&mut start).await.unwrap_or(0);
        if String::from_utf8_lossy(&start[..read]).contains("/api/v9/") {
            return self.answer(stream).await;
        }
        let mut said = self.say.subscribe();
        let Ok(mut ws) = tokio_tungstenite::accept_async(stream).await else {
            return;
        };
        let text = |value: Value| WsMessage::Text(value.to_string().into());
        let hello = json!({ "op": 10, "d": { "heartbeat_interval": 41_250 } });
        let _ = ws.send(text(hello)).await;
        loop {
            tokio::select! {
                said = said.recv() => match said {
                    Ok(Some(dispatch)) => drop(ws.send(text(dispatch)).await),
                    _ => return,
                },
                frame = ws.next() => {
                    let Some(Ok(frame)) = frame else { return };
                    if let WsMessage::Close(close) = &frame {
                        let code = close.as_ref().map(|close| u16::from(close.code));
                        self.closed.lock().unwrap().push(code);
                    }
                    let Ok(frame) = serde_json::from_slice::<Value>(&frame.into_data()) else {
                        continue;
                    };
                    let status = match frame["op"].as_u64() {
                        Some(2) => frame["d"]["presence"]["status"].as_str(),
                        Some(3) => frame["d"]["status"].as_str(),
                        _ => None,
                    };
                    self.statuses.lock().unwrap().extend(status.map(str::to_owned));
                    let answer = match frame["op"].as_u64() {
                        Some(2) => {
                            // Read first: who hears the question may change it.
                            let required = *self.required.lock().unwrap();
                            self.asked.lock().unwrap().push("identify");
                            let mut ready = json!({ "op": 0, "s": 1, "t": "READY", "d": {
                                "v": 9, "session_id": "s1",
                                "resume_gateway_url": format!("ws://127.0.0.1:{}", self.port),
                                "required_action": required,
                                "user": { "id": "1", "username": "tester", "discriminator": "0",
                                    "global_name": null, "avatar": null },
                            } });
                            let more = self.ready.lock().unwrap().clone();
                            for (name, value) in more.as_object().expect("fields") {
                                ready["d"][name] = value.clone();
                            }
                            ready
                        }
                        Some(6) => {
                            self.asked.lock().unwrap().push("resume");
                            json!({ "op": 0, "s": 2, "t": "RESUMED", "d": {} })
                        }
                        _ => continue,
                    };
                    let _ = self.slow.subscribe().wait_for(|slow| !slow).await;
                    let _ = ws.send(text(answer)).await;
                }
            }
        }
    }

    fn require(&self, action: Option<&'static str>) {
        *self.required.lock().unwrap() = action;
    }

    /// `USER_REQUIRED_ACTION_UPDATE` on the open connection.
    fn update(&self, action: Option<&'static str>) {
        self.require(action);
        let update = json!({ "op": 0, "s": 3, "t": "USER_REQUIRED_ACTION_UPDATE",
            "d": { "required_action": action } });
        self.say.send(Some(update)).expect("connected");
    }

    /// What was asked since the last call.
    fn asked(&self) -> Vec<&'static str> {
        std::mem::take(&mut self.asked.lock().unwrap())
    }

    fn accounts(&self, root: &Path, now: &Arc<AtomicI64>) -> Accounts {
        let base = format!("ws://127.0.0.1:{}", self.port);
        let connect: Connector = Arc::new(move |dir| {
            let base = base.clone();
            Box::pin(async move { Client::open_at(&base, dir).await })
        });
        let mut accounts = Accounts::with_connector(root.to_owned(), None, connect, SOON);
        let now = Arc::clone(now);
        accounts.clock = Arc::new(move || now.load(Ordering::SeqCst));
        accounts
    }
}

async fn open(accounts: &Accounts) -> Arc<AccountRuntime> {
    accounts.restore().await.expect("restores");
    accounts.active("dc-1").await.expect("open")
}

#[test]
fn a_note_changed_on_another_device_is_told() {
    block_on(async {
        let root = saved_account("note").await;
        let (gateway, now) = (Gateway::new().await, Arc::new(AtomicI64::new(1_000)));
        let accounts = gateway.accounts(&root, &now);
        let rt = open(&accounts).await;
        until(&rt, Connection::Ready).await;
        for note in ["met in May", ""] {
            let update = json!({ "op": 0, "s": 3, "t": "USER_NOTE_UPDATE",
                "d": { "id": "5", "note": note } });
            gateway.say.send(Some(update)).expect("connected");
            let told = LiveEvent::PersonNote {
                user: "5".into(),
                text: note.into(),
            };
            let heard = || rt.inner.lock().expect("lock").events.contains(&told);
            for _ in 0..1_000 {
                if heard() {
                    break;
                }
                tokio::time::sleep(SOON).await;
            }
            assert!(heard(), "{note:?}");
        }
        accounts.close().await;
        let _ = tokio::fs::remove_dir_all(&root).await;
    });
}

/// Discord shows an account as offline at once only when its client closes
/// with code 1000.
#[test]
fn an_app_that_ends_says_goodbye() {
    block_on(async {
        let root = saved_account("goodbye").await;
        let (gateway, now) = (Gateway::new().await, Arc::new(AtomicI64::new(1_000)));
        let accounts = gateway.accounts(&root, &now);
        let rt = open(&accounts).await;
        until(&rt, Connection::Ready).await;
        accounts.close().await;
        assert_eq!(*gateway.closed.lock().unwrap(), [Some(1_000)]);
        let _ = tokio::fs::remove_dir_all(&root).await;
    });
}

/// Waits until the server was asked `what`, and nothing else.
async fn hears(gateway: &Gateway, what: &[&str]) {
    for _ in 0..1_000 {
        if gateway.asked.lock().unwrap().len() >= what.len() {
            break;
        }
        tokio::time::sleep(SOON).await;
    }
    assert_eq!(gateway.asked(), what);
}

/// Waits until the account has taken in the answer to its last look: it is
/// due again in `seconds`.
async fn looks_in(rt: &AccountRuntime, seconds: u64) {
    let due = Some(Duration::from_secs(seconds));
    let mut left = None;
    for _ in 0..1_000 {
        left = rt.pacer.look(|pace, now| pace.look_in(now));
        if left == due {
            return;
        }
        tokio::time::sleep(SOON).await;
    }
    panic!("looks in {left:?}, not {due:?}");
}

const A_MOMENT: Duration = Duration::from_millis(300);

#[test]
fn a_required_action_pauses_the_account_until_discord_clears_it() {
    block_on(async {
        let root = saved_account("required").await;
        let (gateway, now) = (Gateway::new().await, Arc::new(AtomicI64::new(1_000)));
        let accounts = gateway.accounts(&root, &now);
        let rt = open(&accounts).await;
        until(&rt, Connection::Ready).await;
        hears(&gateway, &["identify"]).await;

        gateway.update(Some(PHONE));
        until(&rt, Connection::ActionRequired).await;
        let told = accounts.updates("dc-1", true).await.expect("updates");
        assert!(told.iter().any(|event| matches!(
            event,
            LiveEvent::Trouble { page: Some(page), .. } if page == ACTION_PAGE
        )));
        // Nothing goes out, from the page or behind it, and it says why.
        let sent = accounts
            .send_message("dc-1", "dc-1:5", "hi", None, false)
            .await;
        assert_eq!(sent, Err(pace::paused_text("Discord")));
        let client = Arc::clone(rt.opened().expect("open"));
        assert!(matches!(
            client.history("5", None, 50).await,
            Err(crate::Error::ActionRequired(action)) if action == PHONE
        ));
        assert!(!root.join("dc-1").join(LOGGED_OUT_FILE).exists());

        // Discord clears it on the same connection: it goes on by itself.
        gateway.update(None);
        until(&rt, Connection::Ready).await;
        assert!(client.asks().borrow().is_none());
        assert_eq!(rt.inner.lock().unwrap().trouble, Default::default());
        assert_eq!(gateway.asked(), Vec::<&str>::new());
        accounts.close().await;
        let _ = tokio::fs::remove_dir_all(&root).await;
    });
}

#[test]
fn a_paused_account_connects_again_only_to_look() {
    block_on(async {
        let root = saved_account("looks").await;
        let (gateway, now) = (Gateway::new().await, Arc::new(AtomicI64::new(1_000)));
        gateway.require(Some(PHONE));
        let accounts = gateway.accounts(&root, &now);
        let rt = open(&accounts).await;
        until(&rt, Connection::ActionRequired).await;
        hears(&gateway, &["identify"]).await;

        // The connection is lost: not made again until it is time to look.
        gateway.say.send(None).expect("connected");
        tokio::time::sleep(A_MOMENT).await;
        assert_eq!(gateway.asked(), Vec::<&str>::new());
        now.fetch_add(301, Ordering::SeqCst);
        rt.retry_now.notify_one();
        looks_in(&rt, 600).await;
        tokio::time::sleep(A_MOMENT).await;
        assert_eq!(gateway.asked(), ["identify"]);
        accounts.close().await;

        // The next start of the app waits as well.
        let accounts = gateway.accounts(&root, &now);
        let rt = open(&accounts).await;
        until(&rt, Connection::ActionRequired).await;
        tokio::time::sleep(A_MOMENT).await;
        assert_eq!(gateway.asked(), Vec::<&str>::new());
        // "I've done it", too early: asked once. Then it is.
        accounts.try_again("dc-1").await.expect("looks");
        looks_in(&rt, 1_200).await;
        tokio::time::sleep(A_MOMENT).await;
        assert_eq!(gateway.asked(), ["identify"]);
        gateway.require(None);
        accounts.try_again("dc-1").await.expect("looks");
        until(&rt, Connection::Ready).await;
        assert_eq!(gateway.asked(), ["identify"]);
        assert!(!rt.paused());
        accounts.close().await;
        let _ = tokio::fs::remove_dir_all(&root).await;
    });
}

/// The person is done while the app is looking, and Discord's answer is from
/// before: it looks once more, instead of leaving them paused until the next
/// look. Once, however often they say so.
#[test]
fn who_is_done_during_a_look_is_not_left_waiting() {
    block_on(async {
        let root = saved_account("meanwhile").await;
        let (gateway, now) = (Gateway::new().await, Arc::new(AtomicI64::new(1_000)));
        gateway.require(Some(PHONE));
        let accounts = gateway.accounts(&root, &now);
        let rt = open(&accounts).await;
        looks_in(&rt, 300).await;
        hears(&gateway, &["identify"]).await;

        // On the open connection, and still not done.
        gateway.slow.send_replace(true);
        accounts.try_again("dc-1").await.expect("looks");
        hears(&gateway, &["identify"]).await;
        for _ in 0..3 {
            accounts.try_again("dc-1").await.expect("looks");
        }
        gateway.slow.send_replace(false);
        looks_in(&rt, 1_200).await;
        tokio::time::sleep(A_MOMENT).await;
        assert_eq!(gateway.asked(), ["identify"]);
        accounts.close().await;

        // As the app starts, and done by then.
        let accounts = gateway.accounts(&root, &now);
        let rt = open(&accounts).await;
        until(&rt, Connection::ActionRequired).await;
        gateway.slow.send_replace(true);
        accounts.try_again("dc-1").await.expect("looks");
        hears(&gateway, &["identify"]).await;
        gateway.require(None);
        accounts.try_again("dc-1").await.expect("looks");
        gateway.slow.send_replace(false);
        until(&rt, Connection::Ready).await;
        assert_eq!(gateway.asked(), ["identify"]);
        assert!(!rt.paused());
        accounts.close().await;
        let _ = tokio::fs::remove_dir_all(&root).await;
    });
}

/// The ids `Sent` replaced, once there are `wanted`.
async fn sent(accounts: &Accounts, wanted: usize) -> Vec<String> {
    let mut told = Vec::new();
    for _ in 0..2_000 {
        for event in accounts.updates("dc-1", true).await.expect("updates") {
            match event {
                LiveEvent::Sent {
                    old_id, message, ..
                } => {
                    assert_eq!(message.sending, None);
                    told.push(old_id);
                }
                LiveEvent::SendFailed { message, .. } => panic!("{:?}", message.sending),
                _ => {}
            }
        }
        if told.len() >= wanted {
            break;
        }
        tokio::time::sleep(SOON).await;
    }
    told
}

/// Without a network a text shows as being sent; the network back, each
/// goes out once, in the order written.
#[test]
fn texts_written_without_a_network_go_out_once_it_is_back() {
    block_on(async {
        let root = saved_account("outbox").await;
        let (gateway, now) = (Gateway::new().await, Arc::new(AtomicI64::new(1_000)));
        let accounts = gateway.accounts(&root, &now);
        let rt = open(&accounts).await;
        until(&rt, Connection::Ready).await;
        accounts.lose_network("dc-1", true).await.expect("lost");
        let mut ids = Vec::new();
        for text in ["one", "two", "one"] {
            let shown = accounts
                .send_message("dc-1", "dc-1:5", text, None, false)
                .await;
            let shown = shown.expect("waits");
            assert_eq!(shown.sending, Some(crm_chat_core::Sending::Pending));
            ids.push(shown.id);
        }
        until(&rt, Connection::WaitingForNetwork).await;
        assert!(gateway.posted.lock().unwrap().is_empty());

        accounts.lose_network("dc-1", false).await.expect("back");
        assert_eq!(sent(&accounts, 3).await, ids);
        assert_eq!(*gateway.posted.lock().unwrap(), ["one", "two", "one"]);
        until(&rt, Connection::Ready).await;
        let page = accounts.messages("dc-1", "dc-1:5", None).await;
        let page = page.expect("a page");
        assert_eq!(page.len(), 3);
        assert!(page.iter().all(|message| message.sending.is_none()));
        accounts.close().await;
        let _ = tokio::fs::remove_dir_all(&root).await;
    });
}

/// Discord took the text and its answer was lost: it is found in the chat,
/// not sent again.
#[test]
fn a_text_whose_answer_was_lost_is_not_sent_twice() {
    block_on(async {
        let root = saved_account("lost-answer").await;
        let (gateway, now) = (Gateway::new().await, Arc::new(AtomicI64::new(1_000)));
        let accounts = gateway.accounts(&root, &now);
        let rt = open(&accounts).await;
        until(&rt, Connection::Ready).await;
        gateway.lose_answers.store(1, Ordering::SeqCst);
        let shown = accounts
            .send_message("dc-1", "dc-1:5", "once", None, false)
            .await;
        let shown = shown.expect("waits");
        assert_eq!(shown.sending, Some(crm_chat_core::Sending::Pending));
        assert_eq!(sent(&accounts, 1).await, [shown.id]);
        assert_eq!(*gateway.posted.lock().unwrap(), ["once"]);
        accounts.close().await;
        let _ = tokio::fs::remove_dir_all(&root).await;
    });
}

/// Deleting one file's line takes that file off the message; the message
/// goes with its last file, and someone else's only whole, which is said.
#[test]
fn a_file_deleted_leaves_the_others_of_its_message() {
    block_on(async {
        let root = saved_account("one-file").await;
        let (gateway, now) = (Gateway::new().await, Arc::new(AtomicI64::new(1_000)));
        let accounts = gateway.accounts(&root, &now);
        let rt = open(&accounts).await;
        until(&rt, Connection::Ready).await;
        let files = ["11", "12", "13"].map(ToOwned::to_owned).to_vec();
        *gateway.filed.lock().unwrap() = ("1", files.clone());
        let changed = || std::mem::take(&mut *gateway.changed.lock().unwrap());
        let delete = |ids: &'static [&'static str]| {
            let accounts = &accounts;
            async move {
                let ids: Vec<String> = ids.iter().map(ToString::to_string).collect();
                accounts.delete_messages("dc-1", "dc-1:6", &ids).await
            }
        };

        // Not seen in this run yet: it is asked for.
        delete(&["900#1"]).await.expect("one off");
        assert_eq!(changed(), [r#"{"attachments":[{"id":"11"},{"id":"13"}]}"#]);
        let events = accounts.updates("dc-1", true).await.expect("updates");
        assert!(events.iter().any(|event| matches!(
            event,
            LiveEvent::Sent { old_id, message, .. }
                if old_id == "900#2" && message.id == "900#1"
        )));
        let mine = accounts.message_actions("dc-1", "dc-1:6", "900").await;
        assert_eq!(mine.expect("actions").goes_with, Vec::<String>::new());
        // The first: the text stays with the other.
        delete(&["900"]).await.expect("one off");
        assert_eq!(changed(), [r#"{"attachments":[{"id":"13"}]}"#]);
        delete(&["900"]).await.expect("the last");
        assert_eq!(changed(), ["all"]);

        // All at once is one deletion.
        *gateway.filed.lock().unwrap() = ("1", files.clone());
        accounts
            .messages("dc-1", "dc-1:6", None)
            .await
            .expect("a page");
        delete(&["900", "900#1", "900#2"]).await.expect("all");
        assert_eq!(changed(), ["all"]);

        *gateway.filed.lock().unwrap() = ("2", files);
        accounts
            .messages("dc-1", "dc-1:6", None)
            .await
            .expect("a page");
        let theirs = accounts.message_actions("dc-1", "dc-1:6", "900#1").await;
        assert_eq!(theirs.expect("actions").goes_with, ["900", "900#2"]);
        delete(&["900#1"]).await.expect("whole");
        assert_eq!(changed(), ["all"]);
        accounts.close().await;
        let _ = tokio::fs::remove_dir_all(&root).await;
    });
}

/// Discord is asked for the messages, and waited for while it gets a chat
/// ready.
#[test]
fn a_message_is_found_by_discords_own_search() {
    block_on(async {
        let root = saved_account("search").await;
        let (gateway, now) = (Gateway::new().await, Arc::new(AtomicI64::new(1_000)));
        let accounts = gateway.accounts(&root, &now);
        let rt = open(&accounts).await;
        until(&rt, Connection::Ready).await;
        let in_chat = accounts
            .search_chat_from("dc-1", "dc-1:5", "a needle", Some("me"))
            .await
            .expect("searches");
        assert_eq!(in_chat.len(), 1);
        assert_eq!(in_chat[0].text, "a needle");
        let everywhere = accounts.search_messages("dc-1", "needle").await;
        assert_eq!(everywhere.expect("searches")[0].chat_id, "dc-1:5");
        let nothing = accounts.search_messages("dc-1", " ").await;
        assert_eq!(nothing, Ok(Vec::new()));
        let asked = gateway.searched.lock().unwrap().clone();
        assert_eq!(asked.len(), 3);
        assert_eq!(asked[0], asked[1]);
        assert!(asked[0].contains("&content=a%20needle&author_id=1 "));
        assert!(asked[2].contains(r#""content":"needle""#));
        accounts.close().await;
        let _ = tokio::fs::remove_dir_all(&root).await;
    });
}

#[test]
fn in_ghost_mode_nothing_is_told() {
    block_on(async {
        let root = saved_account("ghost").await;
        let (gateway, now) = (Gateway::new().await, Arc::new(AtomicI64::new(1_000)));
        let accounts = gateway.accounts(&root, &now);
        let rt = open(&accounts).await;
        until(&rt, Connection::Ready).await;
        let shows = async |wanted: &[&str]| {
            for _ in 0..1_000 {
                if gateway.statuses.lock().unwrap().len() >= wanted.len() {
                    break;
                }
                tokio::time::sleep(SOON).await;
            }
            assert_eq!(*gateway.statuses.lock().unwrap(), wanted);
        };
        shows(&["unknown"]).await;
        accounts.stay_hidden("dc-1", true).await.expect("hidden");
        shows(&["unknown", "invisible"]).await;

        // It hears, reads the history and sends: no read mark, no typing.
        accounts
            .send_message("dc-1", "dc-1:5", "a word", None, false)
            .await
            .expect("sent");
        accounts
            .messages("dc-1", "dc-1:5", None)
            .await
            .expect("the history");
        // A status chosen meanwhile waits too.
        let mut online = IdentifyPresence::invisible();
        online.status = "online".to_owned();
        let client = rt.client().expect("connected");
        client.tell_presence(online).expect("heard");
        tokio::time::sleep(A_MOMENT).await;
        assert_eq!(*gateway.told.lock().unwrap(), Vec::<String>::new());
        shows(&["unknown", "invisible"]).await;
        accounts.close().await;

        // The next start is invisible from its first moment, and going back
        // is a new connection with the person's own status.
        let accounts = gateway.accounts(&root, &now);
        let rt = open(&accounts).await;
        until(&rt, Connection::Ready).await;
        shows(&["unknown", "invisible", "invisible"]).await;
        accounts.stay_hidden("dc-1", false).await.expect("shown");
        shows(&["unknown", "invisible", "invisible", "unknown"]).await;
        accounts.close().await;
        let _ = tokio::fs::remove_dir_all(&root).await;
    });
}

/// Discord is told also when the file cannot be written, and the account's
/// next connections go by it.
#[cfg(unix)]
#[test]
fn hidden_holds_in_the_running_app_where_it_cannot_be_kept() {
    block_on(async {
        let root = saved_account("ghost-not-kept").await;
        // Leads nowhere: not there, and cannot be written.
        let marker = root.join("dc-1").join("hidden");
        std::os::unix::fs::symlink(root.join("none").join("hidden"), &marker).expect("a link");
        let (gateway, now) = (Gateway::new().await, Arc::new(AtomicI64::new(1_000)));
        let accounts = gateway.accounts(&root, &now);
        let rt = open(&accounts).await;
        until(&rt, Connection::Ready).await;
        let shows = async |wanted: &[&str]| {
            for _ in 0..1_000 {
                if gateway.statuses.lock().unwrap().len() >= wanted.len() {
                    break;
                }
                tokio::time::sleep(SOON).await;
            }
            assert_eq!(*gateway.statuses.lock().unwrap(), wanted);
        };
        shows(&["unknown"]).await;
        let not_kept = accounts.stay_hidden("dc-1", true).await;
        assert!(not_kept.is_err(), "it says that it was not kept");
        shows(&["unknown", "invisible"]).await;
        accounts.close().await;

        // Opened again in the same app: invisible from its first moment.
        let accounts = gateway.accounts(&root, &now);
        let rt = open(&accounts).await;
        until(&rt, Connection::Ready).await;
        shows(&["unknown", "invisible", "invisible"]).await;
        accounts.close().await;
        let _ = tokio::fs::remove_dir_all(&root).await;
    });
}

/// A chat opens where it was read to, also where that message is no more.
#[test]
fn refused_at_the_edge_nothing_more_is_asked_until_it_connects_again() {
    block_on(async {
        let root = saved_account("refused-at-the-edge").await;
        let (gateway, now) = (Gateway::new().await, Arc::new(AtomicI64::new(1_000)));
        let accounts = gateway.accounts(&root, &now);
        let rt = open(&accounts).await;
        until(&rt, Connection::Ready).await;

        gateway.refuses.store(true, Ordering::SeqCst);
        for _ in 0..3 {
            let why = accounts.messages("dc-1", "dc-1:7", None).await;
            let why = why.expect_err("refused");
            assert_eq!(
                why,
                "Discord refused this connection. A VPN or the network you are on can be the reason. Try again in a minute."
            );
        }
        let sent = accounts.messages("dc-1", "dc-1:6", None).await;
        assert!(sent.is_err(), "another chat waits too");
        assert_eq!(gateway.refused.load(Ordering::SeqCst), 1);
        assert_eq!(rt.connection(), Connection::Ready);

        // The device is on another network, which is refused as well: asked
        // once more, and then not again.
        accounts.network_changed("dc-1").await.expect("told");
        for _ in 0..3 {
            let why = accounts.messages("dc-1", "dc-1:7", None).await;
            assert!(why.expect_err("refused").ends_with("in 2 minutes."));
        }
        assert_eq!(gateway.refused.load(Ordering::SeqCst), 2);
        // On the next one Discord answers.
        gateway.refuses.store(false, Ordering::SeqCst);
        accounts.network_changed("dc-1").await.expect("told");
        let loaded = accounts.messages("dc-1", "dc-1:7", None).await;
        assert_eq!(loaded.expect("the messages").len(), 3);

        // The Gateway coming back ends the wait too.
        gateway.refuses.store(true, Ordering::SeqCst);
        assert!(accounts.messages("dc-1", "dc-1:7", None).await.is_err());
        gateway.refuses.store(false, Ordering::SeqCst);
        gateway.asked();
        gateway.say.send(None).expect("connected");
        hears(&gateway, &["resume"]).await;
        let mut loaded = Err(String::new());
        for _ in 0..1_000 {
            loaded = accounts.messages("dc-1", "dc-1:7", None).await;
            if loaded.is_ok() {
                break;
            }
            tokio::time::sleep(SOON).await;
        }
        assert_eq!(loaded.expect("the messages").len(), 3);
        accounts.close().await;
        let _ = tokio::fs::remove_dir_all(&root).await;
    });
}

#[test]
fn a_chat_says_how_far_it_is_read() {
    block_on(async {
        let root = saved_account("read-to").await;
        let (gateway, now) = (Gateway::new().await, Arc::new(AtomicI64::new(1_000)));
        *gateway.ready.lock().unwrap() = json!({
            "private_channels": [{ "id": "7", "type": 1, "last_message_id": "903",
                "recipients": [{ "id": "2", "username": "ann", "discriminator": "0",
                    "global_name": null, "avatar": null }] }],
            "read_state": { "version": 1, "partial": false, "entries": [
                { "id": "7", "last_message_id": "900", "mention_count": 2 }] },
        });
        let accounts = gateway.accounts(&root, &now);
        let rt = open(&accounts).await;
        until(&rt, Connection::Ready).await;
        let read_to = async |wanted: &str| {
            let mut found = None;
            for _ in 0..1_000 {
                let previews = accounts.chat_previews("dc-1").await.expect("previews");
                found = previews.into_iter().find(|chat| chat.id == "dc-1:7");
                if found.as_ref().is_some_and(|chat| chat.read_inbox == wanted) {
                    return found.expect("the chat");
                }
                tokio::time::sleep(SOON).await;
            }
            panic!(
                "read to {:?}, not {wanted}",
                found.map(|chat| chat.read_inbox)
            );
        };
        assert!(read_to("900").await.unread > 0);
        let around = accounts.messages_around("dc-1", "dc-1:7", "900").await;
        let around: Vec<String> = around
            .expect("what is around it")
            .into_iter()
            .map(|message| message.id)
            .collect();
        assert_eq!(around, ["899", "902", "903"]);
        // Another message that is gone is still said to be.
        let gone = accounts.messages_around("dc-1", "dc-1:7", "901").await;
        assert!(gone.is_err());

        // Read further on another device.
        let ack = json!({ "op": 0, "s": 3, "t": "MESSAGE_ACK",
            "d": { "channel_id": "7", "message_id": "902", "version": 2 } });
        gateway.say.send(Some(ack)).expect("connected");
        read_to("902").await;
        accounts.close().await;
        let _ = tokio::fs::remove_dir_all(&root).await;
    });
}

/// A message of Ann's, as Discord sends it.
fn from_ann(channel: &str, id: &str) -> Value {
    json!({ "id": id, "channel_id": channel, "content": id, "type": 0,
        "timestamp": "2026-12-22T10:00:00.000000+00:00", "edited_timestamp": null,
        "author": { "id": "2", "username": "ann", "discriminator": "0",
            "global_name": null, "avatar": null },
        "attachments": [], "embeds": [], "mentions": [], "mention_roles": [],
        "mention_everyone": false, "pinned": false, "tts": false })
}

/// What is unread and not counted to its end is said to be more, a server's
/// channel says how far it is read, and nothing is asked to count it.
#[test]
fn unread_counts_say_when_there_may_be_more() {
    block_on(async {
        let root = saved_account("counts").await;
        let (gateway, now) = (Gateway::new().await, Arc::new(AtomicI64::new(1_000)));
        let channel = |id: &str, last: &str| {
            json!({ "id": id, "type": 0, "name": format!("room-{id}"), "position": 0,
                "last_message_id": last })
        };
        *gateway.ready.lock().unwrap() = json!({
            "private_channels": [{ "id": "8", "type": 1, "last_message_id": "1100",
                "recipients": [{ "id": "2", "username": "ann", "discriminator": "0",
                    "global_name": null, "avatar": null }] }],
            "guilds": [{ "id": "30",
                "properties": { "id": "30", "name": "Club", "icon": null },
                "channels": [channel("31", "500"), channel("32", "500")] }],
            "read_state": { "version": 1, "partial": false, "entries": [
                { "id": "8", "last_message_id": "900", "mention_count": 0 },
                { "id": "31", "last_message_id": "500", "mention_count": 0 },
                { "id": "32", "last_message_id": "400", "mention_count": 0 }] },
        });
        let accounts = gateway.accounts(&root, &now);
        let rt = open(&accounts).await;
        until(&rt, Connection::Ready).await;

        let rooms = async || {
            let page = accounts.forum_topics("dc-1", "dc-1:30", None).await;
            let row = |topic: crm_chat_core::ForumTopic| {
                let unread = (topic.unread, topic.unread_at_least);
                (topic.info.name, topic.read_inbox, unread, topic.mentions)
            };
            page.expect("topics")
                .topics
                .into_iter()
                .map(row)
                .collect::<Vec<_>>()
        };
        let row = |name: &str, read: &str, unread, mentions| {
            (name.to_owned(), read.to_owned(), unread, mentions)
        };
        assert_eq!(
            rooms().await,
            [
                row("room-31", "500", (0, false), 0),
                row("room-32", "400", (1, true), 0)
            ]
        );

        // The DM is counted from one page, all of it unread.
        let mut shown = (0, false);
        for _ in 0..1_000 {
            let previews = accounts.chat_previews("dc-1").await.expect("previews");
            let chat = previews.iter().find(|chat| chat.id == "dc-1:8");
            shown = chat.map_or(shown, |chat| (chat.unread, chat.unread_at_least));
            if shown.0 == 100 {
                break;
            }
            tokio::time::sleep(SOON).await;
        }
        assert_eq!(shown, (100, true));

        // A room read to its end is counted; everyone is named in it.
        let say = |message: Value| {
            let event = json!({ "op": 0, "s": 3, "t": "MESSAGE_CREATE", "d": message });
            gateway.say.send(Some(event)).expect("connected");
        };
        let mut everyone = from_ann("31", "601");
        everyone["guild_id"] = json!("30");
        everyone["mention_everyone"] = json!(true);
        say(everyone);
        let mut plain = from_ann("32", "602");
        plain["guild_id"] = json!("30");
        say(plain);
        let wanted = [
            row("room-31", "500", (1, false), 1),
            row("room-32", "400", (1, true), 0),
        ];
        let mut found = rooms().await;
        for _ in 0..1_000 {
            if found == wanted && last_of(&accounts).await == "602" {
                break;
            }
            tokio::time::sleep(SOON).await;
            found = rooms().await;
        }
        assert_eq!(found, wanted);

        // Read on another device: the page is told all of the row.
        accounts.updates("dc-1", true).await.expect("updates");
        let ack = json!({ "op": 0, "s": 5, "t": "MESSAGE_ACK",
            "d": { "channel_id": "31", "message_id": "601", "version": 2 } });
        gateway.say.send(Some(ack)).expect("connected");
        // What was said of the other room may still come before it.
        let mut told = Vec::new();
        for _ in 0..1_000 {
            let events = accounts.updates("dc-1", true).await.expect("updates");
            told.extend(events.into_iter().filter_map(|event| match event {
                LiveEvent::Topic { state, .. } => {
                    state.map(|state| (state.read_inbox, state.unread, state.mentions))
                }
                _ => None,
            }));
            if told.iter().any(|(read, ..)| read == "601") {
                break;
            }
            tokio::time::sleep(SOON).await;
        }
        assert_eq!(told.last(), Some(&("601".to_owned(), Some(0), 0)));
        accounts.close().await;
        let _ = tokio::fs::remove_dir_all(&root).await;
    });
}

/// The newest unread message is deleted: reading what is left reads the
/// channel to its end.
#[test]
fn a_channel_whose_last_message_is_deleted_is_read() {
    block_on(async {
        let root = saved_account("deleted-last").await;
        let (gateway, now) = (Gateway::new().await, Arc::new(AtomicI64::new(1_000)));
        *gateway.ready.lock().unwrap() = json!({
            "guilds": [{ "id": "30",
                "properties": { "id": "30", "name": "Club", "icon": null },
                "channels": [{ "id": "7", "type": 0, "name": "general", "position": 0,
                    "last_message_id": "905" }] }],
            "read_state": { "version": 1, "partial": false, "entries": [
                { "id": "7", "last_message_id": "899", "mention_count": 0 }] },
        });
        let accounts = gateway.accounts(&root, &now);
        let rt = open(&accounts).await;
        until(&rt, Connection::Ready).await;
        let page = accounts.forum_topics("dc-1", "dc-1:30", None).await;
        let topic = format!("dc-1:30~t{}", page.expect("topics").topics[0].info.id);

        // 903, 902 and 899 are there; 905 is not.
        let page = accounts.messages("dc-1", &topic, None).await;
        assert_eq!(page.expect("messages").len(), 3);
        for upto in ["902", "903", "905"] {
            let what = format!("POST /channels/7/messages/{upto}/ack");
            let answer = ("200 OK", json!({ "token": null }), None);
            gateway.answers.lock().unwrap().insert(what, answer);
        }
        // Loading them tells nothing: in ghost mode the page asks for no more.
        assert_eq!(*gateway.told.lock().unwrap(), Vec::<String>::new());
        for read in ["902", "903"] {
            let read = [read.to_owned()];
            let read = accounts.mark_read("dc-1", &topic, &read);
            read.await.expect("read");
        }
        let told = gateway.told.lock().unwrap().clone();
        let acked: Vec<_> = told.iter().filter(|line| line.contains("/ack")).collect();
        assert!(acked[0].contains("/messages/902/ack"), "{acked:?}");
        assert!(acked[1].contains("/messages/905/ack"), "{acked:?}");
        accounts.close().await;
        let _ = tokio::fs::remove_dir_all(&root).await;
    });
}

/// Only this account's own messages are left, the newest unread one is
/// deleted: opening the chat reads it.
#[test]
fn a_chat_left_with_own_messages_is_read() {
    block_on(async {
        let root = saved_account("own-left").await;
        let (gateway, now) = (Gateway::new().await, Arc::new(AtomicI64::new(1_000)));
        *gateway.ready.lock().unwrap() = json!({
            "private_channels": [{ "id": "6", "type": 1, "last_message_id": "905",
                "recipients": [{ "id": "2", "username": "ann", "discriminator": "0",
                    "global_name": null, "avatar": null }] }],
            "read_state": { "version": 1, "partial": false, "entries": [
                { "id": "6", "last_message_id": "900", "mention_count": 0 }] },
        });
        // Message 900 is this account's own, and all there is.
        gateway.filed.lock().unwrap().0 = "1";
        let what = "POST /channels/6/messages/905/ack".to_owned();
        let answer = ("200 OK", json!({ "token": null }), None);
        gateway.answers.lock().unwrap().insert(what, answer);
        let accounts = gateway.accounts(&root, &now);
        let rt = open(&accounts).await;
        until(&rt, Connection::Ready).await;

        let page = accounts.messages("dc-1", "dc-1:6", None).await;
        assert!(page.expect("messages").iter().all(|line| line.outgoing));
        assert_eq!(*gateway.told.lock().unwrap(), Vec::<String>::new());
        let read = accounts.mark_read("dc-1", "dc-1:6", &[]).await;
        read.expect("read");
        let told = gateway.told.lock().unwrap().clone();
        assert_eq!(told.len(), 1, "{told:?}");
        assert!(told[0].contains("/channels/6/messages/905/ack"), "{told:?}");
        accounts.close().await;
        let _ = tokio::fs::remove_dir_all(&root).await;
    });
}

/// A server renamed and its channels renamed, made and deleted elsewhere: the
/// page is told of each.
#[test]
fn a_server_changed_on_another_device_is_told() {
    block_on(async {
        let root = saved_account("changed-server").await;
        let (gateway, now) = (Gateway::new().await, Arc::new(AtomicI64::new(1_000)));
        let channel = |id: &str, kind: u8, name: &str| {
            json!({ "id": id, "type": kind, "name": name, "position": 0, "guild_id": "30",
                "last_message_id": null })
        };
        let mut thread = channel("33", 11, "aside");
        thread["parent_id"] = json!("32");
        *gateway.ready.lock().unwrap() = json!({
            "guilds": [{ "id": "30",
                "properties": { "id": "30", "name": "Club", "icon": null, "owner_id": "1" },
                "channels": [channel("31", 0, "general"), channel("32", 0, "plans")],
                "threads": [thread] }],
        });
        let accounts = gateway.accounts(&root, &now);
        let rt = open(&accounts).await;
        until(&rt, Connection::Ready).await;
        accounts.updates("dc-1", true).await.expect("updates");

        let told = async |name: &str, data: Value, wanted: &str| {
            let event = json!({ "op": 0, "s": 3, "t": name, "d": data });
            gateway.say.send(Some(event)).expect("connected");
            for _ in 0..1_000 {
                let events = accounts.updates("dc-1", true).await.expect("updates");
                let events = events.into_iter().filter_map(|event| match event {
                    LiveEvent::Preview { preview } => Some(format!("chat {}", preview.title)),
                    LiveEvent::Topic { info, .. } => Some(format!("topic {}", info?.name)),
                    LiveEvent::TopicGone { .. } => Some("gone".to_owned()),
                    _ => None,
                });
                let events: Vec<String> = events.collect();
                if events.iter().any(|event| event == wanted) {
                    return events;
                }
                tokio::time::sleep(SOON).await;
            }
            panic!("not told: {wanted}");
        };
        told(
            "GUILD_UPDATE",
            json!({ "id": "30", "name": "Den" }),
            "chat Den",
        )
        .await;
        told("CHANNEL_UPDATE", channel("31", 0, "lobby"), "topic lobby").await;
        told("CHANNEL_CREATE", channel("34", 0, "photos"), "topic photos").await;
        // The channel's thread goes with it.
        told("CHANNEL_DELETE", channel("32", 0, "plans"), "gone").await;
        let page = accounts.forum_topics("dc-1", "dc-1:30", None).await;
        let left = page.expect("topics").topics;
        let left: Vec<_> = left.iter().map(|topic| topic.info.name.as_str()).collect();
        assert_eq!(left, ["lobby", "photos"]);
        accounts.close().await;
        let _ = tokio::fs::remove_dir_all(&root).await;
    });
}

/// The server's newest message.
async fn last_of(accounts: &Accounts) -> String {
    let page = accounts.forum_topics("dc-1", "dc-1:30", None).await;
    let topics = page.expect("topics").topics;
    let last = topics.iter().filter_map(|topic| topic.last.as_ref());
    last.map(|message| message.id.clone())
        .max()
        .unwrap_or_default()
}

/// "Mark as read" on a server, which goes in ghost mode too, as nobody else
/// sees an ack: every channel with something unread, a muted one as well, in
/// one request; and a DM by its own.
#[test]
fn a_server_is_read_with_all_its_channels_in_ghost_mode_too() {
    block_on(async {
        let root = saved_account("read-server").await;
        let (gateway, now) = (Gateway::new().await, Arc::new(AtomicI64::new(1_000)));
        let channel = |id: &str, last: &str| {
            json!({ "id": id, "type": 0, "name": format!("room-{id}"), "position": 0,
                "guild_id": "30", "last_message_id": last })
        };
        *gateway.ready.lock().unwrap() = json!({
            "private_channels": [{ "id": "6", "type": 1, "last_message_id": "905",
                "recipients": [{ "id": "2", "username": "ann", "discriminator": "0",
                    "global_name": null, "avatar": null }] }],
            "guilds": [{ "id": "30",
                "properties": { "id": "30", "name": "Club", "icon": null },
                "channels": [channel("31", "500"), channel("32", "400"), channel("33", "300")] }],
            "user_guild_settings": { "version": 1, "partial": false, "entries": [
                { "guild_id": "30", "channel_overrides": [
                    { "channel_id": "32", "muted": true }] }] },
            "read_state": { "version": 1, "partial": false, "entries": [
                { "id": "6", "last_message_id": "900", "mention_count": 0 },
                { "id": "31", "last_message_id": "499", "mention_count": 1 },
                { "id": "32", "last_message_id": "10", "mention_count": 0 },
                { "id": "33", "last_message_id": "300", "mention_count": 0 }] },
        });
        let bulk = "POST /read-states/ack-bulk";
        let one = "POST /channels/6/messages/905/ack";
        for (what, answer) in [
            (bulk, ("204 No Content", json!({}), None)),
            (one, ("200 OK", json!({ "token": null }), None)),
        ] {
            let answers = &gateway.answers;
            answers.lock().unwrap().insert(what.to_owned(), answer);
        }
        let accounts = gateway.accounts(&root, &now);
        let rt = open(&accounts).await;
        until(&rt, Connection::Ready).await;
        accounts.ghosts.set("dc-1", Arc::new(|_| true));
        let unread = async |chat: &str| {
            let rows = accounts.chat_previews("dc-1").await.expect("rows");
            let row = rows.into_iter().find(|row| row.id == chat).expect("a row");
            (row.unread, row.marked_unread)
        };
        assert!(unread("dc-1:30").await.0 > 0);

        let read = accounts.read_privately("dc-1", "dc-1:30", &[]).await;
        read.expect("read");
        assert_eq!(unread("dc-1:30").await, (0, false));
        let page = accounts.forum_topics("dc-1", "dc-1:30", None).await;
        let topics = page.expect("topics").topics;
        assert!(topics.iter().all(|topic| topic.unread == 0), "{topics:?}");
        let asked = gateway.requests.lock().unwrap()[0].body.clone();
        let mut states = asked["read_states"].as_array().expect("states").clone();
        states.sort_by_key(|state| state["channel_id"].to_string());
        let state = |channel: &str, message: &str| json!({ "channel_id": channel, "message_id": message, "read_state_type": 0 });
        assert_eq!(states, [state("31", "500"), state("32", "400")]);

        // Read already: nothing is asked again.
        let read = accounts.set_chat_read("dc-1", "dc-1:30", true).await;
        read.expect("read");
        assert_eq!(gateway.requests.lock().unwrap().len(), 1);

        // By hand, on this device; reading takes it off.
        let marked = accounts.set_chat_read("dc-1", "dc-1:30", false).await;
        marked.expect("marked");
        assert_eq!(unread("dc-1:30").await, (0, true));
        let read = accounts.set_chat_read("dc-1", "dc-1:30", true).await;
        read.expect("read");
        assert_eq!(unread("dc-1:30").await, (0, false));

        assert_eq!(unread("dc-1:6").await.0, 1);
        let newest = ["905".to_owned()];
        let read = accounts.mark_read("dc-1", "dc-1:6", &newest).await;
        read.expect("read");
        assert_eq!(unread("dc-1:6").await.0, 0);
        let told = gateway.told.lock().unwrap().clone();
        assert!(told[0].contains("/read-states/ack-bulk"), "{told:?}");
        assert!(told[1].contains("/channels/6/messages/905/ack"), "{told:?}");
        assert_eq!(told.len(), 2, "{told:?}");
        accounts.close().await;
        let _ = tokio::fs::remove_dir_all(&root).await;
    });
}
