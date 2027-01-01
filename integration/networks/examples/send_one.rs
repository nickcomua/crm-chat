//! One message from a test account, for a push check on a phone:
//!
//! ```text
//! cargo run -p crm-chat-integration-networks --example send_one -- NETWORK ACCOUNT chats
//! cargo run -p crm-chat-integration-networks --example send_one -- NETWORK ACCOUNT media CHAT_ID
//! cargo run -p crm-chat-integration-networks --example send_one -- NETWORK ACCOUNT send CHAT_ID TEXT…
//! ```
//!
//! The account is `$CRM_CHAT_TEST_ACCOUNTS/NETWORK/ACCOUNT` (default
//! `~/.local/share/crm-chat-dev`). `chats` lists the private chats' ids
//! and titles; `media` says which files the chat's newest messages have;
//! `scheduled` lists what waits in the chat to be sent later, `unschedule` deletes it;
//! `bio` is the account's own bio or a chat's, and `set-bio` writes the own one;
//! `send` sends one text and waits a little for it to leave.

use std::path::PathBuf;
use std::time::Duration;

use anyhow::{anyhow, Result};
use crm_chat_core::SendOptions;

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [network, account, command, rest @ ..] = args.as_slice() else {
        return Err(anyhow!(
            "NETWORK ACCOUNT (chats | media CHAT_ID | scheduled CHAT_ID | unschedule CHAT_ID | bio [CHAT_ID] | set-bio TEXT | send CHAT_ID TEXT…)"
        ));
    };
    let root = std::env::var_os("CRM_CHAT_TEST_ACCOUNTS")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").expect("HOME")).join(".local/share/crm-chat-dev")
        });
    let entry = crm_chat_integration_networks::registry::registry()
        .into_iter()
        .find(|entry| entry.name == network)
        .ok_or_else(|| anyhow!("no network {network}"))?;
    let net = (entry.open)(root.join(network).join(account)).await?;
    let accounts = net.restore().await?;
    let id = accounts
        .first()
        .map(|account| account.id.clone())
        .ok_or_else(|| anyhow!("no account in {network}/{account}"))?;
    for _ in 0..30 {
        if format!("{:?}", net.connection(&id).await?).contains("Ready") {
            break;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    match (command.as_str(), rest) {
        ("chats", _) => {
            for chat in net.chat_previews(&id).await? {
                println!("{}\t{:?}\t{}", chat.id, chat.kind, chat.title);
            }
        }
        // What waits in the chat to be sent later.
        ("scheduled", [chat]) => {
            let scheduling = net.scheduling().ok_or_else(|| anyhow!("no scheduled"))?;
            for message in scheduling.scheduled_messages(&id, chat).await? {
                println!(
                    "{}\t{:?}\t{:?}\t{}",
                    message.date, message.scheduled, message.sending, message.text
                );
            }
        }
        // Takes back what a broken-off run left waiting there.
        ("unschedule", [chat]) => {
            let scheduling = net.scheduling().ok_or_else(|| anyhow!("no scheduled"))?;
            let deletes = net.deletes().ok_or_else(|| anyhow!("no deleting"))?;
            for message in scheduling.scheduled_messages(&id, chat).await? {
                deletes
                    .delete_messages(&id, chat, std::slice::from_ref(&message.id), true)
                    .await?;
                println!("deleted: {}", message.text);
            }
        }
        // The chat's newest messages that contain `WORD`, one line each.
        ("grep", [chat, word]) => {
            for message in net.messages(&id, chat, None).await? {
                if message.text.contains(word.as_str()) {
                    println!("{}\t{}", message.date, message.text.replace('\n', " | "));
                }
            }
        }
        ("media", [chat]) => {
            for message in net.messages(&id, chat, None).await? {
                let Some(media) = &message.media else {
                    continue;
                };
                println!(
                    "{}\t{}\t{:?}\t{}\t{} bytes\t{} s\t{}",
                    message.date,
                    if message.outgoing { "sent" } else { "received" },
                    media.kind,
                    media.mime,
                    media.size,
                    media.duration,
                    media.name,
                );
            }
        }
        // What the account says about itself, or a chat's bio or description.
        ("bio", []) => {
            let bio = net.bio().ok_or_else(|| anyhow!("no ownBio"))?;
            println!("{:?}", bio.own_bio_now(&id).await?.text);
        }
        ("bio", [chat]) => {
            let own = match net.profiles() {
                Some(profiles) => profiles.chat_profile(&id, chat).await?.bio,
                None => String::new(),
            };
            let person = match net.people() {
                Some(people) if own.is_empty() => people.person_of_chat(&id, chat).await?,
                _ => None,
            };
            println!("{:?}", person.map_or(own, |person| person.bio));
        }
        ("set-bio", [text]) => {
            let bio = net.bio().ok_or_else(|| anyhow!("no ownBio"))?;
            println!("{:?}", bio.set_own_bio(&id, text).await?.text);
        }
        ("send", [chat, text @ ..]) if !text.is_empty() => {
            let sent = net
                .send_message(&id, chat, &text.join(" "), None, &SendOptions::default())
                .await?;
            println!("sent {}", sent.id);
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
        _ => {
            return Err(anyhow!(
                "chats | media CHAT_ID | bio [CHAT_ID] | set-bio TEXT | send CHAT_ID TEXT…"
            ))
        }
    }
    net.close().await;
    Ok(())
}
