//! A chat muted and unmuted in an app that was only just opened, over and
//! over, on the test accounts (B is sent nothing):
//!
//! ```text
//! cargo run -p crm-chat-integration-networks --example telegram_unmute -- CHAT_OF_B TIMES
//! ```
//!
//! What Telegram says of a chat while a change of ours is on its way can be
//! from before the change: B's profile, opened between the two, says whether
//! the chat is muted. This prints when A's own row turned after the
//! unmute, and what A's second session says Telegram kept.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Result};
use crm_chat_core::Connection;
use crm_chat_network::Network;

async fn open(account: &str) -> Result<(Arc<dyn Network>, String)> {
    let root = std::env::var_os("CRM_CHAT_TEST_ACCOUNTS")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").expect("HOME")).join(".local/share/crm-chat-dev")
        });
    let entry = crm_chat_integration_networks::registry::registry()
        .into_iter()
        .find(|entry| entry.name == "telegram")
        .ok_or_else(|| anyhow!("no telegram"))?;
    let net = (entry.open)(root.join("telegram").join(account)).await?;
    let id = net
        .restore()
        .await?
        .first()
        .map(|account| account.id.clone())
        .ok_or_else(|| anyhow!("no account in {account}"))?;
    for _ in 0..600 {
        if net.connection(&id).await? == Connection::Ready {
            return Ok((net, id));
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    bail!("not connected")
}

async fn muted(net: &dyn Network, id: &str, peer: &str) -> Result<bool> {
    let chat = format!("{id}:{peer}");
    net.chat_previews(id)
        .await?
        .into_iter()
        .find(|row| row.id == chat)
        .map(|row| row.muted)
        .ok_or_else(|| anyhow!("no such chat"))
}

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [peer, times] = args.as_slice() else {
        bail!("CHAT_OF_B TIMES");
    };
    let (second, second_id) = open("a2").await?;
    let (mut here, mut there) = (0, 0);
    let times: usize = times.parse()?;
    for turn in 1..=times {
        let (a, id) = open("a").await?;
        let chat = format!("{id}:{peer}");
        let mute = a.mute().ok_or_else(|| anyhow!("no mute"))?;
        // Each turn begins a little later after the connection came.
        tokio::time::sleep(Duration::from_millis(150 * (turn as u64 % 4))).await;
        let began = Instant::now();
        mute.mute_for(&id, &chat, 60 * 60).await?;
        let set = began.elapsed().as_millis();
        // B's profile, asked for while the chat is muted: its answer says so
        // and may come once the chat is not.
        let profile = {
            let (a, id, chat) = (Arc::clone(&a), id.clone(), chat.clone());
            tokio::spawn(async move {
                if let Some(profiles) = a.profiles() {
                    let _ = profiles.chat_profile(&id, &chat).await;
                }
            })
        };
        tokio::time::sleep(Duration::from_millis(10 * (turn as u64 % 5))).await;
        mute.set_muted(&id, &chat, false).await?;
        let unset = began.elapsed().as_millis();
        let mut last = muted(&*a, &id, peer).await?;
        let mut turns = format!("{last}");
        while began.elapsed() < Duration::from_secs(4) {
            let now = muted(&*a, &id, peer).await?;
            if now != last {
                last = now;
                turns += &format!(" -> {now} at {} ms", began.elapsed().as_millis());
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let _ = profile.await;
        let kept = muted(&*second, &second_id, peer).await?;
        println!("{turn}: mute {set} ms, unmute {unset} ms; muted here {turns}; there {kept}");
        here += usize::from(last);
        there += usize::from(kept);
        if last || kept {
            // A change of its own, so Telegram hears of it.
            mute.set_muted(&id, &chat, true).await?;
            tokio::time::sleep(Duration::from_secs(1)).await;
            mute.set_muted(&id, &chat, false).await?;
            tokio::time::sleep(Duration::from_secs(1)).await;
            println!("   put right: muted here {}", muted(&*a, &id, peer).await?);
        }
        a.close().await;
    }
    println!("still muted after an unmute: {here} here, {there} at Telegram, of {times}");
    second.close().await;
    Ok(())
}
