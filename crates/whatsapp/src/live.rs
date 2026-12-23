//! Live traffic: messages, receipts and the chat-list changes other devices
//! make (pin, mute, archive, read, delete), applied to the store and passed
//! on as [`Update`]s.

use std::sync::Arc;

use crm_chat_core::ServiceEvent;
use whatsapp_rust::prelude::{Client, Event, Jid};
use whatsapp_rust::types::events::UnavailableType;
use whatsapp_rust::types::message::{EditAttribute, MessageInfo};
use whatsapp_rust::types::presence::{ChatActivity, PresenceStatus, ReceiptType};
use whatsapp_rust::wacore::stanza::groups::GroupNotificationAction;
use whatsapp_rust::waproto::codec;
use whatsapp_rust::waproto::whatsapp as wa;
use whatsapp_rust::GroupHierarchy;

use crate::content::{self, Content};
use crate::ids;
use crate::model::{Activity, ChatKind, Receipt, Update};
use crate::rooms::Place;
use crate::session::{store_error, Inner};
use crate::store::{ChatRow, Db, MessageRow};
use crate::view::{self, ME};
use crate::{channels, events, pins, polls, service, Error};

/// Where one message came from, as the store keeps it.
pub struct Incoming<'a> {
    pub id: &'a str,
    /// A group message's author (as WhatsApp addressed them); "" otherwise.
    pub sender: &'a str,
    pub from_me: bool,
    pub ts: i64,
    pub receipt: Receipt,
    pub server_id: Option<i64>,
}

/// What one message did to the store.
pub enum Effect {
    /// A new message to show.
    Inserted(MessageRow),
    /// The reactions of the message with this id changed.
    Reacted(String),
    /// The message with this id was pinned, or its pin taken off.
    Pinned(String, bool),
    /// The votes of the poll with this id changed.
    Voted(String),
    /// What the message with this id shows besides its text changed: an
    /// event was answered, or is another one now.
    Extras(String),
    /// The message with this id got this text.
    Edited(String, String),
    /// Someone else deleted these messages for everyone: kept, marked
    /// deleted.
    Deleted(Vec<String>),
    /// This account deleted its own messages (on another device): gone.
    Removed(Vec<String>),
    /// The chat's disappearing-messages setting is another one now.
    Timer,
    Nothing,
}

/// Stores what a message is: a new message, or a reaction, edit or deletion
/// of one already here.
pub fn apply_content(
    db: &Db<'_>,
    chat_id: &str,
    kind: ChatKind,
    incoming: &Incoming<'_>,
    message: &wa::Message,
) -> rusqlite::Result<Effect> {
    Ok(match content::classify(message) {
        Content::Shown => {
            let row = MessageRow {
                chat: chat_id.to_owned(),
                id: incoming.id.to_owned(),
                sender: incoming.sender.to_owned(),
                from_me: incoming.from_me,
                ts: incoming.ts,
                receipt: incoming.receipt,
                edited_text: None,
                deleted: false,
                server_id: incoming.server_id,
                body: codec::message_to_vec(message),
            };
            if db.insert_message(&row)? {
                Effect::Inserted(row)
            } else {
                Effect::Nothing
            }
        }
        Content::Reaction { key, emoji } => {
            let Some(target) = key.id.as_deref() else {
                return Ok(Effect::Nothing);
            };
            let reactor = if incoming.from_me {
                ME.to_owned()
            } else if kind == ChatKind::Group {
                view::person_key(db, incoming.sender)?
            } else {
                chat_id.to_owned()
            };
            db.set_reaction(chat_id, target, &reactor, emoji, incoming.ts)?;
            Effect::Reacted(target.to_owned())
        }
        Content::Edit { key, message } => {
            let Some(target) = key.id.as_deref() else {
                return Ok(Effect::Nothing);
            };
            if events::of(message).is_some() {
                return Ok(if events::change(db, chat_id, target, message)? {
                    Effect::Extras(target.to_owned())
                } else {
                    Effect::Nothing
                });
            }
            let text = content::text_of(message);
            if db.edit_message(chat_id, target, &text)? {
                Effect::Edited(target.to_owned(), text)
            } else {
                Effect::Nothing
            }
        }
        Content::Pin(pin) => {
            if pins::keep(db, chat_id, &pin, incoming.ts)? {
                Effect::Pinned(pin.message.to_owned(), pin.pinned)
            } else {
                Effect::Nothing
            }
        }
        Content::Vote { update } => polls::apply_vote(
            db,
            chat_id,
            incoming.from_me,
            incoming.sender,
            incoming.ts,
            update,
        )?
        .map_or(Effect::Nothing, Effect::Voted),
        Content::Answer { answer } => events::apply(
            db,
            chat_id,
            incoming.from_me,
            incoming.sender,
            incoming.ts,
            answer,
        )?
        .map_or(Effect::Nothing, Effect::Extras),
        Content::Revoke { key } => {
            let Some(target) = key.id.as_deref() else {
                return Ok(Effect::Nothing);
            };
            let Some(row) = db.message(chat_id, target)? else {
                return Ok(Effect::Nothing);
            };
            if row.from_me {
                // As when it is deleted here.
                Effect::Removed(db.remove_messages(chat_id, &[row.id])?)
            } else {
                Effect::Deleted(db.mark_deleted(chat_id, &[row.id])?)
            }
        }
        // A group's setting comes as a notice of the group's.
        Content::Timer { .. } if !matches!(kind, ChatKind::Dialog | ChatKind::Saved) => {
            Effect::Nothing
        }
        Content::Timer { seconds } => {
            if db.learn_chat_timer(chat_id, seconds, incoming.ts)? {
                Effect::Timer
            } else {
                Effect::Nothing
            }
        }
        Content::Nothing => Effect::Nothing,
    })
}

/// Learns that two JIDs are one person's LID and phone number (in either
/// order). A chat kept under the LID moves to the phone number; its id is
/// returned so the page can drop it.
pub fn learn_alias(db: &Db<'_>, a: &Jid, b: &Jid) -> rusqlite::Result<Option<String>> {
    let (lid, pn) = match (a.server.is_lid_family(), b.server.is_pn_family()) {
        (true, true) => (a, b),
        _ if b.server.is_lid_family() && a.server.is_pn_family() => (b, a),
        _ => return Ok(None),
    };
    if !db.set_alias(&lid.user, &pn.user)? {
        return Ok(None);
    }
    let lid_chat = ids::bare(lid).to_string();
    if db.chat(&lid_chat)?.is_none() {
        return Ok(None);
    }
    db.merge_chat(&lid_chat, &ids::bare(pn).to_string())?;
    Ok(Some(lid_chat))
}

pub(crate) fn chat_update(db: &Db<'_>, id: &str) -> rusqlite::Result<Option<Update>> {
    Ok(match db.chat(id)? {
        Some(row) => Some(Update::Chat {
            chat: view::chat(db, &row)?,
        }),
        None => None,
    })
}

/// Applies one event that is not about logging in or the connection.
pub fn apply(inner: &Arc<Inner>, client: &Arc<Client>, event: &Event) -> Result<(), Error> {
    match event {
        Event::Messages(batch) => {
            for inbound in batch.iter() {
                on_message(inner, client, &inbound.info, &inbound.message)?;
            }
            Ok(())
        }
        // To be seen once: WhatsApp gave it to the phone alone. It is told
        // of, so that nobody waits for it here.
        Event::UndecryptableMessage(kept)
            if kept.is_unavailable && kept.unavailable_type == UnavailableType::ViewOnce =>
        {
            on_message(inner, client, &kept.info, &crate::albums::on_phone_only())
        }
        Event::Receipt(receipt) => {
            inner.heard_from(&receipt.source, receipt.timestamp.as_secs());
            #[cfg(feature = "testing")]
            if receipt.source.chat == Jid::status_broadcast()
                && matches!(receipt.r#type, ReceiptType::Read | ReceiptType::Played)
            {
                crate::people::TEST_STATUS_READS
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .extend(receipt.message_ids.iter().map(|id| id.as_str().to_owned()));
            }
            let state = match receipt.r#type {
                // `inactive`: delivered to a device of theirs that is not in
                // use (a linked device in the background); WhatsApp Web shows
                // it as delivered too.
                ReceiptType::Delivered | ReceiptType::Inactive => Receipt::Delivered,
                ReceiptType::Read => Receipt::Read,
                ReceiptType::Played => Receipt::Played,
                ReceiptType::PlayedSelf => {
                    let ids: Vec<String> = receipt
                        .message_ids
                        .iter()
                        .map(|id| id.as_str().to_owned())
                        .collect();
                    let chat_id = inner
                        .store
                        .read(|db| view::chat_key(db, &receipt.source.chat))
                        .map_err(store_error)?;
                    return inner.played(&chat_id, &ids);
                }
                ReceiptType::ReadSelf => {
                    // Messages this read covers may still be on their way:
                    // the offline queue can hand the receipt over first.
                    let chat_id = inner
                        .store
                        .read(|db| view::chat_key(db, &receipt.source.chat))
                        .map_err(store_error)?;
                    let ids: Vec<String> = receipt
                        .message_ids
                        .iter()
                        .map(|id| id.as_str().to_owned())
                        .collect();
                    inner.read_elsewhere(&chat_id, &ids, receipt.timestamp.as_secs());
                    return change_chat(inner, &receipt.source.chat, |chat| {
                        chat.unread = 0;
                        chat.marked_unread = false;
                    });
                }
                _ => return Ok(()),
            };
            let ids: Vec<String> = receipt
                .message_ids
                .iter()
                .map(|id| id.as_str().to_owned())
                .collect();
            let update = inner
                .store
                .write(|db| {
                    let chat_id = view::chat_key(db, &receipt.source.chat)?;
                    if state >= Receipt::Read {
                        // In a private chat the reader is the chat.
                        let who = view::chat_key(db, &receipt.source.sender)?;
                        db.read_by(&chat_id, &ids, &who, receipt.timestamp.as_secs())?;
                    }
                    let changed = db.raise_receipt(&chat_id, &ids, state)?;
                    // A status is in no chat: who saw it is asked for.
                    let shown = !changed.is_empty() && chat_id != crate::people::STATUS_CHAT;
                    Ok(shown.then_some(Update::Receipt {
                        chat_id,
                        message_ids: changed,
                        receipt: state,
                    }))
                })
                .map_err(store_error)?;
            if let Some(update) = update {
                inner.emit(update);
            }
            Ok(())
        }
        Event::PictureUpdate(update) => {
            // A new picture without an id is new all the same: the time names it.
            let id = (!update.removed).then(|| {
                update
                    .picture_id
                    .clone()
                    .unwrap_or_else(|| format!("at{}", update.timestamp.as_secs()))
            });
            inner.picture_changed(&update.jid, id.as_deref())?;
            service::on_picture(inner, update)
        }
        Event::IncomingCall(call) => {
            inner.calls.heard(&call.action);
            Ok(())
        }
        Event::MissedCall(call) => {
            service::on_missed(inner, &call.from, &call.call_id, call.timestamp.as_secs())
        }
        Event::CallEndedElsewhere(call) => service::on_elsewhere(
            inner,
            &call.from,
            &call.call_id,
            call.timestamp.as_secs(),
            call.outcome,
        ),
        Event::CallLogSync(call) => service::on_logged(
            inner,
            &call.call_creator_jid,
            &call.call_id,
            call.from_me,
            &call.record,
        ),
        Event::CallLogHistory(call) => match (&call.call_creator_jid, call.from_me) {
            (Some(creator), Some(from_me)) => {
                let id = call.record.call_id.clone().unwrap_or_default();
                service::on_logged(inner, creator, &id, from_me, &call.record)
            }
            _ => Ok(()),
        },
        Event::GroupUpdate(update) => {
            inner.asked_for.forget(&update.group_jid);
            service::on_group(inner, update)?;
            match &*update.action {
                GroupNotificationAction::Subject { subject, .. } => {
                    let subject = subject.clone();
                    let updates = inner
                        .store
                        .write(|db| {
                            let id = ids::bare(&update.group_jid).to_string();
                            let (mut chat, _) = db.ensure_chat(&id, ChatKind::Group)?;
                            chat.title = subject;
                            db.put_chat(&chat)?;
                            chat_update(db, &id)
                        })
                        .map_err(store_error)?;
                    if let Some(update) = updates {
                        inner.emit(update);
                    }
                    Ok(())
                }
                GroupNotificationAction::Ephemeral { expiration, .. } => {
                    let seconds = *expiration;
                    let updates = inner
                        .store
                        .write(|db| {
                            let id = ids::bare(&update.group_jid).to_string();
                            let at = update.timestamp.as_secs();
                            if db.learn_chat_timer(&id, seconds, at)? {
                                chat_update(db, &id)
                            } else {
                                Ok(None)
                            }
                        })
                        .map_err(store_error)?;
                    if let Some(update) = updates {
                        inner.emit(update);
                    }
                    Ok(())
                }
                GroupNotificationAction::Create { .. } => {
                    ask_group_title(inner, client, &update.group_jid);
                    Ok(())
                }
                _ => Ok(()),
            }
        }
        Event::UserAboutUpdate(update) => {
            inner.asked_for.forget(&update.jid);
            Ok(())
        }
        Event::ContactUpdate(contact) => {
            let name = contact
                .action
                .full_name
                .clone()
                .filter(|name| !name.is_empty())
                .or_else(|| contact.action.first_name.clone())
                .unwrap_or_default();
            let alias = contact
                .action
                .lid_jid
                .as_deref()
                .or(contact.action.pn_jid.as_deref())
                .and_then(ids::parse);
            let updates = inner
                .store
                .write(|db| {
                    let mut updates = Vec::new();
                    if let Some(alias) = alias {
                        if let Some(removed) = learn_alias(db, &contact.jid, &alias)? {
                            updates.push(Update::ChatRemoved { chat_id: removed });
                        }
                    }
                    if !name.is_empty() {
                        db.set_contact_name(&ids::bare(&contact.jid).to_string(), &name)?;
                    }
                    let chat_id = view::chat_key(db, &contact.jid)?;
                    updates.extend(chat_update(db, &chat_id)?);
                    Ok(updates)
                })
                .map_err(store_error)?;
            for update in updates {
                inner.emit(update);
            }
            Ok(())
        }
        Event::NewsletterLiveUpdate(update) => channels::on_counts(inner, update),
        Event::ChatPresence(update) => on_activity(inner, update),
        Event::Presence(update) => on_presence(inner, update),
        Event::PinUpdate(pin) => {
            let at = pin.timestamp.as_secs().max(1);
            let pinned = pin.action.pinned.unwrap_or(false);
            change_chat(inner, &pin.jid, |chat| {
                chat.pinned = if pinned { at } else { 0 }
            })
        }
        Event::MuteUpdate(mute) => {
            let until = if mute.action.muted.unwrap_or(false) {
                mute_until(mute.action.mute_end_timestamp.unwrap_or(-1))
            } else {
                0
            };
            change_chat(inner, &mute.jid, |chat| chat.muted_until = until)
        }
        Event::FavoriteStickerUpdate(update) => inner
            .store
            .write(|db| {
                let at = update.timestamp.as_secs();
                crate::stickers::favorite(db, &update.filehash, at, &update.action)
            })
            .map_err(store_error),
        Event::LabelEditUpdate(update) => {
            crate::lists::on_list(inner, &update.label_id, &update.action)
        }
        Event::LabelAssociationUpdate(update) => {
            let inside = update.action.labeled.unwrap_or(false);
            crate::lists::on_place(inner, &update.label_id, &update.chat_jid, inside)
        }
        Event::QuickReplyUpdate(update) => {
            crate::quick::on_reply(inner, &update.id, &update.action)
        }
        Event::StarUpdate(star) => {
            let starred = star.action.starred.unwrap_or(false);
            crate::stars::keep(inner, &star.chat_jid, &star.message_id, starred)
        }
        Event::ArchiveUpdate(archive) => {
            let archived = archive.action.archived.unwrap_or(false);
            change_chat(inner, &archive.jid, |chat| chat.archived = archived)
        }
        Event::MarkChatAsReadUpdate(update) => {
            let read = update.action.read.unwrap_or(true);
            change_chat(inner, &update.jid, |chat| {
                if read {
                    chat.unread = 0;
                    chat.marked_unread = false;
                } else {
                    chat.marked_unread = true;
                }
            })
        }
        Event::ClearChatUpdate(clear) => {
            let chat_id = inner
                .store
                .read(|db| view::chat_key(db, &clear.jid))
                .map_err(store_error)?;
            // What it covers; the time it was made where it does not say.
            let until = clear
                .action
                .message_range
                .as_option()
                .and_then(|range| range.last_message_timestamp)
                .filter(|ts| *ts > 0)
                .map_or(clear.timestamp.as_secs(), crate::timers::seconds);
            inner.cleared(&chat_id, until, clear.delete_starred)
        }
        Event::DeleteChatUpdate(delete) => {
            let removed = inner
                .store
                .write(|db| {
                    let chat_id = view::chat_key(db, &delete.jid)?;
                    if db.chat(&chat_id)?.is_none() {
                        return Ok(None);
                    }
                    db.delete_chat(&chat_id)?;
                    Ok(Some(chat_id))
                })
                .map_err(store_error)?;
            if let Some(chat_id) = removed {
                inner.emit(Update::ChatRemoved { chat_id });
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

impl Inner {
    /// This account played messages of others, here or on another device.
    pub(crate) fn played(&self, chat_id: &str, ids: &[String]) -> Result<(), Error> {
        let message_ids = self
            .store
            .write(|db| db.set_played(chat_id, ids))
            .map_err(store_error)?;
        if !message_ids.is_empty() {
            self.emit(Update::Played {
                chat_id: chat_id.to_owned(),
                message_ids,
            });
        }
        Ok(())
    }

    /// A chat was emptied, here or on another device: its messages up to
    /// `until` go, but for those kept after someone deleted them, and the
    /// starred ones unless they go too.
    pub(crate) fn cleared(&self, chat_id: &str, until: i64, starred: bool) -> Result<(), Error> {
        let updates = self
            .store
            .write(|db| {
                let Some(mut chat) = db.chat(chat_id)? else {
                    return Ok(Vec::new());
                };
                let gone = db.clear_chat(chat_id, until, starred)?;
                let left = db.newest_incoming(chat_id, i64::from(chat.unread))?.len();
                chat.unread = chat.unread.min(u32::try_from(left).unwrap_or(u32::MAX));
                db.put_chat(&chat)?;
                let mut updates = vec![Update::Deleted {
                    chat_id: chat_id.to_owned(),
                    message_ids: gone,
                    kept: false,
                }];
                updates.extend(chat_update(db, chat_id)?);
                Ok(updates)
            })
            .map_err(store_error)?;
        for update in updates {
            self.emit(update);
        }
        Ok(())
    }
}

/// A mute's end as WhatsApp's app state gives it (milliseconds, -1 for
/// ever) in Unix seconds, -1 for ever.
pub fn mute_until(end: i64) -> i64 {
    match end {
        end if end < 0 => -1,
        // Seconds would be before 1973 at this size: these are milliseconds.
        end if end > 100_000_000_000 => end / 1000,
        end => end,
    }
}

/// Changes a chat row that is already here and passes the new row on.
fn change_chat(inner: &Inner, jid: &Jid, change: impl FnOnce(&mut ChatRow)) -> Result<(), Error> {
    let update = inner
        .store
        .write(|db| {
            let chat_id = view::chat_key(db, jid)?;
            let Some(mut chat) = db.chat(&chat_id)? else {
                return Ok(None);
            };
            change(&mut chat);
            db.put_chat(&chat)?;
            chat_update(db, &chat_id)
        })
        .map_err(store_error)?;
    if let Some(update) = update {
        inner.emit(update);
    }
    Ok(())
}

/// A subscribed person came online or went offline.
fn on_presence(
    inner: &Arc<Inner>,
    update: &whatsapp_rust::wacore::types::events::PresenceUpdate,
) -> Result<(), Error> {
    let jid = ids::bare(&update.from);
    if ids::chat_kind(&jid, &inner.own().jids()) != Some(ChatKind::Dialog) {
        return Ok(());
    }
    let chat_id = inner
        .store
        .read(|db| view::chat_key(db, &jid))
        .map_err(store_error)?;
    let online = update.status == PresenceStatus::Available;
    let last_seen = update.last_seen.map(|at| at.as_secs());
    inner.saw_presence(&chat_id, online, last_seen);
    inner.emit(Update::Presence {
        chat_id,
        online,
        last_seen,
    });
    Ok(())
}

/// Someone typing, recording or stopping in a chat. This account's own
/// (from its other devices) is not shown.
fn on_activity(
    inner: &Arc<Inner>,
    update: &whatsapp_rust::wacore::types::events::ChatPresenceUpdate,
) -> Result<(), Error> {
    let source = &update.source;
    if source.is_from_me {
        return Ok(());
    }
    let activity = match update.state {
        ChatActivity::Typing => Activity::Typing,
        ChatActivity::RecordingAudio => Activity::Recording,
        _ => Activity::Idle,
    };
    let own = inner.own();
    let chat_jid = ids::bare(&source.chat);
    let Some(kind) = ids::chat_kind(&chat_jid, &own.jids()) else {
        return Ok(());
    };
    let sender = ids::bare(&source.sender).to_string();
    let update = inner
        .store
        .read(|db| {
            let chat_id = view::chat_key(db, &chat_jid)?;
            let (sender, name) = if kind == ChatKind::Group {
                (
                    view::person_key(db, &sender)?,
                    view::person_name(db, &sender)?,
                )
            } else {
                (chat_id.clone(), String::new())
            };
            Ok(Update::Activity {
                chat_id,
                sender,
                name,
                activity,
            })
        })
        .map_err(store_error)?;
    inner.emit(update);
    Ok(())
}

fn on_message(
    inner: &Arc<Inner>,
    client: &Arc<Client>,
    info: &MessageInfo,
    message: &wa::Message,
) -> Result<(), Error> {
    let own = inner.own();
    let chat_jid = ids::bare(&info.source.chat);
    if chat_jid == Jid::status_broadcast() {
        return crate::people::on_status(inner, info, message);
    }
    let Some(kind) = ids::chat_kind(&chat_jid, &own.jids()) else {
        return Ok(());
    };
    let from_me = info.source.is_from_me;
    inner.heard_from(&info.source, info.timestamp.as_secs());
    let (updates, ask_title) = inner
        .store
        .write(|db| {
            let mut updates = Vec::new();
            if let Some(alt) = &info.source.sender_alt {
                updates.extend(
                    learn_alias(db, &info.source.sender, alt)?
                        .map(|chat_id| Update::ChatRemoved { chat_id }),
                );
            }
            if let (Some(alt), ChatKind::Dialog | ChatKind::Saved) =
                (&info.source.recipient_alt, kind)
            {
                updates.extend(
                    learn_alias(db, &chat_jid, alt)?.map(|chat_id| Update::ChatRemoved { chat_id }),
                );
            }
            let chat_id = view::chat_key(db, &chat_jid)?;
            let (mut chat, new) = db.ensure_chat(&chat_id, kind)?;
            let sender = if kind == ChatKind::Group && !from_me {
                ids::bare(&info.source.sender).to_string()
            } else {
                String::new()
            };
            if !from_me && !info.push_name.is_empty() && kind != ChatKind::Channel {
                let who = if kind == ChatKind::Group {
                    &sender
                } else {
                    &chat_id
                };
                db.set_push_name(who, &info.push_name)?;
            }
            let number = info
                .newsletter_server_id
                .and_then(|number| i64::try_from(number).ok());
            if kind == ChatKind::Channel {
                let (target, edit) = match content::classify(message) {
                    Content::Edit { key, .. } => (key.id.as_deref(), &EditAttribute::AdminEdit),
                    Content::Revoke { key } => (key.id.as_deref(), &EditAttribute::AdminRevoke),
                    _ => (None, &info.edit),
                };
                let sent_as = target.unwrap_or(info.id.as_str());
                // A change has a number of its own, or its post's.
                let number = number.filter(|_| target.is_none());
                if let Some(told) = channels::again(db, &chat_id, number, sent_as, edit, message)? {
                    updates.extend(told);
                    return Ok((updates, false));
                }
            }
            let id = match (kind, info.newsletter_server_id) {
                (ChatKind::Channel, Some(server_id)) => server_id.to_string(),
                _ => info.id.as_str().to_owned(),
            };
            let ts = info.timestamp.as_secs();
            let incoming = Incoming {
                id: &id,
                sender: &sender,
                from_me,
                ts,
                receipt: if from_me {
                    Receipt::Sent
                } else {
                    Receipt::None
                },
                server_id: number,
            };
            let effect = apply_content(db, &chat_id, kind, &incoming, message)?;
            let inserted = matches!(effect, Effect::Inserted(_));
            if inserted && kind == ChatKind::Channel {
                if id != info.id.as_str() {
                    db.set_sent_as(&chat_id, &id, info.id.as_str())?;
                }
                // Only looked into here, and followed on the phone since.
                if db.room(&chat_id)?.1 == Place::Out {
                    db.set_room(&chat_id, true, Place::Member)?;
                }
            }
            if inserted && matches!(kind, ChatKind::Dialog | ChatKind::Saved) {
                crate::timers::learn_from(db, &chat_id, message, ts)?;
            }
            if inserted {
                if from_me {
                    chat.unread = 0;
                    chat.marked_unread = false;
                } else if !inner.was_read_elsewhere(&chat_id, &id, ts) {
                    chat.unread += 1;
                }
                chat.last_ts = chat.last_ts.max(ts);
                db.put_chat(&chat)?;
            }
            let mut changed = false;
            match effect {
                Effect::Inserted(row) => {
                    if from_me
                        && (polls::creation(message).is_some() || events::of(message).is_some())
                    {
                        polls::remember_author(db, &chat_id, &row.id, &info.source.sender)?;
                    }
                    updates.push(Update::Message {
                        message: Box::new(view::message(db, &row, kind)?),
                    });
                    // A message ends its sender's typing: WhatsApp sends no
                    // "paused" when the message goes.
                    if !from_me {
                        let sender = if kind == ChatKind::Group {
                            view::person_key(db, &sender)?
                        } else {
                            chat_id.clone()
                        };
                        updates.push(Update::Activity {
                            chat_id: chat_id.clone(),
                            sender,
                            name: String::new(),
                            activity: Activity::Idle,
                        });
                    }
                }
                Effect::Reacted(message_id) => updates.push(Update::Reactions {
                    reactions: view::reactions(db, &chat_id, &message_id)?,
                    chat_id: chat_id.clone(),
                    message_id,
                }),
                Effect::Pinned(message_id, pinned) => {
                    updates.push(Update::Pinned {
                        chat_id: chat_id.clone(),
                        message_id: message_id.clone(),
                        pinned,
                    });
                    if pinned {
                        let line = service::Line {
                            id: format!("pin:{id}"),
                            by: Some(info.source.sender.clone()),
                            ts,
                            event: ServiceEvent::Pinned { message_id },
                        };
                        updates.extend(service::told(db, &chat_id, kind, &line)?);
                    }
                }
                Effect::Voted(message_id) => {
                    let poll = match db.message(&chat_id, &message_id)? {
                        Some(row) => view::message(db, &row, kind)?.poll,
                        None => None,
                    };
                    updates.extend(poll.map(|poll| Update::Poll {
                        chat_id: chat_id.clone(),
                        message_id,
                        poll: Box::new(poll),
                    }));
                }
                Effect::Extras(message_id) => {
                    if let Some(row) = db.message(&chat_id, &message_id)? {
                        updates.push(Update::Extras {
                            message: Box::new(view::message(db, &row, kind)?),
                        });
                    }
                }
                Effect::Edited(message_id, text) => {
                    let (text, entities) = crate::mentions::shown(db, &text, None)?;
                    updates.push(Update::Edited {
                        chat_id: chat_id.clone(),
                        message_id,
                        text,
                        entities,
                    });
                }
                Effect::Deleted(message_ids) => {
                    // An unread message deleted is not counted any more.
                    let unread = db.newest_incoming(&chat_id, i64::from(chat.unread))?;
                    let counted = message_ids.iter().filter(|id| unread.contains(id)).count();
                    if counted > 0 {
                        chat.unread = chat
                            .unread
                            .saturating_sub(u32::try_from(counted).unwrap_or(u32::MAX));
                        db.put_chat(&chat)?;
                    }
                    updates.push(Update::Deleted {
                        chat_id: chat_id.clone(),
                        message_ids,
                        kept: true,
                    });
                    changed = true;
                }
                Effect::Removed(message_ids) => {
                    updates.push(Update::Deleted {
                        chat_id: chat_id.clone(),
                        message_ids,
                        kept: false,
                    });
                    changed = true;
                }
                Effect::Timer => {
                    let (seconds, _) = db.chat_timer(&chat_id)?.unwrap_or_default();
                    let line = service::Line {
                        id: format!("timer:{id}"),
                        by: Some(info.source.sender.clone()),
                        ts,
                        event: ServiceEvent::Timer {
                            seconds: i32::try_from(seconds).unwrap_or(i32::MAX),
                        },
                    };
                    updates.extend(service::told(db, &chat_id, kind, &line)?);
                    changed = true;
                }
                Effect::Nothing => {}
            }
            if inserted || new || changed {
                updates.extend(chat_update(db, &chat_id)?);
            }
            Ok((updates, kind == ChatKind::Group && chat.title.is_empty()))
        })
        .map_err(store_error)?;
    for update in updates {
        inner.emit(update);
    }
    if ask_title {
        ask_group_title(inner, client, &chat_jid);
    }
    Ok(())
}

/// Asks WhatsApp for a group's subject, once per session.
fn ask_group_title(inner: &Arc<Inner>, client: &Arc<Client>, group: &Jid) {
    let group = ids::bare(group);
    if !inner.first_ask(&group.to_string()) {
        return;
    }
    let inner = inner.clone();
    let client = client.clone();
    tokio::spawn(async move {
        let metadata = match client.groups().fetch_metadata(&group).await {
            Ok(metadata) => metadata,
            Err(error) => {
                log::warn!("whatsapp: group subject: {error}");
                return;
            }
        };
        let Some(subject) = metadata.subject.filter(|subject| !subject.is_empty()) else {
            return;
        };
        let community = metadata.parent_group_jid;
        let update = inner.store.write(|db| {
            let id = group.to_string();
            let (mut chat, _) = db.ensure_chat(&id, ChatKind::Group)?;
            chat.title = subject;
            chat.is_community = metadata.is_parent_group;
            chat.community = community.map(|community| ids::bare(&community).to_string());
            db.put_chat(&chat)?;
            chat_update(db, &id)
        });
        match update {
            Ok(Some(update)) => inner.emit(update),
            Ok(None) => {}
            Err(error) => log::warn!("whatsapp: group subject: {error}"),
        }
    });
}

/// Group subjects, communities and channel names, after connecting.
pub async fn refresh_titles(inner: &Arc<Inner>, client: &Arc<Client>) -> Result<(), Error> {
    let groups = client
        .groups()
        .list_participating()
        .await
        .map_err(|error| Error::WhatsApp(error.to_string()))?;
    let followed = client
        .newsletter()
        .list_subscribed()
        .await
        .map_err(|error| Error::WhatsApp(error.to_string()))?;
    let updates = inner
        .store
        .write(|db| {
            let mut updates = Vec::new();
            for group in &groups {
                let id = ids::bare(&group.id).to_string();
                let (mut chat, new) = db.ensure_chat(&id, ChatKind::Group)?;
                let before = chat.clone();
                if let Some(subject) = group.subject.as_ref().filter(|subject| !subject.is_empty())
                {
                    chat.title = subject.clone();
                }
                match &group.hierarchy {
                    GroupHierarchy::Community => chat.is_community = true,
                    GroupHierarchy::Subgroup { parent, .. } => {
                        chat.community = Some(ids::bare(parent).to_string());
                    }
                    // Taken out of one while this device was away.
                    _ => chat.community = None,
                }
                if new || chat != before {
                    db.put_chat(&chat)?;
                    updates.extend(chat_update(db, &id)?);
                }
            }
            updates.extend(channels::keep_followed(db, &followed)?);
            Ok(updates)
        })
        .map_err(store_error)?;
    for update in updates {
        inner.emit(update);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;
    use whatsapp_rust::proto_helpers::MessageBuilderExt;
    use whatsapp_rust::waproto::protobuf::MessageField;

    fn incoming<'a>(id: &'a str, sender: &'a str, from_me: bool, ts: i64) -> Incoming<'a> {
        Incoming {
            id,
            sender,
            from_me,
            ts,
            receipt: Receipt::None,
            server_id: None,
        }
    }

    fn key(id: &str) -> MessageField<wa::MessageKey> {
        let mut key = wa::MessageKey::default();
        key.id = Some(id.into());
        MessageField::some(key)
    }

    #[test]
    fn a_dialogs_timer_is_set_and_turned_off_by_either_side() {
        let setting = |seconds: Option<u32>| {
            let mut message = wa::Message::default();
            message.protocol_message = MessageField::some({
                let mut p = wa::message::ProtocolMessage::default();
                p.r#type = Some(wa::message::protocol_message::Type::EPHEMERAL_SETTING);
                p.ephemeral_expiration = seconds;
                p
            });
            message
        };
        let chat = "15552223333@s.whatsapp.net";
        let group = "120363000000000001@g.us";
        Store::memory()
            .write(|db| {
                let set = |id: &str, chat, kind, from_me, ts, seconds| {
                    let incoming = incoming(id, "", from_me, ts);
                    apply_content(db, chat, kind, &incoming, &setting(seconds))
                        .map(|effect| matches!(effect, Effect::Timer))
                };
                assert!(set("T1", chat, ChatKind::Dialog, false, 10, Some(86_400))?);
                assert_eq!(db.chat_timer(chat)?, Some((86_400, 10)));
                let (row, _) = db.ensure_chat(chat, ChatKind::Dialog)?;
                assert_eq!(view::chat(db, &row)?.auto_delete, 86_400);
                assert!(set("T2", chat, ChatKind::Dialog, true, 20, None)?);
                assert_eq!(db.chat_timer(chat)?, Some((0, 20)));
                assert!(!set("T1", chat, ChatKind::Dialog, false, 10, Some(86_400))?);
                // A group's comes from its server, not from a member.
                assert!(!set("T3", group, ChatKind::Group, false, 10, Some(86_400))?);
                assert_eq!(db.chat_timer(group)?, None);
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn a_dialog_message_its_reaction_edit_and_deletion() {
        let store = Store::memory();
        let chat = "15552223333@s.whatsapp.net";
        store
            .write(|db| {
                db.ensure_chat(chat, ChatKind::Dialog)?;
                let first = apply_content(db, chat, ChatKind::Dialog, &incoming("A1", "", false, 10), &wa::Message::text("hi"))?;
                assert!(matches!(first, Effect::Inserted(_)));
                let again = apply_content(db, chat, ChatKind::Dialog, &incoming("A1", "", false, 10), &wa::Message::text("hi"))?;
                assert!(matches!(again, Effect::Nothing));

                let mut reaction = wa::Message::default();
                reaction.reaction_message = MessageField::some({
                    let mut r = wa::message::ReactionMessage::default();
                    r.key = key("A1");
                    r.text = Some("❤️".into());
                    r
                });
                assert!(matches!(
                    apply_content(db, chat, ChatKind::Dialog, &incoming("R1", "", true, 11), &reaction)?,
                    Effect::Reacted(target) if target == "A1"
                ));
                assert_eq!(db.reactions(chat, "A1")?, [(ME.to_owned(), "❤️".to_owned())]);

                let mut edit = wa::Message::default();
                edit.protocol_message = MessageField::some({
                    let mut p = wa::message::ProtocolMessage::default();
                    p.key = key("A1");
                    p.r#type = Some(wa::message::protocol_message::Type::MESSAGE_EDIT);
                    p.edited_message = MessageField::some(wa::Message::text("hi!"));
                    p
                });
                assert!(matches!(
                    apply_content(db, chat, ChatKind::Dialog, &incoming("E1", "", false, 12), &edit)?,
                    Effect::Edited(target, text) if target == "A1" && text == "hi!"
                ));

                let mut revoke = wa::Message::default();
                revoke.protocol_message = MessageField::some({
                    let mut p = wa::message::ProtocolMessage::default();
                    p.key = key("A1");
                    p.r#type = Some(wa::message::protocol_message::Type::REVOKE);
                    p
                });
                assert!(matches!(
                    apply_content(db, chat, ChatKind::Dialog, &incoming("D1", "", false, 13), &revoke)?,
                    Effect::Deleted(ids) if ids == ["A1"]
                ));
                let row = db.message(chat, "A1")?.unwrap();
                assert!(row.deleted);
                assert_eq!(row.edited_text.as_deref(), Some("hi!"));

                // This account's own, deleted on another device, goes.
                assert!(matches!(
                    apply_content(db, chat, ChatKind::Dialog, &incoming("M1", "", true, 14), &wa::Message::text("mine"))?,
                    Effect::Inserted(_)
                ));
                let mut mine = wa::Message::default();
                mine.protocol_message = MessageField::some({
                    let mut p = wa::message::ProtocolMessage::default();
                    p.key = key("M1");
                    p.r#type = Some(wa::message::protocol_message::Type::REVOKE);
                    p
                });
                assert!(matches!(
                    apply_content(db, chat, ChatKind::Dialog, &incoming("D2", "", true, 15), &mine)?,
                    Effect::Removed(ids) if ids == ["M1"]
                ));
                assert!(db.message(chat, "M1")?.is_none());
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn a_lid_chat_moves_to_the_phone_number() {
        let store = Store::memory();
        store
            .write(|db| {
                db.ensure_chat("777@lid", ChatKind::Dialog)?;
                let lid = Jid::lid("777");
                let pn = Jid::pn("15552223333");
                assert_eq!(learn_alias(db, &pn, &lid)?.as_deref(), Some("777@lid"));
                assert!(db.chat("15552223333@s.whatsapp.net")?.is_some());
                assert_eq!(learn_alias(db, &lid, &pn)?, None);
                assert_eq!(
                    view::chat_key(db, &Jid::lid_device("777", 3))?,
                    "15552223333@s.whatsapp.net"
                );
                assert_eq!(learn_alias(db, &pn, &Jid::pn("1"))?, None);
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn mute_ends() {
        assert_eq!(mute_until(-1), -1);
        assert_eq!(mute_until(1_800_000_000_000), 1_800_000_000);
        assert_eq!(mute_until(1_800_000_000), 1_800_000_000);
    }
}
