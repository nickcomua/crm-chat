//! Strangers and the blocked: letting someone in, turning them down,
//! blocking and unblocking.
//!
//! The account's other devices hear the answer as Signal's apps say it, and
//! the phone does the same there. What the devices share (`phone`) is
//! changed too; a stranger so new that the phone has not shared them yet is
//! noted here until it does.
//!
//! Signal's apps also make a new profile key when somebody is blocked, so
//! that they no longer see the profile. That is left to the phone, and the
//! new key is taken over once the phone tells it (`phone`).

use crm_chat_core::PersonAction;
use crm_chat_network::{Error, Result};
use presage::libsignal_service::proto::sync_message::{
    self, message_request_response::Type, MessageRequestResponse,
};
use presage::libsignal_service::proto::SyncMessage;
use presage::libsignal_service::protocol::ServiceId;
use presage::store::{ContentsStore, Thread};

use crate::client::{group_id, Worker};
use crate::convert::{chat_id, Place};
use crate::numbers;
use crate::phone::Change;

/// An answer another device of this account gave.
#[derive(Debug, Clone, PartialEq)]
pub struct Answered {
    pub place: Place,
    pub change: Option<Change>,
    pub deleted: bool,
}

fn answer(thread: &Thread, r#type: Type) -> MessageRequestResponse {
    let mut answer = MessageRequestResponse {
        r#type: Some(r#type.into()),
        ..Default::default()
    };
    match thread {
        Thread::Contact(id) => {
            answer.thread_aci = Some(id.service_id_string());
            answer.thread_aci_binary = Some(id.service_id_binary());
        }
        Thread::Group(key) => answer.group_id = Some(group_id(key)),
    }
    answer
}

pub fn read(answer: &MessageRequestResponse) -> Option<Answered> {
    let place = if let Some(id) = &answer.group_id {
        Place::Group(id.clone())
    } else {
        let binary = answer.thread_aci_binary.as_deref();
        let text = answer.thread_aci.as_deref();
        let who = binary
            .and_then(ServiceId::parse_from_service_id_binary)
            .or_else(|| text.and_then(ServiceId::parse_from_service_id_string))?;
        Place::Chat(Thread::Contact(who))
    };
    let (change, deleted) = match answer.r#type() {
        Type::Accept => (Some(Change::Accepted), false),
        Type::Delete => (None, true),
        Type::Block | Type::BlockAndSpam => (Some(Change::Blocked(true)), false),
        Type::BlockAndDelete => (Some(Change::Blocked(true)), true),
        Type::Spam | Type::Unknown => return None,
    };
    Some(Answered {
        place,
        change,
        deleted,
    })
}

impl Worker {
    async fn respond(&self, thread: &Thread, r#type: Type) -> Result<()> {
        let answer = sync_message::Content::MessageRequestResponse(answer(thread, r#type));
        self.sync(SyncMessage {
            content: Some(answer),
            ..SyncMessage::with_padding(&mut rand::rng())
        })
        .await
    }

    /// Lets someone in or blocks them, on every device.
    async fn decide(&self, chat: &str, change: Change) -> Result<()> {
        let thread = self.thread(chat)?;
        let blocked = change == Change::Blocked(true);
        let r#type = if blocked { Type::Block } else { Type::Accept };
        self.respond(&thread, r#type).await?;
        // Written by the one who writes what waits, as often as it takes: the
        // phone has heard it too, but may share it much later or never.
        self.decided(chat, change)?;
        self.block(&thread, blocked).await?;
        self.look_again();
        Ok(())
    }

    /// presage drops what the blocked send.
    async fn block(&self, thread: &Thread, blocked: bool) -> Result<()> {
        let saved = self.store.clone().set_blocked(thread, blocked).await;
        saved.map_err(|error| Error::new(error.to_string()))
    }

    /// Answers a request. The hub forgets the chat of one turned down.
    pub(crate) async fn answer(&self, chat: &str, accept: bool) -> Result<()> {
        numbers::only_known(chat)?;
        let thread = self.thread(chat)?;
        if let Thread::Group(key) = thread {
            if !accept {
                self.leave(key).await?;
            } else if self.invited(key).await? {
                self.join(key).await?;
            }
        }
        if accept {
            self.decide(chat, Change::Accepted).await
        } else {
            self.respond(&thread, Type::Delete).await?;
            self.undecided(chat)
        }
    }

    pub(crate) async fn relate(&self, chat: &str, action: PersonAction) -> Result<()> {
        numbers::only_known(chat)?;
        match action {
            PersonAction::Block => self.decide(chat, Change::Blocked(true)).await,
            // As in Signal's apps, who is unblocked is let in again.
            PersonAction::Unblock => self.decide(chat, Change::Accepted).await,
            PersonAction::Accept => self.answer(chat, true).await,
            PersonAction::Decline => {
                self.answer(chat, false).await?;
                self.hub.forget_chat(chat)
            }
            _ => Err(Error::new("Signal has no friends or followers")),
        }
    }

    /// Another device gave an answer.
    pub(crate) async fn answered(&self, answered: Answered) -> Result<()> {
        let thread = match answered.place {
            Place::Chat(thread) => Some(thread),
            Place::Group(id) => self.group_named(&id).await,
        };
        let Some(thread) = thread else {
            return Ok(());
        };
        let chat = chat_id(&thread);
        if self.hub.find_chat(&chat)?.is_none() {
            return Ok(());
        }
        // Newer than what was answered here.
        self.undecided(&chat)?;
        if let Some(change) = answered.change {
            self.note(&chat, change)?;
            self.block(&thread, change == Change::Blocked(true)).await?;
        }
        if answered.deleted {
            self.hub.forget_chat(&chat)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use presage::libsignal_service::prelude::Uuid;
    use presage::libsignal_service::protocol::Aci;

    #[test]
    fn an_answer_is_read_as_it_is_sent() {
        let ann = Thread::Contact(Aci::from(Uuid::from_u128(2)).into());
        let read_back = |thread: &Thread, r#type| read(&answer(thread, r#type)).expect("read");
        let accepted = read_back(&ann, Type::Accept);
        assert_eq!(accepted.place, Place::Chat(ann.clone()));
        assert_eq!(accepted.change, Some(Change::Accepted));
        assert!(!accepted.deleted);
        // Older versions name them in text only.
        let mut old = answer(&ann, Type::BlockAndDelete);
        old.thread_aci_binary = None;
        let old = read(&old).expect("read");
        assert_eq!(old.place, Place::Chat(ann));
        assert_eq!(old.change, Some(Change::Blocked(true)));
        assert!(old.deleted);

        let team = [7; 32];
        let gone = read_back(&Thread::Group(team), Type::Delete);
        assert_eq!(gone.place, Place::Group(group_id(&team)));
        assert_eq!((gone.change, gone.deleted), (None, true));
        assert_eq!(read(&answer(&Thread::Group(team), Type::Spam)), None);
    }
}
