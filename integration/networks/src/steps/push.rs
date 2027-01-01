//! Push and notifications: the run's own Web Push receiver (Mozilla's
//! autopush, `crm-chat-webpush`) takes A's pushes and decrypts them; the
//! notifier is a [`Shown`](crm_chat_network::notices::Shown), fed as a shell
//! feeds it: `pushed()` for a push, `notices()` once the woken account
//! caught up.

use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{anyhow, ensure, Context as _, Result};
use crm_chat_core::{NoticeGroup, WebPushAddress};
use crm_chat_network::notices;
use crm_chat_webpush::autopush::Receiver;
use crm_chat_webpush::{decrypt, Keys};

use super::Args;
use crate::eventually;
use crate::sentence::ChatRef;
use crate::text::plain;
use crate::world::{Push, Received, RunPush, World, DEFAULT};

/// A notification check after a push on a `pushContent` network.
const AFTER_PUSH_CONTENT: Duration = Duration::from_secs(2);
/// ... and on one whose push only wakes the account.
const AFTER_WAKE: Duration = Duration::from_secs(12);
/// How long a woken account may take to catch up (`caught_up`).
const CATCH_UP: Duration = Duration::from_secs(8);

/// The longest rate-limit wait a step waits out.
const MAX_FLOOD_WAIT: Duration = Duration::from_secs(15 * 60);

/// The wait a network's `FLOOD_WAIT_N` error names, wherever it is in the
/// error's text.
fn flood_wait(error: &str) -> Option<Duration> {
    let (_, rest) = error.split_once("FLOOD_WAIT_")?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse::<u64>().ok().map(Duration::from_secs)
}

async fn receiver(w: &mut World) -> Result<Arc<Receiver>> {
    if let Some(push) = &w.push {
        return Ok(push.receiver.clone());
    }
    let kept = w.run.push.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let receiver = match kept {
        Some(kept) => {
            // What came for an earlier scenario is not this one's.
            kept.receiver.drain().await;
            kept.receiver
        }
        None => Arc::new(
            Receiver::connect()
                .await
                .map_err(|e| anyhow!("connecting to the push service: {}", e.text()))?,
        ),
    };
    w.push = Some(Push {
        receiver: receiver.clone(),
        addresses: Vec::new(),
        received: Vec::new(),
        taken: None,
    });
    Ok(receiver)
}

/// Gives A an address on the receiver: the run's first one again for a
/// scenario's first, else a new one.
async fn give_address(w: &mut World) -> Result<()> {
    ensure!(w.a.pushes(), "the network does not push");
    let receiver = receiver(w).await?;
    let first = w.push.as_ref().is_none_or(|push| push.addresses.is_empty());
    let kept = w.run.push.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let (channel, keys) = match kept {
        Some(kept) if first => (kept.channel, kept.keys),
        _ => {
            let channel = receiver
                .register()
                .await
                .map_err(|e| anyhow!("registering a push address: {}", e.text()))?;
            let keys = Keys::generate().map_err(|e| anyhow!("making push keys: {}", e.text()))?;
            (channel, keys)
        }
    };
    let address = WebPushAddress {
        endpoint: channel.endpoint.clone(),
        p256dh: keys.p256dh(),
        auth: keys.auth(),
    };
    // A rate limit is no failure: its named wait is waited out (the client
    // tries the address again once it is over), then the address is given
    // again.
    let mut tries = 0;
    loop {
        let error = match w
            .a
            .set_push_address(&w.aid, Some(address.clone().into()))
            .await
        {
            Ok(()) => break,
            Err(error) => anyhow::Error::from(error),
        };
        let wait = flood_wait(&error.to_string()).filter(|wait| *wait <= MAX_FLOOD_WAIT);
        match wait {
            Some(wait) if tries < 2 => {
                tries += 1;
                println!(
                    "      registering the push address: waiting out a flood wait of {wait:?}"
                );
                tokio::time::sleep(wait + Duration::from_secs(3)).await;
            }
            _ => return Err(error),
        }
    }
    {
        let mut run_push = w.run.push.lock().unwrap_or_else(|e| e.into_inner());
        if run_push.is_none() {
            *run_push = Some(RunPush {
                receiver: receiver.clone(),
                channel: channel.clone(),
                keys: keys.clone(),
            });
        }
    }
    if let Some(push) = w.push.as_mut() {
        push.addresses.push((channel, keys, Instant::now()));
    }
    Ok(())
}

pub async fn registered(w: &mut World, _: Args) -> Result<()> {
    give_address(w).await
}

pub async fn new_address(w: &mut World, _: Args) -> Result<()> {
    ensure!(w.push.is_some(), "A has no push address to replace");
    give_address(w).await
}

/// Takes in what the receiver got: decrypted, by address.
async fn collect(w: &mut World, wait: Duration) {
    let Some(push) = w.push.as_mut() else { return };
    let mut got = push.receiver.drain().await;
    if got.is_empty() && !wait.is_zero() {
        if let Some(one) = push.receiver.next(wait).await {
            got.push(one);
        }
    }
    for one in got {
        let Some(address) = push
            .addresses
            .iter()
            .position(|(channel, _, _)| channel.id == one.channel)
        else {
            continue;
        };
        let keys = &push.addresses[address].1;
        let payload = decrypt(&one.sealed(), keys)
            .map_err(|e| e.text().to_owned())
            .and_then(|bytes| String::from_utf8(bytes).map_err(|e| e.to_string()));
        push.received.push(Received {
            address,
            at: one.received_at,
            payload,
            applied: false,
        });
    }
}

pub async fn gets_push(w: &mut World, a: Args, new: bool) -> Result<()> {
    let bound = a.bound();
    // Counted from the moment the action before it returned.
    let since = w.action_done;
    let deadline = since + bound;
    let push = w
        .push
        .as_ref()
        .ok_or_else(|| anyhow!("A has no push address"))?;
    let address = if new {
        push.addresses.len().checked_sub(1).filter(|at| *at > 0)
    } else {
        push.addresses.len().checked_sub(1)
    }
    .ok_or_else(|| anyhow!("A has no such push address"))?;
    let first_new = push.taken.map(|t| t + 1).unwrap_or(0);
    loop {
        let found = w.push.as_ref().and_then(|push| {
            push.received
                .iter()
                .enumerate()
                .skip(first_new)
                .find(|(_, got)| got.address == address)
                .map(|(at, _)| at)
        });
        if let Some(at) = found {
            let push = w.push.as_mut().expect("checked");
            let got = &push.received[at];
            ensure!(
                got.at <= deadline,
                "the push came {:?} after the action, later than {bound:?}",
                got.at.saturating_duration_since(since)
            );
            if let Err(error) = &got.payload {
                anyhow::bail!("the push did not decrypt: {error}");
            }
            if new {
                ensure!(
                    !push
                        .received
                        .iter()
                        .skip(first_new)
                        .any(|got| got.address == 0),
                    "a push went to the old address too"
                );
            }
            push.taken = Some(at);
            return Ok(());
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            anyhow::bail!("no push for A within {bound:?}");
        }
        collect(w, left.min(Duration::from_millis(500))).await;
    }
}

/// The push the last "A gets a push" took: when it came, its text.
fn taken(w: &World) -> Option<(Instant, String, bool)> {
    let push = w.push.as_ref()?;
    let got = push.received.get(push.taken?)?;
    Some((got.at, got.payload.clone().ok()?, got.applied))
}

/// A notification check's bound: by the push when there was one.
fn notice_bound(w: &World, a: &Args) -> Duration {
    if a.within.is_some() {
        return a.bound();
    }
    match taken(w) {
        Some((at, _, _)) => {
            let after = if w.a.push_content() {
                AFTER_PUSH_CONTENT
            } else {
                AFTER_WAKE
            };
            (at + after).saturating_duration_since(Instant::now())
        }
        None => DEFAULT,
    }
}

/// What A's notifier shows now: the push's groups (applied once), merged
/// with `notices(A)` once the account caught up (woken when offline, as
/// the shell wakes it).
async fn refresh(w: &mut World) -> Result<()> {
    if let Some((_, payload, false)) = taken(w) {
        let groups = w.a.pushed(&w.aid, &payload).await?;
        w.shown.apply_pushed(groups);
        if let Some(push) = w.push.as_mut() {
            if let Some(at) = push.taken {
                push.received[at].applied = true;
            }
        }
    }
    // A logged-out account shows nothing.
    let groups = current(w).await.unwrap_or_default();
    let pushed: Vec<NoticeGroup> = w
        .shown
        .groups
        .iter()
        .filter(|g| g.account == w.aid)
        .filter(|g| !groups.iter().any(|n| n.chat_id == g.chat_id))
        .filter(|_| taken(w).is_some() && w.a.push_content())
        .cloned()
        .collect();
    w.shown.apply_notices(&w.aid, groups);
    w.shown.apply_pushed(pushed);
    Ok(())
}

/// `notices(A)`: woken first when offline.
async fn current(w: &mut World) -> Result<Vec<NoticeGroup>> {
    if !w.online && !w.woken {
        w.a.restore().await?;
        w.woken = true;
        return Ok(
            notices::after_catching_up(w.a.as_ref(), &w.aid, CATCH_UP, tokio::time::sleep).await?,
        );
    }
    Ok(w.a.notices(&w.aid).await?)
}

pub async fn woken(w: &mut World, _: Args) -> Result<()> {
    w.woken = false;
    let was_online = w.online;
    w.online = false;
    let result = refresh(w).await;
    w.online = was_online;
    result
}

pub async fn push_alone(w: &mut World, a: Args) -> Result<()> {
    ensure!(
        w.a.push_content(),
        "the network's push has no content (pushContent)"
    );
    let (_, payload, _) = taken(w).ok_or_else(|| anyhow!("A got no push"))?;
    let chat = w.a_chat(&a.chat(0)?).await?;
    // Without connecting: A stays offline.
    let groups = w.a.pushed(&w.aid, &payload).await?;
    ensure!(
        groups.iter().any(|g| g.chat_id == chat),
        "the push alone shows {:?}, not {chat}",
        groups.iter().map(|g| &g.chat_id).collect::<Vec<_>>()
    );
    w.shown.apply_pushed(groups);
    if let Some(push) = w.push.as_mut() {
        if let Some(at) = push.taken {
            push.received[at].applied = true;
        }
    }
    Ok(())
}

async fn group(w: &mut World, chat: &ChatRef) -> Result<Option<NoticeGroup>> {
    refresh(w).await?;
    let id = w.a_chat(chat).await?;
    Ok(w.shown
        .groups
        .iter()
        .find(|g| g.account == w.aid && g.chat_id == id)
        .cloned())
}

pub async fn has_notification(w: &mut World, a: Args, positive: bool) -> Result<()> {
    let chat = a.chat(0)?;
    let bound = notice_bound(w, &a);
    let started = Instant::now();
    let result: Result<()> = eventually!(bound, {
        let found = group(w, &chat).await?;
        ensure!(
            found.is_some() == positive,
            "A has {} notification for {chat}",
            if positive { "no" } else { "a" }
        );
        Ok(())
    });
    result?;
    if !positive {
        let end = Instant::now() + crate::world::QUIET;
        while Instant::now() < end {
            tokio::time::sleep(crate::world::POLL).await;
            ensure!(
                group(w, &chat).await?.is_none(),
                "a notification for {chat} came up after {:?}",
                started.elapsed()
            );
        }
    }
    Ok(())
}

/// A's notifications, but those of the test account's own unread chats
/// (`World::background`).
fn mine(w: &World) -> usize {
    w.shown
        .groups
        .iter()
        .filter(|g| g.account == w.aid)
        .filter(|g| {
            !w.background
                .as_ref()
                .is_some_and(|b| b.contains(&g.chat_id))
        })
        .count()
}

pub async fn count(w: &mut World, a: Args) -> Result<()> {
    let n = a.n(0)? as usize;
    let bound = notice_bound(w, &a);
    eventually!(bound, {
        refresh(w).await?;
        let have = mine(w);
        ensure!(have == n, "A has {have} notifications, not {n}");
        Ok(())
    })
}

pub async fn none(w: &mut World, a: Args) -> Result<()> {
    let bound = notice_bound(w, &a);
    eventually!(bound, {
        refresh(w).await?;
        let have = mine(w);
        ensure!(have == 0, "A has {have} notifications");
        Ok(())
    })?;
    let end = Instant::now() + crate::world::QUIET;
    while Instant::now() < end {
        tokio::time::sleep(crate::world::POLL).await;
        refresh(w).await?;
        ensure!(mine(w) == 0, "a notification came up: {:?}", w.shown.groups);
    }
    Ok(())
}

async fn shown_for(w: &mut World, a: &Args) -> Result<NoticeGroup> {
    let chat = a.chat(0)?;
    group(w, &chat)
        .await?
        .ok_or_else(|| anyhow!("A has no notification for {chat}"))
}

pub async fn titled(w: &mut World, a: Args) -> Result<()> {
    let bound = notice_bound(w, &a);
    // "B" is B's name as A's account shows it (the mock's B is "B").
    let title = match a.text(1) {
        "B" if !w.b_name().is_empty() => w.b_name().to_owned(),
        text => w.alias(text),
    };
    eventually!(bound, {
        let group = shown_for(w, &a).await?;
        ensure!(group.title == title, "it is titled {:?}", group.title);
        Ok(())
    })
}

pub async fn shows_count(w: &mut World, a: Args) -> Result<()> {
    let bound = notice_bound(w, &a);
    let n = a.n(1)? as usize;
    eventually!(bound, {
        let group = shown_for(w, &a).await?;
        ensure!(
            group.notices.len() == n,
            "it shows {} messages",
            group.notices.len()
        );
        Ok(())
    })
}

pub async fn shows_table(w: &mut World, a: Args) -> Result<()> {
    let bound = notice_bound(w, &a);
    let rows = a.rows()?;
    eventually!(bound, {
        let group = shown_for(w, &a).await?;
        let lines: Vec<(String, String)> = group
            .notices
            .iter()
            .map(|n| (n.sender.clone(), n.text.clone()))
            .collect();
        ensure!(
            lines.len() == rows.len(),
            "it shows {} lines, not {}: {lines:?}",
            lines.len(),
            rows.len()
        );
        for ((from, text), (sender, line)) in rows.iter().zip(&lines) {
            ensure!(w.is(line, &plain(text)), "{line:?} is not {text:?}");
            let sender_ok = match from.as_str() {
                // A direct chat's lines may name nobody: the title is B.
                "B" => sender.is_empty() || w.b_name().is_empty() || sender == w.b_name(),
                "A" => true,
                name => sender == name,
            };
            ensure!(sender_ok, "{line:?} is from {sender:?}, not {from}");
        }
        Ok(())
    })
}

pub async fn replies(w: &mut World, a: Args) -> Result<()> {
    let chat_ref = a.chat(1)?;
    let chat = w.a_chat(&chat_ref).await?;
    if !w.online && !w.woken {
        w.a.restore().await?;
        w.woken = true;
    }
    w.a.reply_from_notice(&w.aid, &chat, &w.tag(a.text(0)))
        .await
        .context("reply_from_notice")?;
    w.shown.dismiss(&w.aid, &chat);
    w.sent_in.insert(a.text(0).to_owned(), chat_ref);
    Ok(())
}

pub async fn marks_read(w: &mut World, a: Args) -> Result<()> {
    let chat = w.a_chat(&a.chat(0)?).await?;
    if !w.online && !w.woken {
        w.a.restore().await?;
        w.woken = true;
    }
    w.a.read_from_notice(&w.aid, &chat)
        .await
        .context("read_from_notice")?;
    w.shown.dismiss(&w.aid, &chat);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flood_wait_is_read_from_the_error() {
        assert_eq!(
            flood_wait("setting the push address: FLOOD_WAIT_576"),
            Some(Duration::from_secs(576))
        );
        assert_eq!(
            flood_wait("FLOOD_WAIT_7 (registerDevice)"),
            Some(Duration::from_secs(7))
        );
        assert_eq!(flood_wait("PHONE_NUMBER_INVALID"), None);
    }
}
