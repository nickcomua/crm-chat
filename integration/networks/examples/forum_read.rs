//! What Telegram counts unread of a forum and of its topics as A reads them,
//! on the test accounts' own forum (B writes six short messages there):
//!
//! ```text
//! cargo run -p crm-chat-integration-networks --example forum_read
//! ```
//!
//! TDLib alone leaves the forum's number as topics are read, and the topics'
//! as the forum is; `crates/telegram`, `forums.rs`, makes them agree. Only
//! numbers are printed.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use crm_chat_core::{Connection, SendOptions};
use crm_chat_integration_networks::config::{default_root, Config};
use crm_chat_integration_networks::world::topic_id;
use crm_chat_network::Network;

async fn open(account: &str) -> Result<(Arc<dyn Network>, String)> {
    let entry = crm_chat_integration_networks::registry::registry()
        .into_iter()
        .find(|entry| entry.name == "telegram")
        .ok_or_else(|| anyhow!("no telegram"))?;
    let net = (entry.open)(default_root().join("telegram").join(account)).await?;
    let known = net.restore().await?;
    let id = known.first().ok_or_else(|| anyhow!("no account"))?;
    let id = id.id.clone();
    for _ in 0..600 {
        if net.connection(&id).await? == Connection::Ready {
            tokio::time::sleep(Duration::from_secs(3)).await;
            return Ok((net, id));
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    bail!("not connected")
}

async fn forum_of(net: &dyn Network, id: &str, title: &str) -> Result<String> {
    for _ in 0..20 {
        let rows = net.chat_previews(id).await?;
        if let Some(row) = rows.into_iter().find(|row| row.title == title) {
            return Ok(row.id);
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    bail!("no such forum")
}

/// The row, and the topics as they are listed and as one is asked for.
async fn say(net: &dyn Network, id: &str, forum: &str, when: &str) -> Result<()> {
    let row = net.chat_previews(id).await?;
    let row = row.into_iter().find(|row| row.id == forum);
    let row = row.ok_or_else(|| anyhow!("no row"))?;
    println!(
        "{when}: the row {} unread, read to {}, muted {}",
        row.unread, row.read_inbox, row.muted
    );
    let forums = net.forums().ok_or_else(|| anyhow!("no forums"))?;
    for topic in forums.forum_topics(id, forum, None).await?.topics {
        let last = topic.last.as_ref();
        println!(
            "    topic {}: {} unread, read to {}, last {} mine {}",
            topic.info.id,
            topic.unread,
            topic.read_inbox,
            last.map_or("-", |last| last.id.as_str()),
            last.is_some_and(|last| last.outgoing)
        );
    }
    Ok(())
}

async fn read(net: &dyn Network, id: &str, chat: &str) -> Result<()> {
    let ids: Vec<String> = net
        .messages(id, chat, None)
        .await?
        .into_iter()
        .filter(|message| !message.outgoing)
        .map(|message| message.id)
        .collect();
    net.mark_read(id, chat, &ids).await?;
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let config = Config::load(&default_root().join("telegram"))?;
    let (title, name) = (config.alias("Test forum"), config.alias("Test topic"));
    let plain = SendOptions::default();
    let pause = || tokio::time::sleep(Duration::from_secs(5));
    let (b, b_id) = open("b").await?;
    let (mut a, id) = open("a").await?;
    let b_forum = forum_of(&*b, &b_id, &title).await?;
    let forum = forum_of(&*a, &id, &title).await?;
    let topic = topic_id(&*a, &id, &forum, &name).await?;
    let (b_topic, b_general) = (
        topic_id(&*b, &b_id, &b_forum, &name).await?,
        format!("{b_forum}~t1"),
    );
    say(&*a, &id, &forum, "at first").await?;

    b.send_message(&b_id, &b_topic, "count one", None, &plain)
        .await?;
    pause().await;
    b.send_message(&b_id, &b_general, "count two", None, &plain)
        .await?;
    pause().await;
    say(&*a, &id, &forum, "B wrote in both topics").await?;
    read(&*a, &id, &topic).await?;
    say(&*a, &id, &forum, "one topic read, at once").await?;
    pause().await;
    say(&*a, &id, &forum, "five seconds later").await?;
    read(&*a, &id, &format!("{forum}~t1")).await?;
    pause().await;
    say(&*a, &id, &forum, "General read too").await?;

    b.send_message(&b_id, &b_topic, "count three", None, &plain)
        .await?;
    pause().await;
    b.send_message(&b_id, &b_general, "count four", None, &plain)
        .await?;
    pause().await;
    say(&*a, &id, &forum, "B wrote in both again").await?;
    let marks = a.mark_unread().ok_or_else(|| anyhow!("no marks"))?;
    marks.set_chat_read(&id, &forum, true).await?;
    say(&*a, &id, &forum, "the forum marked read, at once").await?;
    pause().await;
    say(&*a, &id, &forum, "five seconds later").await?;

    b.send_message(&b_id, &b_topic, "count five", None, &plain)
        .await?;
    pause().await;
    read(&*a, &id, &topic).await?;
    pause().await;
    say(&*a, &id, &forum, "one more, its topic read").await?;
    a.close().await;
    a = open("a").await?.0;
    say(&*a, &id, &forum, "after a restart").await?;
    pause().await;
    say(&*a, &id, &forum, "five seconds later").await?;
    a.close().await;
    b.close().await;
    Ok(())
}
