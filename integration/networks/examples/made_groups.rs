//! Groups and channels that runs made and A still lists, by the runs' own tag
//! in the title ("… (crm-chat ab3cd)"); no other chat is named or touched:
//!
//! ```text
//! cargo run -p crm-chat-integration-networks --example made_groups -- NETWORK ACCOUNT (look | remove)
//! ```
//!
//! `look` says whether A is still in each. `remove` deletes one A may delete
//! for everyone, and leaves and takes off the list any other.

use std::time::Duration;

use anyhow::{anyhow, bail, ensure, Result};
use crm_chat_core::{ChatKind, ChatPreview};
use crm_chat_integration_networks::config::default_root;
use crm_chat_integration_networks::groups::is_made_title;
use crm_chat_integration_networks::world::{ready, CONNECT};
use crm_chat_network::Network;

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [network, account, what] = args.as_slice() else {
        bail!("NETWORK ACCOUNT (look | remove)");
    };
    let remove = match what.as_str() {
        "look" => false,
        "remove" => true,
        other => bail!("look or remove, not {other}"),
    };
    let entry = crm_chat_integration_networks::registry::registry()
        .into_iter()
        .find(|entry| entry.name == network)
        .ok_or_else(|| anyhow!("no network {network}"))?;
    let net = (entry.open)(default_root().join(network).join(account)).await?;
    let done = go(net.as_ref(), remove).await;
    net.close().await;
    done
}

/// The list comes in pieces: read until it stays as long.
async fn made(net: &dyn Network, id: &str) -> Result<Vec<ChatPreview>> {
    let mut rows = net.chat_previews(id).await?;
    loop {
        tokio::time::sleep(Duration::from_secs(3)).await;
        let again = net.chat_previews(id).await?;
        let same = again.len() == rows.len() && !again.is_empty();
        rows = again;
        if same {
            break;
        }
    }
    rows.retain(|row| {
        matches!(row.kind, ChatKind::Group | ChatKind::Channel) && is_made_title(&row.title)
    });
    Ok(rows)
}

/// Out of the group, and off the list.
async fn leave(net: &dyn Network, id: &str, chat: &str) -> Result<()> {
    net.delete_chats()
        .ok_or_else(|| anyhow!("the network has no deleteChat"))?
        .delete_chat(id, chat, false)
        .await?;
    Ok(())
}

async fn go(net: &dyn Network, remove: bool) -> Result<()> {
    let id = net
        .restore()
        .await?
        .first()
        .ok_or_else(|| anyhow!("no account"))?
        .id
        .clone();
    ready(net, &id, CONNECT).await;
    let rows = made(net, &id).await?;
    println!("{} made by a run", rows.len());
    for row in &rows {
        let member = match net.joining() {
            Some(joining) => joining.membership(&id, &row.id).await?.member,
            None => bail!("the network does not say who is in a group"),
        };
        println!(
            "{:?}: A is in it: {member}, may delete it for everyone: {}",
            row.title, row.can_delete_for_all
        );
        if !remove {
            continue;
        }
        match net.group_admin() {
            // Asked of the network: the row says "may not" of one's own channel
            // until the client has read all about it, and leaving that would
            // orphan it.
            Some(admin) if member && admin.deletes_groups() => {
                let deleted = admin.delete_group(&id, &row.id).await;
                let others = deleted
                    .as_ref()
                    .is_err_and(|error| error.to_string().contains("Only the group's owner"));
                if others {
                    leave(net, &id, &row.id).await?;
                } else {
                    deleted?;
                }
            }
            _ => leave(net, &id, &row.id).await?,
        }
    }
    if remove && !rows.is_empty() {
        tokio::time::sleep(Duration::from_secs(5)).await;
        let left = made(net, &id).await?.len();
        println!("still listed: {left}");
        ensure!(left == 0, "not all went");
    }
    Ok(())
}
