//! Keeps a test account open and says what comes in one private chat with
//! the other test account, for checks with a phone in somebody's hand:
//!
//! ```text
//! cargo run -p crm-chat-integration-networks --example keep_open -- NETWORK ACCOUNT CHAT_ID FILE
//! ```
//!
//! Each line written to `FILE` is sent as one text; `/stop` ends it. Nothing
//! is marked read and nothing is downloaded. Ids are not printed.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, Result};
use crm_chat_core::{ChatPreview, LiveEvent, SendOptions};
use crm_chat_integration_networks::{config::default_root, registry::registry, world};

/// The time of day, in UTC.
fn now() -> String {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    clock(since.map_or(0, |since| since.as_secs() as i64))
}

fn clock(at: i64) -> String {
    let day = at.rem_euclid(86_400);
    format!("{:02}:{:02}:{:02}", day / 3600, day / 60 % 60, day % 60)
}

fn say_row(row: &ChatPreview) {
    let read = match crm_chat_core::ReadMark::parse(&row.read_outbox) {
        crm_chat_core::ReadMark::Until(at) => format!("until {}", clock(at)),
        crm_chat_core::ReadMark::UpToId(_) => "up to a message".to_owned(),
        crm_chat_core::ReadMark::Unknown => "nothing known".to_owned(),
    };
    println!(
        "{} row: last {:?} of {}, receipt {:?}; the other side has read: {read}",
        now(),
        row.text,
        clock(i64::from(row.date)),
        row.receipt,
    );
}

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [network, account, chat, file] = args.as_slice() else {
        return Err(anyhow!("NETWORK ACCOUNT CHAT_ID FILE"));
    };
    let entry = registry()
        .into_iter()
        .find(|entry| entry.name == network)
        .ok_or_else(|| anyhow!("no network {network}"))?;
    let net = (entry.open)(default_root().join(network).join(account)).await?;
    let accounts = net.restore().await?;
    let id = accounts
        .first()
        .map(|account| account.id.clone())
        .ok_or_else(|| anyhow!("no account in {network}/{account}"))?;
    world::ready(net.as_ref(), &id, world::CONNECT).await;
    println!("{} connection {:?}", now(), net.connection(&id).await?);
    let rows = net.chat_previews(&id).await?;
    if let Some(row) = rows.iter().find(|row| row.id == *chat) {
        say_row(row);
    }
    let listening = tokio::spawn({
        let (net, id, chat) = (net.clone(), id.clone(), chat.clone());
        async move {
            let mut first = true;
            loop {
                let Ok(events) = net.updates(&id, first).await else {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    continue;
                };
                first = false;
                for event in events {
                    match event {
                        LiveEvent::Connection { state } => {
                            println!("{} connection {state:?}", now());
                        }
                        LiveEvent::Message { chat_id, message } if chat_id == chat => println!(
                            "{} {} of {}: {:?}",
                            now(),
                            if message.outgoing { "own" } else { "RECEIVED" },
                            clock(i64::from(message.date)),
                            message.text
                        ),
                        LiveEvent::Preview { preview } if preview.id == chat => say_row(&preview),
                        _ => {}
                    }
                }
            }
        }
    });
    let mut done = 0;
    'open: loop {
        tokio::time::sleep(Duration::from_millis(300)).await;
        let asked = std::fs::read_to_string(file).unwrap_or_default();
        // Whole lines only.
        let whole = asked.rfind('\n').map_or("", |end| &asked[..end]);
        for line in whole.lines().skip(done) {
            done += 1;
            if line == "/stop" {
                break 'open;
            }
            let sent = net
                .send_message(&id, chat, line, None, &SendOptions::default())
                .await;
            match sent {
                Ok(_) => println!("{} sent {line:?}", now()),
                Err(error) => println!("{} NOT sent: {error}", now()),
            }
        }
    }
    listening.abort();
    net.close().await;
    println!("{} closed", now());
    Ok(())
}
