//! One message from a test account, for a push check on a phone:
//!
//! ```text
//! cargo run -p crm-chat-integration-networks --example send_one -- NETWORK ACCOUNT chats
//! cargo run -p crm-chat-integration-networks --example send_one -- NETWORK ACCOUNT send CHAT_ID TEXT…
//! ```
//!
//! The account is `$CRM_CHAT_TEST_ACCOUNTS/NETWORK/ACCOUNT` (default
//! `~/.local/share/crm-chat-dev`). `chats` lists the private chats' ids
//! and titles; `send` sends one text and waits a little for it to leave.

use std::path::PathBuf;
use std::time::Duration;

use anyhow::{anyhow, Result};
use crm_chat_core::SendOptions;

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [network, account, command, rest @ ..] = args.as_slice() else {
        return Err(anyhow!("NETWORK ACCOUNT (chats | send CHAT_ID TEXT…)"));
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
        // The chat's newest messages that contain `WORD`, one line each.
        ("grep", [chat, word]) => {
            for message in net.messages(&id, chat, None).await? {
                if message.text.contains(word.as_str()) {
                    println!("{}\t{}", message.date, message.text.replace('\n', " | "));
                }
            }
        }
        ("send", [chat, text @ ..]) if !text.is_empty() => {
            let sent = net
                .send_message(&id, chat, &text.join(" "), None, &SendOptions::default())
                .await?;
            println!("sent {}", sent.id);
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
        _ => return Err(anyhow!("chats | send CHAT_ID TEXT…")),
    }
    net.close().await;
    Ok(())
}
