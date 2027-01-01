//! Stored rows as the page model sees them: titles from names, the last
//! message as a line of text, reactions counted.

use whatsapp_rust::waproto::codec;
use whatsapp_rust::waproto::whatsapp as wa;

use crate::channels;
use crate::content;
use crate::ids;
use crate::mentions;
use crate::model::{Chat, ChatKind, Message, Reaction, Reply, Sender, SAVED_MESSAGES};
use crate::store::{ChatRow, Db, MessageRow};
use crate::{buttons, places, polls, service};

/// Who a stored reaction or message is from when it is this account: one
/// key, whichever of the account's JIDs WhatsApp used.
pub const ME: &str = "me";

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

/// The JID a chat is keyed by: the phone-number JID when a LID's number is
/// known, else the JID itself without its device.
pub fn chat_key(db: &Db<'_>, jid: &whatsapp_rust::Jid) -> rusqlite::Result<String> {
    let bare = ids::bare(jid);
    if bare.server.is_lid_family() {
        if let Some(pn) = db.pn_for_lid(&bare.user)? {
            return Ok(format!("{pn}@s.whatsapp.net"));
        }
    }
    Ok(bare.to_string())
}

/// The same for a JID kept as text; text that is not a JID is kept as it is.
pub fn person_key(db: &Db<'_>, id: &str) -> rusqlite::Result<String> {
    match ids::parse(id) {
        Some(jid) => chat_key(db, &jid),
        None => Ok(id.to_owned()),
    }
}

/// A person's name as this account knows it: the address-book name, else
/// their WhatsApp name, else their number. Either of their JIDs (phone
/// number and LID) may carry the address-book name: a group's messages
/// come from the LID, which may know only the WhatsApp name.
pub fn person_name(db: &Db<'_>, id: &str) -> rusqlite::Result<String> {
    let (contact, push) = db.names(id)?;
    if !contact.is_empty() {
        return Ok(contact);
    }
    let Some(jid) = ids::parse(id) else {
        return Ok(if push.is_empty() { id.to_owned() } else { push });
    };
    let other = if jid.server.is_lid_family() {
        db.pn_for_lid(&jid.user)?
            .map(|pn| format!("{pn}@s.whatsapp.net"))
    } else {
        db.lid_for_pn(&jid.user)?.map(|lid| format!("{lid}@lid"))
    };
    let Some(other) = other else {
        return Ok(if push.is_empty() {
            ids::phone(&jid)
        } else {
            push
        });
    };
    let (other_contact, other_push) = db.names(&other)?;
    if !other_contact.is_empty() {
        return Ok(other_contact);
    }
    if !push.is_empty() {
        return Ok(push);
    }
    if !other_push.is_empty() {
        return Ok(other_push);
    }
    if let Some(other) = ids::parse(&other) {
        if other.server.is_pn_family() {
            return Ok(ids::phone(&other));
        }
    }
    Ok(ids::phone(&jid))
}

fn chat_title(db: &Db<'_>, row: &ChatRow) -> rusqlite::Result<String> {
    Ok(match row.kind {
        ChatKind::Saved => SAVED_MESSAGES.to_owned(),
        ChatKind::Dialog => {
            let name = db.name(&row.id)?;
            if !name.is_empty() {
                name
            } else if !row.title.is_empty() {
                row.title.clone()
            } else {
                person_name(db, &row.id)?
            }
        }
        ChatKind::Group if row.title.is_empty() => "Group".to_owned(),
        ChatKind::Channel if row.title.is_empty() => "Channel".to_owned(),
        ChatKind::Group | ChatKind::Channel => row.title.clone(),
    })
}

pub fn chat(db: &Db<'_>, row: &ChatRow) -> rusqlite::Result<Chat> {
    let last = db.last_shown(&row.id)?;
    let label = match &last {
        Some(message) if message.deleted && !db.expired(&message.chat, &message.id)? => true,
        Some(message) if message.body.is_empty() => true,
        Some(message) => {
            message
                .edited_text
                .as_deref()
                .unwrap_or_default()
                .is_empty()
                && codec::message_decode(&message.body).is_ok_and(|body| content::is_label(&body))
        }
        None => false,
    };
    let text = match &last {
        Some(message) if message.deleted && !db.expired(&message.chat, &message.id)? => {
            "Deleted message".to_owned()
        }
        Some(message) if message.body.is_empty() => match service::event_of(db, message)? {
            Some(event) => service::words(db, message, row.kind, &event)?,
            None => String::new(),
        },
        Some(message) => match &message.edited_text {
            Some(text) if !text.is_empty() => mentions::shown(db, text, None)?.0,
            _ => match codec::message_decode(&message.body) {
                Ok(body) => match content::text_of(&body) {
                    text if text.is_empty() => content::summary(&body),
                    text => mentions::shown(db, &text, Some(&mentions::listed(&body)))?.0,
                },
                Err(_) => String::new(),
            },
        },
        None => String::new(),
    };
    // Who wrote it, where a group's row names them.
    let writer = last.as_ref().filter(|message| {
        row.kind == ChatKind::Group && !message.from_me && !message.sender.is_empty()
    });
    let last_shared = last.as_ref().is_some_and(|message| {
        !message.from_me
            && !message.deleted
            && !message.body.is_empty()
            && (crm_chat_core::only_links(&text)
                || codec::message_decode(&message.body).is_ok_and(|body| content::forwarded(&body)))
    });
    Ok(Chat {
        id: row.id.clone(),
        title: chat_title(db, row)?,
        kind: row.kind,
        text,
        label,
        last_by: match writer {
            Some(message) => person_name(db, &message.sender)?,
            None => String::new(),
        },
        last_by_id: match writer {
            Some(message) => person_key(db, &message.sender)?,
            None => String::new(),
        },
        last_outgoing: last.as_ref().is_some_and(|message| message.from_me),
        last_shared,
        date: last
            .as_ref()
            .map_or(row.last_ts, |message| message.ts.max(row.last_ts)),
        unread: row.unread,
        mentions: db.unread_mentions(&row.id, row.unread)?,
        marked_unread: row.marked_unread,
        pinned: row.pinned > 0,
        archived: row.archived,
        muted: row.muted_until == -1 || row.muted_until > now(),
        community: row.community.clone(),
        hidden: row.is_community || channels::is_hidden(db, row)?,
        draft: db.draft(&row.id)?,
        read_outbox: db.read_outbox(&row.id)?,
        receipt: match &last {
            Some(message) if message.from_me => message.receipt,
            _ => crate::model::Receipt::None,
        },
        auto_delete: db.chat_timer(&row.id)?.map_or(0, |(seconds, _)| seconds),
        photo: crate::pictures::on_row(db, &row.id, now())?,
        closed: {
            let (quiet, place) = db.room(&row.id)?;
            crate::rooms::closed_in(&row.id, quiet, place)
        },
        folders: crate::lists::of_chat(db, &row.id)?,
    })
}

/// A message's reactions, one entry per emoji in the order they first came.
pub fn reactions(db: &Db<'_>, chat: &str, message: &str) -> rusqlite::Result<Vec<Reaction>> {
    if channels::is(chat) {
        return channels::reactions(db, chat, message);
    }
    let mut counted: Vec<Reaction> = Vec::new();
    for (sender, emoji) in db.reactions(chat, message)? {
        let chosen = sender == ME;
        match counted.iter_mut().find(|reaction| reaction.emoji == emoji) {
            Some(reaction) => {
                reaction.count += 1;
                reaction.chosen |= chosen;
            }
            None => counted.push(Reaction {
                emoji,
                count: 1,
                chosen,
            }),
        }
    }
    Ok(counted)
}

pub fn message(db: &Db<'_>, row: &MessageRow, kind: ChatKind) -> rusqlite::Result<Message> {
    let body = codec::message_decode(&row.body).unwrap_or_default();
    let text = row
        .edited_text
        .clone()
        .unwrap_or_else(|| content::text_of(&body));
    let (text, entities) = if text.is_empty() {
        (content::line_of(&body).unwrap_or_default(), Vec::new())
    } else {
        let listed = mentions::listed(&body);
        // An edit may name others, and does not keep whom.
        let listed = row.edited_text.is_none().then_some(listed.as_slice());
        mentions::shown(db, &text, listed)?
    };
    let service = service::event_of(db, row)?;
    let text = match &service {
        Some(event) => service::words(db, row, kind, event)?,
        None => text,
    };
    let sender = if kind == ChatKind::Group && !row.from_me && !row.sender.is_empty() {
        Some(Sender {
            id: person_key(db, &row.sender)?,
            name: person_name(db, &row.sender)?,
        })
    } else {
        None
    };
    let reply = match content::quote(&body) {
        Some((message_id, author, text)) => Some(Reply {
            message_id,
            sender: quoted_author(db, row, kind, &author)?,
            sender_id: quoted_id(db, row, kind, &author)?,
            text: mentions::shown(db, &text, None)?.0,
            label: content::quotes_label(&body),
        }),
        None => None,
    };
    let mut media = content::media_of(&body);
    if let Some(media) = &mut media {
        media.set = crate::packs::set_of(db, &body)?;
    }
    Ok(Message {
        id: row.id.clone(),
        chat_id: row.chat.clone(),
        text,
        service,
        pinned: db
            .pins(&row.chat, now())?
            .iter()
            .take(crate::pins::MOST)
            .any(|id| *id == row.id),
        starred: db.starred(&row.chat, &row.id)?,
        entities,
        outgoing: row.from_me,
        date: row.ts,
        sender,
        media,
        reply,
        reactions: reactions(db, &row.chat, &row.id)?,
        views: match kind {
            ChatKind::Channel => channels::views(db, &row.chat, &row.id)?,
            _ => None,
        },
        album: content::album(&body),
        edited: row.edited_text.is_some(),
        earlier: if row.edited_text.is_some() {
            vec![mentions::shown(db, &content::text_of(&body), Some(&mentions::listed(&body)))?.0]
        } else {
            Vec::new()
        },
        deleted: row.deleted,
        expired: row.deleted && db.expired(&row.chat, &row.id)?,
        expires: crate::timers::ends(row, &body),
        forwarded: content::forwarded(&body),
        receipt: row.receipt,
        poll: polls::poll_of(db, row, &body)?,
        location: places::location_of(&body, row.ts),
        // An edited text is sent without a card.
        card: match row.edited_text {
            None if !row.deleted => crate::cards::of(&body),
            _ => None,
        },
        contacts: places::contacts_of(&body),
        about: buttons::card_of(db, row, &body)?,
        buttons: buttons::under(db, row, kind, &body)?,
        unsupported: unsupported(&body),
    })
}

/// The quoted message's author's name: "You" for this account.
fn quoted_author(
    db: &Db<'_>,
    row: &MessageRow,
    kind: ChatKind,
    author: &str,
) -> rusqlite::Result<String> {
    if author.is_empty() {
        // A dialog's quote may leave the author out: it is the other side
        // unless the quoting message is theirs.
        return if kind == ChatKind::Dialog && row.from_me {
            person_name(db, &row.chat)
        } else {
            Ok(String::new())
        };
    }
    let key = person_key(db, author)?;
    if db.meta("account")?.as_deref() == Some(key.as_str())
        || db.meta("lid")?.as_deref() == Some(author)
    {
        return Ok("You".to_owned());
    }
    person_name(db, author)
}

/// Whose the quoted message is, as [`quoted_author`] names them.
fn quoted_id(
    db: &Db<'_>,
    row: &MessageRow,
    kind: ChatKind,
    author: &str,
) -> rusqlite::Result<String> {
    if !author.is_empty() {
        return person_key(db, author);
    }
    Ok(if kind == ChatKind::Dialog && row.from_me {
        row.chat.clone()
    } else {
        String::new()
    })
}

fn unsupported(body: &wa::Message) -> Option<String> {
    if !content::text_of(body).is_empty()
        || content::line_of(body).is_some()
        || content::media_of(body).is_some()
    {
        return None;
    }
    content::unsupported(body).map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Receipt;
    use crate::store::Store;
    use whatsapp_rust::proto_helpers::MessageBuilderExt;

    fn row(chat: &str, id: &str, ts: i64, body: &wa::Message) -> MessageRow {
        MessageRow {
            chat: chat.into(),
            id: id.into(),
            sender: String::new(),
            from_me: false,
            ts,
            receipt: Receipt::None,
            edited_text: None,
            deleted: false,
            server_id: None,
            body: codec::message_to_vec(body),
        }
    }

    #[test]
    fn titles_and_last_lines() {
        let store = Store::memory();
        store
            .write(|db| {
                let pn = "15552223333@s.whatsapp.net";
                db.ensure_chat(pn, ChatKind::Dialog)?;
                let chat_row = db.chat(pn)?.unwrap();
                assert_eq!(chat(db, &chat_row)?.title, "+15552223333");
                db.set_alias("777", "15552223333")?;
                db.set_push_name("777@lid", "Sam")?;
                assert_eq!(chat(db, &chat_row)?.title, "Sam");
                db.set_contact_name(pn, "Samantha")?;
                assert_eq!(chat(db, &chat_row)?.title, "Samantha");

                db.insert_message(&row(pn, "a", 5, &wa::Message::text("hi there")))?;
                let view = chat(db, &db.chat(pn)?.unwrap())?;
                assert_eq!((view.text.as_str(), view.date), ("hi there", 5));
                db.edit_message(pn, "a", "hi, edited")?;
                assert_eq!(chat(db, &db.chat(pn)?.unwrap())?.text, "hi, edited");
                db.mark_deleted(pn, &["a".to_owned()])?;
                assert_eq!(chat(db, &db.chat(pn)?.unwrap())?.text, "Deleted message");

                let lid_only = "4242@lid";
                db.ensure_chat(lid_only, ChatKind::Dialog)?;
                assert_eq!(chat(db, &db.chat(lid_only)?.unwrap())?.title, "4242");
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn marks_are_shown_as_formatting() {
        let store = Store::memory();
        store
            .write(|db| {
                let pn = "15552223333@s.whatsapp.net";
                db.ensure_chat(pn, ChatKind::Dialog)?;
                db.insert_message(&row(pn, "a", 5, &wa::Message::text("*first* one")))?;
                db.edit_message(pn, "a", "*bold* and _this_")?;
                let shown = super::message(db, &db.message(pn, "a")?.unwrap(), ChatKind::Dialog)?;
                assert_eq!(shown.text, "bold and this");
                assert_eq!(shown.earlier, ["first one"]);
                let kinds: Vec<_> = shown.entities.iter().map(|e| e.kind.clone()).collect();
                assert_eq!(
                    kinds,
                    [
                        crm_chat_core::EntityKind::Bold,
                        crm_chat_core::EntityKind::Italic
                    ]
                );
                assert_eq!(chat(db, &db.chat(pn)?.unwrap())?.text, "bold and this");
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn a_sender_by_lid_has_the_address_book_name_of_their_number() {
        let store = Store::memory();
        store
            .write(|db| {
                let lid = "99887766@lid";
                let pn = "15550009999@s.whatsapp.net";
                db.set_push_name(lid, "Pat")?;
                assert_eq!(super::person_name(db, lid)?, "Pat");
                db.set_alias("99887766", "15550009999")?;
                db.set_contact_name(pn, "Patricia Smith")?;
                assert_eq!(super::person_name(db, lid)?, "Patricia Smith");
                assert_eq!(super::person_name(db, pn)?, "Patricia Smith");
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn group_messages_name_their_sender_and_count_reactions() {
        let store = Store::memory();
        store
            .write(|db| {
                let group = "120363000000000001@g.us";
                db.ensure_chat(group, ChatKind::Group)?;
                db.set_push_name("15550009999@s.whatsapp.net", "Pat")?;
                let mut message = row(group, "m1", 9, &wa::Message::text("hello group"));
                message.sender = "15550009999@s.whatsapp.net".into();
                db.insert_message(&message)?;
                db.set_reaction(group, "m1", ME, "👍", 1)?;
                db.set_reaction(group, "m1", "15550009999@s.whatsapp.net", "👍", 2)?;
                db.set_reaction(group, "m1", "1@s.whatsapp.net", "😂", 3)?;
                let view = super::message(db, &db.message(group, "m1")?.unwrap(), ChatKind::Group)?;
                assert_eq!(view.sender.as_ref().unwrap().name, "Pat");
                assert_eq!(view.text, "hello group");
                let listed = super::chat(db, &db.chat(group)?.unwrap())?;
                assert_eq!(
                    (listed.last_by.as_str(), listed.last_outgoing),
                    ("Pat", false)
                );
                // As the message says it: the page knows them by it.
                assert_eq!(listed.last_by_id, view.sender.as_ref().unwrap().id);
                assert_eq!(
                    view.reactions,
                    [
                        Reaction {
                            emoji: "👍".into(),
                            count: 2,
                            chosen: true
                        },
                        Reaction {
                            emoji: "😂".into(),
                            count: 1,
                            chosen: false
                        }
                    ]
                );
                Ok(())
            })
            .unwrap();
    }
}
