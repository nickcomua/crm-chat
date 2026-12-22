//! An account against a stand-in for Discord's Gateway on this machine,
//! over a plain WebSocket: what it does once Discord wants the person to do
//! something first.

use std::sync::atomic::AtomicI64;

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{broadcast, watch};
use tokio_tungstenite::tungstenite::Message as WsMessage;

use super::tests::{block_on, saved_account, until, SOON};
use super::*;

const PHONE: &str = "REQUIRE_VERIFIED_PHONE";

#[derive(Clone)]
struct Gateway {
    /// What a `READY` says is required, and what the client sent.
    required: Arc<Mutex<Option<&'static str>>>,
    asked: Arc<Mutex<Vec<&'static str>>>,
    /// A dispatch for the open connection, or none to hang up.
    say: broadcast::Sender<Option<Value>>,
    /// While true, a `READY` stays on its way.
    slow: watch::Sender<bool>,
    port: u16,
}

impl Gateway {
    async fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
        let gateway = Self {
            required: Arc::default(),
            asked: Arc::default(),
            say: broadcast::channel(16).0,
            slow: watch::Sender::new(false),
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

    async fn serve(&self, stream: TcpStream) {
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
                    let Ok(frame) = serde_json::from_slice::<Value>(&frame.into_data()) else {
                        continue;
                    };
                    let answer = match frame["op"].as_u64() {
                        Some(2) => {
                            // Read first: who hears the question may change it.
                            let required = *self.required.lock().unwrap();
                            self.asked.lock().unwrap().push("identify");
                            json!({ "op": 0, "s": 1, "t": "READY", "d": {
                                "v": 9, "session_id": "s1",
                                "resume_gateway_url": format!("ws://127.0.0.1:{}", self.port),
                                "required_action": required,
                                "user": { "id": "1", "username": "tester", "discriminator": "0",
                                    "global_name": null, "avatar": null },
                            } })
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
        let sent = accounts.send_message("dc-1", "dc-1:5", "hi", None).await;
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
