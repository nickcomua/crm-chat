//! Forwarding and stickers between two real networks, both ways: B writes to
//! A on one, A sends it on (`crm_chat_share`) to B on the other, and B's side
//! there is read. Only the test accounts' own chat is used
//! (`network-half.json`).
//!
//! Needs both networks' locks (`docs/plans/forward-and-stickers.md`):
//! `cargo run --release -p crm-chat-integration-networks --example across --
//! telegram whatsapp`, under `secretspec` for Telegram's application.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use crm_chat_core::{MediaKind, Message};
use crm_chat_integration_networks::world::{peer, ready, Run, CONNECT};
use crm_chat_integration_networks::{config, registry, run};
use crm_chat_network::peer::{Conversation, Peer, PeerMedia};
use crm_chat_network::Network;
use serde_json::json;
use sha2::{Digest, Sha256};

/// How long a message may take to arrive.
const ARRIVAL: Duration = Duration::from_secs(60);
/// Between two messages: no burst from a test account.
const PAUSE: Duration = Duration::from_secs(2);

struct Hub {
    runs: [Arc<Run>; 2],
    stickers: PathBuf,
}

impl crm_chat_share::Hub for Hub {
    fn network(&self, name: &str) -> crm_chat_network::Result<Arc<dyn Network>> {
        self.runs
            .iter()
            .find(|run| run.network == name)
            .map(|run| run.a.clone())
            .ok_or_else(|| crm_chat_network::Error::new("not in this run"))
    }

    fn stickers(&self) -> crm_chat_network::Result<PathBuf> {
        Ok(self.stickers.clone())
    }
}

/// Reads a chat until `found` finds the message there.
async fn arrives(
    network: &dyn Network,
    account: &str,
    chat: &str,
    found: impl Fn(&Message) -> bool,
) -> Result<Message> {
    let end = tokio::time::Instant::now() + ARRIVAL;
    loop {
        let lines = network.messages(account, chat, None).await?;
        if let Some(message) = lines.into_iter().rev().find(|message| found(message)) {
            return Ok(message);
        }
        if tokio::time::Instant::now() > end {
            return Err(anyhow!("did not arrive"));
        }
        tokio::time::sleep(PAUSE).await;
    }
}

async fn digest(network: &dyn Network, account: &str, message: &Message) -> Result<Vec<u8>> {
    let media = message.media.as_ref().context("no media")?;
    let path = network.file_path(account, media.file_id).await?;
    Ok(Sha256::digest(std::fs::read(path)?).to_vec())
}

fn is_new(message: &Message, before: &[String]) -> bool {
    !message.outgoing && message.sending.is_none() && !before.contains(&message.id)
}

async fn ids(network: &dyn Network, account: &str, chat: &str) -> Result<Vec<String>> {
    let lines = network.messages(account, chat, None).await?;
    Ok(lines.into_iter().map(|message| message.id).collect())
}

/// What B sends, and what its kind may arrive as.
type Sample = (PeerMedia, Vec<MediaKind>);

fn samples(run: &Run) -> Result<Vec<Sample>> {
    let own = |name: &str| std::fs::read(run.samples.join(name));
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let made = |name: &str| std::fs::read(repository.join(name));
    let media = |kind, name: &str, bytes, caption: &str, duration| PeerMedia {
        kind,
        name: name.to_owned(),
        bytes,
        caption: caption.to_owned(),
        duration,
    };
    use MediaKind::*;
    Ok(vec![
        (
            media(
                Photo,
                "photo.jpg",
                made("crates/mock-network/samples/photo.jpg")?,
                "a caption",
                0,
            ),
            vec![Photo],
        ),
        (
            media(Video, "video.mp4", own("video.mp4")?, "", 0),
            vec![Video],
        ),
        (
            media(Voice, "voice.ogg", own("voice.ogg")?, "", 2),
            vec![Voice],
        ),
        (
            media(Document, "note.txt", b"a file\n".to_vec(), "", 0),
            vec![Document],
        ),
        (
            media(
                Sticker,
                "moving.webp",
                made("crates/stickers/tests/samples/moving.webp")?,
                "",
                0,
            ),
            vec![Sticker],
        ),
    ])
}

async fn way(hub: &Hub, from: &Run, to: &Run) -> Result<usize> {
    let mut failed = 0;
    let b_from = peer("b", &from.b, &from.config.mention);
    let there = to.b.direct.clone().context("B's chat")?;
    let place =
        |run: &Run| json!({"network": run.network, "account": run.a_id, "chat": run.a_direct});
    let title = |what: &str| format!("{} -> {}: {what}", from.network, to.network);

    let mut items: Vec<(String, Option<Sample>)> = vec![("text".into(), None)];
    for sample in samples(from)? {
        items.push((format!("{:?}", sample.0.kind), Some(sample)));
    }
    for (name, media) in items {
        let result: Result<String> = async {
            let before = ids(from.a.as_ref(), &from.a_id, &from.a_direct).await?;
            let nonce = format!("carried {} {name}", from.nonce);
            match &media {
                Some((media, _)) => {
                    let media = PeerMedia {
                        kind: media.kind,
                        name: media.name.clone(),
                        bytes: media.bytes.clone(),
                        caption: media.caption.clone(),
                        duration: media.duration,
                    };
                    b_from.send_media(&Conversation::Direct, media).await?
                }
                None => b_from.send(&Conversation::Direct, &nonce).await?,
            };
            let original = arrives(from.a.as_ref(), &from.a_id, &from.a_direct, |message| {
                is_new(message, &before)
                    && message.media.as_ref().map(|m| m.kind) == media.as_ref().map(|m| m.0.kind)
            })
            .await
            .context("B's message at A")?;
            let before = ids(to.b.network.as_ref(), &to.b.id, &there).await?;
            let answer = crm_chat_share::run(
                hub,
                "forward_across",
                json!({"job": name, "from": place(from), "to": place(to), "messages": [original]}),
                1,
            )
            .await?;
            let failures = answer["failed"].as_array().map_or(0, Vec::len);
            anyhow::ensure!(failures == 0, "refused: {}", answer["failed"]);
            let got = arrives(to.b.network.as_ref(), &to.b.id, &there, |message| {
                is_new(message, &before)
            })
            .await
            .context("at B on the other network")?;
            let Some((_, kinds)) = &media else {
                anyhow::ensure!(got.text == nonce, "another text arrived");
                return Ok("same text".into());
            };
            let shown = got.media.as_ref().context("arrived without its file")?;
            anyhow::ensure!(kinds.contains(&shown.kind), "arrived as {:?}", shown.kind);
            anyhow::ensure!(
                original.media.as_ref().map(|m| &m.caption) == Some(&shown.caption),
                "another caption"
            );
            let same = digest(from.a.as_ref(), &from.a_id, &original).await?
                == digest(to.b.network.as_ref(), &to.b.id, &got).await?;
            Ok(format!(
                "as {:?} {}x{} {}, {}",
                shown.kind,
                shown.width,
                shown.height,
                shown.mime,
                if same { "same bytes" } else { "other bytes" }
            ))
        }
        .await;
        match result {
            Ok(said) => println!("ok    {}: {said}", title(&name)),
            Err(error) => {
                failed += 1;
                println!("FAIL  {}: {error:#}", title(&name));
            }
        }
        tokio::time::sleep(PAUSE).await;
    }

    // A sticker of this network's own pack, straight to the other network.
    let pack = from.config.aliases.get("Test pack").cloned();
    if let (Some(stickers), Some(pack)) = (from.a.stickers(), pack) {
        let result: Result<String> = async {
            let found = stickers.sticker_pack_named(&from.a_id, &pack).await?;
            let sticker = found.stickers.first().context("an empty pack")?;
            let before = ids(to.b.network.as_ref(), &to.b.id, &there).await?;
            crm_chat_share::run(
                hub,
                "sticker_send",
                json!({"to": place(to), "from": place(from), "sticker": sticker}),
                2,
            )
            .await?;
            let got = arrives(to.b.network.as_ref(), &to.b.id, &there, |m| {
                is_new(m, &before)
            })
            .await?;
            let shown = got.media.context("arrived without its file")?;
            anyhow::ensure!(
                shown.kind == MediaKind::Sticker,
                "arrived as {:?}",
                shown.kind
            );
            Ok(format!("{} as {}", sticker.mime, shown.mime))
        }
        .await;
        match result {
            Ok(said) => println!("ok    {}: {said}", title("a pack's sticker")),
            Err(error) => {
                failed += 1;
                println!("FAIL  {}: {error:#}", title("a pack's sticker"));
            }
        }
    }
    Ok(failed)
}

#[tokio::main]
async fn main() -> Result<()> {
    let names: Vec<String> = std::env::args().skip(1).collect();
    let [first, second] = names.as_slice() else {
        return Err(anyhow!("name two networks"));
    };
    let root = config::default_root();
    let mut runs = Vec::new();
    for name in [first, second] {
        let entry = registry::pick(name, &root)?.pop().context("a network")?;
        let run = run::prepare(&entry, &root)
            .await?
            .into_iter()
            .next()
            .context("no run")?;
        for (network, id) in [(&run.a, &run.a_id), (&run.b.network, &run.b.id)] {
            network.restore().await?;
            ready(network.as_ref(), id, CONNECT).await;
        }
        runs.push(run);
    }
    let kept = std::env::temp_dir().join(format!("crm-chat-across-{}", std::process::id()));
    let [first, second] = <[Arc<Run>; 2]>::try_from(runs).map_err(|_| anyhow!("two runs"))?;
    let hub = Hub {
        runs: [first.clone(), second.clone()],
        stickers: kept.clone(),
    };
    let failed = way(&hub, &first, &second).await? + way(&hub, &second, &first).await?;
    for run in [&first, &second] {
        run.a.close().await;
        run.b.network.close().await;
    }
    let _ = std::fs::remove_dir_all(kept);
    anyhow::ensure!(failed == 0, "{failed} failed");
    Ok(())
}
