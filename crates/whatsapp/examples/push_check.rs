//! Presence and push checks between the two test accounts, A and B
//! (`docs/plans/android-native-push.md`, "WhatsApp Web Push, tested").
//!
//! ```text
//! cargo run -p crm-chat-whatsapp --features testing --example push_check -- presence
//! cargo run -p crm-chat-whatsapp --features testing --example push_check -- settings
//! cargo run -p crm-chat-whatsapp --features testing --example push_check -- push SECONDS [KIND…]
//! ```
//!
//! - `presence`: what A hears of B, and B of A, while A shows online, does
//!   not, and connects again.
//! - `settings`: the push address WhatsApp keeps for A, against `push.json`.
//! - `push`: gives A a new address on Mozilla's push service, disconnects
//!   A, has B send, and waits up to `SECONDS` for a push. The kinds sent
//!   (`text` by default; `voice`, `video`) go a few seconds apart.
//!   `CRM_CHAT_SERVER_KEY=1` subscribes with the key WhatsApp names, as
//!   WhatsApp Web does.
//!
//! The accounts are `~/.local/share/crm-chat-dev/whatsapp/{a,b}`. Only their
//! chat with each other is written to. Prints no address, key or number.
//! `RUST_LOG=whatsapp_rust::features::presence=debug` shows each status sent.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use base64::Engine as _;
use crm_chat_core::{Activity, Connection, LiveEvent, Presence, WebPushAddress};
use crm_chat_network::Network;
use crm_chat_webpush::autopush::Receiver;
use crm_chat_webpush::{decrypt, Keys};
use crm_chat_whatsapp::page::Accounts;
use whatsapp_rust::serde_json::{self, Value};

type Result<T> = std::result::Result<T, String>;

fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").expect("HOME"))
        .join(".local/share/crm-chat-dev/whatsapp")
}

/// One test account, opened alone.
struct Side {
    name: &'static str,
    accounts: Accounts,
    root: PathBuf,
    /// Its chat with the other.
    chat: String,
}

impl Side {
    /// `name` in a folder of its own, so that nothing else is opened.
    fn new(name: &'static str) -> Result<Self> {
        let config = std::fs::read_to_string(home().join("network-half.json"))
            .map_err(|error| error.to_string())?;
        let config: Value = serde_json::from_str(&config).map_err(|error| error.to_string())?;
        let chat = config["direct"]["plain"][name]
            .as_str()
            .ok_or("network-half.json names no chat")?
            .to_owned();
        let root = std::env::temp_dir().join(format!(
            "crm-chat-whatsapp-check-{name}-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&root).map_err(|error| error.to_string())?;
        std::os::unix::fs::symlink(home().join(name), root.join(name))
            .map_err(|error| error.to_string())?;
        Ok(Self {
            name,
            accounts: Accounts::new(&root),
            root,
            chat,
        })
    }

    async fn connect(&self) -> Result<()> {
        self.accounts.restore().await?;
        let start = Instant::now();
        loop {
            match self.accounts.connection(self.name).await? {
                Connection::Ready => return Ok(()),
                state if start.elapsed() > Duration::from_secs(60) => {
                    return Err(format!("{} is {state:?} after a minute", self.name))
                }
                _ => pause(1).await,
            }
        }
    }

    async fn online(&self, online: bool) -> Result<()> {
        self.accounts.set_online(self.name, online).await
    }

    async fn typing(&self, action: Activity) -> Result<()> {
        self.accounts
            .chat_action(self.name, &self.chat, action)
            .await
    }

    /// What came of the other's presence and typing in the next `seconds`.
    async fn hears(&self, what: &str, seconds: u64) -> Result<()> {
        let start = Instant::now();
        let limit = Duration::from_secs(seconds);
        let mut heard = Vec::new();
        while let Some(left) = limit.checked_sub(start.elapsed()) {
            let events = tokio::time::timeout(left, self.accounts.updates(self.name, false)).await;
            let Ok(events) = events else { break };
            for event in events? {
                let line = match &event {
                    LiveEvent::Status { chat_id, status } if *chat_id == self.chat => {
                        match status {
                            Presence::Online => "online".to_owned(),
                            _ => "offline".to_owned(),
                        }
                    }
                    LiveEvent::Activity(activity) if activity.chat_id == self.chat => {
                        format!("{:?}", activity.action)
                    }
                    _ => continue,
                };
                heard.push(format!("{line} (+{:.1} s)", start.elapsed().as_secs_f32()));
            }
        }
        println!("{}: {what}: {heard:?}", self.name);
        Ok(())
    }

    async fn close(self) {
        self.accounts.close().await;
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

async fn pause(seconds: u64) {
    tokio::time::sleep(Duration::from_secs(seconds)).await;
}

async fn presence(a: &Side, b: &Side) -> Result<()> {
    b.connect().await?;
    // Subscribes B to A.
    b.accounts.presence(b.name, &b.chat).await?;
    b.online(true).await?;
    pause(3).await;
    b.accounts.updates(b.name, true).await?;
    a.connect().await?;
    b.hears("A connected in the background", 8).await?;
    a.accounts.presence(a.name, &a.chat).await?;
    a.hears("B is online, A never said available", 6).await?;
    b.typing(Activity::Typing).await?;
    a.hears("B types, A unavailable", 5).await?;
    b.typing(Activity::Cancel).await?;
    pause(3).await;

    a.online(true).await?;
    a.hears("A available now, B online all along", 8).await?;
    b.hears("A available", 1).await?;
    b.typing(Activity::Typing).await?;
    a.hears("B types, A available", 5).await?;
    b.typing(Activity::Cancel).await?;
    pause(3).await;

    a.accounts.set_hidden(true);
    a.accounts.tell_hidden().await;
    b.hears("A's app hidden", 8).await?;
    b.typing(Activity::Typing).await?;
    a.hears("B types, A hidden", 5).await?;
    b.typing(Activity::Cancel).await?;
    b.online(false).await?;
    a.hears("B went offline, A hidden", 6).await?;
    a.accounts.set_hidden(false);
    a.accounts.tell_hidden().await;
    a.hears("A's app shown again, B offline since", 8).await?;
    b.online(true).await?;
    a.hears("B back online", 6).await?;
    b.accounts.updates(b.name, true).await?;

    // The connection drops and comes back while the app shows.
    a.accounts
        .drop_connections(a.name)
        .await
        .map_err(String::from)?;
    b.hears("A dropped and connected again", 20).await?;
    a.hears("after connecting again", 2).await?;
    b.typing(Activity::Typing).await?;
    a.hears("B types after A connected again", 5).await?;
    b.typing(Activity::Cancel).await
}

async fn settings(a: &Side) -> Result<()> {
    a.connect().await?;
    pause(3).await;
    println!("{}", a.accounts.stored_push_address(a.name).await?);
    Ok(())
}

async fn push(a: &Side, b: &Side, seconds: u64, kinds: &[String]) -> Result<()> {
    let text = |error: crm_chat_webpush::Error| error.text().to_owned();
    a.connect().await?;
    let key = match std::env::var_os("CRM_CHAT_SERVER_KEY") {
        Some(_) => Some(a.accounts.push_server_key(a.name).await?),
        None => None,
    };
    let receiver = Receiver::connect().await.map_err(text)?;
    let channel = receiver.register_for(key.as_deref()).await.map_err(text)?;
    let keys = Keys::generate().map_err(text)?;
    let address = WebPushAddress {
        endpoint: channel.endpoint.clone(),
        p256dh: keys.p256dh(),
        auth: keys.auth(),
    };
    a.accounts
        .set_push_address(a.name, Some(address.into()))
        .await?;
    pause(3).await;
    println!("{}", a.accounts.stored_push_address(a.name).await?);
    a.online(false).await?;
    pause(3).await;
    a.accounts.close().await;
    println!("A disconnected");
    b.connect().await?;
    pause(10).await;
    let start = Instant::now();
    for kind in kinds {
        let sent = match kind.as_str() {
            "voice" | "video" => {
                let (kind, name) = match kind.as_str() {
                    "voice" => ("voice", "voice.ogg"),
                    _ => ("video", "video.mp4"),
                };
                let bytes = std::fs::read(home().join("../samples").join(name))
                    .map_err(|error| error.to_string())?;
                let upload = serde_json::json!({
                    "kind": kind,
                    "name": name,
                    "data": base64::engine::general_purpose::STANDARD.encode(bytes),
                });
                let upload = serde_json::from_value(upload).map_err(|error| error.to_string())?;
                b.accounts.send_media(b.name, &b.chat, upload).await
            }
            text => {
                b.accounts
                    .send_message(b.name, &b.chat, &format!("push check {text}"), None)
                    .await
            }
        };
        sent?;
        println!("B sent {kind} at +{:.1} s", start.elapsed().as_secs_f32());
        pause(6).await;
    }
    let limit = Duration::from_secs(seconds);
    let mut came = 0;
    while let Some(left) = limit.checked_sub(start.elapsed()) {
        let Some(push) = receiver.next(left).await else {
            break;
        };
        came += 1;
        let what = match decrypt(&push.sealed(), &keys) {
            // The shape only: a push may name a chat.
            Ok(bytes) => match serde_json::from_slice::<Value>(&bytes) {
                Ok(Value::Object(fields)) => {
                    format!("JSON with {:?}", fields.keys().collect::<Vec<_>>())
                }
                _ => format!("{} bytes, not a JSON object", bytes.len()),
            },
            Err(error) => format!("does not decrypt: {}", error.text()),
        };
        println!(
            "push {came} at +{:.1} s ({}): {what}",
            start.elapsed().as_secs_f32(),
            push.encoding()
        );
        // What else comes with it, then done.
        if start.elapsed() + Duration::from_secs(20) < limit && came >= kinds.len() {
            break;
        }
    }
    println!("{came} pushes in {:.0} s", start.elapsed().as_secs_f32());
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    env_logger::init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (a, b) = (Side::new("a")?, Side::new("b")?);
    let done = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["presence"] => presence(&a, &b).await,
        ["settings"] => settings(&a).await,
        ["push", seconds, ..] => {
            let seconds = seconds.parse().map_err(|_| "SECONDS is a number")?;
            let kinds = match &args[2..] {
                [] => vec!["text".to_owned()],
                kinds => kinds.to_vec(),
            };
            push(&a, &b, seconds, &kinds).await
        }
        _ => Err("push_check presence | settings | push SECONDS [KIND…]".to_owned()),
    };
    a.close().await;
    b.close().await;
    done
}
