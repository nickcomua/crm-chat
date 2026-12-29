//! A: setup and actions, through the trait on test account A.

use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, ensure, Context as _, Result};
use base64::Engine;
use crm_chat_core::{
    Activity, ChatKind, Connection, LinkTarget, LiveEvent, NewPoll, Schedule, SendOptions, Sending,
    Upload,
};
use crm_chat_network::Network;

use super::Args;
use crate::eventually;
use crate::sentence::{ChatRef, Kind, MsgRef, Named, Side};
use crate::world::{generated_media, peer, topic_id, World, DEFAULT};

/// Above this many bytes, a file goes up in parts.
const INLINE: usize = 4 * 1024 * 1024;
const PART: usize = 1024 * 1024;

fn now() -> i32 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i32)
        .unwrap_or_default()
}

pub async fn has_chat_with_b(w: &mut World, _: Args) -> Result<()> {
    if !w.online {
        // The list is read through the client: open it (not yet `Ready`).
        w.come_online(false).await?;
    }
    let id = w.a_chat(&ChatRef::Direct).await?;
    let listed = eventually!(Duration::from_secs(10), {
        ensure!(
            w.previews().await?.iter().any(|row| row.id == id),
            "no chat"
        );
        Ok(())
    });
    if listed.is_err() {
        // A run before may have ended with the chat deleted: B begins it
        // again.
        super::b::send(w, &ChatRef::Direct, "hello again").await?;
    }
    let row = eventually!(w.run.connect, {
        w.previews()
            .await?
            .into_iter()
            .find(|row| row.id == id)
            .ok_or_else(|| anyhow!("A's chat list has no chat {id} with B"))
    })?;
    fresh(w, &row).await?;
    use crm_chat_network::peer::Peer;
    w.b.view(&crm_chat_network::peer::Conversation::Direct)
        .await
        .context("B's chat with A")?;
    Ok(())
}

/// A real chat keeps what earlier scenarios left in it: each starts read,
/// unmuted, not marked unread and with nothing pinned, as a fresh chat
/// would be.
async fn fresh(w: &World, row: &crm_chat_core::ChatPreview) -> Result<()> {
    let id = &row.id;
    // A server (`RunForums`) holds no messages itself: its topics do
    // (`fresh_topics`).
    let holds = !(row.forum && w.a.run_forums().is_some());
    let pins = holds && w.a.message_pins().is_some();
    if !(row.marked_unread || row.unread > 0 || row.muted || pins) {
        return Ok(());
    }
    // The list may be what the client kept from before: telling the network
    // waits until it is connected.
    let _ = eventually!(w.run.connect, {
        let state = w.connection().await?;
        ensure!(
            state == crm_chat_core::Connection::Ready,
            "A's connection is {state:?}"
        );
        Ok(())
    });
    // The mark first, as `A reads` does.
    if row.marked_unread {
        if let Some(marks) = w.a.mark_unread() {
            marks.set_chat_read(&w.aid, id, true).await?;
        }
    }
    if holds && row.unread > 0 {
        // Until the row says 0: the network may count the read only once
        // its server has it, and a message from the scenario before may come
        // in after the history was read. A count left over would be added
        // to what the next checks count.
        for _ in 0..3 {
            let history = w.history(id).await?;
            w.a.mark_read(&w.aid, id, &incoming(&history)).await?;
            let read = eventually!(Duration::from_secs(10), {
                let now = w.row_of(id).await?;
                ensure!(
                    now.unread == 0,
                    "{} still shows {} unread",
                    now.title,
                    now.unread
                );
                Ok(())
            });
            if read.is_ok() {
                break;
            }
        }
    }
    if row.muted {
        if let Some(mute) = w.a.mute() {
            mute.set_muted(&w.aid, id, false).await?;
        }
    }
    if let Some(pins) = w.a.message_pins().filter(|_| holds) {
        for _ in 0..5 {
            let Some(pinned) = pins.pinned_message(&w.aid, id).await? else {
                break;
            };
            pins.set_message_pinned(&w.aid, id, &pinned.id, false)
                .await?;
        }
    }
    Ok(())
}

/// Reads what earlier runs left unread in a forum's topics, whose counts
/// are their own.
async fn fresh_topics(w: &World, forum: &str) -> Result<()> {
    let Some(forums) = w.a.forums() else {
        return Ok(());
    };
    for topic in forums.forum_topics(&w.aid, forum, None).await?.topics {
        if topic.unread == 0 {
            continue;
        }
        let id = topic_id(w.a.as_ref(), &w.aid, forum, &topic.info.name).await?;
        let history = w.history(&id).await?;
        w.a.mark_read(&w.aid, &id, &incoming(&history)).await?;
    }
    eventually!(Duration::from_secs(10), {
        let topics = forums.forum_topics(&w.aid, forum, None).await?.topics;
        let unread = topics
            .iter()
            .filter(|topic| topic.unread != 0)
            .map(|topic| (&topic.info.name, topic.unread))
            .collect::<Vec<_>>();
        ensure!(unread.is_empty(), "topics still unread: {unread:?}");
        Ok(())
    })
}

pub async fn in_group(w: &mut World, a: Args, forum: bool) -> Result<()> {
    if !w.online {
        w.come_online(false).await?;
    }
    let alias = a.text(0);
    // No group configured and none of that title: the run makes one (a
    // forum: below).
    if !forum && !w.run.config.aliases.contains_key(alias) && w.run.groups.title(alias).is_none() {
        crate::world::ready(w.a.as_ref(), &w.aid, w.run.connect).await;
        let rows = w.previews().await?;
        if !rows
            .iter()
            .any(|row| row.title == alias && row.kind == ChatKind::Group)
        {
            let run = w.run.clone();
            run.groups.ensure(&run, alias).await?;
        }
    }
    // A forum it can make in the app: the run's one, with B in it.
    if forum && w.a.run_forums().is_some() && !w.run.config.aliases.contains_key(alias) {
        crate::world::ready(w.a.as_ref(), &w.aid, w.run.connect).await;
        let run = w.run.clone();
        run.servers.ensure(&run, alias).await?;
        run.servers.ensure_topic(&run).await?;
        run.servers.let_b_in(&run).await?;
    }
    let title = w.alias(alias);
    let row = eventually!(w.run.connect, {
        w.previews()
            .await?
            .into_iter()
            .find(|row| row.title == title && row.kind == ChatKind::Group)
            .ok_or_else(|| anyhow!("A is not in a group titled {title:?}"))
    })?;
    ensure!(!forum || row.forum, "{title:?} is not a forum");
    fresh(w, &row).await?;
    if forum {
        fresh_topics(w, &row.id).await?;
    }
    // The scenario uses this group: it is no background chat, even if an
    // earlier scenario left it unread when A came online.
    if let Some(background) = w.background.as_mut() {
        background.remove(&row.id);
    }
    let chat = ChatRef::Group(a.text(0).to_owned());
    w.b_chat(&chat).await.context("B is not in it")?;
    Ok(())
}

pub async fn stranger(w: &mut World, _: Args) -> Result<()> {
    let third = w
        .run
        .third
        .clone()
        .ok_or_else(|| anyhow!("the run has no third account"))?;
    third.network.restore().await?;
    w.b = Arc::new(peer("B (stranger)", &third, ""));
    w.b_other = third;
    w.stranger = true;
    w.start_b_pump();
    Ok(())
}

pub async fn not_in_channel(w: &mut World, a: Args) -> Result<()> {
    if !w.online {
        w.come_online(false).await?;
    }
    let title = w.alias(a.text(0));
    let found = w
        .previews()
        .await?
        .into_iter()
        .find(|row| row.title == title && row.kind == ChatKind::Channel);
    if let Some(row) = found {
        let leave =
            w.a.delete_chats()
                .ok_or_else(|| anyhow!("A is in {title:?} and the network cannot leave it"))?;
        leave.delete_chat(&w.aid, &row.id, false).await?;
    }
    eventually!(DEFAULT, {
        let rows = w.previews().await?;
        ensure!(
            !rows
                .iter()
                .any(|row| row.title == title && row.kind == ChatKind::Channel),
            "A is still in {title:?}"
        );
        Ok(())
    })
}

/// A is in the channel: it joins by the channel's public link when it is
/// not (a scenario before may have left it).
pub async fn in_channel(w: &mut World, a: Args) -> Result<()> {
    if !w.online {
        w.come_online(false).await?;
    }
    let title = w.alias(a.text(0));
    let listed = |rows: &[crm_chat_core::ChatPreview]| {
        rows.iter()
            .any(|row| row.title == title && row.kind == ChatKind::Channel)
    };
    if listed(&w.previews().await?) {
        return Ok(());
    }
    let joining =
        w.a.joining()
            .ok_or_else(|| anyhow!("A is not in {title:?} and the network has no join"))?;
    let url = w
        .run
        .config
        .channel_links(a.text(0))
        .public
        .ok_or_else(|| anyhow!("A is not in {title:?} and it has no public link"))?;
    let chat = match joining.open_link(&w.aid, &url).await? {
        LinkTarget::Chat { chat, .. } | LinkTarget::Message { chat, .. } => chat.id,
        other => bail!("the link to {title:?} opened {other:?}"),
    };
    joining.join_chat(&w.aid, &chat).await?;
    eventually!(DEFAULT, {
        ensure!(listed(&w.previews().await?), "A is not in {title:?} yet");
        Ok(())
    })
}

pub async fn online(w: &mut World, _: Args) -> Result<()> {
    w.come_online(true).await?;
    // A scenario before may have left ghost mode on.
    if w.a.ghost() {
        let _ = w.a.set_ghost(&w.aid, false).await;
    }
    Ok(())
}

pub async fn offline(w: &mut World, _: Args) -> Result<()> {
    w.go_offline().await;
    Ok(())
}

pub async fn comes_online(w: &mut World, _: Args) -> Result<()> {
    w.come_online(true).await
}

pub async fn restarts(w: &mut World, _: Args) -> Result<()> {
    w.go_offline().await;
    w.come_online(false).await
}

pub async fn restarts_while_uploading(w: &mut World, a: Args) -> Result<()> {
    let message = a.msg(0)?;
    let since = w.upload_at;
    eventually!(Duration::from_secs(60), {
        // By the last word of it: one that is over is not in the middle.
        let uploading = w
            .a_events(since)
            .iter()
            .rev()
            .find_map(|event| match event {
                LiveEvent::Progress {
                    upload: true,
                    complete,
                    done,
                    total,
                    ..
                } => Some(!complete && done < total),
                _ => None,
            })
            .unwrap_or(false);
        let (listed, pending) = match w.find(&message).await {
            Ok((_, found)) => (true, found.sending == Some(Sending::Pending)),
            Err(_) => (false, false),
        };
        ensure!(uploading || pending, "nothing is uploading");
        w.upload_unlisted = !listed;
        Ok(())
    })?;
    w.go_offline().await;
    w.come_online(false).await
}

pub async fn loses_network(w: &mut World, _: Args) -> Result<()> {
    w.a.lose_network(&w.aid, true).await?;
    w.network_lost = true;
    Ok(())
}

pub async fn network_back(w: &mut World, _: Args) -> Result<()> {
    // The client is not told: it reconnects by itself.
    w.a.lose_network(&w.aid, false).await?;
    w.network_lost = false;
    let reading = std::mem::take(&mut w.reading);
    if reading.is_empty() {
        return Ok(());
    }
    eventually!(Duration::from_secs(60), {
        let state = w.a.connection(&w.aid).await?;
        ensure!(state == Connection::Ready, "A is {state:?}");
        Ok(())
    })?;
    // As the page does (`retryReads` in web/src/main.ts).
    for read in reading {
        if read.told.await?.is_err() && !w.ghost_in(&read.chat).await {
            w.a.mark_read(&w.aid, &read.chat, &read.ids).await?;
        }
    }
    Ok(())
}

/// A read mark waits, and ghost mode is to come on before it can go: where
/// A's client is connected again by itself, the scenario proves nothing.
async fn still_waits(w: &World) -> Result<()> {
    if !w.reading.is_empty() {
        let state = w.a.connection(&w.aid).await?;
        ensure!(
            state != Connection::Ready,
            "A's network was back before ghost mode came on: run it again"
        );
    }
    Ok(())
}

/// Hands A's client the rules the page would (`ghostRules` in
/// web/src/ghost.ts), for what it tells late.
async fn tell_rules(w: &World) {
    let direct = w.a_chat(&ChatRef::Direct).await.ok();
    let (all, with_b, here) = (w.ghost, w.ghost_with_b, w.ghost_here.clone());
    let rules = move |chat: &str| {
        let of_b = with_b.filter(|_| direct.as_deref() == Some(chat));
        here.contains(chat) || of_b.unwrap_or(all)
    };
    w.a.ghost_rules(&w.aid, std::sync::Arc::new(rules));
}

pub async fn network_changes(w: &mut World, _: Args) -> Result<()> {
    w.a.drop_connections(&w.aid).await?;
    w.a.network_changed(&w.aid).await?;
    w.network_lost = false;
    Ok(())
}

pub async fn seconds_pass(_: &mut World, a: Args) -> Result<()> {
    tokio::time::sleep(Duration::from_secs(a.n(0)? as u64)).await;
    Ok(())
}

pub async fn has_open(w: &mut World, a: Args) -> Result<()> {
    let chat = w.a_chat(&a.chat(0)?).await?;
    w.open
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(chat.clone());
    // Opening a chat reads what it shows.
    let history = w.history(&chat).await?;
    let ids = incoming(&history);
    if w.ghost_in(&chat).await {
        reads_quietly(w, chat, &ids).await?;
    } else if !ids.is_empty() {
        w.a.mark_read(&w.aid, &chat, &ids).await?;
    }
    if !w.ghost {
        let told = w.a.set_in_use(&w.aid, true).await;
        if w.a.online_status().is_some() {
            told?;
        }
    }
    Ok(())
}

/// Reading in ghost mode: by the network's client where nobody else learns of
/// it, else on the page alone, which no network shows.
async fn reads_quietly(w: &mut World, chat: String, ids: &[String]) -> Result<()> {
    match w.a.private_reading() {
        Some(quiet) => quiet.read_privately(&w.aid, &chat, ids).await?,
        None => drop(w.read_here.insert(chat)),
    }
    Ok(())
}

fn incoming(history: &[crm_chat_core::Message]) -> Vec<String> {
    history
        .iter()
        .filter(|m| !m.outgoing)
        .map(|m| m.id.clone())
        .collect()
}

pub async fn reads(w: &mut World, a: Args) -> Result<()> {
    let chat_ref = a.chat(0)?;
    let chat = w.a_chat(&chat_ref).await?;
    // What B just sent there may still be on its way to A (a real network
    // delivers in a second or two): give it that long, then read what came.
    if w.online {
        let sent: Vec<String> = w
            .sent_in
            .iter()
            .filter(|(text, to)| **to == chat_ref && w.b_sent_in.contains_key(*text))
            .map(|(text, _)| text.clone())
            .collect();
        let _ = eventually!(crate::world::ARRIVAL, {
            let history = w.history(&chat).await?;
            let missing = sent
                .iter()
                .filter(|text| !history.iter().any(|m| !m.outgoing && w.is(&m.text, text)))
                .count();
            ensure!(missing == 0, "{missing} of B's messages have not come yet");
            Ok(())
        });
    }
    // A chat marked unread by hand: reading it clears the mark, as the
    // shells do on opening it (not in ghost mode, where nothing is told).
    // Looked at first: the client may clear its own mark on reading, but
    // not the network's.
    let ghost = w.ghost_in(&chat).await;
    let marks = w.a.mark_unread().filter(|_| !ghost);
    let marked = match marks {
        Some(_) => w
            .previews()
            .await?
            .iter()
            .any(|row| row.id == chat && row.marked_unread),
        None => false,
    };
    // The mark goes first: a client may take reading as clearing its own
    // mark, and then not tell the network.
    if let (Some(marks), true) = (marks, marked) {
        marks.set_chat_read(&w.aid, &chat, true).await?;
    }
    let history = w.history(&chat).await?;
    // The page asks for no read mark in ghost mode. Telegram's client holds
    // one back by itself while the whole account is in it: that is asked.
    let own = w.a.network() == crm_chat_core::Network::Telegram
        && w.ghost_with_b.is_none()
        && w.ghost_here.is_empty();
    let ids = incoming(&history);
    if ghost && !own {
        return reads_quietly(w, chat, &ids).await;
    }
    if w.network_lost {
        // Not before the client knows its connection is gone.
        let _ = eventually!(Duration::from_secs(3), {
            let state = w.a.connection(&w.aid).await?;
            ensure!(state != Connection::Ready, "A is still connected");
            Ok(())
        });
        let (network, id) = (w.a.clone(), w.aid.clone());
        let told = tokio::spawn({
            let (chat, ids) = (chat.clone(), ids.clone());
            async move { network.mark_read(&id, &chat, &ids).await }
        });
        w.reading.push(crate::world::Reading { chat, ids, told });
        return Ok(());
    }
    w.a.mark_read(&w.aid, &chat, &ids).await?;
    Ok(())
}

pub async fn reads_before_history(w: &mut World, a: Args) -> Result<()> {
    let chat = w.a_chat(&a.chat(0)?).await?;
    let kept = w
        .kept
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&chat)
        .cloned()
        .ok_or_else(|| anyhow!("A read no history of {chat} before the restart"))?;
    w.a.mark_read(&w.aid, &chat, &incoming(&kept)).await?;
    Ok(())
}

#[derive(Debug, Clone, Copy)]
pub enum Send {
    Plain,
    Silent,
    WhenOnline,
}

/// B's chat with sound on. Telegram's silence is read from B's notification,
/// and a chat muted at B (by itself, or with all of B's private chats) makes
/// none.
async fn unmute_at_b(w: &World, chat: &ChatRef) -> Result<()> {
    let other = &w.b_other;
    let Some(mute) = other.network.mute() else {
        return Ok(());
    };
    let id = w.b_chat(chat).await?;
    let rows = other.network.chat_previews(&other.id).await?;
    if rows.iter().any(|row| row.id == id && row.muted) {
        mute.set_muted(&other.id, &id, false).await?;
    }
    Ok(())
}

pub async fn sends(w: &mut World, a: Args, how: Send) -> Result<()> {
    let text = a.text(0).to_owned();
    let chat_ref = a.chat(1)?;
    let options = match how {
        Send::Plain => SendOptions::default(),
        Send::Silent => SendOptions {
            silent: true,
            schedule: None,
            ..Default::default()
        },
        Send::WhenOnline => {
            ensure!(w.a.scheduling().is_some(), "the network has no scheduling");
            SendOptions {
                silent: false,
                schedule: Some(Schedule::WhenOnline),
                ..Default::default()
            }
        }
    };
    if matches!(how, Send::Silent) {
        unmute_at_b(w, &chat_ref).await?;
    }
    send_text(w, &chat_ref, &text, None, &options).await?;
    if matches!(how, Send::Plain) && w.online {
        // What comes next is ordered after it: wait until the network has
        // it (a real network numbers messages as they reach it).
        let _ = w
            .find_arrived(&MsgRef {
                what: Named::Text(text.clone()),
                chat: Some(chat_ref.clone()),
            })
            .await;
    }
    Ok(())
}

pub(super) async fn send_text(
    w: &mut World,
    chat_ref: &ChatRef,
    text: &str,
    reply_to: Option<&str>,
    options: &SendOptions,
) -> Result<crm_chat_core::Message> {
    let chat = w.a_chat(chat_ref).await?;
    let sent = crate::world::within(Duration::from_secs(60), "sending", async {
        Ok(w.a
            .send_message(&w.aid, &chat, &w.expand(&w.tag(text)), reply_to, options)
            .await?)
    })
    .await?;
    if sent.sending == Some(Sending::Pending) {
        let mut waiting = w.waiting.lock().unwrap_or_else(|e| e.into_inner());
        waiting.push((chat, sent.clone()));
    }
    w.sent_in.insert(crate::text::plain(text), chat_ref.clone());
    w.sent_in.insert(text.to_owned(), chat_ref.clone());
    Ok(sent)
}

pub async fn sends_numbered(w: &mut World, a: Args) -> Result<()> {
    let n = a.n(0)?;
    let prefix = a.text(1).to_owned();
    let chat_ref = a.chat(2)?;
    for i in 1..=n {
        let text = format!("{prefix} {i}");
        send_text(w, &chat_ref, &text, None, &SendOptions::default()).await?;
        let message = MsgRef {
            what: Named::Text(text.clone()),
            chat: Some(chat_ref.clone()),
        };
        // Each after the network took the one before.
        eventually!(DEFAULT, {
            let (_, found) = w.find(&message).await?;
            ensure!(found.sending.is_none(), "{text:?} is still being sent");
            Ok(())
        })?;
    }
    Ok(())
}

#[derive(Debug, Clone, Copy)]
pub enum Size {
    Sample,
    Megabytes,
    Seconds,
}

/// What a sent music file's tags say, as the page reads them
/// (web/src/songTags.ts), and its cover.
pub const SONG: (&str, &str, i32) = ("Test song", "crm-chat", 3);
pub const COVER: &[u8] = include_bytes!("../../samples/cover.jpg");

/// A file as an upload: inline, or in parts through `upload_part`.
pub async fn upload(
    network: &dyn Network,
    id: &str,
    kind: Kind,
    name: String,
    bytes: &[u8],
    caption: String,
    duration: i32,
) -> Result<Upload> {
    let engine = base64::engine::general_purpose::STANDARD;
    let (data, part) = if bytes.len() <= INLINE {
        (engine.encode(bytes), None)
    } else {
        let mut part: Option<String> = None;
        for (index, chunk) in bytes.chunks(PART).enumerate() {
            let name = network
                .upload_part(
                    id,
                    part.as_deref(),
                    (index * PART) as u64,
                    &engine.encode(chunk),
                )
                .await?;
            part = Some(name);
        }
        (String::new(), part)
    };
    let music = kind == Kind::Music;
    Ok(Upload {
        kind: kind.media(),
        name,
        data,
        part,
        caption,
        width: 0,
        height: 0,
        duration: if music { SONG.2 } else { duration },
        self_destruct: (kind == Kind::ViewOnce).then_some(0),
        waveform: String::new(),
        thumbnail: music.then(|| crm_chat_core::UploadThumbnail {
            data: engine.encode(COVER),
            width: 320,
            height: 320,
        }),
        title: if music { SONG.0.into() } else { String::new() },
        performer: if music { SONG.1.into() } else { String::new() },
        reply_to: None,
        options: SendOptions::default(),
        spoiler: false,
    })
}

pub async fn sends_media(w: &mut World, a: Args, size: Size) -> Result<()> {
    let (kind, seconds, megabytes, chat_at) = match size {
        Size::Sample => (a.kind(0)?, None, None, 1),
        Size::Megabytes => (a.kind(0)?, None, Some(a.n(1)? as usize), 2),
        Size::Seconds => (Kind::Voice, Some(a.n(0)? as i32), None, 1),
    };
    let chat = w.a_chat(&a.chat(chat_at)?).await?;
    let (name, bytes) = match megabytes {
        Some(mb) => (
            kind.sample().to_owned(),
            generated_media(kind, mb * 1000 * 1000),
        ),
        None => w.sample(kind, seconds),
    };
    let upload = upload(
        w.a.as_ref(),
        &w.aid,
        kind,
        name,
        &bytes,
        String::new(),
        seconds.unwrap_or(0),
    )
    .await?;
    w.sent_bytes.insert((Side::A, kind), bytes);
    // The send goes on in the background: a big one is still uploading
    // while the next steps look at its progress, or restart the app.
    let network = w.a.clone();
    let id = w.aid.clone();
    let started = Instant::now();
    w.upload_at = Instant::now();
    w.uploads.push(tokio::spawn(async move {
        let _ = network.send_media(&id, &chat, upload).await;
    }));
    let message = MsgRef {
        what: Named::Last(Side::A, kind),
        chat: Some(a.chat(chat_at)?),
    };
    eventually!(Duration::from_secs(60), {
        // Where a file has no row before it is up, its progress shows it on
        // its way. Only for a document, which the restart in the middle of an
        // upload sends: a later look at A's last video must find the new one.
        let uploading = megabytes.is_some()
            && kind == Kind::Document
            && w.a_events(w.upload_at)
                .iter()
                .any(|event| matches!(event, LiveEvent::Progress { upload: true, .. }));
        if uploading {
            return Ok(());
        }
        let (_, found) = w.find(&message).await?;
        ensure!(
            found.date as i64 >= now() as i64 - 120,
            "no new {kind:?} yet"
        );
        Ok(())
    })
    .with_context(|| format!("A's {kind:?} did not show ({:?})", started.elapsed()))
}

pub async fn sends_sticker(w: &mut World, a: Args) -> Result<()> {
    let stickers =
        w.a.stickers()
            .ok_or_else(|| anyhow!("the network has no stickers"))?;
    let chat = w.a_chat(&a.chat(1)?).await?;
    let pack = stickers
        .sticker_pack_named(&w.aid, &w.alias(a.text(0)))
        .await?;
    let sticker = pack
        .stickers
        .into_iter()
        .next()
        .ok_or_else(|| anyhow!("the pack is empty"))?;
    stickers.send_sticker(&w.aid, &chat, sticker, None).await?;
    Ok(())
}

pub async fn sends_own_sticker(w: &mut World, a: Args) -> Result<()> {
    let stickers =
        w.a.stickers()
            .ok_or_else(|| anyhow!("the network has no stickers"))?;
    let chat = w.a_chat(&a.chat(0)?).await?;
    for pack in stickers.sticker_packs(&w.aid).await? {
        let pack = stickers.sticker_pack(&w.aid, &pack.id).await?;
        if let Some(sticker) = pack.stickers.into_iter().next() {
            stickers.send_sticker(&w.aid, &chat, sticker, None).await?;
            return Ok(());
        }
    }
    bail!("A has no stickers")
}

pub async fn replies(w: &mut World, a: Args) -> Result<()> {
    let message = a.msg(0)?;
    let chat_ref = w.chat_of(&message);
    let (_, original) = w.find_arrived(&message).await?;
    send_text(
        w,
        &chat_ref,
        a.text(1),
        Some(&original.id),
        &SendOptions::default(),
    )
    .await?;
    Ok(())
}

pub async fn edits(w: &mut World, a: Args) -> Result<()> {
    let edits =
        w.a.edits()
            .ok_or_else(|| anyhow!("the network has no edit"))?;
    let message = a.msg(0)?;
    let (chat, found) = w.find_arrived(&message).await?;
    let text = a.text(1).to_owned();
    edits
        .edit_message(&w.aid, &chat, &found.id, &w.tag(&text))
        .await?;
    let chat_ref = w.chat_of(&message);
    w.sent_in.insert(crate::text::plain(&text), chat_ref);
    w.ids
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(crate::text::plain(&text), (chat, found.id));
    Ok(())
}

pub async fn deletes(w: &mut World, a: Args) -> Result<()> {
    let deletes =
        w.a.deletes()
            .ok_or_else(|| anyhow!("the network has no delete"))?;
    let (chat, found) = w.find_arrived(&a.msg(0)?).await?;
    deletes
        .delete_messages(&w.aid, &chat, &[found.id], true)
        .await?;
    Ok(())
}

pub async fn forgets_deleted(w: &mut World, a: Args) -> Result<()> {
    let kept =
        w.a.kept_deletes()
            .ok_or_else(|| anyhow!("the network keeps no deleted messages"))?;
    let chat = w.a_chat(&a.chat(0)?).await?;
    kept.clear_deleted(&w.aid, &chat).await?;
    Ok(())
}

pub async fn reacts(w: &mut World, a: Args, add: bool) -> Result<()> {
    let (chat, found) = w.find_arrived(&a.msg(1)?).await?;
    w.a.react(&w.aid, &chat, &found.id, a.text(0), add).await?;
    Ok(())
}

pub async fn forwards(w: &mut World, a: Args) -> Result<()> {
    let forwards =
        w.a.forwards()
            .ok_or_else(|| anyhow!("the network has no forward"))?;
    let (from, found) = w.find_arrived(&a.msg(0)?).await?;
    let to = w.a_chat(&a.chat(1)?).await?;
    forwards
        .forward_messages(&w.aid, &from, &[found.id], &to)
        .await?;
    Ok(())
}

pub async fn pins_message(w: &mut World, a: Args, pinned: bool) -> Result<()> {
    let pins =
        w.a.message_pins()
            .ok_or_else(|| anyhow!("the network has no pinMessages"))?;
    let (chat, found) = w.find_arrived(&a.msg(0)?).await?;
    pins.set_message_pinned(&w.aid, &chat, &found.id, pinned)
        .await?;
    Ok(())
}

pub async fn pins_chat(w: &mut World, a: Args, pinned: bool) -> Result<()> {
    let pins =
        w.a.pin_chats()
            .ok_or_else(|| anyhow!("the network has no pinChats"))?;
    let row = w.row(&a.chat(0)?).await?;
    pins.set_pinned(&w.aid, &row.id, pinned, row.archived)
        .await?;
    Ok(())
}

pub async fn archives(w: &mut World, a: Args, on: bool) -> Result<()> {
    let archive =
        w.a.archive()
            .ok_or_else(|| anyhow!("the network has no archive"))?;
    let chat = w.a_chat(&a.chat(0)?).await?;
    archive.set_archived(&w.aid, &chat, on).await?;
    Ok(())
}

pub async fn marks_unread(w: &mut World, a: Args) -> Result<()> {
    let mark =
        w.a.mark_unread()
            .ok_or_else(|| anyhow!("the network has no markUnread"))?;
    let chat = w.a_chat(&a.chat(0)?).await?;
    mark.set_chat_read(&w.aid, &chat, false).await?;
    Ok(())
}

pub async fn mutes(w: &mut World, a: Args, on: bool) -> Result<()> {
    let mute =
        w.a.mute()
            .ok_or_else(|| anyhow!("the network has no mute"))?;
    let chat = w.a_chat(&a.chat(0)?).await?;
    mute.set_muted(&w.aid, &chat, on).await?;
    Ok(())
}

pub async fn sets_draft(w: &mut World, a: Args) -> Result<()> {
    let chat = w.a_chat(&a.chat(1)?).await?;
    w.a.set_draft(&w.aid, &chat, &w.tag(a.text(0))).await?;
    Ok(())
}

pub async fn typing(w: &mut World, a: Args, activity: Activity) -> Result<()> {
    let typing =
        w.a.typing()
            .ok_or_else(|| anyhow!("the network has no typing"))?;
    // In ghost mode the page does not report typing (decision 4 of
    // "Reconciled with the scenarios"); the network must not either.
    let chat = w.a_chat(&a.chat(0)?).await?;
    if w.ghost_in(&chat).await {
        return Ok(());
    }
    typing.chat_action(&w.aid, &chat, activity).await?;
    Ok(())
}

pub async fn plays(w: &mut World, a: Args) -> Result<()> {
    let (chat, found) = w.find_arrived(&a.msg(0)?).await?;
    let media = found
        .media
        .clone()
        .ok_or_else(|| anyhow!("the message has no media"))?;
    if !w.ghost_in(&chat).await {
        let listened =
            w.a.listened()
                .ok_or_else(|| anyhow!("the network has no listened"))?;
        listened.open_content(&w.aid, &chat, &found.id).await?;
    }
    w.a.file_path(&w.aid, media.file_id).await?;
    Ok(())
}

pub async fn opens(w: &mut World, a: Args) -> Result<()> {
    let secret =
        w.a.secret_media()
            .ok_or_else(|| anyhow!("the network has no secretMedia"))?;
    let (chat, found) = w.find_arrived(&a.msg(0)?).await?;
    let opened = secret.open_secret(&w.aid, &chat, &found.id).await?;
    if let Some(media) = opened.media.or(found.media) {
        w.a.file_path(&w.aid, media.file_id).await?;
    }
    Ok(())
}

pub async fn translates(w: &mut World, a: Args) -> Result<()> {
    let translate =
        w.a.translation()
            .ok_or_else(|| anyhow!("the network has no translate"))?;
    let (chat, found) = w.find_arrived(&a.msg(0)?).await?;
    let translation = translate.translate(&w.aid, &chat, &found.id, "en").await?;
    w.translation = Some(translation.text);
    Ok(())
}

fn search(w: &World) -> Result<&dyn crm_chat_network::Search> {
    w.a.search()
        .ok_or_else(|| anyhow!("the network has no search"))
}

/// The texts this scenario sent that a search for `query` should find
/// (`from_b`: only B's).
fn searched_for(w: &World, query: &str, from_b: bool) -> Vec<String> {
    w.sent_in
        .keys()
        .filter(|text| text.contains(query) && (!from_b || w.b_sent_in.contains_key(*text)))
        .cloned()
        .collect()
}

/// How long a network may take to find a message it was just sent (Discord
/// took more than half a minute, live).
const INDEXED: Duration = Duration::from_secs(120);
/// The longest wait between two searches. Discord refuses more than a few in
/// a row.
const SEARCH_AGAIN: Duration = Duration::from_secs(8);

/// A real network's search finds a message some time after it was sent:
/// searches again, less and less often, until it finds all of `texts` or
/// [`INDEXED`] is over, then takes what it finds.
async fn search_settled<F, Fut>(
    w: &World,
    texts: &[String],
    search: F,
) -> Result<Vec<(String, crm_chat_core::Message)>>
where
    F: Fn() -> Fut,
    Fut: std::future::Future<Output = Result<Vec<(String, crm_chat_core::Message)>>>,
{
    let deadline = Instant::now() + INDEXED;
    let mut wait = Duration::from_secs(1);
    loop {
        let answer = search().await;
        let all = answer.as_ref().is_ok_and(|found| {
            texts
                .iter()
                .all(|text| found.iter().any(|(_, m)| w.is(&m.text, text)))
        });
        if all || Instant::now() >= deadline {
            return answer;
        }
        tokio::time::sleep(wait).await;
        wait = (wait * 2).min(SEARCH_AGAIN);
    }
}

pub async fn searches_chat(w: &mut World, a: Args, _: bool) -> Result<()> {
    let chat = w.a_chat(&a.chat(0)?).await?;
    let texts = searched_for(w, a.text(1), false);
    let search = search(w)?;
    let found = search_settled(w, &texts, || async {
        Ok(search
            .search_chat_messages(&w.aid, &chat, a.text(1))
            .await?
            .into_iter()
            .map(|m| (chat.clone(), m))
            .collect())
    })
    .await?;
    w.found = Some(found);
    Ok(())
}

pub async fn searches_all(w: &mut World, a: Args) -> Result<()> {
    let texts = searched_for(w, a.text(0), false);
    let search = search(w)?;
    let found = search_settled(w, &texts, || async {
        Ok(search
            .search_messages(&w.aid, a.text(0))
            .await?
            .into_iter()
            .map(|found| (found.chat_id, found.message))
            .collect())
    })
    .await?;
    w.found = Some(found);
    Ok(())
}

pub async fn searches_from_b(w: &mut World, a: Args, with_text: bool) -> Result<()> {
    let chat = w.a_chat(&a.chat(0)?).await?;
    let search = search(w)?;
    let name = w.b_name().to_owned();
    let members = search.chat_members(&w.aid, &chat, &name).await?;
    let b = members
        .iter()
        .find(|member| member.name == name)
        .or(members.first())
        .ok_or_else(|| anyhow!("the member search finds no {name:?}"))?;
    let query = if with_text { a.text(1) } else { "" };
    let texts = searched_for(w, query, true);
    let found = search_settled(w, &texts, || async {
        Ok(search
            .search_chat_from(&w.aid, &chat, query, Some(&b.id))
            .await?
            .into_iter()
            .map(|m| (chat.clone(), m))
            .collect())
    })
    .await?;
    w.found = Some(found);
    Ok(())
}

pub async fn searches_chat_list(w: &mut World, _: Args) -> Result<()> {
    let name = w.b_name().to_owned();
    ensure!(
        !name.is_empty(),
        "B's name is not known (names.b in the configuration)"
    );
    w.found_chats = Some(search(w)?.search_chats(&w.aid, &name).await?);
    Ok(())
}

pub async fn pages_back(w: &mut World, a: Args) -> Result<()> {
    let chat = w.a_chat(&a.chat(0)?).await?;
    let n = a.n(1)?;
    let mut pages = vec![w.history(&chat).await?];
    for _ in 0..n {
        let oldest = pages
            .last()
            .and_then(|page| page.first())
            .map(|m| m.id.clone())
            .ok_or_else(|| anyhow!("the history ended after {} pages", pages.len()))?;
        let page = w.a.messages(&w.aid, &chat, Some(&oldest)).await?;
        ensure!(
            !page.is_empty(),
            "the history ended after {} pages",
            pages.len()
        );
        pages.push(page);
    }
    w.pages = pages;
    Ok(())
}

pub async fn pages_to_first(w: &mut World, a: Args) -> Result<()> {
    let backfill =
        w.a.backfill()
            .ok_or_else(|| anyhow!("the network has no firstMessage"))?;
    let chat = w.a_chat(&a.chat(0)?).await?;
    w.first_message = Some(backfill.first_message(&w.aid, &chat).await?);
    Ok(())
}

/// The poll asking `question` in A's chats where it was sent (else the chat
/// with B): its chat and message. B's poll may still be on its way.
pub async fn find_poll(w: &World, question: &str) -> Result<(String, crm_chat_core::Message)> {
    let chat_ref = w.sent_in.get(question).cloned().unwrap_or(ChatRef::Direct);
    let chat = w.a_chat(&chat_ref).await?;
    crate::eventually!(crate::world::ARRIVAL, {
        let history = w.history(&chat).await?;
        history
            .into_iter()
            .rev()
            .find(|m| m.poll.as_ref().is_some_and(|p| w.is(&p.question, question)))
            .map(|m| (chat.clone(), m))
            .ok_or_else(|| anyhow!("no poll {question:?} in {chat}"))
    })
}

pub async fn votes(w: &mut World, a: Args, count: usize) -> Result<()> {
    let polls =
        w.a.polls()
            .ok_or_else(|| anyhow!("the network has no polls"))?;
    let question = a.text(count).to_owned();
    let (chat, message) = find_poll(w, &question).await?;
    let poll = message.poll.clone().unwrap_or_default();
    let mut ids = Vec::new();
    for at in 0..count {
        let option = a.text(at);
        ids.push(
            poll.options
                .iter()
                .find(|o| o.text == option)
                .map(|o| o.id)
                .ok_or_else(|| anyhow!("the poll has no option {option:?}"))?,
        );
    }
    polls.vote(&w.aid, &chat, &message.id, &ids).await?;
    Ok(())
}

/// A makes a poll with several answers, or a quiz with one right.
pub async fn creates_poll(w: &mut World, a: Args, quiz: bool) -> Result<()> {
    let polls =
        w.a.polls()
            .ok_or_else(|| anyhow!("the network has no polls"))?;
    let chat_ref = a.chat(if quiz { 3 } else { 2 })?;
    let chat = w.a_chat(&chat_ref).await?;
    let options = options(a.text(1));
    let right = |option: &String| quiz && option == a.text(2);
    let poll = NewPoll {
        question: w.tag(a.text(0)),
        correct: options.iter().position(right).map(|place| place as i32),
        options,
        anonymous: false,
        multiple: !quiz,
        quiz,
        explanation: String::new(),
        duration: 0,
        open: false,
        about: String::new(),
        photo: None,
        option_photos: Vec::new(),
    };
    polls
        .send_poll(&w.aid, &chat, &poll, &SendOptions::default())
        .await?;
    w.sent_in.insert(a.text(0).to_owned(), chat_ref);
    Ok(())
}

/// "Red, Green, Blue".
pub fn options(list: &str) -> Vec<String> {
    list.split(',').map(|o| o.trim().to_owned()).collect()
}

pub async fn closes_poll(w: &mut World, a: Args) -> Result<()> {
    let polls =
        w.a.polls()
            .ok_or_else(|| anyhow!("the network has no polls"))?;
    // Just sent, it may still be on its way, under an id the network replaces
    // (Telegram's): only a sent poll can be closed.
    let (chat, message) = eventually!(crate::world::ARRIVAL, {
        let (chat, message) = find_poll(w, a.text(0)).await?;
        ensure!(
            message.sending != Some(Sending::Pending),
            "the poll {:?} is still being sent",
            a.text(0)
        );
        Ok((chat, message))
    })?;
    polls.stop_poll(&w.aid, &chat, &message.id).await?;
    Ok(())
}

pub async fn schedules(w: &mut World, a: Args) -> Result<()> {
    ensure!(w.a.scheduling().is_some(), "the network has no scheduling");
    let minutes = a.n(2)?;
    let options = SendOptions {
        silent: false,
        schedule: Some(Schedule::At {
            date: now() + (minutes as i32) * 60,
        }),
        ..Default::default()
    };
    send_text(w, &a.chat(1)?, a.text(0), None, &options).await?;
    Ok(())
}

/// A scheduled message of A's, by its text: its chat and message.
pub async fn find_scheduled(w: &World, text: &str) -> Result<(String, crm_chat_core::Message)> {
    let scheduling =
        w.a.scheduling()
            .ok_or_else(|| anyhow!("the network has no scheduling"))?;
    let chat_ref = w.sent_in.get(text).cloned().unwrap_or(ChatRef::Direct);
    let chat = w.a_chat(&chat_ref).await?;
    let list = scheduling.scheduled_messages(&w.aid, &chat).await?;
    list.into_iter()
        .find(|m| w.is(&m.text, text))
        .map(|m| (chat.clone(), m))
        .ok_or_else(|| anyhow!("{text:?} is not scheduled in {chat}"))
}

#[derive(Debug, Clone, Copy)]
pub enum Scheduled {
    DayLater,
    Now,
    Delete,
}

pub async fn scheduled(w: &mut World, a: Args, what: Scheduled) -> Result<()> {
    // Just scheduled, it may still be on its way to the network, under an
    // id the network replaces (Telegram's): wait, then take it as it is.
    let waited = eventually!(crate::world::ARRIVAL, {
        let (chat, message) = find_scheduled(w, a.text(0)).await?;
        ensure!(
            message.sending != Some(Sending::Pending),
            "{:?} is still being scheduled",
            message.text
        );
        Ok((chat, message))
    });
    let (chat, message) = match waited {
        Ok(found) => found,
        Err(_) => find_scheduled(w, a.text(0)).await?,
    };
    let scheduling =
        w.a.scheduling()
            .ok_or_else(|| anyhow!("the network has no scheduling"))?;
    match what {
        Scheduled::DayLater => {
            let date = match message.scheduled {
                Some(Schedule::At { date }) => date,
                other => bail!("{:?} is scheduled {other:?}, not at a time", a.text(0)),
            };
            scheduling
                .reschedule(
                    &w.aid,
                    &chat,
                    &message.id,
                    Some(Schedule::At {
                        date: date + 86_400,
                    }),
                )
                .await?;
        }
        Scheduled::Now => {
            scheduling
                .reschedule(&w.aid, &chat, &message.id, None)
                .await?;
        }
        Scheduled::Delete => {
            let deletes =
                w.a.deletes()
                    .ok_or_else(|| anyhow!("the network cannot delete a scheduled message"))?;
            deletes
                .delete_messages(&w.aid, &chat, &[message.id], true)
                .await?;
        }
    }
    Ok(())
}

pub async fn sticker_pack(w: &mut World, a: Args, install: bool) -> Result<()> {
    let stickers =
        w.a.stickers()
            .ok_or_else(|| anyhow!("the network has no stickers"))?;
    let pack = stickers
        .sticker_pack_named(&w.aid, &w.alias(a.text(0)))
        .await?;
    stickers
        .set_sticker_pack_installed(&w.aid, &pack.id, install)
        .await?;
    Ok(())
}

pub async fn ghost(w: &mut World, _: Args, on: bool) -> Result<()> {
    if on {
        still_waits(w).await?;
    }
    w.ghost = on;
    if on && (w.ghost_with_b.is_some() || !w.ghost_here.is_empty()) {
        // Marks and typing are held back by chat, as in [`only_hidden`].
        w.a.stay_hidden(&w.aid, true).await?;
    } else {
        w.a.set_ghost(&w.aid, on).await?;
    }
    tell_rules(w).await;
    if on && w.a.online_status().is_some() {
        // A was online a moment ago (`A is online`): a real network tells B
        // A went offline a second or two later. The checks after start once
        // it has, or after this long.
        let _ = eventually!(Duration::from_secs(30), {
            ensure!(
                super::features::b_presence(w).await? != Some(crm_chat_core::Presence::Online),
                "B still sees A online"
            );
            Ok(())
        });
    }
    Ok(())
}

/// B's own switch, which the app keeps: the network only stays hidden as
/// Settings say, and is asked for what the chat allows.
pub async fn ghost_with_b(w: &mut World, _: Args, on: bool) -> Result<()> {
    if on {
        still_waits(w).await?;
    }
    only_hidden(w).await?;
    w.ghost_with_b = Some(on);
    tell_rules(w).await;
    if let Some(online) = w.a.online_status().filter(|o| o.hides_online()) {
        let chat = w.a_chat(&ChatRef::Direct).await?;
        if on {
            if online.hide_online(&w.aid, &chat, true).await? {
                w.hidden_from_b = Some(chat);
            }
        } else if let Some(chat) = w.hidden_from_b.take() {
            online.hide_online(&w.aid, &chat, false).await?;
        }
    }
    Ok(())
}

/// A chat's own switch, which the app keeps too.
pub async fn ghost_here(w: &mut World, a: Args, on: bool) -> Result<()> {
    if on {
        still_waits(w).await?;
    }
    only_hidden(w).await?;
    let chat = w.a_chat(&a.chat(0)?).await?;
    if on {
        w.ghost_here.insert(chat);
    } else {
        w.ghost_here.remove(&chat);
    }
    tell_rules(w).await;
    Ok(())
}

/// With ghost mode on in Settings, leaves to the network only the online
/// status: marks and typing are the run's to hold back, by chat.
async fn only_hidden(w: &World) -> Result<()> {
    if w.ghost {
        w.a.set_ghost(&w.aid, false).await?;
        w.a.stay_hidden(&w.aid, true).await?;
    }
    Ok(())
}

/// Takes B off the list [`ghost_with_b`] put them on, after the scenario.
pub async fn shows_b_again(w: &mut World) {
    let Some(chat) = w.hidden_from_b.take() else {
        return;
    };
    let shown = match w.a.online_status() {
        Some(online) => online.hide_online(&w.aid, &chat, false).await.map(|_| ()),
        None => Ok(()),
    };
    if let Err(error) = shown {
        println!("  B still does not see A online, take them off the list by hand: {error}");
    }
}

pub async fn background(w: &mut World, _: Args, on: bool) -> Result<()> {
    let backfill =
        w.a.backfill()
            .ok_or_else(|| anyhow!("the network has no firstMessage"))?;
    backfill.set_background_download(&w.aid, on).await?;
    Ok(())
}

pub async fn auto_delete(w: &mut World, a: Args, seconds: i32) -> Result<()> {
    let auto =
        w.a.auto_delete()
            .ok_or_else(|| anyhow!("the network has no autoDelete"))?;
    let chat = w.a_chat(&a.chat(0)?).await?;
    auto.set_auto_delete(&w.aid, &chat, seconds).await?;
    Ok(())
}

#[derive(Debug, Clone, Copy)]
pub enum Link {
    Public,
    Post,
    Invite,
    Broken,
}

pub async fn opens_link(w: &mut World, a: Args, which: Link) -> Result<()> {
    let joining =
        w.a.joining()
            .ok_or_else(|| anyhow!("the network has no join"))?;
    let links = w.run.config.channel_links(a.text(0));
    let url = match which {
        Link::Public => links.public,
        // The newest post's link now: a configured one names the newest
        // only until something else is posted.
        Link::Post => match newest_post_link(w, a.text(0)).await.or(links.post) {
            Some(link) => Some(link),
            None => numbered_post_link(w, links.public.as_deref()).await,
        },
        Link::Invite => links.invite,
        Link::Broken => Some(w.run.config.broken_invite(joining.link_hosts())),
    }
    .ok_or_else(|| anyhow!("no {which:?} link to {:?} in the configuration", a.text(0)))?;
    w.link = Some(
        joining
            .open_link(&w.aid, &url)
            .await
            .map_err(|error| error.to_string()),
    );
    Ok(())
}

/// On WhatsApp a post's link is the channel's with the post's number, which is
/// its id for whoever reads the channel.
async fn numbered_post_link(w: &World, public: Option<&str>) -> Option<String> {
    let public = public.filter(|_| w.run.network == "whatsapp")?;
    let opened = w.a.joining()?.open_link(&w.aid, public).await.ok()?;
    let LinkTarget::Chat { chat, .. } = opened else {
        return None;
    };
    let newest = w.a.messages(&w.aid, &chat.id, None).await.ok()?.pop()?;
    newest.id.parse::<u64>().ok()?;
    Some(format!("{public}/{}", newest.id))
}

/// The link to the newest post of B's channel `alias`, as B's network
/// gives it (`Details`); none where it gives none.
async fn newest_post_link(w: &World, alias: &str) -> Option<String> {
    let details = w.b_other.network.details()?;
    let channel = w.b_chat(&ChatRef::Channel(alias.to_owned())).await.ok()?;
    let newest = w
        .b_other
        .network
        .messages(&w.b_other.id, &channel, None)
        .await
        .ok()?
        .into_iter()
        .rev()
        .find(|m| !m.deleted && m.sending.is_none())?;
    let found = details
        .message_details(&w.b_other.id, &channel, &newest.id)
        .await
        .ok()?;
    (!found.link.is_empty()).then_some(found.link)
}

/// The channel's chat id: from the link opened, else A's list.
pub async fn channel_id(w: &World, alias: &str) -> Result<String> {
    if let Some(Ok(LinkTarget::Chat { chat, .. } | LinkTarget::Message { chat, .. })) = &w.link {
        return Ok(chat.id.clone());
    }
    w.a_chat(&ChatRef::Channel(alias.to_owned())).await
}

pub async fn joins(w: &mut World, a: Args, join: bool) -> Result<()> {
    let chat = channel_id(w, a.text(0)).await?;
    if join {
        let joining =
            w.a.joining()
                .ok_or_else(|| anyhow!("the network has no join"))?;
        joining.join_chat(&w.aid, &chat).await?;
    } else {
        let leave =
            w.a.delete_chats()
                .ok_or_else(|| anyhow!("the network cannot leave a channel (deleteChat)"))?;
        leave.delete_chat(&w.aid, &chat, false).await?;
    }
    w.link = None;
    Ok(())
}

pub async fn comments(w: &mut World, a: Args) -> Result<()> {
    let comments =
        w.a.comments()
            .ok_or_else(|| anyhow!("the network has no comments"))?;
    let message = a.msg(1)?;
    let (chat, post) = w.find_arrived(&message).await?;
    let thread = comments.comment_thread(&w.aid, &chat, &post.id).await?;
    w.a.send_message(
        &w.aid,
        &thread.chat_id,
        &w.tag(a.text(0)),
        None,
        &SendOptions::default(),
    )
    .await?;
    Ok(())
}

pub async fn logs_out(w: &mut World, _: Args) -> Result<()> {
    // Not the run's own session, unless `allow_logout` says it may go.
    super::login::disposable(w).await?;
    w.stop_a_pump();
    w.a.logout(&w.aid).await?;
    w.online = false;
    w.shown.apply_notices(&w.aid, Vec::new());
    Ok(())
}
