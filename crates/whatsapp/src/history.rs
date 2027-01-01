//! History from the phone. After linking, the phone sends its recent chats
//! and messages in chunks (initial bootstrap, then recent and full
//! history); later, [`crate::WhatsApp::load_older`] asks it for older
//! messages of one chat (on-demand). Each chunk is stored here.

use whatsapp_rust::waproto::whatsapp as wa;

use crate::ids;
use crate::live::{self, Incoming};
use crate::model::{ChatKind, Receipt};
use crate::session::{store_error, Own};
use crate::store::{Db, Store};
use crate::view::{self, ME};
use crate::{events, pins, polls, service, timers, Error};

/// What one chunk brought.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Applied {
    pub chats: u32,
    pub messages: u32,
    pub progress: Option<u32>,
    /// Chats kept under a LID until now, moved to the phone number.
    pub removed: Vec<String>,
}

pub fn apply(store: &Store, own: &Own, history: &wa::HistorySync) -> Result<Applied, Error> {
    use wa::history_sync::HistorySyncType;
    // An on-demand chunk answers a request for older messages: its chats'
    // unread counts, pins and so on are not current.
    let on_demand = matches!(
        history.sync_type,
        HistorySyncType::ON_DEMAND | HistorySyncType::RECENT_CONVERSATIONS_ON_DEMAND
    );
    store
        .write(|db| {
            let mut applied = Applied {
                progress: history.progress,
                ..Applied::default()
            };
            for mapping in &history.phone_number_to_lid_mappings {
                let pn = mapping.pn_jid.as_deref().and_then(ids::parse);
                let lid = mapping.lid_jid.as_deref().and_then(ids::parse);
                if let (Some(pn), Some(lid)) = (pn, lid) {
                    applied.removed.extend(live::learn_alias(db, &lid, &pn)?);
                }
            }
            for contact in &history.inline_contacts {
                let pn = contact.pn_jid.as_deref().and_then(ids::parse);
                let lid = contact.lid_jid.as_deref().and_then(ids::parse);
                if let (Some(pn), Some(lid)) = (&pn, &lid) {
                    applied.removed.extend(live::learn_alias(db, lid, pn)?);
                }
                let name = contact
                    .full_name
                    .as_deref()
                    .or(contact.first_name.as_deref())
                    .unwrap_or_default();
                if let (Some(jid), false) = (pn.or(lid), name.is_empty()) {
                    db.set_contact_name(&ids::bare(&jid).to_string(), name)?;
                }
            }
            for pushname in &history.pushnames {
                if let (Some(id), Some(name)) =
                    (pushname.id.as_deref(), pushname.pushname.as_deref())
                {
                    if let Some(jid) = ids::parse(id) {
                        db.set_push_name(&ids::bare(&jid).to_string(), name)?;
                    }
                }
            }
            for conversation in &history.conversations {
                if let Some(messages) =
                    apply_conversation(db, own, conversation, on_demand, &mut applied.removed)?
                {
                    applied.chats += 1;
                    applied.messages += messages;
                }
            }
            crate::stickers::recent(db, &history.recent_stickers)?;
            Ok(applied)
        })
        .map_err(store_error)
}

/// Stores one chat and its messages; `None` when it is not a chat here.
fn apply_conversation(
    db: &Db<'_>,
    own: &Own,
    conversation: &wa::Conversation,
    on_demand: bool,
    removed: &mut Vec<String>,
) -> rusqlite::Result<Option<u32>> {
    use wa::conversation::EndOfHistoryTransferType;
    let Some(jid) = ids::parse(&conversation.id) else {
        return Ok(None);
    };
    let Some(kind) = ids::chat_kind(&jid, &own.jids()) else {
        return Ok(None);
    };
    for other in [&conversation.pn_jid, &conversation.lid_jid]
        .into_iter()
        .flatten()
    {
        if let Some(other) = ids::parse(other) {
            removed.extend(live::learn_alias(db, &jid, &other)?);
        }
    }
    let chat_id = view::chat_key(db, &jid)?;
    let (mut chat, _) = db.ensure_chat(&chat_id, kind)?;
    if !on_demand {
        let name = conversation
            .name
            .as_deref()
            .filter(|name| !name.is_empty())
            .or(conversation.display_name.as_deref());
        if let Some(name) = name.filter(|name| !name.is_empty()) {
            chat.title = name.to_owned();
        }
        chat.unread = conversation.unread_count.unwrap_or(0);
        chat.marked_unread = conversation.marked_as_unread.unwrap_or(false);
        chat.archived = conversation.archived.unwrap_or(false);
        chat.pinned = i64::from(conversation.pinned.unwrap_or(0));
        chat.muted_until = match conversation.mute_end_time {
            Some(end) => live::mute_until(i64::try_from(end).unwrap_or(-1)),
            None => 0,
        };
        chat.is_community = conversation.is_parent_group.unwrap_or(false);
        if let Some(parent) = conversation.parent_group_id.as_deref().and_then(ids::parse) {
            chat.community = Some(ids::bare(&parent).to_string());
        }
    }
    let active = conversation
        .last_msg_timestamp
        .or(conversation.conversation_timestamp)
        .and_then(|ts| i64::try_from(ts).ok())
        .unwrap_or(0);
    chat.last_ts = chat.last_ts.max(active);
    if conversation.end_of_history_transfer_type
        == Some(EndOfHistoryTransferType::COMPLETE_AND_NO_MORE_MESSAGE_REMAIN_ON_PRIMARY)
    {
        chat.history_complete = true;
    }
    db.put_chat(&chat)?;
    if let (Some(seconds), ChatKind::Dialog | ChatKind::Saved | ChatKind::Group) = (
        conversation.ephemeral_expiration.filter(|_| !on_demand),
        kind,
    ) {
        let at = conversation.ephemeral_setting_timestamp.unwrap_or(0);
        db.learn_chat_timer(&chat_id, seconds, timers::seconds(at))?;
    }
    let mut stored = 0;
    for item in &conversation.messages {
        if let Some(info) = item.message.as_option() {
            if apply_message(db, &chat_id, kind, info)? {
                stored += 1;
            }
        }
    }
    // Counts only: no ids or text in logs.
    log::debug!(
        "history: a {kind:?} conversation with {} messages, {stored} new, end of transfer {:?}",
        conversation.messages.len(),
        conversation.end_of_history_transfer_type
    );
    Ok(Some(stored))
}

fn receipt(status: Option<wa::web_message_info::Status>) -> Receipt {
    use wa::web_message_info::Status;
    match status {
        Some(Status::SERVER_ACK) => Receipt::Sent,
        Some(Status::DELIVERY_ACK) => Receipt::Delivered,
        Some(Status::READ) => Receipt::Read,
        Some(Status::PLAYED) => Receipt::Played,
        _ => Receipt::Sent,
    }
}

/// Stores what a message without content tells: who joined, a missed call.
/// Deleted messages have none either, and stay out.
fn apply_stub(
    db: &Db<'_>,
    chat_id: &str,
    kind: ChatKind,
    key: &wa::MessageKey,
    id: &str,
    info: &wa::WebMessageInfo,
) -> rusqlite::Result<bool> {
    let by = if key.from_me.unwrap_or(false) {
        db.meta("account")?
    } else {
        key.participant
            .clone()
            .or_else(|| info.participant.clone())
            .or_else(|| (kind == ChatKind::Dialog).then(|| chat_id.to_owned()))
    };
    let by = by.as_deref().and_then(ids::parse);
    let Some(ts) = info.message_timestamp.and_then(|ts| i64::try_from(ts).ok()) else {
        return Ok(false);
    };
    let mut stored = false;
    for (n, (by, event)) in service::of_stub(db, info, by.as_ref())?
        .into_iter()
        .enumerate()
    {
        let line = service::Line {
            id: if n == 0 {
                id.to_owned()
            } else {
                format!("{id}:{n}")
            },
            by,
            ts,
            event,
        };
        stored |= service::put(db, chat_id, kind, &line)?.is_some();
    }
    Ok(stored)
}

/// Stores one message of a history chunk, with its reactions. True when
/// it was new.
fn apply_message(
    db: &Db<'_>,
    chat_id: &str,
    kind: ChatKind,
    info: &wa::WebMessageInfo,
) -> rusqlite::Result<bool> {
    let Some(key) = info.key.as_option() else {
        return Ok(false);
    };
    let Some(id) = key.id.as_deref() else {
        return Ok(false);
    };
    let Some(message) = info.message.as_option() else {
        return apply_stub(db, chat_id, kind, key, id, info);
    };
    let from_me = key.from_me.unwrap_or(false);
    let sender = match (kind, from_me) {
        (ChatKind::Group, false) => key
            .participant
            .as_deref()
            .or(info.participant.as_deref())
            .and_then(ids::parse)
            .map(|jid| ids::bare(&jid).to_string())
            .unwrap_or_default(),
        _ => String::new(),
    };
    if let (Some(name), false) = (info.push_name.as_deref(), from_me) {
        let who = if kind == ChatKind::Group {
            sender.as_str()
        } else {
            chat_id
        };
        if !who.is_empty() && kind != ChatKind::Channel {
            db.set_push_name(who, name)?;
        }
    }
    let ts = info
        .message_timestamp
        .and_then(|ts| i64::try_from(ts).ok())
        .unwrap_or(0);
    let incoming = Incoming {
        id,
        sender: &sender,
        from_me,
        ts,
        receipt: if from_me {
            receipt(info.status)
        } else {
            Receipt::None
        },
        server_id: None,
    };
    // The secret a poll's votes and an event's answers need may come beside
    // the message.
    let mut kept = std::borrow::Cow::Borrowed(message);
    let answered = polls::creation(message).is_some() || events::of(message).is_some();
    if let (Some(secret), true) = (&info.message_secret, answered) {
        let context = kept.to_mut().message_context_info.get_or_insert_default();
        if context.message_secret.is_none() {
            context.message_secret = Some(secret.clone());
        }
    }
    let message = &*kept;
    let inserted = matches!(
        live::apply_content(db, chat_id, kind, &incoming, message)?,
        live::Effect::Inserted(_)
    );
    if let Some(pin) = pins::beside(id, info) {
        pins::keep(db, chat_id, &pin, ts)?;
    }
    if info.starred == Some(true) {
        db.set_star(chat_id, id, true)?;
    }
    polls::apply_history(db, chat_id, id, &info.poll_updates)?;
    events::apply_history(db, chat_id, id, &info.event_responses)?;
    if from_me {
        for receipt in &info.user_receipt {
            // The phone keeps 0 for what has not happened.
            let read = receipt.read_timestamp.or(receipt.played_timestamp);
            if let Some(at) = read.filter(|at| *at > 0) {
                let who = view::person_key(db, &receipt.user_jid)?;
                db.read_by(chat_id, &[id.to_owned()], &who, at)?;
            }
        }
    }
    for reaction in &info.reactions {
        let Some(emoji) = reaction.text.as_deref() else {
            continue;
        };
        let reactor = match reaction.key.as_option() {
            Some(key) if key.from_me == Some(true) => ME.to_owned(),
            Some(key) => match key.participant.as_deref().or(key.remote_jid.as_deref()) {
                Some(who) => view::person_key(db, who)?,
                None => continue,
            },
            None => continue,
        };
        let at = reaction.sender_timestamp_ms.unwrap_or(0) / 1000;
        db.set_reaction(chat_id, id, &reactor, emoji, at)?;
    }
    Ok(inserted)
}

#[cfg(test)]
mod tests {
    use super::*;
    use whatsapp_rust::proto_helpers::MessageBuilderExt;
    use whatsapp_rust::waproto::protobuf::MessageField;
    use whatsapp_rust::Jid;

    fn web_message(
        id: &str,
        from_me: bool,
        participant: Option<&str>,
        ts: u64,
        text: &str,
    ) -> wa::HistorySyncMsg {
        let mut info = wa::WebMessageInfo::default();
        info.key = MessageField::some({
            let mut key = wa::MessageKey::default();
            key.id = Some(id.into());
            key.from_me = Some(from_me);
            key.participant = participant.map(Into::into);
            key
        });
        info.message = MessageField::some(wa::Message::text(text));
        info.message_timestamp = Some(ts);
        if from_me {
            info.status = Some(wa::web_message_info::Status::READ);
        }
        let mut item = wa::HistorySyncMsg::default();
        item.message = MessageField::some(info);
        item
    }

    #[test]
    fn a_bootstrap_chunk() {
        let store = Store::memory();
        let own = Own {
            pn: Some(Jid::pn("15550001111")),
            lid: Some(Jid::lid("999")),
            name: "Me".into(),
        };
        let mut history = wa::HistorySync::default();
        history.sync_type = wa::history_sync::HistorySyncType::INITIAL_BOOTSTRAP;
        history.progress = Some(40);
        history.phone_number_to_lid_mappings.push({
            let mut mapping = wa::PhoneNumberToLIDMapping::default();
            mapping.pn_jid = Some("15552223333@s.whatsapp.net".into());
            mapping.lid_jid = Some("777@lid".into());
            mapping
        });
        history.pushnames.push({
            let mut name = wa::Pushname::default();
            name.id = Some("15559990000@s.whatsapp.net".into());
            name.pushname = Some("Pat".into());
            name
        });
        // A dialog keyed by the LID, with one message each way.
        history.conversations.push({
            let mut conversation = wa::Conversation::default();
            conversation.id = "777@lid".into();
            conversation.unread_count = Some(1);
            conversation.pinned = Some(1_700_000_000);
            conversation.ephemeral_expiration = Some(604_800);
            conversation.ephemeral_setting_timestamp = Some(5);
            conversation
                .messages
                .push(web_message("M2", true, None, 20, "fine, you?"));
            conversation
                .messages
                .push(web_message("M1", false, None, 10, "how are you"));
            conversation
        });
        // A group with a member's message.
        history.conversations.push({
            let mut conversation = wa::Conversation::default();
            conversation.id = "120363000000000001@g.us".into();
            conversation.name = Some("Book club".into());
            conversation.end_of_history_transfer_type = Some(
                wa::conversation::EndOfHistoryTransferType::COMPLETE_AND_NO_MORE_MESSAGE_REMAIN_ON_PRIMARY,
            );
            conversation
                .messages
                .push(web_message("G1", false, Some("15559990000@s.whatsapp.net"), 30, "chapter 3"));
            conversation
        });
        // Status updates are not a chat here.
        history.conversations.push({
            let mut conversation = wa::Conversation::default();
            conversation.id = "status@broadcast".into();
            conversation
        });

        let applied = apply(&store, &own, &history).unwrap();
        assert_eq!(
            applied,
            Applied {
                chats: 2,
                messages: 3,
                progress: Some(40),
                removed: Vec::new(),
            }
        );
        store
            .read(|db| {
                let dialog = db.chat("15552223333@s.whatsapp.net")?.unwrap();
                assert_eq!(
                    (dialog.unread, dialog.pinned, dialog.last_ts),
                    (1, 1_700_000_000, 20)
                );
                assert_eq!(
                    db.chat_timer(&dialog.id)?,
                    Some((604_800, 5)),
                    "the phone says the chat's timer"
                );
                assert_eq!(db.chat_timer("120363000000000001@g.us")?, None);
                let page = db.page("15552223333@s.whatsapp.net", None, 10)?;
                assert_eq!(
                    page.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
                    ["M2", "M1"]
                );
                assert_eq!(page[0].receipt, Receipt::Read);
                let group = db.chat("120363000000000001@g.us")?.unwrap();
                assert_eq!(group.title, "Book club");
                assert!(group.history_complete);
                let view = view::message(
                    db,
                    &db.message("120363000000000001@g.us", "G1")?.unwrap(),
                    ChatKind::Group,
                )?;
                assert_eq!(view.sender.unwrap().name, "Pat");
                Ok(())
            })
            .unwrap();

        // An on-demand chunk adds older messages and leaves the chat alone.
        let mut older = wa::HistorySync::default();
        older.sync_type = wa::history_sync::HistorySyncType::ON_DEMAND;
        older.conversations.push({
            let mut conversation = wa::Conversation::default();
            conversation.id = "15552223333@s.whatsapp.net".into();
            conversation
                .messages
                .push(web_message("M0", false, None, 5, "hello"));
            conversation
        });
        let applied = apply(&store, &own, &older).unwrap();
        assert_eq!((applied.chats, applied.messages), (1, 1));
        store
            .read(|db| {
                let dialog = db.chat("15552223333@s.whatsapp.net")?.unwrap();
                assert_eq!(dialog.unread, 1);
                assert_eq!(db.oldest_message(&dialog.id)?.unwrap().id, "M0");
                Ok(())
            })
            .unwrap();
    }
}
