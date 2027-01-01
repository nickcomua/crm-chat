//! Two races between this client and Telegram, provoked over and over
//! between the test accounts A and B (B is sent nothing):
//!
//! ```text
//! cargo run -p crm-chat-integration-networks --example telegram_races -- CHAT_OF_B TIMES
//! ```
//!
//! - A chat muted and unmuted at once: Telegram may take the two changes in
//!   the other order. A's second session says what Telegram kept.
//! - A message scheduled right after the network came back, and the list of
//!   scheduled messages read at once: an answer from before the message
//!   takes it off this device's list again.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use crm_chat_core::{Connection, Schedule, SendOptions, Sending};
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
    ready(&*net, &id).await?;
    Ok((net, id))
}

async fn ready(net: &dyn Network, id: &str) -> Result<()> {
    for _ in 0..600 {
        if net.connection(id).await? == Connection::Ready {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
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
    let times: usize = times.parse()?;
    let (a, id) = open("a").await?;
    let (second, second_id) = open("a2").await?;
    let chat = format!("{id}:{peer}");

    let mute = a.mute().ok_or_else(|| anyhow!("no mute"))?;
    let mut wrong = 0;
    for _ in 0..times {
        mute.set_muted(&id, &chat, true).await?;
        mute.set_muted(&id, &chat, false).await?;
        tokio::time::sleep(Duration::from_secs(3)).await;
        wrong += usize::from(muted(&*second, &second_id, peer).await?);
    }
    // Left as it was: a change of its own, so Telegram hears of it.
    mute.set_muted(&id, &chat, true).await?;
    tokio::time::sleep(Duration::from_secs(2)).await;
    mute.set_muted(&id, &chat, false).await?;
    println!("muted at Telegram after an unmute: {wrong} of {times}");

    let scheduling = a.scheduling().ok_or_else(|| anyhow!("no scheduling"))?;
    let deletes = a.deletes().ok_or_else(|| anyhow!("no deleting"))?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_secs();
    let options = SendOptions {
        silent: false,
        schedule: Some(Schedule::At {
            date: i32::try_from(now)? + 6 * 60 * 60,
        }),
        ..SendOptions::default()
    };
    let mut lost = 0;
    for turn in 0..times {
        a.network_changed(&id).await?;
        tokio::time::sleep(Duration::from_millis(300)).await;
        ready(&*a, &id).await?;
        let text = format!("race {now} {turn}");
        a.send_message(&id, &chat, &text, None, &options).await?;
        for _ in 0..20 {
            scheduling.scheduled_messages(&id, &chat).await?;
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        tokio::time::sleep(Duration::from_secs(3)).await;
        let listed = scheduling.scheduled_messages(&id, &chat).await?;
        let found = listed
            .iter()
            .find(|message| message.text == text && message.sending != Some(Sending::Pending));
        lost += usize::from(found.is_none());
        for message in listed.iter().filter(|m| m.text.starts_with("race ")) {
            deletes
                .delete_messages(&id, &chat, std::slice::from_ref(&message.id), true)
                .await?;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    println!("scheduled messages missing from the list: {lost} of {times}");
    // What was missing is listed once the list is read from Telegram anew.
    a.network_changed(&id).await?;
    tokio::time::sleep(Duration::from_secs(3)).await;
    for _ in 0..2 {
        for message in scheduling.scheduled_messages(&id, &chat).await? {
            if message.text.starts_with("race ") {
                deletes
                    .delete_messages(&id, &chat, std::slice::from_ref(&message.id), true)
                    .await?;
            }
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    a.close().await;
    second.close().await;
    Ok(())
}
