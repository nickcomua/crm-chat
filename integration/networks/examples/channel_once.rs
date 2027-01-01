//! A public channel for one run: B makes it with one post, the channel
//! scenarios join, read and leave it, and it is deleted again. For a
//! network whose channels are all public, where none is to stay:
//!
//! ```text
//! cargo run -p crm-chat-integration-networks --example channel_once -- NETWORK make FILE
//! cargo run -p crm-chat-integration-networks --example channel_once -- NETWORK delete FILE
//! cargo run -p crm-chat-integration-networks --example channel_once -- NETWORK look FILE
//! ```
//!
//! `make` writes the channel into `FILE`, as `network-half.json` has it, at
//! once: a channel that is in the file is there to be deleted. `delete`
//! deletes it and looks for it on B and on A; `look` only looks for it on A.
//! It is made once; a network that says no is not asked again.

use std::time::Duration;

use anyhow::{anyhow, bail, ensure, Context as _, Result};
use crm_chat_core::{LinkTarget, SendOptions};
use crm_chat_integration_networks::config::{default_root, Config};
use crm_chat_integration_networks::text::Nonce;
use crm_chat_integration_networks::world::{ready, CONNECT};
use crm_chat_network::Network;
use serde_json::{json, Value};

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [network, command, file] = args.as_slice() else {
        bail!("NETWORK (make | delete) FILE");
    };
    let dir = default_root().join(network);
    let config = Config::load(&dir)?;
    let entry = crm_chat_integration_networks::registry::registry()
        .into_iter()
        .find(|entry| entry.name == network)
        .ok_or_else(|| anyhow!("no network {network}"))?;
    let b = (entry.open)(dir.join(&config.accounts.b)).await?;
    let done = match command.as_str() {
        "make" => make(b.as_ref(), file).await,
        "delete" => delete(b.as_ref(), file).await,
        "look" => Ok(()),
        other => Err(anyhow!("make, look or delete, not {other}")),
    };
    b.close().await;
    done?;
    if command != "make" {
        let channel = kept(file)?;
        let a = (entry.open)(dir.join(&config.accounts.a)).await?;
        let there = listed(a.as_ref(), &channel).await;
        let opens = opens(a.as_ref(), file).await;
        a.close().await;
        println!("in A's chat list: {}", there?);
        println!("its link still opens for A: {}", opens?);
    }
    Ok(())
}

async fn online(net: &dyn Network) -> Result<String> {
    let known = net.restore().await?;
    let id = known.first().ok_or_else(|| anyhow!("no account"))?;
    ready(net, &id.id, CONNECT).await;
    Ok(id.id.clone())
}

fn kept(file: &str) -> Result<String> {
    let kept: Value = serde_json::from_slice(&std::fs::read(file)?)?;
    let id = kept["channel"].as_str();
    Ok(id.context("no channel in the file")?.to_owned())
}

/// Whether the account has the channel; ids differ in the account's part.
async fn listed(net: &dyn Network, channel: &str) -> Result<bool> {
    let id = online(net).await?;
    tokio::time::sleep(Duration::from_secs(5)).await;
    let its = |chat: &str| chat.split_once(':').map(|(_, its)| its.to_owned());
    let rows = net.chat_previews(&id).await?;
    Ok(rows.iter().any(|row| its(&row.id) == its(channel)))
}

/// Whether the channel's link still leads somewhere.
async fn opens(net: &dyn Network, file: &str) -> Result<bool> {
    let kept: Value = serde_json::from_slice(&std::fs::read(file)?)?;
    let Some(link) = kept["links"]["Test channel"]["public"].as_str() else {
        bail!("no link in the file");
    };
    let id = online(net).await?;
    let joining = net.joining().ok_or_else(|| anyhow!("no join"))?;
    Ok(match joining.open_link(&id, link).await {
        Ok(LinkTarget::Notice { reason }) => {
            println!("A is told: {reason}");
            false
        }
        Ok(_) => true,
        Err(error) => {
            println!("A is told: {error}");
            false
        }
    })
}

fn write(file: &str, found: &Value) -> Result<()> {
    Ok(std::fs::write(file, serde_json::to_vec_pretty(found)?)?)
}

async fn make(b: &dyn Network, file: &str) -> Result<()> {
    ensure!(!std::path::Path::new(file).exists(), "{file} is there");
    let id = online(b).await?;
    let joining = b.joining().ok_or_else(|| anyhow!("no join"))?;
    let title = format!("Evening walk {}", Nonce::run());
    let made = joining.create_chat(&id, &title, "", true).await?;
    let mut found = json!({ "channel": made.id, "aliases": {"Test channel": title} });
    write(file, &found)?;
    println!("made {title:?}");
    let link = joining.invite_link(&id, &made.id).await?;
    found["links"]["Test channel"] = json!({"public": link, "invite": link});
    write(file, &found)?;
    let text = "The first walk";
    b.send_message(&id, &made.id, text, None, &SendOptions::default())
        .await?;
    println!("one post is in it");
    let Some(details) = b.details() else {
        println!("the network tells no post's link");
        return Ok(());
    };
    // A message just sent has its server id a moment later.
    for _ in 0..20 {
        tokio::time::sleep(Duration::from_secs(1)).await;
        let page = b.messages(&id, &made.id, None).await?;
        let Some(post) = page.iter().rev().find(|message| message.text == text) else {
            continue;
        };
        if let Ok(told) = details.message_details(&id, &made.id, &post.id).await {
            if !told.link.is_empty() {
                found["links"]["Test channel"]["post"] = json!(told.link);
                println!("the post has its link");
                return write(file, &found);
            }
        }
    }
    bail!("the post got no link")
}

async fn delete(b: &dyn Network, file: &str) -> Result<()> {
    let channel = kept(file)?;
    let id = online(b).await?;
    let groups = b.group_admin().ok_or_else(|| anyhow!("no groups"))?;
    groups.delete_group(&id, &channel).await?;
    println!("deleted");
    println!("in B's chat list: {}", listed(b, &channel).await?);
    Ok(())
}
