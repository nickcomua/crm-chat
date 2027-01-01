//! A few messages from Telegram to one careful network, at a person's pace:
//! A sends a sample to its own Saved Messages, sends it on
//! (`crm_chat_share`) to B on the other network, and B's side there is read.
//!
//! For Discord, Messenger and Instagram, whose bot detection ends sessions:
//! only A and B are opened, never a second session, and the first thing that
//! goes wrong ends the run. Name only the sends that are needed:
//! `… --example small -- discord photo,song,poll,sticker,own-forward`, with
//! both networks' `live-*.lock`s taken. The kinds: photo, song, poll, sticker,
//! gif, file, own-forward (the last message sent, within the network), and look
//! (sends nothing: B's last four messages).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, bail, ensure, Context, Result};
use crm_chat_core::{Connection, MediaKind, Message, NewPoll};
use crm_chat_integration_networks::config::{self, Config};
use crm_chat_integration_networks::registry;
use crm_chat_integration_networks::world::{ready, CONNECT};
use crm_chat_network::peer::{AccountPeer, Conversation, Peer, PeerMedia};
use crm_chat_network::Network;
use serde_json::json;
use sha2::{Digest, Sha256};

/// How long a message may take to arrive, and how often it is looked for.
const ARRIVAL: Duration = Duration::from_secs(60);
const LOOK: Duration = Duration::from_secs(5);
/// Between two messages.
const PAUSE: Duration = Duration::from_secs(30);

/// One account and its chat with the other.
struct Side {
    name: String,
    network: Arc<dyn Network>,
    id: String,
    chat: String,
}

impl Side {
    async fn is_ready(&self) -> Result<()> {
        let state = self.network.connection(&self.id).await?;
        ensure!(
            state == Connection::Ready,
            "{} is {state:?}, not connected",
            self.name
        );
        Ok(())
    }

    fn at(&self) -> serde_json::Value {
        json!({"network": self.network.network(), "account": self.id, "chat": self.chat})
    }

    async fn ids(&self) -> Result<Vec<String>> {
        let lines = self.network.messages(&self.id, &self.chat, None).await?;
        Ok(lines.into_iter().map(|message| message.id).collect())
    }

    /// Waits for a message that is not among `before`, one with a file when
    /// `file`: Instagram has no captions, and a photo's words follow it as a
    /// message of their own.
    async fn next(&self, before: &[String], outgoing: bool, file: bool) -> Result<Message> {
        let end = tokio::time::Instant::now() + ARRIVAL;
        loop {
            let lines = self.network.messages(&self.id, &self.chat, None).await?;
            let found = lines.into_iter().rev().find(|message| {
                message.outgoing == outgoing
                    && message.sending.is_none()
                    && (!file || message.media.is_some())
                    && !before.contains(&message.id)
            });
            if let Some(message) = found {
                return Ok(message);
            }
            self.is_ready().await?;
            if tokio::time::Instant::now() > end {
                bail!("nothing arrived at {}", self.name);
            }
            tokio::time::sleep(LOOK).await;
        }
    }

    async fn digest(&self, message: &Message) -> Result<Vec<u8>> {
        let media = message.media.as_ref().context("no media")?;
        let path = self.network.file_path(&self.id, media.file_id).await?;
        Ok(Sha256::digest(std::fs::read(path)?).to_vec())
    }
}

struct Hub {
    networks: [Arc<dyn Network>; 2],
    stickers: PathBuf,
}

impl crm_chat_share::Hub for Hub {
    fn network(&self, name: &str) -> crm_chat_network::Result<Arc<dyn Network>> {
        self.networks
            .iter()
            .find(|network| network.network().as_str() == name)
            .cloned()
            .ok_or_else(|| crm_chat_network::Error::new("not in this run"))
    }

    fn stickers(&self) -> crm_chat_network::Result<PathBuf> {
        Ok(self.stickers.clone())
    }
}

async fn open(name: &str, network: &str, b: bool) -> Result<(Side, Config)> {
    let root = config::default_root();
    let dir = root.join(network);
    let config = Config::load(&dir)?;
    let entry = registry::pick(network, &root)?.pop().context("a network")?;
    let account = if b {
        &config.accounts.b
    } else {
        &config.accounts.a
    };
    let opened = (entry.open)(dir.join(account)).await?;
    let kind = config.kinds(opened.dialog_kinds())?[0];
    let direct = config.direct(kind).context("their chat")?;
    let chat = if b { &direct.b } else { &direct.a }.clone();
    let accounts = opened.restore().await?;
    let role = if b { "b" } else { "a" };
    let id = match config.account_ids.get(role) {
        Some(id) => id.clone(),
        None => accounts.first().context("no account")?.id.clone(),
    };
    ready(opened.as_ref(), &id, CONNECT).await;
    let side = Side {
        name: name.to_owned(),
        network: opened,
        id,
        chat,
    };
    Ok((side, config))
}

fn sample(what: &str) -> Result<PeerMedia> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let (kind, name, bytes) = match what {
        "photo" => (
            MediaKind::Photo,
            "photo.png",
            std::fs::read(root.join("desktop/icons/256x256.png"))?,
        ),
        "song" => (
            MediaKind::Audio,
            "Mock - Mock tune.mp3",
            std::fs::read(root.join("crates/mock-network/samples/music.mp3"))?,
        ),
        "gif" => (
            MediaKind::Animation,
            "gif.mp4",
            std::fs::read(config::default_root().join("samples/gif.mp4"))?,
        ),
        "file" => (MediaKind::Document, "note.txt", b"a file\n".to_vec()),
        other => bail!("no sample called {other:?}"),
    };
    let caption = if what == "photo" { "a caption" } else { "" };
    Ok(PeerMedia {
        kind,
        name: name.into(),
        bytes,
        caption: caption.into(),
        duration: 0,
    })
}

/// Puts the sample in A's Saved Messages on Telegram and hands it back.
async fn saved(hub: &Hub, from: &Side, pack: &str, what: &str) -> Result<Message> {
    let before = from.ids().await?;
    match what {
        "poll" => {
            let poll = NewPoll {
                question: "Tea?".into(),
                options: vec!["Yes".into(), "No".into()],
                ..NewPoll::default()
            };
            let polls = from.network.polls().context("no polls")?;
            polls
                .send_poll(&from.id, &from.chat, &poll, &Default::default())
                .await?;
        }
        "sticker" => {
            let stickers = from.network.stickers().context("no stickers")?;
            let pack = stickers.sticker_pack_named(&from.id, pack).await?;
            let sticker = pack.stickers.first().context("an empty pack")?;
            let args = json!({"to": from.at(), "from": from.at(), "sticker": sticker});
            crm_chat_share::run(hub, "sticker_send", args, 1).await?;
        }
        _ => {
            AccountPeer::new("A", from.network.clone(), from.id.clone())
                .with_direct(from.chat.clone())
                .send_media(&Conversation::Direct, sample(what)?)
                .await?;
        }
    }
    from.next(&before, true, what != "poll").await
}

/// Sends one thing on and says how it arrived.
async fn one(
    hub: &Hub,
    from: &Side,
    (a, b): (&Side, &Side),
    pack: &str,
    what: &str,
    last: &mut Option<Message>,
) -> Result<String> {
    if what == "look" {
        let lines = b.network.messages(&b.id, &b.chat, None).await?;
        let last = lines.iter().rev().take(4).map(|message| {
            let kind = message.media.as_ref().map(|media| media.kind);
            let side = if message.outgoing { "B" } else { "A" };
            format!("{side}: {kind:?} {:?} at {}", message.text, message.date)
        });
        return Ok(last.collect::<Vec<_>>().join("; "));
    }
    // A forward within the network is of the photo sent before.
    let file = what != "poll";
    let (source, original) = if what == "own-forward" {
        (a, last.clone().context("nothing was sent before")?)
    } else {
        (from, saved(hub, from, pack, what).await?)
    };
    a.is_ready().await?;
    b.is_ready().await?;
    let before = b.ids().await?;
    let mine = a.ids().await?;
    let args = json!({"job": what, "from": source.at(), "to": a.at(), "messages": [original]});
    let answer = crm_chat_share::run(hub, "forward_across", args, 2).await?;
    let failures = answer["failed"].as_array().map_or(0, Vec::len);
    ensure!(failures == 0, "refused: {}", answer["failed"]);
    let got = b.next(&before, false, file).await?;
    *last = Some(a.next(&mine, true, file).await?);
    if what == "own-forward" {
        ensure!(got.forward.is_some(), "it is not marked forwarded");
        return Ok("marked forwarded".into());
    }
    if let Some(poll) = &got.poll {
        return Ok(format!("a poll: {}", poll.question));
    }
    let Some(media) = &got.media else {
        ensure!(what == "poll" && got.text.contains("Tea?"), "no file came");
        return Ok("in words".into());
    };
    let same = source.digest(&original).await? == b.digest(&got).await?;
    Ok(format!(
        "as {:?} {:?} {} {}x{}, caption {:?}, {}",
        media.kind,
        media.name,
        media.mime,
        media.width,
        media.height,
        media.caption,
        if same { "same bytes" } else { "other bytes" }
    ))
}

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [network, whats] = args.as_slice() else {
        return Err(anyhow!("name a network and what to send"));
    };
    ensure!(
        ["discord", "messenger", "instagram"].contains(&network.as_str()),
        "this is for Discord, Messenger and Instagram"
    );
    let (mut from, telegram) = open("A on Telegram", "telegram", false).await?;
    // B's chat with A is named by A's user id: A's Saved Messages.
    let direct = telegram.direct(crm_chat_network::DialogKind::Plain);
    let own = &direct.context("their chat")?.b;
    let user = own.rsplit(':').next().context("A's user id")?;
    from.chat = format!("{}:{user}", from.id);
    from.is_ready().await?;
    let (a, _) = open("A", network, false).await?;
    let (b, _) = open("B", network, true).await?;
    let kept = std::env::temp_dir().join(format!("crm-chat-small-{}", std::process::id()));
    let hub = Hub {
        networks: [from.network.clone(), a.network.clone()],
        stickers: kept.clone(),
    };
    let pack = telegram.alias("Test pack");
    let mut last = None;
    let mut result = async {
        a.is_ready().await?;
        b.is_ready().await
    }
    .await;
    if result.is_ok() {
        for what in whats.split(',') {
            tokio::time::sleep(PAUSE).await;
            match one(&hub, &from, (&a, &b), &pack, what, &mut last).await {
                Ok(said) => println!("ok    {network}: {what}: {said}"),
                Err(error) => {
                    result = Err(error.context(format!("{network}: {what}")));
                    break;
                }
            }
        }
    }
    for side in [&a, &b] {
        let state = side.network.connection(&side.id).await;
        println!("{} ends {state:?}", side.name);
    }
    for side in [&a, &b, &from] {
        side.network.close().await;
    }
    let _ = std::fs::remove_dir_all(kept);
    result
}
