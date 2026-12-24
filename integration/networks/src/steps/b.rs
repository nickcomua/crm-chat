//! B (the other person) and "A elsewhere" (A's second session): their
//! actions, through `Peer`, and the second session's own `Network` for what
//! `Peer` has no method for (pinning, archiving, muting, drafts).

use std::sync::Arc;

use anyhow::{anyhow, Result};
use crm_chat_core::{Activity, NewPoll, SendOptions};
use crm_chat_network::peer::{AccountPeer, Conversation, Peer, PeerMedia};

use super::Args;
use crate::sentence::{ChatRef, Kind, MsgRef, Named, Side};
use crate::text::plain;
use crate::world::{generated_media, World};

fn elsewhere(w: &World) -> Result<Arc<AccountPeer>> {
    w.elsewhere
        .clone()
        .ok_or_else(|| anyhow!("the run has no second session of A"))
}

/// A's chat as A's second session names it.
fn elsewhere_conversation(w: &World, chat: &ChatRef) -> Result<Conversation> {
    w.b_conversation(chat)
}

/// B sets how long new messages in the chat with A stay. Done once A heard.
pub async fn sets_timer(w: &mut World, a: Args, seconds: u32) -> Result<()> {
    let hands = w.run.hands.clone();
    let hands = hands.ok_or_else(|| anyhow!("B's account has no test hooks"))?;
    // Noted first: one that was set although it failed is turned off too.
    w.run.up.lock().await.timer = true;
    hands.set_timer(&w.b_other.id, seconds).await?;
    w.run.up.lock().await.timer = seconds > 0;
    let want = i32::try_from(seconds)?;
    crate::eventually!(a.bound(), {
        let row = w.row(&ChatRef::Direct).await?;
        anyhow::ensure!(
            row.auto_delete == want,
            "A's chat with B deletes after {} s",
            row.auto_delete
        );
        Ok(())
    })
}

/// The text a peer finds a message by (its text at the peer, with this
/// scenario's nonce).
async fn peer_text(w: &World, message: &MsgRef) -> Result<String> {
    match &message.what {
        Named::Text(text) => Ok(w.expand(&w.tag(&plain(text)))),
        Named::Last(..) => w.peer_text(message).await,
    }
}

/// The text B finds a message by, once B has it: A's message may still be
/// on its way to B (a real network delivers in a second or two).
async fn b_text(w: &World, message: &MsgRef) -> Result<String> {
    if let Named::Text(_) = &message.what {
        // B's own message may still be being sent, under an id the network
        // replaces once it is (Telegram's), which B cannot act on.
        crate::eventually!(crate::world::ARRIVAL, {
            let found = w.b_find(message).await?;
            anyhow::ensure!(
                found.sending != Some(crm_chat_core::Sending::Pending),
                "B's {:?} is still being sent",
                found.text
            );
            Ok(())
        })?;
    }
    peer_text(w, message).await
}

/// B's conversation of a message: where B (or A) sent it.
fn conversation_of(w: &World, message: &MsgRef) -> Result<Conversation> {
    if let Named::Text(text) = &message.what {
        if message.chat.is_none() {
            if let Some(conversation) = w.b_sent_in.get(text) {
                return Ok(conversation.clone());
            }
        }
    }
    w.b_conversation(&w.chat_of(message))
}

/// Whether A's second session has what B sent into the chat.
pub(super) async fn b_sent_is_elsewhere(w: &World, chat: &ChatRef) -> Result<()> {
    let sent = w.sent_in.iter();
    let sent = sent.filter(|(text, to)| *to == chat && w.b_sent_in.contains_key(*text));
    let messages = elsewhere(w)?
        .received(&elsewhere_conversation(w, chat)?)
        .await?;
    let missing = sent
        .filter(|(text, _)| !messages.iter().any(|m| !m.outgoing && w.is(&m.text, text)))
        .count();
    anyhow::ensure!(missing == 0, "{missing} of B's messages have not come yet");
    Ok(())
}

pub async fn elsewhere_reads(w: &mut World, a: Args) -> Result<()> {
    let peer = elsewhere(w)?;
    let chat = a.chat(0)?;
    let conversation = elsewhere_conversation(w, &chat)?;
    // What B just sent there may still be on its way to the second session:
    // give it that long, then read what came.
    let _ = crate::eventually!(crate::world::ARRIVAL, {
        b_sent_is_elsewhere(w, &chat).await
    });
    peer.read(&conversation).await?;
    Ok(())
}

pub async fn elsewhere_sends(w: &mut World, a: Args) -> Result<()> {
    let peer = elsewhere(w)?;
    let chat = a.chat(1)?;
    peer.send(&elsewhere_conversation(w, &chat)?, &w.tag(a.text(0)))
        .await?;
    w.sent_in.insert(a.text(0).to_owned(), chat);
    Ok(())
}

pub async fn elsewhere_edits(w: &mut World, a: Args) -> Result<()> {
    let peer = elsewhere(w)?;
    let message = a.msg(0)?;
    let conversation = elsewhere_conversation(w, &w.chat_of(&message))?;
    let text = peer_text(w, &message).await?;
    // A's message may still be on its way to the second session.
    let new_text = w.tag(a.text(1));
    crate::eventually!(crate::world::ARRIVAL, {
        Ok(peer.edit(&conversation, &text, &new_text).await?)
    })?;
    w.sent_in.insert(a.text(1).to_owned(), w.chat_of(&message));
    Ok(())
}

pub async fn elsewhere_deletes(w: &mut World, a: Args) -> Result<()> {
    let peer = elsewhere(w)?;
    let message = a.msg(0)?;
    let conversation = elsewhere_conversation(w, &w.chat_of(&message))?;
    let text = peer_text(w, &message).await?;
    crate::eventually!(crate::world::ARRIVAL, {
        Ok(peer.delete(&conversation, &text, true).await?)
    })?;
    Ok(())
}

pub async fn elsewhere_reacts(w: &mut World, a: Args) -> Result<()> {
    let peer = elsewhere(w)?;
    let message = a.msg(1)?;
    let conversation = elsewhere_conversation(w, &w.chat_of(&message))?;
    let text = peer_text(w, &message).await?;
    crate::eventually!(crate::world::ARRIVAL, {
        Ok(peer.react(&conversation, &text, a.text(0), true).await?)
    })?;
    Ok(())
}

#[derive(Debug, Clone, Copy)]
pub enum Mark {
    Pin(bool),
    Archive(bool),
    Mute(bool),
}

/// The second session's id of a chat of A's.
pub async fn elsewhere_chat(
    w: &World,
    chat: &ChatRef,
) -> Result<(Arc<dyn crm_chat_network::Network>, String, String)> {
    let other = w
        .run
        .elsewhere
        .clone()
        .ok_or_else(|| anyhow!("the run has no second session of A"))?;
    let id = match chat {
        ChatRef::Direct => other
            .direct
            .clone()
            .ok_or_else(|| anyhow!("direct.<kind>.elsewhere is not configured"))?,
        ChatRef::Notes => {
            let saved = other
                .network
                .saved()
                .ok_or_else(|| anyhow!("the network has no savedMessages"))?;
            saved.saved_messages(&other.id).await?.id
        }
        ChatRef::Group(alias) | ChatRef::Channel(alias) => {
            let title = w.alias(alias);
            other
                .network
                .chat_previews(&other.id)
                .await?
                .into_iter()
                .find(|row| row.title == title)
                .map(|row| row.id)
                .ok_or_else(|| anyhow!("A elsewhere has no chat {title:?}"))?
        }
        ChatRef::Topic { .. } => anyhow::bail!("topics are not followed on A's second session"),
    };
    Ok((other.network, other.id, id))
}

pub async fn elsewhere_marks(w: &mut World, a: Args, mark: Mark) -> Result<()> {
    let (network, id, chat) = elsewhere_chat(w, &a.chat(0)?).await?;
    match mark {
        Mark::Pin(on) => {
            let row = network
                .chat_previews(&id)
                .await?
                .into_iter()
                .find(|row| row.id == chat)
                .ok_or_else(|| anyhow!("A elsewhere does not list {chat}"))?;
            network
                .pin_chats()
                .ok_or_else(|| anyhow!("the network has no pinChats"))?
                .set_pinned(&id, &chat, on, row.archived)
                .await?;
        }
        Mark::Archive(on) => {
            network
                .archive()
                .ok_or_else(|| anyhow!("the network has no archive"))?
                .set_archived(&id, &chat, on)
                .await?
        }
        Mark::Mute(on) => {
            network
                .mute()
                .ok_or_else(|| anyhow!("the network has no mute"))?
                .set_muted(&id, &chat, on)
                .await?
        }
    }
    Ok(())
}

pub async fn elsewhere_draft(w: &mut World, a: Args) -> Result<()> {
    let (network, id, chat) = elsewhere_chat(w, &a.chat(1)?).await?;
    network.set_draft(&id, &chat, &w.tag(a.text(0))).await?;
    Ok(())
}

/// B sends a text in a chat: through `Peer`, or B's network for a topic.
pub(super) async fn send(w: &mut World, chat: &ChatRef, text: &str) -> Result<()> {
    let tagged = w.expand(&w.tag(text));
    w.touches(chat).await;
    match chat {
        ChatRef::Topic { .. } => {
            let id = w.b_chat(chat).await?;
            w.b_other
                .network
                .send_message(&w.b_other.id, &id, &tagged, None, &SendOptions::default())
                .await?;
        }
        _ => {
            let conversation = w.b_conversation(chat)?;
            w.b.send(&conversation, &tagged).await?;
            w.b_sent_in.insert(plain(text), conversation);
        }
    }
    w.sent_in.insert(plain(text), chat.clone());
    w.sent_in.insert(text.to_owned(), chat.clone());
    // `Peer::send` answers once B's network took it: a real network may
    // still be sending it, and what comes next is ordered after it.
    if !w.b_offline && !matches!(chat, ChatRef::Topic { .. }) {
        let message = MsgRef {
            what: Named::Text(plain(text)),
            chat: Some(chat.clone()),
        };
        let _ = crate::eventually!(crate::world::ARRIVAL, {
            let found = w.b_find(&message).await?;
            anyhow::ensure!(
                found.sending != Some(crm_chat_core::Sending::Pending),
                "B's {:?} is still being sent",
                found.text
            );
            Ok(())
        });
    }
    Ok(())
}

pub async fn sends(w: &mut World, a: Args, in_chat: bool) -> Result<()> {
    let chat = if in_chat { a.chat(1)? } else { ChatRef::Direct };
    send(w, &chat, a.text(0)).await
}

pub async fn sends_numbered(w: &mut World, a: Args, in_chat: bool) -> Result<()> {
    let n = a.n(0)?;
    let chat = if in_chat { a.chat(2)? } else { ChatRef::Direct };
    for i in 1..=n {
        // `Peer::send` answers once B's network took it.
        send(w, &chat, &format!("{} {i}", a.text(1))).await?;
    }
    Ok(())
}

#[derive(Debug, Clone, Copy)]
pub enum Media {
    Sample,
    Megabytes,
    Seconds,
    Caption,
    /// `B posts a {kind} in the channel {text}`.
    Post,
}

pub async fn sends_media(w: &mut World, a: Args, how: Media) -> Result<()> {
    let to = match how {
        Media::Post => ChatRef::Channel(a.text(1).to_owned()),
        _ => ChatRef::Direct,
    };
    let (kind, seconds, megabytes, caption) = match how {
        Media::Sample | Media::Post => (a.kind(0)?, None, None, None),
        Media::Megabytes => (a.kind(0)?, None, Some(a.n(1)? as usize), None),
        Media::Seconds => (Kind::Voice, Some(a.n(0)? as i32), None, None),
        Media::Caption => (a.kind(0)?, None, None, Some(a.text(1).to_owned())),
    };
    let (name, bytes) = match megabytes {
        Some(mb) => (
            kind.sample().to_owned(),
            generated_media(kind, mb * 1000 * 1000),
        ),
        None => w.sample(kind, seconds),
    };
    if let Ok(chat) = w.a_chat(&to).await {
        if let Ok(history) = w.history(&chat).await {
            w.before_media = history.into_iter().map(|m| m.id).collect();
        }
    }
    let caption_text = caption.as_deref().map(|c| w.tag(c)).unwrap_or_default();
    if kind == Kind::ViewOnce {
        // `PeerMedia` has no self-destruct: B's network sends it.
        let chat = w.b_chat(&to).await?;
        let upload = super::a::upload(
            w.b_other.network.as_ref(),
            &w.b_other.id,
            kind,
            name,
            &bytes,
            caption_text,
            0,
        )
        .await?;
        w.b_other
            .network
            .send_media(&w.b_other.id, &chat, upload)
            .await?;
    } else {
        let media = PeerMedia {
            kind: kind.media(),
            name,
            bytes: bytes.clone(),
            caption: caption_text,
            duration: seconds.unwrap_or(0),
        };
        let conversation = w.b_conversation(&to)?;
        w.b.send_media(&conversation, media).await?;
    }
    if let Some(caption) = caption {
        w.sent_in.insert(caption, to);
    }
    w.sent_bytes.insert((Side::B, kind), bytes);
    Ok(())
}

/// Two files in one message (Discord), the words with the first.
pub async fn sends_two_files(w: &mut World, a: Args) -> Result<()> {
    let caption = a.text(2).to_owned();
    if let Ok(chat) = w.a_chat(&ChatRef::Direct).await {
        if let Ok(history) = w.history(&chat).await {
            w.before_media = history.into_iter().map(|m| m.id).collect();
        }
    }
    let mut media = Vec::new();
    for (at, words) in [(0, w.tag(&caption)), (1, String::new())] {
        let kind = a.kind(at)?;
        let (name, bytes) = w.sample(kind, None);
        w.sent_bytes.insert((Side::B, kind), bytes.clone());
        media.push(PeerMedia {
            kind: kind.media(),
            name,
            bytes,
            caption: words,
            duration: 0,
        });
    }
    w.b.send_album(&Conversation::Direct, media).await?;
    w.sent_in.insert(caption, ChatRef::Direct);
    Ok(())
}

pub async fn sends_album(w: &mut World, a: Args) -> Result<()> {
    let n = a.n(0)?;
    let media = (0..n)
        .map(|i| {
            let (name, bytes) = w.sample(Kind::Photo, None);
            PeerMedia {
                kind: Kind::Photo.media(),
                name: format!("{i}-{name}"),
                bytes,
                caption: String::new(),
                duration: 0,
            }
        })
        .collect();
    w.b.send_album(&Conversation::Direct, media).await?;
    Ok(())
}

pub async fn sends_sticker(w: &mut World, a: Args) -> Result<()> {
    w.b.send_sticker(&Conversation::Direct, &w.alias(a.text(0)))
        .await?;
    Ok(())
}

/// B sends a poll, or a quiz once its right answer is named; `chat` is the
/// chat's place among the step's words.
pub async fn sends_poll(w: &mut World, a: Args, chat: usize) -> Result<()> {
    let quiz = chat > 2;
    let options = super::a::options(a.text(1));
    let correct = if quiz {
        let right = a.text(2);
        Some(
            options
                .iter()
                .position(|o| o == right)
                .ok_or_else(|| anyhow!("{right:?} is not an option"))? as i32,
        )
    } else {
        None
    };
    let poll = NewPoll {
        question: w.tag(a.text(0)),
        options,
        anonymous: false,
        multiple: false,
        quiz,
        correct,
        explanation: if chat > 3 {
            a.text(3).to_owned()
        } else {
            String::new()
        },
        duration: 0,
        open: false,
        about: String::new(),
        photo: None,
        option_photos: Vec::new(),
    };
    let chat = a.chat(chat)?;
    w.b.send_poll(&w.b_conversation(&chat)?, &poll).await?;
    w.sent_in.insert(a.text(0).to_owned(), chat);
    Ok(())
}

pub async fn posts(w: &mut World, a: Args) -> Result<()> {
    send(w, &ChatRef::Channel(a.text(1).to_owned()), a.text(0)).await
}

pub async fn has_in_notes(w: &mut World, a: Args) -> Result<()> {
    w.b.send(&Conversation::Notes, &w.tag(a.text(0))).await?;
    w.b_sent_in
        .insert(a.text(0).to_owned(), Conversation::Notes);
    Ok(())
}

pub async fn forwards(w: &mut World, a: Args) -> Result<()> {
    let message = a.msg(0)?;
    let from = conversation_of(w, &message)?;
    let text = b_text(w, &message).await?;
    w.b.forward(&from, &text, &Conversation::Direct).await?;
    if let Named::Text(name) = &message.what {
        w.sent_in.insert(name.clone(), ChatRef::Direct);
    }
    Ok(())
}

pub async fn replies(w: &mut World, a: Args) -> Result<()> {
    let message = a.msg(0)?;
    let conversation = conversation_of(w, &message)?;
    let to = b_text(w, &message).await?;
    w.b.reply(&conversation, &to, &w.tag(a.text(1))).await?;
    w.sent_in.insert(a.text(1).to_owned(), w.chat_of(&message));
    Ok(())
}

pub async fn edits(w: &mut World, a: Args) -> Result<()> {
    let message = a.msg(0)?;
    let conversation = conversation_of(w, &message)?;
    let text = b_text(w, &message).await?;
    w.b.edit(&conversation, &text, &w.tag(a.text(1))).await?;
    w.sent_in.insert(a.text(1).to_owned(), w.chat_of(&message));
    Ok(())
}

pub async fn deletes(w: &mut World, a: Args) -> Result<()> {
    let message = a.msg(0)?;
    let conversation = conversation_of(w, &message)?;
    let text = b_text(w, &message).await?;
    w.b.delete(&conversation, &text, true).await?;
    Ok(())
}

pub async fn reacts(w: &mut World, a: Args, add: bool) -> Result<()> {
    let message = a.msg(1)?;
    let conversation = conversation_of(w, &message)?;
    let text = b_text(w, &message).await?;
    w.b.react(&conversation, &text, a.text(0), add).await?;
    Ok(())
}

pub async fn pins(w: &mut World, a: Args) -> Result<()> {
    let message = a.msg(0)?;
    let conversation = conversation_of(w, &message)?;
    let text = b_text(w, &message).await?;
    w.b.pin(&conversation, &text, true).await?;
    Ok(())
}

pub async fn votes(w: &mut World, a: Args) -> Result<()> {
    // In the chat the poll was sent in.
    let chat = w.sent_in.get(a.text(1)).cloned().unwrap_or(ChatRef::Direct);
    w.b.vote(&w.b_conversation(&chat)?, &w.tag(a.text(1)), a.text(0))
        .await?;
    Ok(())
}

pub async fn reads(w: &mut World, _: Args) -> Result<()> {
    // What A just sent may still be on its way to B (a real network
    // delivers in a second or two): give it that long, then read what came.
    let sent: Vec<String> = w
        .sent_in
        .iter()
        .filter(|(text, to)| **to == ChatRef::Direct && !w.b_sent_in.contains_key(*text))
        .map(|(text, _)| text.clone())
        .collect();
    let _ = crate::eventually!(crate::world::ARRIVAL, {
        let view = w.b.view(&Conversation::Direct).await?;
        let missing = sent
            .iter()
            .filter(|text| {
                !view
                    .messages
                    .iter()
                    .any(|m| !m.outgoing && w.is(&m.text, text))
            })
            .count();
        anyhow::ensure!(missing == 0, "{missing} of A's messages have not reached B");
        Ok(())
    });
    w.b.read(&Conversation::Direct).await?;
    Ok(())
}

pub async fn reads_group(w: &mut World, a: Args) -> Result<()> {
    let conversation = w.b_conversation(&ChatRef::Group(a.text(0).to_owned()))?;
    w.b.read(&conversation).await?;
    Ok(())
}

pub async fn plays(w: &mut World, a: Args) -> Result<()> {
    let message = a.msg(0)?;
    let conversation = conversation_of(w, &message)?;
    let text = match &message.what {
        Named::Text(_) => b_text(w, &message).await?,
        // "" is the newest media.
        Named::Last(..) => w.b_find(&message).await?.text,
    };
    w.b.open_content(&conversation, &text).await?;
    Ok(())
}

pub async fn typing(w: &mut World, a: Args, activity: Activity, in_chat: bool) -> Result<()> {
    let chat = if in_chat { a.chat(0)? } else { ChatRef::Direct };
    w.b.typing(&w.b_conversation(&chat)?, activity).await?;
    Ok(())
}

pub async fn presence(w: &mut World, _: Args, online: bool) -> Result<()> {
    if online {
        w.b.go_online().await?;
        crate::world::ready(w.b_other.network.as_ref(), &w.b_other.id, w.run.connect).await;
        w.start_b_pump();
        let _ = w.b_other.network.set_in_use(&w.b_other.id, true).await;
    } else {
        w.b.go_offline().await?;
    }
    w.b_offline = !online;
    Ok(())
}

pub async fn mentions(w: &mut World, a: Args) -> Result<()> {
    let chat = ChatRef::Group(a.text(0).to_owned());
    w.b.send_mentioning_a(&w.b_conversation(&chat)?, &w.tag(a.text(1)))
        .await?;
    w.names_a.insert(a.text(1).to_owned());
    w.sent_in.insert(a.text(1).to_owned(), chat);
    Ok(())
}
