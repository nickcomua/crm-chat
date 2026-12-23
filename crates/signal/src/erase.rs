//! Deleting for this account only: every device of it takes the messages,
//! or the whole chat, away. The others in the chat keep theirs.
//!
//! A chat is deleted up to its newest messages, which are named: a device
//! that has later ones keeps those.

use crm_chat_account_kit::model::Message;
use crm_chat_network::Result;
use presage::libsignal_service::prelude::Uuid;
use presage::libsignal_service::proto::{
    addressable_message, conversation_identifier::Identifier, sync_message,
    sync_message::delete_for_me::ConversationDelete, AddressableMessage, ConversationIdentifier,
    SyncMessage,
};
use presage::libsignal_service::protocol::ServiceId;
use presage::store::Thread;

use crate::client::{group_id, Worker};
use crate::convert::{addressed, chat_id, message_id, parse_id, whole, Place};

/// Signal's apps name this many of a chat's newest messages.
const NAMED: usize = 5;

#[derive(Debug, Clone, PartialEq)]
pub struct Erased {
    pub place: Place,
    /// Its newest messages then: who wrote them, and when.
    pub newest: Vec<(Uuid, u64)>,
}

pub fn conversation(thread: &Thread) -> ConversationIdentifier {
    ConversationIdentifier {
        identifier: Some(match thread {
            Thread::Contact(id) => Identifier::ThreadServiceId(id.service_id_string()),
            Thread::Group(key) => Identifier::ThreadGroupId(group_id(key)),
        }),
    }
}

pub fn address((time, author): (u64, Uuid)) -> AddressableMessage {
    AddressableMessage {
        author: Some(addressable_message::Author::AuthorServiceId(
            author.to_string(),
        )),
        sent_timestamp: Some(time),
    }
}

/// The chats another device of this account deleted.
pub fn read(delete: &sync_message::DeleteForMe) -> Vec<Erased> {
    let place = |conversation: Option<&ConversationIdentifier>| {
        let person = |id: Option<ServiceId>| id.map(|id| Place::Chat(Thread::Contact(id)));
        match conversation?.identifier.as_ref()? {
            Identifier::ThreadServiceId(id) => person(ServiceId::parse_from_service_id_string(id)),
            Identifier::ThreadServiceIdBinary(id) => {
                person(ServiceId::parse_from_service_id_binary(id))
            }
            Identifier::ThreadGroupId(id) => Some(Place::Group(id.clone())),
            Identifier::ThreadE164(_) => None,
        }
    };
    let named = |messages: &[AddressableMessage]| -> Vec<(Uuid, u64)> {
        let known = messages.iter();
        known
            .filter_map(|message| Some((addressed(message)?, message.sent_timestamp?)))
            .collect()
    };
    let whole = delete.conversation_deletes.iter().filter_map(|chat| {
        let newest = [
            &chat.most_recent_messages,
            &chat.most_recent_non_expiring_messages,
        ];
        Some(Erased {
            place: place(chat.conversation.as_ref())?,
            newest: newest.into_iter().flat_map(|list| named(list)).collect(),
        })
    });
    // A chat that had nothing but lines of the device's own.
    let empty = delete
        .local_only_conversation_deletes
        .iter()
        .filter_map(|chat| {
            Some(Erased {
                place: place(chat.conversation.as_ref())?,
                newest: Vec::new(),
            })
        });
    whole.chain(empty).collect()
}

/// The request to the account's other devices, from a chat's messages, the
/// newest first.
fn request(thread: &Thread, messages: &[Message]) -> sync_message::DeleteForMe {
    // A grey line and the rows of further files are only here.
    let of_all = messages
        .iter()
        .filter(|row| row.service.is_none() && row.sending.is_none() && whole(&row.id) == row.id);
    let newest = |rows: Vec<&Message>| -> Vec<AddressableMessage> {
        rows.into_iter()
            .filter_map(|row| parse_id(&row.id))
            .take(NAMED)
            .map(address)
            .collect()
    };
    let conversation = Some(conversation(thread));
    let recent = newest(of_all.clone().collect());
    if recent.is_empty() {
        return sync_message::DeleteForMe {
            local_only_conversation_deletes: vec![
                sync_message::delete_for_me::LocalOnlyConversationDelete { conversation },
            ],
            ..Default::default()
        };
    }
    let timed = |row: &&Message| row.extra.get("timer").is_some();
    // Those named above may be gone from a device by the time it hears this.
    let staying = if of_all.clone().take(NAMED).any(|row| timed(&row)) {
        newest(of_all.filter(|row| !timed(row)).collect())
    } else {
        Vec::new()
    };
    sync_message::DeleteForMe {
        conversation_deletes: vec![ConversationDelete {
            conversation,
            most_recent_messages: recent,
            is_full_delete: Some(true),
            most_recent_non_expiring_messages: staying,
        }],
        ..Default::default()
    }
}

impl Worker {
    pub(crate) async fn sync_deletes(&self, deletes: sync_message::DeleteForMe) -> Result<()> {
        self.sync(SyncMessage {
            content: Some(sync_message::Content::DeleteForMe(deletes)),
            ..SyncMessage::with_padding(&mut rand::rng())
        })
        .await
    }

    /// Deletes a chat on the account's other devices.
    pub(crate) async fn erase(&self, chat: &str) -> Result<()> {
        let thread = self.thread(chat)?;
        let messages = self.hub.newest(chat, usize::MAX)?;
        self.sync_deletes(request(&thread, &messages)).await
    }

    pub(crate) async fn erased(&self, erased: Erased) -> Result<()> {
        let thread = match erased.place {
            Place::Chat(thread) => Some(thread),
            Place::Group(id) => self.group_named(&id).await,
        };
        let Some(chat) = thread.map(|thread| chat_id(&thread)) else {
            return Ok(());
        };
        if self.hub.find_chat(&chat)?.is_none() {
            return Ok(());
        }
        if erased.newest.is_empty() {
            let last = self.hub.newest(&chat, usize::MAX)?;
            // Something was said here that the other device has not seen.
            if last.iter().any(|row| row.service.is_none()) {
                return Ok(());
            }
            return self.hub.forget_chat(&chat);
        }
        // Their times, also of those this device never had.
        let mut until = 0;
        for (author, time) in erased.newest {
            let here = self.hub.find_message(&chat, &message_id(time, author))?;
            let time = i64::try_from(time).unwrap_or(0);
            until = until.max(here.map_or(time, |row| row.at));
        }
        self.hub.forget_chat_until(&chat, until)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crm_chat_core::ServiceEvent;
    use presage::libsignal_service::protocol::Aci;
    use serde_json::json;

    #[test]
    fn a_deleted_chat_is_named_by_its_newest_messages() {
        let ann = Uuid::from_u128(2);
        let thread = Thread::Contact(Aci::from(ann).into());
        let row = |time: u64| Message {
            id: message_id(time, ann),
            at: time as i64,
            ..Message::default()
        };
        let mut rows: Vec<Message> = (1..=8).rev().map(row).collect();
        rows[0].extra = json!({ "timer": 60 });
        let file = rows[1].part(1, None);
        rows.insert(1, file);
        rows.insert(
            0,
            Message {
                service: Some(ServiceEvent::Joined),
                ..row(9)
            },
        );
        let sent = request(&thread, &rows);
        let named = |list: &[AddressableMessage]| -> Vec<u64> {
            list.iter().filter_map(|one| one.sent_timestamp).collect()
        };
        let chat = &sent.conversation_deletes[0];
        assert_eq!(named(&chat.most_recent_messages), [8, 7, 6, 5, 4]);
        assert_eq!(
            named(&chat.most_recent_non_expiring_messages),
            [7, 6, 5, 4, 3]
        );
        // And another device reads it so.
        let read = read(&sent);
        assert_eq!(read[0].place, Place::Chat(thread.clone()));
        assert_eq!(read[0].newest[0], (ann, 8));

        let empty = request(&thread, &rows[..1]);
        assert!(empty.conversation_deletes.is_empty());
        assert_eq!(super::read(&empty)[0].newest, []);
    }
}
