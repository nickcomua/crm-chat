//! Checks on A: the chat list, history, messages, marks, media, typing,
//! presence and the connection, through the trait.

use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, ensure, Context as _, Result};
use crm_chat_core::{
    Activity, ChatPreview, EntityKind, LiveEvent, Message, Presence, ReadMark, Receipt, Sending,
    SharedKind,
};

use super::b::{b_sent_is_elsewhere, elsewhere_chat};
use super::Args;
use crate::sentence::{connection, ChatRef, Kind, MsgRef, Named, Side, State};
use crate::text::{plain, utf16_slice};
use crate::world::{named_topic, World, CONNECT};
use crate::{check, eventually, holds};

/// A forum's topic as A's topic list shows it.
async fn topic_of(w: &World, topic: &str, forum: &str) -> Result<crm_chat_core::ForumTopic> {
    let forums =
        w.a.forums()
            .ok_or_else(|| anyhow!("the network has no forums"))?;
    let forum_id = w.a_chat(&ChatRef::Group(forum.to_owned())).await?;
    let page = forums.forum_topics(&w.aid, &forum_id, None).await?;
    let name = w.alias(topic);
    named_topic(&page.topics, &name)
        .cloned()
        .ok_or_else(|| anyhow!("no topic {name:?}"))
}

/// A row's unread count; a topic's from `Forums`.
async fn unread_of(w: &World, chat: &ChatRef) -> Result<i32> {
    if let ChatRef::Topic { topic, forum } = chat {
        return Ok(topic_of(w, topic, forum).await?.unread);
    }
    Ok(w.row(chat).await?.unread)
}

/// What a row's preview reads; a topic's is its newest message.
async fn preview_of(w: &World, chat: &ChatRef) -> Result<String> {
    if let ChatRef::Topic { topic, forum } = chat {
        let topic = topic_of(w, topic, forum).await?;
        return Ok(topic.last.map(|m| m.text).unwrap_or_default());
    }
    Ok(w.row(chat).await?.text)
}

pub async fn shows_unread(w: &mut World, a: Args) -> Result<()> {
    let chat = a.chat(0)?;
    let n = a.n(1)? as i32;
    // The page shows it read; the network was not told.
    if n == 0 && w.read_here.contains(&w.a_chat(&chat).await?) {
        return Ok(());
    }
    // "0 unread" is a negative: it must stay so.
    check!(n == 0, a.bound(), {
        let unread = unread_of(w, &chat).await?;
        ensure!(unread == n, "{chat} shows {unread} unread, not {n}");
        Ok(())
    })
}

/// The row names a photo, and its file comes: a network may find out only
/// then that there is none (WhatsApp).
pub async fn row_has_photo(w: &mut World, a: Args) -> Result<()> {
    let chat = a.chat(0)?;
    eventually!(a.bound(), {
        let photo = w
            .row(&chat)
            .await?
            .photo
            .ok_or_else(|| anyhow!("{chat} has no photo in the chat list"))?;
        let path = w.a.file_path(&w.aid, photo).await?;
        let size = tokio::fs::metadata(&path).await?.len();
        ensure!(size > 0, "the photo of {chat} is an empty file");
        Ok(())
    })
}

pub async fn is_state(w: &mut World, a: Args, elsewhere: bool) -> Result<()> {
    let chat = a.chat(0)?;
    let state = State::parse(a.text(1))?;
    check!(state.negative(), a.bound(), {
        let row = if elsewhere {
            let (network, id, chat_id) = elsewhere_chat(w, &chat).await?;
            // Nothing unread says nothing while B's messages are still on
            // their way there.
            if matches!(state, State::Read) {
                b_sent_is_elsewhere(w, &chat).await?;
            }
            network
                .chat_previews(&id)
                .await?
                .into_iter()
                .find(|row| row.id == chat_id)
                .ok_or_else(|| anyhow!("A elsewhere does not list {chat}"))?
        } else {
            w.row(&chat).await?
        };
        ensure!(
            state.holds(&row),
            "{chat} is not {state:?}: {}",
            describe(&row)
        );
        Ok(())
    })
}

/// The row as an app that is open has it: the newest `LiveEvent::Preview` of
/// the chat, with nothing asked for again.
pub async fn open_app_shows(w: &mut World, a: Args) -> Result<()> {
    let chat = a.chat(0)?;
    let state = State::parse(a.text(1))?;
    let id = w.a_chat(&chat).await?;
    check!(state.negative(), a.bound(), {
        let log = w.a_log.lock().unwrap_or_else(|e| e.into_inner());
        let row = log
            .iter()
            .rev()
            .find_map(|(_, event)| match event {
                LiveEvent::Preview { preview } if preview.id == id => Some(preview),
                _ => None,
            })
            .ok_or_else(|| anyhow!("the open app was told nothing of {chat}"))?;
        ensure!(
            state.holds(row),
            "the open app does not show {chat} {state:?}: {}",
            describe(row)
        );
        Ok(())
    })
}

fn describe(row: &ChatPreview) -> String {
    format!(
        "pinned {}, archived {}, marked unread {}, muted {}, unread {}",
        row.pinned, row.archived, row.marked_unread, row.muted, row.unread
    )
}

/// Where a row sits in the main list, higher first: pinned, then the
/// newest. Times are in seconds, so two chats written to within the same
/// second tie and neither is above the other: WhatsApp's and Discord's
/// order is that time, and Telegram's own order may put either first.
fn rank(row: &ChatPreview) -> (bool, i32) {
    (row.pinned, row.date)
}

pub async fn is_first(w: &mut World, a: Args) -> Result<()> {
    let chat = a.chat(0)?;
    eventually!(a.bound(), {
        let id = w.a_chat(&chat).await?;
        let rows: Vec<ChatPreview> = w
            .previews()
            .await?
            .into_iter()
            .filter(|r| !r.archived)
            .collect();
        let ours = rows
            .iter()
            .find(|r| r.id == id)
            .ok_or_else(|| anyhow!("{chat} is not in the main list"))?;
        // First: no chat above it (a tie, within the same second, is not
        // above: the network cannot tell them apart).
        if let Some(above) = rows.iter().find(|r| rank(r) > rank(ours)) {
            bail!("{:?} is above {chat}", above.title);
        }
        Ok(())
    })
}

pub async fn in_list(w: &mut World, a: Args, present: bool) -> Result<()> {
    let chat = a.chat(0)?;
    check!(!present, a.bound(), {
        let listed = match w.a_chat(&chat).await {
            Ok(id) => w
                .previews()
                .await?
                .iter()
                .any(|row| row.id == id && !row.archived),
            Err(_) => false,
        };
        ensure!(
            listed == present,
            "{chat} is {}in the chat list",
            if listed { "" } else { "not " }
        );
        Ok(())
    })
}

pub async fn lists(w: &mut World, a: Args, before_connected: bool) -> Result<()> {
    let chat = a.chat(0)?;
    if before_connected {
        // What the client had the moment it was restored (`come_online`),
        // before it could connect. A quick network connects before that
        // first look, so A restarts again, some times, to catch it. The list
        // must be there at every first look; when none came before the
        // connection, that is all this run can tell (and it says so).
        let id = w.a_chat(&chat).await?;
        for look in 0.. {
            let (state, previews) = w
                .restored
                .clone()
                .ok_or_else(|| anyhow!("A was not restored in this scenario"))?;
            ensure!(
                previews.iter().any(|row| row.id == id),
                "A's list does not have {chat} when restored ({state:?})"
            );
            if state != crm_chat_core::Connection::Ready {
                break;
            }
            if look == 4 {
                println!("      A was connected already at each first look, the list there");
                break;
            }
            w.go_offline().await;
            w.come_online(false).await?;
        }
        return Ok(());
    }
    eventually!(a.bound(), {
        let id = w.a_chat(&chat).await?;
        ensure!(
            w.previews().await?.iter().any(|row| row.id == id),
            "A's chat list does not list {chat}"
        );
        Ok(())
    })
}

/// Whether a preview line shows the scenario's text.
fn preview_shows(w: &World, line: &str, text: &str) -> bool {
    w.is(line, text) || line.contains(&w.tag(&plain(&w.expand(text))))
}

pub async fn preview_reads(w: &mut World, a: Args) -> Result<()> {
    let chat = a.chat(0)?;
    eventually!(a.bound(), {
        let text = preview_of(w, &chat).await?;
        ensure!(
            preview_shows(w, &text, a.text(1)),
            "the preview reads {text:?}"
        );
        Ok(())
    })
}

/// Whose the newest message is, as the row says it.
async fn preview_by(w: &mut World, a: Args, own: bool) -> Result<()> {
    let chat = a.chat(0)?;
    eventually!(a.bound(), {
        let by = w.row(&chat).await?.by;
        let fits = by
            .as_deref()
            .is_some_and(|by| (by == ChatPreview::ME) == own);
        ensure!(fits, "the row names {by:?}");
        Ok(())
    })
}

pub async fn preview_by_a(w: &mut World, a: Args) -> Result<()> {
    preview_by(w, a, true).await
}

pub async fn preview_by_b(w: &mut World, a: Args) -> Result<()> {
    preview_by(w, a, false).await
}

pub async fn preview_is_newest(w: &mut World, a: Args) -> Result<()> {
    let chat = a.chat(0)?;
    eventually!(a.bound(), {
        let row = w.row(&chat).await?;
        let history = w.history(&row.id).await?;
        let newest = history
            .last()
            .ok_or_else(|| anyhow!("{chat} has no messages"))?;
        let fits = if newest.text.is_empty() {
            !row.text.is_empty()
        } else {
            row.text.contains(newest.text.trim()) || newest.text.contains(row.text.trim())
        };
        ensure!(
            fits && !row.text.is_empty(),
            "the preview {:?} is not the newest message {:?}",
            row.text,
            newest.text
        );
        Ok(())
    })
}

pub async fn preview_read(w: &mut World, a: Args) -> Result<()> {
    let chat = a.chat(0)?;
    eventually!(a.bound(), {
        let row = w.row(&chat).await?;
        let history = w.history(&row.id).await?;
        let newest = history.last().context("the chat has no messages")?;
        ensure!(
            row_is_about(&row, newest),
            "the preview is of an older message"
        );
        ensure!(
            row.receipt == Receipt::Read,
            "the preview is {:?}",
            row.receipt
        );
        Ok(())
    })
}

#[derive(Debug, Clone, Copy)]
pub enum Draft {
    Here,
    None,
    Elsewhere,
}

pub async fn draft(w: &mut World, a: Args, which: Draft) -> Result<()> {
    let (text, chat) = match which {
        Draft::Here => (a.text(1).to_owned(), a.chat(0)?),
        Draft::None => (String::new(), a.chat(0)?),
        Draft::Elsewhere => (a.text(0).to_owned(), a.chat(1)?),
    };
    check!(matches!(which, Draft::None), a.bound(), {
        let draft = match which {
            Draft::Elsewhere => {
                let (network, id, chat_id) = elsewhere_chat(w, &chat).await?;
                network
                    .chat_previews(&id)
                    .await?
                    .into_iter()
                    .find(|row| row.id == chat_id)
                    .map(|row| row.draft)
                    .ok_or_else(|| anyhow!("A elsewhere does not list {chat}"))?
            }
            _ => w.row(&chat).await?.draft,
        };
        if text.is_empty() {
            ensure!(draft.trim().is_empty(), "{chat} has the draft {draft:?}");
        } else {
            ensure!(w.is(&draft, &text), "{chat} has the draft {draft:?}");
        }
        Ok(())
    })
}

pub async fn among_requests(w: &mut World, a: Args, present: bool) -> Result<()> {
    let chat = a.chat(0)?;
    let requests =
        w.a.requests()
            .ok_or_else(|| anyhow!("the network has no message requests"))?;
    check!(!present, a.bound(), {
        let rows = requests.message_requests(&w.aid).await?;
        let found = match &chat {
            ChatRef::Direct => rows.iter().any(|r| r.title == w.b_name()),
            other => {
                let title = match other {
                    ChatRef::Group(t) | ChatRef::Channel(t) => w.alias(t),
                    _ => String::new(),
                };
                rows.iter().any(|r| r.title == title)
            }
        };
        ensure!(
            found == present,
            "{chat} is {}among A's requests",
            if found { "" } else { "not " }
        );
        Ok(())
    })
}

pub async fn search_lists(w: &mut World, a: Args) -> Result<()> {
    let chat = a.chat(0)?;
    let found = w
        .found_chats
        .clone()
        .ok_or_else(|| anyhow!("A searched no chat list"))?;
    let id = w.a_chat(&chat).await.ok();
    let name = match &chat {
        ChatRef::Direct => w.b_name().to_owned(),
        ChatRef::Group(t) | ChatRef::Channel(t) => w.alias(t),
        _ => String::new(),
    };
    ensure!(
        found
            .iter()
            .any(|f| Some(&f.row.id) == id.as_ref() || (!name.is_empty() && f.row.title == name)),
        "the search lists {:?}",
        found.iter().map(|f| &f.row.title).collect::<Vec<_>>()
    );
    Ok(())
}

pub async fn last_messages(w: &mut World, a: Args) -> Result<()> {
    let n = a.n(0)? as usize;
    let chat = a.chat(1)?;
    let rows = a.rows()?;
    ensure!(
        rows.len() == n,
        "the table has {} rows, not {n}",
        rows.len()
    );
    eventually!(a.bound(), {
        let id = w.a_chat(&chat).await?;
        let history = w.history(&id).await?;
        ensure!(history.len() >= n, "{chat} has {} messages", history.len());
        let last = &history[history.len() - n..];
        for ((from, text), message) in rows.iter().zip(last) {
            ensure!(
                w.is(&message.text, text) && w.from_is(from, message),
                "expected {from}: {text:?}, found {}: {:?}",
                if message.outgoing { "A" } else { "B" },
                w.nonce.shown(&message.text)
            );
        }
        Ok(())
    })
}

/// Pages of a chat, newest first, through `messages(before)`.
async fn pages_of(
    network: &dyn crm_chat_network::Network,
    id: &str,
    chat: &str,
    n: usize,
) -> Result<Vec<Vec<Message>>> {
    let mut pages = vec![network.messages(id, chat, None).await?];
    while pages.len() < n {
        let Some(oldest) = pages.last().and_then(|p| p.first()).map(|m| m.id.clone()) else {
            break;
        };
        let page = network.messages(id, chat, Some(&oldest)).await?;
        if page.is_empty() {
            break;
        }
        pages.push(page);
    }
    Ok(pages)
}

/// The chat must be long enough to page back. When it is not (a run's last
/// scenarios delete it, `delete-chat.feature`), B writes the rest, at a pace
/// a network takes from a person.
pub async fn at_least_pages(w: &mut World, a: Args) -> Result<()> {
    const PACE: Duration = Duration::from_millis(1500);
    const MOST: usize = 320;
    let n = a.n(0)? as usize;
    let id = w.a_chat(&ChatRef::Direct).await?;
    let mut written = 0;
    loop {
        // The newest page, and `n` to page back to.
        let pages = pages_of(w.a.as_ref(), &w.aid, &id, n + 1).await?;
        if pages.len() > n && pages.iter().all(|p| !p.is_empty()) {
            return Ok(());
        }
        ensure!(
            written < MOST,
            "the chat with B has {} pages of history after B wrote {written} messages, the \
             scenario needs {n}",
            pages.len()
        );
        for _ in 0..10 {
            written += 1;
            super::b::send(w, &ChatRef::Direct, &format!("history {written}")).await?;
            tokio::time::sleep(PACE).await;
        }
    }
}

pub async fn pages_join(w: &mut World, _: Args) -> Result<()> {
    ensure!(w.pages.len() >= 2, "A paged back {} pages", w.pages.len());
    for pair in w.pages.windows(2) {
        let (newer, older) = (&pair[0], &pair[1]);
        let (Some(last_older), Some(first_newer)) = (older.last(), newer.first()) else {
            bail!("an empty page");
        };
        ensure!(
            !older.iter().any(|m| newer.iter().any(|n| n.id == m.id)),
            "two pages overlap"
        );
        ensure!(
            last_older.date <= first_newer.date,
            "an older page ends after the next begins"
        );
    }
    Ok(())
}

fn key(w: &World, m: &Message) -> (i32, String) {
    (m.date, w.nonce.shown(&m.text).to_owned())
}

/// A message as both sides can tell it: its date, its text, whether it has
/// a file.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Seen {
    date: i32,
    text: String,
    media: bool,
}

/// The messages of `pages` both sides show: a client's kept copy of a
/// deleted message is its own.
fn seen(w: &World, pages: &[Vec<Message>]) -> Vec<Seen> {
    let mut all: Vec<Seen> = pages
        .iter()
        .flatten()
        // A view-once or timed file goes from one side and not the other
        // (opened, or its time ran out): it is no gap.
        .filter(|m| {
            !m.deleted
                && !m
                    .media
                    .as_ref()
                    .is_some_and(|media| media.destruct.is_some() || media.destroyed)
        })
        .map(|m| Seen {
            date: m.date,
            text: w.nonce.shown(&m.text).to_owned(),
            media: m.media.is_some(),
        })
        .collect();
    all.sort();
    all
}

/// Whether two sides' messages are one: dates a second or two apart (the
/// sides may be told a time rounded differently), and the same text, or a
/// file on either (whose text each side makes up).
fn same_message(a: &Seen, b: &Seen) -> bool {
    (a.date - b.date).abs() <= 2 && (a.text == b.text || a.media || b.media)
}

/// What only one side has, the other matched one to one.
fn unmatched(mine: &[Seen], theirs: &[Seen]) -> (Vec<Seen>, Vec<Seen>) {
    let mut left: Vec<Option<&Seen>> = theirs.iter().map(Some).collect();
    let mut only_mine = Vec::new();
    for m in mine {
        // The same text first, then any file at about that time.
        let at = left
            .iter()
            .position(|t| t.is_some_and(|t| same_message(m, t) && t.text == m.text))
            .or_else(|| {
                left.iter()
                    .position(|t| t.is_some_and(|t| same_message(m, t)))
            });
        match at {
            Some(at) => left[at] = None,
            None => only_mine.push(m.clone()),
        }
    }
    (only_mine, left.into_iter().flatten().cloned().collect())
}

pub async fn same_pages(w: &mut World, a: Args) -> Result<()> {
    let n = a.n(0)? as usize;
    let chat = a.chat(1)?;
    let a_pages = if w.pages.len() >= n {
        w.pages[..n].to_vec()
    } else {
        let id = w.a_chat(&chat).await?;
        pages_of(w.a.as_ref(), &w.aid, &id, n).await?
    };
    let b_id = w.b_chat(&chat).await?;
    let b_pages = pages_of(w.b_other.network.as_ref(), &w.b_other.id, &b_id, n + 1).await?;
    // Ids differ between accounts on some networks: compare dates and texts.
    let mine = seen(w, &a_pages);
    let (oldest, newest) = match (mine.first(), mine.last()) {
        (Some(first), Some(last)) => (first.date, last.date),
        _ => bail!("A has no pages"),
    };
    let theirs = seen(w, &b_pages);
    // Where the devices themselves keep the history (Messenger's encrypted
    // chats) B's may begin later, as after B deleted the chat: that far back
    // there is nothing to compare.
    let whole = b_pages.len() <= n;
    let oldest = match theirs.first().filter(|_| whole) {
        Some(first) if first.date > oldest => {
            ensure!(
                theirs.len() >= a_pages.first().map_or(0, Vec::len),
                "B has only {} messages of the chat to compare A's with",
                theirs.len()
            );
            first.date
        }
        _ => oldest,
    };
    let mine: Vec<Seen> = mine.into_iter().filter(|s| s.date >= oldest).collect();
    // Over the same time (B's pages were read later, and reach further).
    let theirs: Vec<Seen> = theirs
        .into_iter()
        .filter(|s| s.date >= oldest - 2 && s.date <= newest + 2)
        .collect();
    let (only_mine, only_theirs) = unmatched(&mine, &theirs);
    // At the edges the other side's neighbour may fall just outside.
    let inside = |s: &Seen| s.date > oldest + 2 && s.date < newest - 2;
    let only_mine: Vec<Seen> = only_mine.into_iter().filter(inside).collect();
    let only_theirs: Vec<Seen> = only_theirs.into_iter().filter(inside).collect();
    if !only_mine.is_empty() || !only_theirs.is_empty() {
        let show = |these: &[Seen]| -> Vec<String> {
            these
                .iter()
                .take(8)
                .map(|s| {
                    format!(
                        "{} {:?}",
                        s.date,
                        s.text.chars().take(30).collect::<String>()
                    )
                })
                .collect()
        };
        bail!(
            "A's last {n} pages have {} messages, B's {} over the same time; only A's: {:?}; only B's: {:?}",
            mine.len(),
            theirs.len(),
            show(&only_mine),
            show(&only_theirs)
        );
    }
    Ok(())
}

pub async fn same_first(w: &mut World, a: Args) -> Result<()> {
    let chat = a.chat(0)?;
    let first = w
        .first_message
        .clone()
        .ok_or_else(|| anyhow!("A did not page back to the first message"))?
        .ok_or_else(|| anyhow!("A found no first message"))?;
    let id = w.a_chat(&chat).await?;
    let jump =
        w.a.jump()
            .ok_or_else(|| anyhow!("the network has no jump"))?;
    let around = jump.messages_around(&w.aid, &id, &first).await?;
    let mine = around
        .iter()
        .find(|m| m.id == first)
        .ok_or_else(|| anyhow!("A cannot load its first message {first}"))?;
    let b_id = w.b_chat(&chat).await?;
    let theirs = match w.b_other.network.backfill() {
        Some(backfill) => {
            let first = backfill
                .first_message(&w.b_other.id, &b_id)
                .await?
                .ok_or_else(|| anyhow!("B finds no first message"))?;
            let jump = w
                .b_other
                .network
                .jump()
                .ok_or_else(|| anyhow!("the network has no jump"))?;
            jump.messages_around(&w.b_other.id, &b_id, &first)
                .await?
                .into_iter()
                .find(|m| m.id == first)
                .ok_or_else(|| anyhow!("B cannot load its first message"))?
        }
        None => bail!("B's network has no firstMessage"),
    };
    // Each side has its own copy, dated when that copy was made.
    let ((mine_at, mine_text), (their_at, their_text)) = (key(w, mine), key(w, &theirs));
    ensure!(
        mine_text == their_text && (mine_at - their_at).abs() <= 2,
        "A's first message {:?} is not B's {:?}",
        key(w, mine),
        key(w, &theirs)
    );
    Ok(())
}

pub async fn sees_newest(w: &mut World, a: Args) -> Result<()> {
    let chat = a.chat(0)?;
    eventually!(a.bound(), {
        let id = w.a_chat(&chat).await?;
        ensure!(
            !w.history(&id).await?.is_empty(),
            "{chat} shows no messages"
        );
        Ok(())
    })
}

fn backfill_done(events: &[LiveEvent]) -> Vec<u32> {
    events
        .iter()
        .filter_map(|e| match e {
            LiveEvent::Backfill { done, .. } => Some(*done),
            _ => None,
        })
        .collect()
}

pub async fn background_moves(w: &mut World, a: Args) -> Result<()> {
    let since = w.action_at;
    eventually!(a.bound(), {
        let done = backfill_done(&w.a_events(since));
        let first = done.first().copied().unwrap_or(0);
        ensure!(
            done.iter().any(|d| *d > first) || (done.len() == 1 && first > 0),
            "the background download counts {done:?}"
        );
        Ok(())
    })
}

pub async fn background_stops(w: &mut World, a: Args) -> Result<()> {
    let seconds = a.n(0)? as u64;
    let start = Instant::now();
    let before = backfill_done(&w.a_events(w.action_at)).last().copied();
    tokio::time::sleep(Duration::from_secs(seconds)).await;
    let after = backfill_done(&w.a_events(start));
    ensure!(
        after.iter().all(|d| Some(*d) == before),
        "the background download moved on: {before:?} then {after:?}"
    );
    Ok(())
}

pub async fn unread_mention(w: &mut World, a: Args, present: bool) -> Result<()> {
    let chat = a.chat(0)?;
    check!(!present, a.bound(), {
        let found = w.row(&chat).await?.mentions > 0;
        ensure!(
            found == present,
            "{chat} shows {}unread mention",
            if found { "an " } else { "no " }
        );
        Ok(())
    })
}

pub async fn sees(w: &mut World, a: Args, from_a: bool) -> Result<()> {
    let chat = a.chat(1)?;
    let text = a.text(0).to_owned();
    let message = MsgRef {
        what: Named::Text(text.clone()),
        chat: Some(chat.clone()),
    };
    let since = w.action_at;
    eventually!(a.bound(), {
        let (_, found) = w.find(&message).await?;
        // Everything in A's own notes is A's: Telegram marks a message A
        // forwarded there from B incoming, shown as its origin's.
        let mine = found.outgoing || (chat == ChatRef::Notes && found.forward.is_some());
        ensure!(
            mine == from_a,
            "{text:?} is {}",
            if mine { "A's" } else { "not A's" }
        );
        if !from_a {
            ensure!(
                w.from_is("B", &found),
                "{text:?} is not from B: its sender is {:?}, B is {:?}",
                found.sender.as_ref().map(|s| s.name.as_str()),
                w.b_name()
            );
        }
        if a.within.is_some() && w.online && !from_a {
            let live = w.a_events(since).iter().any(
                |e| matches!(e, LiveEvent::Message { message, .. } if w.is(&message.text, &text)),
            );
            ensure!(
                live,
                "{text:?} is in the history but did not come on A's updates"
            );
        }
        Ok(())
    })
}

pub async fn is_from_b(w: &mut World, a: Args) -> Result<()> {
    let message = a.msg(0)?;
    eventually!(a.bound(), {
        let (_, found) = w.find(&message).await?;
        ensure!(w.from_is("B", &found), "it is from {:?}", found.sender);
        Ok(())
    })
}

pub async fn quotes(w: &mut World, a: Args, deleted: bool) -> Result<()> {
    let message = a.msg(0)?;
    eventually!(a.bound(), {
        let (chat, found) = w.find(&message).await?;
        let reply = found.reply.clone().ok_or_else(|| {
            anyhow!(
                "it quotes nothing (id {}, edited {}, deleted {})",
                found.id,
                found.edited,
                found.deleted
            )
        })?;
        if deleted {
            let history = w.history(&chat).await?;
            let target = history.iter().find(|m| m.id == reply.message_id);
            ensure!(
                target.is_none_or(|m| m.deleted) || reply.text.is_empty(),
                "it quotes {:?}, which is not deleted",
                reply.text
            );
        } else {
            ensure!(
                w.is(&reply.text, a.text(1)) || reply.text.contains(&plain(a.text(1))),
                "it quotes {:?}",
                reply.text
            );
        }
        Ok(())
    })
}

pub async fn now_reads(w: &mut World, a: Args) -> Result<()> {
    let message = a.msg(0)?;
    eventually!(a.bound(), {
        let (_, found) = w.find(&message).await?;
        ensure!(
            w.is(&found.text, a.text(1)) && found.edited,
            "it reads {:?}, edited {}",
            found.text,
            found.edited
        );
        Ok(())
    })
}

pub async fn keeps_earlier(w: &mut World, a: Args) -> Result<()> {
    let message = a.msg(0)?;
    eventually!(a.bound(), {
        let (_, found) = w.find(&message).await?;
        ensure!(
            found.earlier.iter().any(|e| w.is(e, a.text(1))),
            "its earlier texts are {:?}",
            found.earlier
        );
        Ok(())
    })
}

pub async fn a_has_once(w: &mut World, a: Args) -> Result<()> {
    let text = a.text(0).to_owned();
    let chat = w.a_chat(&a.chat(1)?).await?;
    holds!(a.bound(), {
        let history = w.history(&chat).await?;
        let count = history.iter().filter(|m| w.is(&m.text, &text)).count();
        ensure!(count == 1, "A has {text:?} {count} times");
        Ok(())
    })
}

pub async fn gone(w: &mut World, a: Args) -> Result<()> {
    let forgets = w.a.delete_chats().is_none_or(|d| d.forgets_history());
    if w.chat_deleted && !forgets {
        println!("  the network keeps a deleted chat's messages: not checked");
        return Ok(());
    }
    let mut message = a.msg(0)?;
    message.chat = Some(a.chat(1)?);
    holds!(a.bound(), {
        let chat = w.a_chat(&w.chat_of(&message)).await?;
        let history = w.history(&chat).await?;
        let found = w.pick(&chat, &history, &message);
        ensure!(found.is_err(), "it is still there");
        Ok(())
    })
}

pub async fn marked_deleted(w: &mut World, a: Args) -> Result<()> {
    let mut message = a.msg(0)?;
    message.chat = Some(a.chat(1)?);
    eventually!(a.bound(), {
        let (_, found) = w.find(&message).await?;
        // Secret media the network destroyed stays as this client's copy.
        let destroyed = found.media.as_ref().is_some_and(|m| m.destroyed);
        ensure!(found.deleted || destroyed, "it is not marked deleted");
        Ok(())
    })
}

/// Whether two reactions are the same emoji: a network may drop the
/// variation selector (Instagram answers "❤" for "❤️").
pub(crate) fn same_emoji(a: &str, b: &str) -> bool {
    let bare = |text: &str| {
        text.chars()
            .filter(|c| *c != '\u{fe0f}')
            .collect::<String>()
    };
    bare(a) == bare(b)
}

pub async fn reaction(w: &mut World, a: Args, side: Side) -> Result<()> {
    let message = a.msg(0)?;
    let emoji = a.text(1).to_owned();
    eventually!(a.bound(), {
        let (_, found) = w.find(&message).await?;
        let r = found
            .reactions
            .iter()
            .find(|r| same_emoji(&r.emoji, &emoji))
            .ok_or_else(|| anyhow!("no {emoji} on it: {:?}", found.reactions))?;
        match side {
            Side::A => ensure!(r.chosen, "the {emoji} is not A's"),
            Side::B => ensure!(r.count > i32::from(r.chosen), "the {emoji} is only A's"),
        }
        Ok(())
    })
}

pub async fn no_reactions(w: &mut World, a: Args) -> Result<()> {
    let message = a.msg(0)?;
    holds!(a.bound(), {
        let (_, found) = w.find(&message).await?;
        ensure!(found.reactions.is_empty(), "it shows {:?}", found.reactions);
        Ok(())
    })
}

pub async fn forwarded_from_b(w: &mut World, a: Args) -> Result<()> {
    let message = a.msg(0)?;
    eventually!(a.bound(), {
        let (_, found) = w.find(&message).await?;
        let forward = found
            .forward
            .clone()
            .ok_or_else(|| anyhow!("it is not forwarded"))?;
        if !w
            .a
            .forwards()
            .is_some_and(|forwards| forwards.names_origin())
        {
            ensure!(
                forward.from.is_empty() && forward.source.is_empty(),
                "this network names no origin, and it says {:?}",
                forward.from
            );
            return Ok(());
        }
        ensure!(
            w.b_name().is_empty() || forward.from == w.b_name(),
            "it was forwarded from {:?}",
            forward.from
        );
        Ok(())
    })
}

#[derive(Debug, Clone, Copy)]
pub enum Style {
    Bold,
    Spoiler,
}

/// Whether `m` has an entity of `style` over `text`.
pub fn has_entity(m: &Message, style: Style, text: &str) -> bool {
    m.entities.iter().any(|e| {
        let kind = match style {
            Style::Bold => matches!(e.kind, EntityKind::Bold),
            Style::Spoiler => matches!(e.kind, EntityKind::Spoiler),
        };
        kind && utf16_slice(&m.text, e.offset, e.length).as_deref() == Some(plain(text).as_str())
    })
}

pub async fn entity(w: &mut World, a: Args, style: Style) -> Result<()> {
    let message = a.msg(0)?;
    eventually!(a.bound(), {
        let (_, found) = w.find(&message).await?;
        ensure!(
            has_entity(&found, style, a.text(1)),
            "no {style:?} over {:?}: {:?}",
            a.text(1),
            found.entities
        );
        Ok(())
    })
}

pub async fn translation(w: &mut World, a: Args) -> Result<()> {
    let text = w
        .translation
        .clone()
        .ok_or_else(|| anyhow!("A translated nothing"))?;
    ensure!(
        text.to_lowercase().contains(&a.text(1).to_lowercase()),
        "the translation reads {text:?}"
    );
    Ok(())
}

pub async fn custom_emoji(w: &mut World, a: Args) -> Result<()> {
    let message = a.msg(0)?;
    let emojis =
        w.a.custom_emojis()
            .ok_or_else(|| anyhow!("the network has no custom emoji"))?;
    let stickers =
        w.a.stickers()
            .ok_or_else(|| anyhow!("the network has no stickers"))?;
    let pack = stickers
        .sticker_pack_named(&w.aid, &w.alias(a.text(1)))
        .await?;
    eventually!(a.bound(), {
        let (_, found) = w.find(&message).await?;
        let ids: Vec<String> = found
            .entities
            .iter()
            .filter_map(|e| match &e.kind {
                EntityKind::CustomEmoji { id } => Some(id.clone()),
                _ => None,
            })
            .collect();
        ensure!(!ids.is_empty(), "it has no custom emoji");
        let found = emojis.custom_emoji(&w.aid, &ids).await?;
        ensure!(
            found
                .iter()
                .any(|e| pack.stickers.iter().any(|s| s.file_id == e.file_id)),
            "its custom emoji are not from {:?}",
            pack.title
        );
        Ok(())
    })
}

pub async fn counts_comments(w: &mut World, a: Args) -> Result<()> {
    let message = a.msg(0)?;
    let n = a.n(1)? as i32;
    eventually!(a.bound(), {
        let (_, found) = w.find(&message).await?;
        ensure!(
            found.comments.unwrap_or(0) == n,
            "it counts {:?} comments",
            found.comments
        );
        Ok(())
    })
}

async fn b_topic(w: &World) -> Result<crm_chat_core::SavedTopic> {
    let topics =
        w.a.saved_topic_list()
            .ok_or_else(|| anyhow!("the network has no savedTopics"))?;
    let name = w.b_name().to_owned();
    topics
        .saved_topics(&w.aid)
        .await?
        .into_iter()
        .find(|t| t.title == name)
        .ok_or_else(|| anyhow!("A's notes have no source {name:?}"))
}

pub async fn notes_source(w: &mut World, a: Args) -> Result<()> {
    eventually!(a.bound(), { b_topic(w).await.map(|_| ()) })
}

pub async fn notes_include(w: &mut World, a: Args) -> Result<()> {
    let topics =
        w.a.saved_topic_list()
            .ok_or_else(|| anyhow!("the network has no savedTopics"))?;
    eventually!(a.bound(), {
        let topic = b_topic(w).await?;
        let page = topics.saved_topic_messages(&w.aid, &topic.id, None).await?;
        ensure!(
            page.messages.iter().any(|m| w.is(&m.text, a.text(0))),
            "the notes from B do not include {:?}",
            a.text(0)
        );
        Ok(())
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Sending,
    Sent,
    Delivered,
    Read,
    SentOrFailed,
    Played,
}

/// Whether a chat's `read_outbox` mark covers `message`, as the page reads
/// it (`isRead` in `web/src/threadView.ts`; `ReadMark` in `crm_chat_core`).
pub(crate) fn read_up_to(message: &crm_chat_core::Message, mark: &str) -> bool {
    crm_chat_core::ReadMark::parse(mark).covers(&message.id, i64::from(message.date))
}

/// Whether a chat's row is about `message`, so that the row's receipt is that
/// message's. The row is read a moment before the history and may still be
/// about the message before, which the other side read long ago.
pub(crate) fn row_is_about(row: &ChatPreview, message: &Message) -> bool {
    let (shown, text) = (row.text.trim(), message.text.trim());
    if text.is_empty() {
        return row.date >= message.date;
    }
    !shown.is_empty() && (shown.contains(text) || text.contains(shown))
}

/// Whether the other side has read `message`, one of this side's, as the
/// chat's row and its history say. A mark by time counts whole seconds: of
/// the newest message, sent in the second of the one before it, it says
/// nothing, and only the row's own receipt does.
pub(crate) fn is_read(message: &Message, row: &ChatPreview, history: &[Message]) -> bool {
    let mut own = history.iter().rev().filter(|m| m.outgoing);
    let newest = own.next().is_some_and(|m| m.id == message.id);
    if newest && row_is_about(row, message) && row.receipt == Receipt::Read {
        return true;
    }
    let that_second = match ReadMark::parse(&row.read_outbox) {
        ReadMark::Until(at) | ReadMark::UpToId(at) => at == i64::from(message.date),
        ReadMark::Unknown => return false,
    };
    let unsure = newest && that_second && own.next().is_some_and(|m| m.date == message.date);
    !unsure && read_up_to(message, &row.read_outbox)
}

pub async fn mark(w: &mut World, a: Args, mark: Mark, positive: bool) -> Result<()> {
    let message = a.msg(0)?;
    check!(!positive, a.bound(), {
        // Messenger's client has no message of a file before it is up. What
        // the page does then (`web/src/outgoingKept.ts`: the file shows as
        // not sent) is the UI half's; here nothing may be left.
        if w.upload_unlisted && mark == Mark::SentOrFailed && positive {
            let chat = w.a_chat(&w.chat_of(&message)).await?;
            let there = w.pick(&chat, &w.history(&chat).await?, &message);
            ensure!(
                !there.is_ok_and(|found| found.sending == Some(Sending::Pending)),
                "{message:?} is stuck"
            );
            return Ok(());
        }
        let (chat, found) = w.find(&message).await?;
        let holds = match mark {
            Mark::Sending => found.sending == Some(Sending::Pending),
            Mark::Sent => found.sending.is_none() && !found.id.is_empty(),
            Mark::SentOrFailed => !matches!(found.sending, Some(Sending::Pending)),
            Mark::Played => found.media.as_ref().is_some_and(|m| m.listened),
            Mark::Delivered | Mark::Read => {
                let row = w.row_of(&chat).await?;
                let history = w.history(&chat).await?;
                let newest_own = history
                    .iter()
                    .rev()
                    .find(|m| m.outgoing)
                    .map(|m| m.id.clone());
                let read = is_read(&found, &row, &history);
                match mark {
                    Mark::Read => read,
                    _ => {
                        read || (newest_own.as_deref() == Some(found.id.as_str())
                            && row_is_about(&row, &found)
                            && row.receipt == Receipt::Delivered)
                    }
                }
            }
        };
        ensure!(
            holds == positive,
            "it is {}marked {mark:?}",
            if holds { "" } else { "not " }
        );
        Ok(())
    })
}

#[derive(Debug, Clone, Copy)]
pub enum Received {
    Kind,
    Seconds,
    Album,
}

/// B's file as A sees it. A GIF is looked for as a video only where the
/// network has no kind of its own for the MP4 a phone's GIF is
/// (`Network::arrives_as`).
pub async fn receives(w: &mut World, a: Args, what: Received) -> Result<()> {
    let (kind, n, chat) = match what {
        Received::Kind => (a.kind(0)?, None, a.chat(1)?),
        Received::Seconds => (Kind::Voice, Some(a.n(0)?), a.chat(1)?),
        Received::Album => (Kind::Photo, Some(a.n(0)?), a.chat(1)?),
    };
    let since = w.started;
    eventually!(a.bound(), {
        let id = w.a_chat(&chat).await?;
        let history = w.history(&id).await?;
        let fresh: Vec<&Message> = history
            .iter()
            .filter(|m| {
                !m.outgoing
                    && m.date >= since
                    && !w.before_media.contains(&m.id)
                    && w.is_kind(m, kind)
            })
            .collect();
        match what {
            Received::Kind => ensure!(!fresh.is_empty(), "no {kind:?} from B in {chat}"),
            Received::Seconds => {
                let want = n.unwrap_or(0) as i32;
                ensure!(
                    fresh.iter().any(|m| m
                        .media
                        .as_ref()
                        .is_some_and(|x| (x.duration - want).abs() <= 1)),
                    "no voice message of {want} s from B: {:?}",
                    fresh
                        .iter()
                        .filter_map(|m| m.media.as_ref().map(|x| x.duration))
                        .collect::<Vec<_>>()
                );
            }
            Received::Album => {
                let want = n.unwrap_or(0) as usize;
                let mut albums: std::collections::HashMap<&str, usize> = Default::default();
                for m in &fresh {
                    if let Some(album) = &m.album {
                        *albums.entry(album.as_str()).or_default() += 1;
                    }
                }
                ensure!(
                    albums.values().any(|c| *c == want),
                    "no album of {want} photos from B: {albums:?}"
                );
            }
        }
        Ok(())
    })
}

pub async fn downloads_whole(w: &mut World, a: Args) -> Result<()> {
    let message = a.msg(0)?;
    // Looked up anew until it matches: until B's file arrives, the last one
    // in the chat may be an earlier run's.
    eventually!(a.bound(), {
        let (_, found) = w.find(&message).await?;
        let media = found
            .media
            .clone()
            .ok_or_else(|| anyhow!("it has no file"))?;
        let sent = w
            .sent_bytes
            .iter()
            .find(|((side, kind), _)| {
                *side == Side::B && w.a.arrives_as(kind.media()) == media.kind
            })
            .map(|(_, bytes)| bytes.clone())
            .ok_or_else(|| anyhow!("B sent no {:?} in this scenario", media.kind))?;
        let path = crate::world::within(CONNECT * 5, "the download", async {
            Ok(w.a.file_path(&w.aid, media.file_id).await?)
        })
        .await?;
        let bytes = tokio::fs::read(&path).await?;
        crate::files::same_file(w.a.as_ref(), media.kind, &bytes, &sent)
            .map_err(|error| anyhow!("A's download: {error}"))
    })
}

pub async fn caption(w: &mut World, a: Args) -> Result<()> {
    let message = a.msg(0)?;
    eventually!(a.bound(), {
        let (_, found) = w.find(&message).await?;
        let caption = found
            .media
            .as_ref()
            .map(|m| m.caption.as_str())
            .unwrap_or("");
        ensure!(
            w.is(&found.text, a.text(1)) || w.is(caption, a.text(1)),
            "its caption is {:?}",
            found.text
        );
        Ok(())
    })
}

pub async fn belongs_to_pack(w: &mut World, a: Args) -> Result<()> {
    let message = a.msg(0)?;
    let stickers =
        w.a.stickers()
            .ok_or_else(|| anyhow!("the network has no stickers"))?;
    let pack = stickers
        .sticker_pack_named(&w.aid, &w.alias(a.text(1)))
        .await?;
    eventually!(a.bound(), {
        let (_, found) = w.find(&message).await?;
        let set = found.media.as_ref().and_then(|m| m.set_id.clone());
        ensure!(
            set.as_deref() == Some(pack.id.as_str()),
            "it is from the set {set:?}"
        );
        Ok(())
    })
}

pub async fn progress(w: &mut World, a: Args, upload: bool) -> Result<()> {
    let message = a.msg(0)?;
    let since = w.action_at;
    if !upload {
        // Start the download, as opening the message does.
        let (_, found) = w.find(&message).await?;
        if let Some(media) = found.media {
            let network = w.a.clone();
            let id = w.aid.clone();
            w.uploads.push(tokio::spawn(async move {
                let _ = network.file_path(&id, media.file_id).await;
            }));
        }
    }
    eventually!(a.bound(), {
        let file = if upload {
            None
        } else {
            w.find(&message).await?.1.media.map(|m| m.file_id)
        };
        let seen = w.a_events(since).iter().any(|e| match e {
            LiveEvent::Progress {
                file_id,
                done,
                total,
                upload: up,
                ..
            } => {
                *up == upload
                    && file.is_none_or(|f| f == *file_id)
                    && *done >= 0
                    && (*total == 0 || *done <= *total)
            }
            _ => false,
        });
        ensure!(
            seen,
            "no {} progress",
            if upload { "upload" } else { "download" }
        );
        Ok(())
    })
}

pub async fn shared(w: &mut World, a: Args, kind: SharedKind) -> Result<()> {
    let chat = a.chat(0)?;
    let message = a.msg(1)?;
    let profiles =
        w.a.profiles()
            .ok_or_else(|| anyhow!("the network has no profile"))?;
    eventually!(a.bound(), {
        let id = w.a_chat(&chat).await?;
        let (_, found) = w.find(&message).await?;
        let page = profiles.shared_media(&w.aid, &id, kind, None, None).await?;
        ensure!(
            page.messages.iter().any(|m| m.id == found.id),
            "the shared {kind:?} of {chat} do not include it ({} items)",
            page.messages.len()
        );
        Ok(())
    })
}

pub async fn shared_link(w: &mut World, a: Args) -> Result<()> {
    let chat = a.chat(0)?;
    let link = plain(a.text(1));
    let profiles =
        w.a.profiles()
            .ok_or_else(|| anyhow!("the network has no profile"))?;
    eventually!(a.bound(), {
        let id = w.a_chat(&chat).await?;
        let page = profiles
            .shared_media(&w.aid, &id, SharedKind::Links, None, None)
            .await?;
        ensure!(
            page.messages.iter().any(|m| m.text.contains(&link)),
            "the shared links of {chat} do not include {link:?}"
        );
        Ok(())
    })
}

pub async fn sees_activity(w: &mut World, a: Args, activity: Option<Activity>) -> Result<()> {
    let chat = a.chat(0)?;
    let since = w.action_at;
    eventually!(a.bound(), {
        let id = w.a_chat(&chat).await?;
        // As the page has it (`web/src/activity.ts`): a message of B's ends
        // what B was doing, whether the network says so or not.
        let events: Vec<(Instant, Activity)> = w
            .a_log
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .filter(|(at, _)| *at >= since)
            .filter_map(|(at, e)| match e {
                LiveEvent::Activity(x) if x.chat_id == id => Some((*at, x.action)),
                LiveEvent::Message { chat_id, message } if *chat_id == id && !message.outgoing => {
                    Some((*at, Activity::Cancel))
                }
                _ => None,
            })
            .collect();
        match activity {
            Some(want) => ensure!(
                events.iter().any(|(_, got)| *got == want),
                "A sees no {want:?} in {chat}: {events:?}"
            ),
            None => {
                // A `Cancel`, or the last activity ran out (6 s).
                let done = match events.last() {
                    Some((_, Activity::Cancel)) | None => true,
                    Some((at, _)) => at.elapsed() > Duration::from_secs(6),
                };
                ensure!(done, "A still sees B {:?}", events.last());
            }
        }
        Ok(())
    })
}

pub async fn sees_b_online(w: &mut World, a: Args, online: bool) -> Result<()> {
    let since = w.action_at;
    eventually!(a.bound(), {
        let id = w.a_chat(&ChatRef::Direct).await?;
        let last = w
            .a_events(since)
            .into_iter()
            .filter_map(|e| match e {
                LiveEvent::Status { chat_id, status } if chat_id == id => Some(status),
                _ => None,
            })
            .next_back();
        let status = match (last, w.a.online_status()) {
            (Some(status), _) => status,
            (None, Some(presence)) => presence.presence(&w.aid, &id).await?,
            (None, None) => bail!("A has no presence of B"),
        };
        ensure!(
            (status == Presence::Online) == online,
            "A sees B {status:?}"
        );
        Ok(())
    })
}

pub async fn connection_reports(w: &mut World, a: Args) -> Result<()> {
    let states = connection(a.text(0))?;
    let since = w.action_at;
    eventually!(a.bound(), {
        let reported = w
            .a_events(since)
            .iter()
            .any(|e| matches!(e, LiveEvent::Connection { state } if states.contains(state)));
        if reported {
            return Ok(());
        }
        let now = w.connection().await?;
        ensure!(
            states.contains(&now),
            "A's connection is {now:?}, not {states:?}"
        );
        Ok(())
    })
}

#[cfg(test)]
mod page_tests {
    use super::{unmatched, Seen};

    fn seen(date: i32, text: &str, media: bool) -> Seen {
        Seen {
            date,
            text: text.into(),
            media,
        }
    }

    #[test]
    fn pages_match_a_second_apart_and_files_by_time() {
        let mine = [
            seen(10, "a", false),
            seen(20, "Mock tune", true),
            seen(31, "b", false),
        ];
        let theirs = [
            seen(10, "a", false),
            seen(20, "", true),
            seen(30, "b", false),
            seen(40, "c", false),
        ];
        let (only_mine, only_theirs) = unmatched(&mine, &theirs);
        assert!(only_mine.is_empty());
        assert_eq!(only_theirs, [seen(40, "c", false)]);
    }
}

#[cfg(test)]
mod tests {
    use super::{is_read, row_is_about};
    use crm_chat_core::{Message, Receipt};
    use crm_chat_network::testing::preview;

    #[test]
    fn a_row_of_the_message_before_says_nothing_of_the_new_one() {
        let message = |text: &str, date| Message {
            text: text.into(),
            date,
            ..Message::default()
        };
        let mut row = preview("chat", 0, false);
        row.text = "You: tick 1 (crm-chat ab3cd)".into();
        assert!(row_is_about(&row, &message("tick 1 (crm-chat ab3cd)", 100)));
        assert!(!row_is_about(
            &row,
            &message("tick 2 (crm-chat ab3cd)", 100)
        ));
        // A photo without words is known by its time.
        assert!(row_is_about(&row, &message("", 100)));
        assert!(!row_is_about(&row, &message("", 101)));
        row.text.clear();
        assert!(!row_is_about(&row, &message("tick 1", 100)));
    }

    #[test]
    fn a_time_says_nothing_of_the_second_message_of_that_second() {
        let own = |id: &str, date| Message {
            id: id.into(),
            text: id.into(),
            date,
            outgoing: true,
            ..Message::default()
        };
        let mut row = preview("chat", 0, false);
        row.text = "two".into();
        for mark in ["100", "@100"] {
            row.read_outbox = mark.into();
            row.receipt = Receipt::Delivered;
            let both = [own("one", 100), own("two", 100)];
            assert!(is_read(&both[0], &row, &both));
            assert!(!is_read(&both[1], &row, &both));
            // Alone in its second, the time is its own.
            assert!(is_read(&both[1], &row, &[own("one", 99), own("two", 100)]));
            row.receipt = Receipt::Read;
            assert!(is_read(&both[1], &row, &both));
        }
    }
}
