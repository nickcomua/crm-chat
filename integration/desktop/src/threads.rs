//! `peer-do` actions for `integration/features.mjs`'s `topics` and
//! `comments` steps (crates/telegram's `threads.rs`). The fixtures are made
//! the first time and kept: a run never deletes them, nor the chat with B.
//!
//! - `forum-fixture`: B's forum "crm-chat test forum" (created the first
//!   time), its topic "crm-chat topic" (created the first time), and A in
//!   the forum (added by B, else by its invite link). Prints `peer-do:
//!   forum-fixture forum=… topic=… created=… a-member=… title=…`; the
//!   forum is its TDLib id, the same for both accounts.
//! - `forum-send <marker>`: B sends a message with the marker into that
//!   topic. Prints `peer-do: forum-send id=…`.
//! - `forum-has <marker>`: whether A's message with the marker is in the
//!   topic as B reads it (up to 60 s), and whether it is in General too.
//!   Prints `peer-do: forum-has topic=… general=…`.
//! - `comments-fixture`: the channel "crm-chat test channel" (B's, else
//!   A's; B creates it when neither has it), with a discussion group
//!   ("crm-chat test discussion", created and linked once by the channel's
//!   owner when it has none), and A subscribed. Prints `peer-do:
//!   comments-fixture channel=… group=… owner=a|b created=… linked=…
//!   a-member=… title=…`.
//! - `comments-post <marker>`: the channel's owner posts the marker.
//!   Prints `peer-do: comments-post id=…` (the post's id, the same for A).
//! - `comments-has <post> <marker>`: whether a comment with the marker is
//!   under that post (up to 60 s), and how many comments it has. Prints
//!   `peer-do: comments-has found=… count=…`.

use std::time::{Duration, Instant};

use crm_chat_telegram::{ChatKind, ChatPreview};

use super::{wait_sent_by, Pair};

const FORUM: &str = "crm-chat test forum";
const TOPIC: &str = "crm-chat topic";
const CHANNEL: &str = "crm-chat test channel";
const DISCUSSION: &str = "crm-chat test discussion";

/// Whether `action` is one of these.
pub fn handles(action: &str) -> bool {
    matches!(
        action,
        "forum-fixture"
            | "forum-send"
            | "forum-has"
            | "comments-fixture"
            | "comments-post"
            | "comments-has"
    )
}

pub async fn peer_do(pair: &Pair, action: &str, first: &str, second: &str) -> Result<(), String> {
    match action {
        "forum-fixture" => forum_fixture(pair).await,
        "forum-send" => forum_send(pair, marker(action, first)?).await,
        "forum-has" => forum_has(pair, marker(action, first)?).await,
        "comments-fixture" => comments_fixture(pair).await,
        "comments-post" => comments_post(pair, marker(action, first)?).await,
        "comments-has" => comments_has(pair, first, marker(action, second)?).await,
        _ => Err(format!("unknown peer action {action}")),
    }
}

fn marker<'a>(action: &str, text: &'a str) -> Result<&'a str, String> {
    if text.trim().is_empty() {
        Err(format!("peer-do {action} needs a marker"))
    } else {
        Ok(text)
    }
}

/// A chat's TDLib id, without the account.
fn raw(id: &str) -> &str {
    id.rsplit_once(':').map_or(id, |(_, raw)| raw)
}

/// The account's chat with this title that `pick` accepts: from its list,
/// else Telegram's search.
async fn find_chat(
    pair: &Pair,
    account: &str,
    title: &str,
    pick: impl Fn(&ChatPreview) -> bool,
) -> Option<ChatPreview> {
    let listed = pair.client.chat_previews(account).await.unwrap_or_default();
    let found = pair
        .client
        .search_chats(account, title)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|found| found.row);
    listed
        .into_iter()
        .chain(found)
        .find(|row| row.title == title && pick(row))
}

/// Puts `member` in the chat `owner` runs (by B adding them, else by its
/// invite link). Whether `member` is in it after.
async fn ensure_member(pair: &Pair, owner: &str, chat: &str, member: &str) -> bool {
    let theirs = format!("{member}:{}", raw(chat));
    let is_member = || async {
        pair.client
            .membership(member, &theirs)
            .await
            .is_ok_and(|membership| membership.member)
    };
    if is_member().await {
        return true;
    }
    if let Ok((user, _)) = pair.client.me(member).await {
        if pair.client.add_member(owner, chat, user).await.is_ok() {
            return true;
        }
    }
    match pair.client.invite_link(owner, chat).await {
        Ok(link) => pair.client.join_by_invite(member, &link).await.is_ok() || is_member().await,
        Err(_) => false,
    }
}

/// B's test forum and its topic: `(B's forum id, topic id, created)`.
async fn forum(pair: &Pair) -> Result<(String, i32, bool), String> {
    // Any chat of B's with the forum's title, whatever kind Telegram made
    // it: one is created at most once, never again on later runs.
    let found = find_chat(pair, &pair.b, FORUM, |_| true).await;
    let (chat, created) = match found {
        Some(row) => (row.id, false),
        None => (
            pair.client
                .create_forum(&pair.b, FORUM)
                .await
                .map_err(|error| format!("creating the forum: {error}"))?,
            true,
        ),
    };
    let topics = match pair.client.forum_topics(&pair.b, &chat, None).await {
        Ok(topics) => topics,
        // Telegram can make a new supergroup without topics: turn them on.
        Err(_) => {
            pair.client
                .make_forum(&pair.b, &chat)
                .await
                .map_err(|error| format!("turning topics on (created now: {created}): {error}"))?;
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            pair.client
                .forum_topics(&pair.b, &chat, None)
                .await
                .map_err(|error| {
                    format!("listing the forum's topics (created now: {created}): {error}")
                })?
        }
    };
    let topic = match topics.topics.iter().find(|topic| topic.info.name == TOPIC) {
        Some(topic) => topic.info.id,
        None => {
            pair.client
                .create_topic(&pair.b, &chat, TOPIC)
                .await
                .map_err(|error| format!("creating the topic: {error}"))?
                .id
        }
    };
    Ok((chat, topic, created))
}

async fn forum_fixture(pair: &Pair) -> Result<(), String> {
    let (chat, topic, created) = forum(pair).await?;
    let member = ensure_member(pair, &pair.b, &chat, &pair.a).await;
    println!(
        "peer-do: forum-fixture forum={} topic={topic} created={created} a-member={member} title={FORUM}",
        raw(&chat)
    );
    Ok(())
}

async fn forum_send(pair: &Pair, text: &str) -> Result<(), String> {
    let (chat, topic, _) = forum(pair).await?;
    let sent = pair
        .client
        .send_message(&pair.b, &format!("{chat}~t{topic}"), text, None)
        .await?;
    let sent = wait_sent_by(pair, &pair.b, &[sent.id], "topic message").await?;
    let id = sent.first().map_or("", |message| message.id.as_str());
    println!("peer-do: forum-send id={id}");
    Ok(())
}

async fn forum_has(pair: &Pair, text: &str) -> Result<(), String> {
    let (chat, topic, _) = forum(pair).await?;
    let started = Instant::now();
    let in_topic = loop {
        let page = pair
            .client
            .messages(&pair.b, &format!("{chat}~t{topic}"), None)
            .await?;
        if page.iter().any(|message| message.text.contains(text)) {
            break true;
        }
        if started.elapsed() > Duration::from_secs(60) {
            break false;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    };
    let general = pair
        .client
        .messages(&pair.b, &format!("{chat}~t1"), None)
        .await
        .is_ok_and(|page| page.iter().any(|message| message.text.contains(text)));
    println!("peer-do: forum-has topic={in_topic} general={general}");
    Ok(())
}

/// The test channel, whose account owns it, and whether it was created:
/// `(owner's channel id, owner, created)`.
async fn channel(pair: &Pair) -> Result<(String, String, bool), String> {
    let is_channel = |row: &ChatPreview| row.kind == ChatKind::Channel;
    if let Some(row) = find_chat(pair, &pair.b, CHANNEL, is_channel).await {
        return Ok((row.id, pair.b.clone(), false));
    }
    if let Some(row) = find_chat(pair, &pair.a, CHANNEL, is_channel).await {
        return Ok((row.id, pair.a.clone(), false));
    }
    let chat = pair
        .client
        .create_chat(
            &pair.b,
            CHANNEL,
            "Where crm-chat's integration tests comment on posts.",
            true,
        )
        .await?;
    Ok((chat.id, pair.b.clone(), true))
}

async fn comments_fixture(pair: &Pair) -> Result<(), String> {
    let (chat, owner, created) = channel(pair).await?;
    let (group, linked) = match pair.client.discussion_group(&owner, &chat).await? {
        Some(group) => (group, false),
        None => {
            let group = match find_chat(pair, &owner, DISCUSSION, |row| row.kind == ChatKind::Group)
                .await
            {
                Some(row) => row.id,
                None => {
                    pair.client
                        .create_chat(
                            &owner,
                            DISCUSSION,
                            "Comments on crm-chat's test channel.",
                            false,
                        )
                        .await?
                        .id
                }
            };
            pair.client
                .set_discussion_group(&owner, &chat, &group)
                .await?;
            (group, true)
        }
    };
    let member = owner == pair.a || ensure_member(pair, &owner, &chat, &pair.a).await;
    println!(
        "peer-do: comments-fixture channel={} group={} owner={} created={created} linked={linked} a-member={member} title={CHANNEL}",
        raw(&chat),
        raw(&group),
        if owner == pair.a { "a" } else { "b" },
    );
    Ok(())
}

async fn comments_post(pair: &Pair, text: &str) -> Result<(), String> {
    let (chat, owner, _) = channel(pair).await?;
    let sent = pair.client.send_message(&owner, &chat, text, None).await?;
    let sent = wait_sent_by(pair, &owner, &[sent.id], "post").await?;
    let id = sent.first().map_or("", |message| message.id.as_str());
    println!("peer-do: comments-post id={id}");
    Ok(())
}

async fn comments_has(pair: &Pair, post: &str, text: &str) -> Result<(), String> {
    let (chat, owner, _) = channel(pair).await?;
    let started = Instant::now();
    loop {
        let thread = pair.client.comment_thread(&owner, &chat, post).await?;
        let page = pair.client.messages(&owner, &thread.chat_id, None).await?;
        let found = page.iter().any(|message| message.text.contains(text));
        if found || started.elapsed() > Duration::from_secs(60) {
            println!("peer-do: comments-has found={found} count={}", thread.count);
            return Ok(());
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}
