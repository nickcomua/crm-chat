//! What a network's scenarios need that its `network-half.json` lacks,
//! made once on the test accounts and written into that file, so later
//! runs find it there and nothing is made again. Only with
//! `CRM_CHAT_PROVISION=1`: it changes the test accounts for good.
//!
//! - **The test channel's links** ("Test channel" in `links`): B's channel
//!   of the alias's title (made where B has none) is made public under a
//!   new name (`Joining::set_public_name`); its newest post's link
//!   (`Details`, after posting one where it has none) and its invite link
//!   are noted, and it gets a discussion group for comments
//!   (`Comments::set_discussion_group`) where it has none.
//! - **The test forum** ("Test forum" and "Test topic" in `aliases`): A
//!   makes a forum (`Forums::create_forum`) with a topic, and B joins it by
//!   its invite link.
//! - **A's mention** (`mention`): A is given a public username
//!   (`Profiles::set_username`).
//!
//! These are kept, not taken down: public names and new channels are
//! rate-limited, and the scenarios leave them as they found them. A
//! network without the methods is left as it is.

use std::path::Path;

use anyhow::{anyhow, Context as _, Result};
use crm_chat_core::{ChatKind, SendOptions};
use crm_chat_network::Network;
use serde_json::{json, Value};

use crate::config::{Config, FILE};
use crate::text::Nonce;
use crate::world::{ready, CONNECT};

/// The channel B makes, where the aliased one cannot be made public.
const PUBLIC_CHANNEL: &str = "crm-chat public channel";

/// Whether this run may make what the configuration lacks.
pub fn wanted() -> bool {
    std::env::var("CRM_CHAT_PROVISION").is_ok_and(|v| v == "1")
}

/// One account to provision with.
pub struct Account<'a> {
    pub network: &'a dyn Network,
    pub id: &'a str,
}

/// Makes what `config` lacks and writes it into `dir`'s `network-half.json`;
/// answers whether anything was written. What cannot be made is said, not
/// failed: its scenarios fail as they did.
pub async fn provision(
    dir: &Path,
    config: &Config,
    a: Account<'_>,
    b: Account<'_>,
) -> Result<bool> {
    let wants_channel =
        config.channel_links("Test channel").public.is_none()
            && b.network
                .joining()
                .is_some_and(|joining| joining.public_channels());
    let wants_forum = !config.aliases.contains_key("Test forum") && a.network.forums().is_some();
    let wants_mention = config.mention.is_empty() && a.network.profiles().is_some();
    if !(wants_channel || wants_forum || wants_mention) {
        return Ok(false);
    }
    open_both(&a, &b).await;
    let mut found = Value::Object(serde_json::Map::new());
    let mut any = false;
    if wants_channel {
        let aliased = config.alias("Test channel");
        let made = match channel(&aliased, &b).await {
            Ok(links) => Some((aliased, links)),
            Err(error) => {
                // Not B's own, say: a public channel of B's own instead.
                println!("  {aliased:?} was not made public: {error:#}");
                let own = PUBLIC_CHANNEL.to_owned();
                match channel(&own, &b).await {
                    Ok(links) => Some((own, links)),
                    Err(error) => {
                        println!("  the test channel's links were not made: {error:#}");
                        None
                    }
                }
            }
        };
        if let Some((title, links)) = made {
            found["links"]["Test channel"] = links;
            found["aliases"]["Test channel"] = json!(title);
            any = true;
        }
    }
    if wants_forum {
        match forum(&a, &b).await {
            Ok((title, topic)) => {
                found["aliases"]["Test forum"] = json!(title);
                found["aliases"]["Test topic"] = json!(topic);
                any = true;
            }
            Err(error) => println!("  the test forum was not made: {error:#}"),
        }
    }
    if wants_mention {
        if let Some(profiles) = a.network.profiles() {
            let name = format!("crmchat_a_{}", Nonce::run());
            match profiles.set_username(a.id, &name).await {
                Ok(mention) => {
                    found["mention"] = json!(mention);
                    any = true;
                }
                Err(error) => println!("  A was given no username: {error}"),
            }
        }
    }
    if any {
        write(dir, &found)?;
    }
    Ok(any)
}

async fn open_both(a: &Account<'_>, b: &Account<'_>) {
    for account in [a, b] {
        let _ = account.network.restore().await;
        ready(account.network, account.id, CONNECT).await;
    }
}

/// B's test channel made public, with a post and a discussion group:
/// answers its links (`public`, `post`, `invite`).
async fn channel(title: &str, b: &Account<'_>) -> Result<Value> {
    let joining = b.network.joining().ok_or_else(|| anyhow!("no join"))?;
    let title = title.to_owned();
    let listed = b
        .network
        .chat_previews(b.id)
        .await?
        .into_iter()
        .find(|row| row.title == title && row.kind == ChatKind::Channel);
    let channel = match listed {
        Some(row) => row.id,
        None => {
            println!("  making B's channel {title:?}");
            joining
                .create_chat(b.id, &title, "The crm-chat test channel.", true)
                .await?
                .id
        }
    };
    let name = format!("crmchat_ch_{}", Nonce::run());
    println!("  making B's channel {title:?} public");
    let public = joining
        .set_public_name(b.id, &channel, &name)
        .await
        .context("making it public")?;
    let invite = joining
        .invite_link(b.id, &channel)
        .await
        .context("its invite link")?;
    let newest = b
        .network
        .messages(b.id, &channel, None)
        .await?
        .into_iter()
        .rev()
        .find(|m| !m.text.is_empty() && !m.id.is_empty());
    let post = match newest {
        Some(post) => post,
        None => {
            b.network
                .send_message(
                    b.id,
                    &channel,
                    "crm-chat test post",
                    None,
                    &SendOptions::default(),
                )
                .await?
        }
    };
    let post_link = match b.network.details() {
        Some(details) => {
            // A message just sent has its server id a moment later.
            let mut link = String::new();
            for _ in 0..20 {
                let newest = b
                    .network
                    .messages(b.id, &channel, None)
                    .await?
                    .into_iter()
                    .rev()
                    .find(|m| m.text == post.text);
                if let Some(message) = newest {
                    if let Ok(found) = details.message_details(b.id, &channel, &message.id).await {
                        if !found.link.is_empty() {
                            link = found.link;
                            break;
                        }
                    }
                }
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            }
            link
        }
        None => String::new(),
    };
    if let Some(comments) = b.network.comments() {
        if comments.discussion_group(b.id, &channel).await?.is_none() {
            println!("  giving {title:?} a discussion group");
            let group = joining
                .create_chat(b.id, &format!("{title} comments"), "", false)
                .await?;
            comments
                .set_discussion_group(b.id, &channel, &group.id)
                .await
                .context("linking the discussion group")?;
        }
    }
    let mut links = json!({ "public": public, "invite": invite });
    if !post_link.is_empty() {
        links["post"] = json!(post_link);
    }
    Ok(links)
}

/// A forum A owns with a topic, B in it: answers its title and the topic's.
async fn forum(a: &Account<'_>, b: &Account<'_>) -> Result<(String, String)> {
    let forums = a.network.forums().ok_or_else(|| anyhow!("no forums"))?;
    let a_join = a.network.joining().ok_or_else(|| anyhow!("no join"))?;
    let b_join = b.network.joining().ok_or_else(|| anyhow!("no join"))?;
    let mut title = "crm-chat test forum".to_owned();
    let rows = a.network.chat_previews(a.id).await?;
    // Earlier tries that Telegram made broadcast channels go.
    let made = |row: &crm_chat_core::ChatPreview| {
        row.title == title || row.title.starts_with("crm-chat forum ")
    };
    if let Some(delete) = a.network.delete_chats() {
        for row in rows
            .iter()
            .filter(|row| made(row) && row.kind == ChatKind::Channel)
        {
            println!("  deleting the channel {:?} an earlier try made", row.title);
            if let Err(error) = delete.delete_chat(a.id, &row.id, true).await {
                println!("  it stays: {error}");
            }
        }
    }
    // One an earlier provisioning made, else a new one.
    let listed = rows
        .into_iter()
        .find(|row| row.title == title && row.kind == ChatKind::Group);
    let mut chat = match listed {
        Some(row) => row.id,
        None => {
            println!("  making A's forum {title:?}");
            forums.create_forum(a.id, &title).await?
        }
    };
    let mut fresh = false;
    let topic = loop {
        // A forum an earlier try made may have its topic already.
        if let Ok(page) = forums.forum_topics(a.id, &chat, None).await {
            if let Some(found) = page
                .topics
                .into_iter()
                .find(|t| t.info.name == "crm-chat test topic")
            {
                break found.info;
            }
        }
        // Telegram may make a new supergroup without topics.
        if let Err(error) = forums.make_forum(a.id, &chat).await {
            println!("  turning topics on: {error} (on already?)");
        }
        match forums
            .create_topic(a.id, &chat, "crm-chat test topic")
            .await
        {
            Ok(topic) => break topic,
            // One left by an earlier try that takes no topics: a new one,
            // under a name of its own (the alias records it).
            Err(error) if !fresh => {
                title = format!("crm-chat forum {}", Nonce::run());
                println!("  its topic: {error}; making A's forum {title:?}");
                chat = forums.create_forum(a.id, &title).await?;
                fresh = true;
            }
            Err(error) => return Err(anyhow!(error).context("its topic")),
        }
    };
    // A group just made may answer a link it has already replaced ("This
    // invite link has expired"): asked again, a moment later.
    let mut tries = 0;
    loop {
        let invite = a_join
            .invite_link(a.id, &chat)
            .await
            .context("its invite link")?;
        match b_join.join_by_invite(b.id, &invite).await {
            Ok(_) => break,
            Err(error) if tries < 3 => {
                println!("  B joining it: {error}; again in 5 s");
                tries += 1;
                tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            }
            Err(error) => return Err(anyhow!(error).context("B joining it")),
        }
    }
    Ok((title, topic.name))
}

/// Merges `found` into the network's `network-half.json` (objects key by
/// key), keeping a copy of the file as it was.
fn write(dir: &Path, found: &Value) -> Result<()> {
    let path = dir.join(FILE);
    let text = std::fs::read_to_string(&path)?;
    std::fs::write(dir.join(format!("{FILE}.before-provision")), &text)?;
    let mut config: Value = serde_json::from_str(&text)?;
    merge(&mut config, found);
    std::fs::write(&path, serde_json::to_string_pretty(&config)? + "\n")?;
    println!("  wrote what was made into {}", path.display());
    Ok(())
}

fn merge(into: &mut Value, from: &Value) {
    match (into, from) {
        (Value::Object(into), Value::Object(from)) => {
            for (key, value) in from {
                merge(into.entry(key.clone()).or_insert(Value::Null), value);
            }
        }
        (into, from) => *into = from.clone(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    #[test]
    fn what_was_made_joins_the_configuration() {
        let mut config = json!({
            "aliases": { "Test group": "g" },
            "allow_logout": false
        });
        super::merge(
            &mut config,
            &json!({ "aliases": { "Test forum": "f" }, "mention": "@a" }),
        );
        assert_eq!(
            config,
            json!({
                "aliases": { "Test group": "g", "Test forum": "f" },
                "allow_logout": false,
                "mention": "@a"
            })
        );
    }
}
