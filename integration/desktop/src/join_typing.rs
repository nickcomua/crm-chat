//! `peer-do` actions for `integration/features.mjs`'s `join` and `typing`
//! steps (crates/telegram's `join.rs` and `typing.rs`). B plays the other
//! side; A's side is read with A's own session (the helper's copy of it).
//!
//! - `typing [seconds] [kind]`: B reports `kind` (`typing`, `voice`,
//!   `video` for a round video, `sticker`; `typing` by default) in the chat
//!   with A every 4 s for `seconds` (20 by default), then cancels it.
//!   Prints `peer-do: typing sent=…`.
//! - `a-typing [seconds] [want]`: B watches what A reports in the chat
//!   (`updateChatAction`) for up to `seconds` (30 by default). Prints
//!   `peer-do: a-typing listening` once B is up to date, then `peer-do:
//!   a-typing seen=<Typing,RecordingVoice,… or none>`; done at once when
//!   `want` (such as `Typing`) is seen.
//! - `public-link <channels>`: B sends A a message with links to the first
//!   public channel of the list (usernames, comma separated) A is not in
//!   (else the first): `https://t.me/<name>` and a post's
//!   `https://t.me/<name>/<post>`. Prints `peer-do: public-link chat=…
//!   a-member=… post=… link=… post-link=… title=…`; `post` is the post's id
//!   for A (a channel's ids are the same for everyone).
//! - `invite-link`: B's own private channel for these tests ("crm-chat join
//!   test", created once and kept), whose invite link B sends A. Prints
//!   `peer-do: invite-link chat=… a-member=… created=… title=…`, never the
//!   link.
//! - `a-member <link | invite>`: whether A is in the chat a link (or `invite`:
//!   B's test channel's) leads to. Prints `peer-do: a-member member=…`.
//! - `a-leave <link | invite>`: A leaves that chat if A is in it, the steps'
//!   cleanup. Prints `peer-do: a-leave left=…`.

use std::io::Write;
use std::time::{Duration, Instant};

use crm_chat_telegram::{Activity, ChatKind, ChatPreview, LinkTarget, LiveEvent};

use super::{wait_sent, wait_up_to_date, Pair};

/// B's channel for these tests, found by its title.
const TEST_CHANNEL: &str = "crm-chat join test";
/// What the test channel says, so it opens on a message.
const FIRST_POST: &str = "Joined by invite link.";
/// Telegram's message ids are its server ids times this.
const SERVER_ID_STEP: i64 = 1 << 20;

/// Whether `action` is one of these.
pub fn handles(action: &str) -> bool {
    matches!(
        action,
        "typing" | "a-typing" | "public-link" | "invite-link" | "a-member" | "a-leave"
    )
}

pub async fn peer_do(
    pair: &Pair,
    b_chat: &str,
    action: &str,
    first: &str,
    second: &str,
) -> Result<(), String> {
    match action {
        "typing" => typing(pair, b_chat, seconds(first, 20), second).await,
        "a-typing" => a_typing(pair, b_chat, seconds(first, 30), second).await,
        "public-link" => public_link(pair, b_chat, first).await,
        "invite-link" => invite_link(pair, b_chat).await,
        "a-member" => {
            let link = link_of(pair, first).await?;
            println!("peer-do: a-member member={}", a_member(pair, &link).await);
            Ok(())
        }
        "a-leave" => a_leave(pair, first).await,
        _ => Err(format!("unknown peer action {action}")),
    }
}

fn seconds(text: &str, default: u64) -> u64 {
    text.parse().unwrap_or(default)
}

/// The raw TDLib id in an `account:chat` id.
fn raw(chat_id: &str) -> &str {
    chat_id.rsplit_once(':').map_or(chat_id, |(_, raw)| raw)
}

fn activity(kind: &str) -> Result<Activity, String> {
    Ok(match kind {
        "" | "typing" => Activity::Typing,
        "voice" => Activity::RecordingVoice,
        "video" => Activity::RecordingVideoNote,
        "sticker" => Activity::ChoosingSticker,
        "photo" => Activity::UploadingPhoto,
        _ => return Err(format!("unknown activity {kind}")),
    })
}

async fn typing(pair: &Pair, b_chat: &str, seconds: u64, kind: &str) -> Result<(), String> {
    let action = activity(kind)?;
    wait_up_to_date(&pair.client, &pair.b).await?;
    let started = Instant::now();
    let mut sent = 0;
    while started.elapsed() < Duration::from_secs(seconds) {
        pair.client.chat_action(&pair.b, b_chat, action).await?;
        sent += 1;
        tokio::time::sleep(Duration::from_secs(4)).await;
    }
    pair.client
        .chat_action(&pair.b, b_chat, Activity::Cancel)
        .await?;
    println!("peer-do: typing sent={sent}");
    Ok(())
}

async fn a_typing(pair: &Pair, b_chat: &str, seconds: u64, want: &str) -> Result<(), String> {
    let (a_user, _) = pair.client.me(&pair.a).await?;
    let sender = format!("user:{a_user}");
    wait_up_to_date(&pair.client, &pair.b).await?;
    println!("peer-do: a-typing listening");
    let _ = std::io::stdout().flush();
    let deadline = Instant::now() + Duration::from_secs(seconds);
    let mut seen: Vec<Activity> = Vec::new();
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        let events = tokio::time::timeout(left, pair.client.updates(&pair.b, false))
            .await
            .unwrap_or(Ok(Vec::new()))?;
        for event in events {
            if let LiveEvent::Activity(activity) = event {
                if activity.chat_id == b_chat
                    && activity.sender_id == sender
                    && activity.action != Activity::Cancel
                    && !seen.contains(&activity.action)
                {
                    seen.push(activity.action);
                }
            }
        }
        if !want.is_empty() && seen.iter().any(|action| format!("{action:?}") == want) {
            break;
        }
    }
    let seen = seen
        .iter()
        .map(|action| format!("{action:?}"))
        .collect::<Vec<_>>()
        .join(",");
    println!(
        "peer-do: a-typing seen={}",
        if seen.is_empty() { "none" } else { &seen }
    );
    Ok(())
}

/// Whether A is in the chat a link leads to, as A's session sees it.
async fn a_member(pair: &Pair, link: &str) -> bool {
    match pair.client.open_link(&pair.a, link).await {
        Ok(LinkTarget::Invite { invite, .. }) => invite.member,
        Ok(LinkTarget::Chat { membership, .. } | LinkTarget::Message { membership, .. }) => {
            membership.member
        }
        _ => false,
    }
}

async fn public_link(pair: &Pair, b_chat: &str, channels: &str) -> Result<(), String> {
    let mut chosen: Option<(String, ChatPreview, bool)> = None;
    for name in channels.split(',').filter(|name| !name.is_empty()) {
        let link = format!("https://t.me/{name}");
        let Ok(LinkTarget::Chat { chat, .. }) = pair.client.open_link(&pair.b, &link).await else {
            continue;
        };
        if chat.kind != ChatKind::Channel {
            continue;
        }
        let member = a_member(pair, &link).await;
        if chosen.is_none() || !member {
            chosen = Some((name.to_owned(), chat, member));
        }
        if !member {
            break;
        }
    }
    let (name, chat, member) = chosen.ok_or("no public channel found")?;
    // A post from a while back: the fifth newest with text.
    let page = pair.client.messages(&pair.b, &chat.id, None).await?;
    let post = page
        .iter()
        .rev()
        .filter(|message| !message.text.is_empty())
        .nth(4)
        .or(page.last())
        .ok_or("the channel has no posts")?;
    let post_id = post
        .id
        .parse::<i64>()
        .map_err(|_| "a post id is not a number".to_owned())?;
    let link = format!("https://t.me/{name}");
    let post_link = format!("https://t.me/{name}/{}", post_id / SERVER_ID_STEP);
    let sent = pair
        .client
        .send_message(
            &pair.b,
            b_chat,
            &format!("crm-chat links {link} {post_link}"),
            None,
        )
        .await?;
    wait_sent(pair, &[sent.id], "links").await?;
    println!(
        "peer-do: public-link chat={} a-member={member} post={post_id} link={link} post-link={post_link} title={}",
        raw(&chat.id),
        chat.title
    );
    Ok(())
}

/// B's test channel: found by its title, else created (with one post).
async fn test_channel(pair: &Pair) -> Result<(ChatPreview, bool), String> {
    let found = pair
        .client
        .search_chats(&pair.b, TEST_CHANNEL)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|found| found.row)
        .chain(pair.client.chat_previews(&pair.b).await.unwrap_or_default())
        .find(|row| row.title == TEST_CHANNEL && row.kind == ChatKind::Channel);
    if let Some(row) = found {
        return Ok((row, false));
    }
    let chat = pair
        .client
        .create_chat(
            &pair.b,
            TEST_CHANNEL,
            "Where crm-chat's integration tests join by invite link and leave.",
            true,
        )
        .await?;
    pair.client
        .send_message(&pair.b, &chat.id, FIRST_POST, None)
        .await?;
    let _ = wait_posted(pair, &chat.id).await;
    Ok((chat, true))
}

/// Waits a little for the test channel's first post to reach Telegram.
async fn wait_posted(pair: &Pair, chat: &str) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < deadline {
        let page = pair.client.messages(&pair.b, chat, None).await?;
        if page
            .iter()
            .any(|message| message.text == FIRST_POST && message.sending.is_none())
        {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    Err("the channel's first post did not go".into())
}

/// The link `text` names: itself, or `invite` for B's test channel's.
async fn link_of(pair: &Pair, text: &str) -> Result<String, String> {
    if text == "invite" {
        let (chat, _) = test_channel(pair).await?;
        pair.client.invite_link(&pair.b, &chat.id).await
    } else if text.is_empty() {
        Err("peer-do needs a link".into())
    } else {
        Ok(text.to_owned())
    }
}

async fn invite_link(pair: &Pair, b_chat: &str) -> Result<(), String> {
    let (chat, created) = test_channel(pair).await?;
    let link = pair.client.invite_link(&pair.b, &chat.id).await?;
    let member = a_member(pair, &link).await;
    let sent = pair
        .client
        .send_message(&pair.b, b_chat, &format!("crm-chat invite {link}"), None)
        .await?;
    wait_sent(pair, &[sent.id], "invite").await?;
    println!(
        "peer-do: invite-link chat={} a-member={member} created={created} title={}",
        raw(&chat.id),
        chat.title
    );
    Ok(())
}

async fn a_leave(pair: &Pair, text: &str) -> Result<(), String> {
    let link = link_of(pair, text).await?;
    let chat = match pair.client.open_link(&pair.a, &link).await? {
        LinkTarget::Invite {
            invite,
            chat: Some(chat),
        } if invite.member => Some(chat),
        LinkTarget::Chat { chat, membership }
        | LinkTarget::Message {
            chat, membership, ..
        } if membership.member => Some(chat),
        _ => None,
    };
    if let Some(chat) = &chat {
        pair.client.delete_chat(&pair.a, &chat.id, false).await?;
    }
    println!("peer-do: a-leave left={}", chat.is_some());
    Ok(())
}
