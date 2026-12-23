//! `peer-do` actions for `integration/features.mjs`'s `polls` and
//! `schedule` steps. B plays the other side of a poll; A's scheduled
//! messages are read with A's own session (the helper's copy of it).
//!
//! - `poll <marker> [quiz]`: B sends a public poll (or a quiz, Green right)
//!   to its Saved Messages and forwards it to A: Telegram takes polls in
//!   private chats only from bots, but a forwarded one votes as the
//!   original. Prints `peer-do: poll saved=<B's id> forwarded=<B's id>`.
//! - `poll-voters <marker> <option>[:absent]`: whether A voted for that
//!   option (0-based) of B's newest such poll, as Telegram has it
//!   (`getPollVoters`), waiting up to 60 s for it to be so (or not).
//!   Prints `peer-do: poll-voters option=… a-voted=… count=…`.
//! - `poll-vote <marker> <option>`: B votes in its poll.
//! - `poll-clean <marker>`: deletes the polls with the marker: B's in its
//!   Saved Messages and the forwards in the chat (for both), and A's in
//!   A's Saved Messages. Never the chat.
//! - `scheduled <marker> [absent]`: whether A has a scheduled message with
//!   the marker in the chat with B, waiting up to 60 s for it to be so
//!   (or gone). Prints `peer-do: scheduled found=… date=… online=… count=…`.
//! - `unschedule <marker>`: deletes A's scheduled messages with the marker
//!   in the chat with B. Prints `peer-do: unschedule count=…`.
//! - `has <marker> [absent]`: whether B has a message from A with the
//!   marker, waiting up to 60 s for it (or 15 s that it stays away).
//!   Prints `peer-do: has found=… id=…`.

use std::time::{Duration, Instant};

use crm_chat_telegram::{Message, NewPoll, Schedule, SendOptions};

use super::{pair_chats, wait_sent_by, Pair};

/// Whether `action` is one of these.
pub fn handles(action: &str) -> bool {
    matches!(
        action,
        "poll" | "poll-voters" | "poll-vote" | "poll-clean" | "scheduled" | "unschedule" | "has"
    )
}

pub async fn peer_do(
    pair: &Pair,
    b_chat: &str,
    action: &str,
    first: &str,
    second: &str,
) -> Result<(), String> {
    if first.trim().is_empty() {
        return Err(format!("peer-do {action} needs a marker"));
    }
    match action {
        "poll" => poll(pair, b_chat, first, second == "quiz").await,
        "poll-voters" => voters(pair, first, second).await,
        "poll-vote" => vote(pair, first, second).await,
        "poll-clean" => clean(pair, b_chat, first).await,
        "scheduled" => scheduled(pair, first, second == "absent").await,
        "unschedule" => unschedule(pair, first).await,
        "has" => has(pair, b_chat, first, second == "absent").await,
        _ => Err(format!("unknown peer action {action}")),
    }
}

fn has_marker(message: &Message, marker: &str) -> bool {
    message.text.contains(marker)
        || message
            .poll
            .as_ref()
            .is_some_and(|poll| poll.question.contains(marker))
}

/// B's newest poll with the marker in its Saved Messages.
async fn b_poll(pair: &Pair, marker: &str) -> Result<(String, Message), String> {
    let saved = pair.client.saved_messages(&pair.b).await?;
    let found = pair
        .client
        .messages(&pair.b, &saved.id, None)
        .await?
        .into_iter()
        .rev()
        .find(|message| message.poll.is_some() && has_marker(message, marker))
        .ok_or("B has no such poll")?;
    Ok((saved.id, found))
}

async fn poll(pair: &Pair, b_chat: &str, marker: &str, quiz: bool) -> Result<(), String> {
    let saved = pair.client.saved_messages(&pair.b).await?;
    let new = NewPoll {
        question: if quiz {
            format!("Quiz {marker}: which is green?")
        } else {
            format!("Poll {marker}: which colour?")
        },
        options: vec!["Red".into(), "Green".into(), "Blue".into()],
        anonymous: false,
        multiple: false,
        quiz,
        correct: quiz.then_some(1),
        explanation: if quiz {
            "Green is the colour of grass".into()
        } else {
            String::new()
        },
        duration: 0,
        open: false,
        about: String::new(),
        photo: None,
        option_photos: Vec::new(),
    };
    let sent = pair
        .client
        .send_poll(&pair.b, &saved.id, &new, &SendOptions::default())
        .await?;
    let original = wait_sent_by(pair, &pair.b, &[sent.id], "poll")
        .await?
        .pop()
        .ok_or("the poll was not sent")?;
    let forwarded = pair
        .client
        .forward_messages(
            &pair.b,
            &saved.id,
            std::slice::from_ref(&original.id),
            b_chat,
        )
        .await?;
    let ids: Vec<String> = forwarded.into_iter().map(|message| message.id).collect();
    let copy = wait_sent_by(pair, &pair.b, &ids, "forwarded poll")
        .await?
        .pop()
        .ok_or("the poll was not forwarded")?;
    println!("peer-do: poll saved={} forwarded={}", original.id, copy.id);
    Ok(())
}

async fn voters(pair: &Pair, marker: &str, spec: &str) -> Result<(), String> {
    let (option, absent) = match spec.split_once(':') {
        Some((option, "absent")) => (option, true),
        _ => (spec, false),
    };
    let option: i32 = option.parse().map_err(|_| "option is not a number")?;
    let (a_user, _) = pair.client.me(&pair.a).await?;
    let a_ref = format!("user:{a_user}");
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let (saved, found) = b_poll(pair, marker).await?;
        let list = pair
            .client
            .poll_voters(&pair.b, &saved, &found.id, option)
            .await
            .unwrap_or_default();
        let voted = list.contains(&a_ref);
        if voted != absent || Instant::now() >= deadline {
            println!(
                "peer-do: poll-voters option={option} a-voted={voted} count={}",
                list.len()
            );
            return Ok(());
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

async fn vote(pair: &Pair, marker: &str, option: &str) -> Result<(), String> {
    let option: i32 = option.parse().map_err(|_| "option is not a number")?;
    let (saved, found) = b_poll(pair, marker).await?;
    pair.client
        .vote(&pair.b, &saved, &found.id, &[option])
        .await?;
    println!("peer-do: poll-vote option={option}");
    Ok(())
}

async fn clean(pair: &Pair, b_chat: &str, marker: &str) -> Result<(), String> {
    let polls_in = |messages: Vec<Message>| -> Vec<String> {
        messages
            .into_iter()
            .filter(|message| message.poll.is_some() && has_marker(message, marker))
            .map(|message| message.id)
            .collect()
    };
    let mut count = 0;
    let b_saved = pair.client.saved_messages(&pair.b).await?;
    let a_saved = pair.client.saved_messages(&pair.a).await?;
    for (account, chat) in [
        (&pair.b, b_saved.id.as_str()),
        (&pair.b, b_chat),
        (&pair.a, a_saved.id.as_str()),
    ] {
        let ids = polls_in(pair.client.messages(account, chat, None).await?);
        if !ids.is_empty() {
            count += ids.len();
            pair.client
                .delete_messages(account, chat, &ids, true)
                .await?;
        }
    }
    println!("peer-do: poll-clean count={count}");
    Ok(())
}

/// A's scheduled messages with the marker in the chat with B.
async fn a_scheduled(pair: &Pair, marker: &str) -> Result<(String, Vec<Message>), String> {
    let (a_chat, _) = pair_chats(pair).await?;
    let found = pair
        .client
        .scheduled_messages(&pair.a, &a_chat)
        .await?
        .into_iter()
        .filter(|message| has_marker(message, marker))
        .collect();
    Ok((a_chat, found))
}

async fn scheduled(pair: &Pair, marker: &str, absent: bool) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let (_, found) = a_scheduled(pair, marker).await?;
        if found.is_empty() == absent || Instant::now() >= deadline {
            let first = found.first();
            let (date, online) = match first.and_then(|message| message.scheduled) {
                Some(Schedule::At { date }) => (date, false),
                Some(Schedule::WhenOnline) => (0, true),
                None => (0, false),
            };
            println!(
                "peer-do: scheduled found={} date={date} online={online} count={}",
                !found.is_empty(),
                found.len()
            );
            return Ok(());
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

async fn unschedule(pair: &Pair, marker: &str) -> Result<(), String> {
    let (a_chat, found) = a_scheduled(pair, marker).await?;
    let ids: Vec<String> = found.into_iter().map(|message| message.id).collect();
    if !ids.is_empty() {
        pair.client
            .delete_messages(&pair.a, &a_chat, &ids, true)
            .await?;
    }
    println!("peer-do: unschedule count={}", ids.len());
    Ok(())
}

async fn has(pair: &Pair, b_chat: &str, marker: &str, absent: bool) -> Result<(), String> {
    let wait = Duration::from_secs(if absent { 15 } else { 60 });
    let deadline = Instant::now() + wait;
    loop {
        let found = pair
            .client
            .messages(&pair.b, b_chat, None)
            .await?
            .into_iter()
            .rev()
            .find(|message| !message.outgoing && has_marker(message, marker));
        if found.is_some() != absent || Instant::now() >= deadline {
            println!(
                "peer-do: has found={} id={}",
                found.is_some(),
                found.as_ref().map_or("none", |message| message.id.as_str())
            );
            return Ok(());
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}
