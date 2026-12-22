//! The videos of a public channel's posts, read and never joined: what
//! Telegram says of each (kind, MIME, size, length) and where the downloaded
//! file is, for `ffprobe` and for a look at its boxes (`moov` before or after
//! `mdat`).
//!
//! ```text
//! cargo run --example channel_video -- https://t.me/telegram 3 60
//! ```
//!
//! The channel, how many videos (default 3), and how many MiB one may have at
//! most (default 60). Uses Telegram test account A; take
//! `live-telegram.lock` first; needs `TG_ID` and `TG_HASH`. Prints nothing a
//! post says.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::time::Instant;

use anyhow::{bail, Context, Result};
use crm_chat_core::{LinkTarget, MediaKind};
use crm_chat_integration_networks::config::{self, Config};
use crm_chat_integration_networks::registry;
use crm_chat_integration_networks::world::{ready, CONNECT};
use crm_chat_network::Network as _;

/// Pages of history looked through for videos.
const PAGES: usize = 12;

/// The top-level boxes of an MP4 file, in order, with their sizes.
fn boxes(path: &str) -> Result<Vec<(String, u64)>> {
    let mut file = File::open(path)?;
    let end = file.metadata()?.len();
    let mut at = 0;
    let mut found = Vec::new();
    while at + 8 <= end && found.len() < 32 {
        file.seek(SeekFrom::Start(at))?;
        let mut head = [0u8; 16];
        file.read_exact(&mut head[..8])?;
        let name = String::from_utf8_lossy(&head[4..8]).into_owned();
        let size = match u32::from_be_bytes([head[0], head[1], head[2], head[3]]) {
            0 => end - at,
            1 => {
                file.read_exact(&mut head[8..])?;
                u64::from_be_bytes(head[8..].try_into()?)
            }
            n => u64::from(n),
        };
        if size < 8 {
            bail!("a box {name:?} of {size} bytes at {at}");
        }
        found.push((name, size));
        at += size;
    }
    Ok(found)
}

#[tokio::main]
async fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let link = args.next().context("which channel: https://t.me/<name>")?;
    let wanted: usize = args.next().map_or(Ok(3), |n| n.parse())?;
    let most: i64 = args.next().map_or(Ok(60), |n| n.parse())? * 1024 * 1024;
    let root = config::default_root().join("telegram");
    let config = Config::load(&root)?;
    let network = registry::telegram_network(&root.join(&config.accounts.a))?;
    let accounts = network.restore().await?;
    let id = match config.account_ids.get("a") {
        Some(id) => id.clone(),
        None => accounts.first().context("no account")?.id.clone(),
    };
    ready(network.as_ref(), &id, CONNECT).await;
    let joining = network.joining().context("no join")?;
    let chat = match joining.open_link(&id, &link).await? {
        LinkTarget::Chat { chat, .. } | LinkTarget::Message { chat, .. } => chat,
        _ => bail!("the link opens no channel"),
    };
    let mut before: Option<String> = None;
    let mut seen = 0;
    'pages: for _ in 0..PAGES {
        let page = network.messages(&id, &chat.id, before.as_deref()).await?;
        let Some(oldest) = page.first() else { break };
        before = Some(oldest.id.clone());
        for message in page.iter().rev() {
            let Some(media) = &message.media else {
                continue;
            };
            if !matches!(media.kind, MediaKind::Video | MediaKind::Animation) {
                continue;
            }
            println!(
                "post {}: {:?} {} {} bytes, {} s, {}x{}, name {:?}, thumb {}",
                message.id,
                media.kind,
                media.mime,
                media.size,
                media.duration,
                media.width,
                media.height,
                media.name,
                media.thumb_file_id.is_some(),
            );
            if media.size > most {
                println!("  larger than asked for: not downloaded");
                continue;
            }
            let begun = Instant::now();
            match network.file_path(&id, media.file_id).await {
                Ok(path) => {
                    println!(
                        "  downloaded in {:.1} s: {path}",
                        begun.elapsed().as_secs_f32()
                    );
                    println!("  boxes: {:?}", boxes(&path));
                }
                Err(error) => println!("  not downloaded: {error}"),
            }
            seen += 1;
            if seen >= wanted {
                break 'pages;
            }
        }
    }
    println!("{seen} videos looked at");
    network.close().await;
    Ok(())
}
