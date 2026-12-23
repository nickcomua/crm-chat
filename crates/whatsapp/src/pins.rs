//! Pinned messages. A pin is a message of its own that names the pinned one
//! and how long it stays on top; WhatsApp's apps show the three newest. The
//! servers keep no list, so what is pinned is what this device was told.

use whatsapp_rust::prelude::{MessageId, MessageRef};
use whatsapp_rust::waproto::whatsapp as wa;
use whatsapp_rust::PinDuration;

use crm_chat_core::ServiceEvent;

use crate::live::chat_update;
use crate::model::Update;
use crate::store::Db;
use crate::{ids, parse_chat, service, store_error, view, wa_error, Error, Message, WhatsApp};

/// As many as WhatsApp's apps show in a chat.
pub(crate) const MOST: usize = 3;
/// How long a pin stays when it does not say: the apps' first choice.
const USUAL: u32 = 604_800;
/// How long this client's pins stay: the longest WhatsApp has.
const OURS: (PinDuration, i64) = (PinDuration::Days30, 2_592_000);

/// A pin put on a message, or taken off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Pin<'a> {
    pub message: &'a str,
    pub pinned: bool,
    /// Milliseconds, by the sender's clock; 0 where it does not say.
    pub at: i64,
    /// How long it stays, in seconds.
    pub lasts: u32,
}

/// The pin a message is.
pub(crate) fn of(message: &wa::Message) -> Option<Pin<'_>> {
    use wa::message::pin_in_chat_message::Type;
    let base = whatsapp_rust::proto_helpers::MessageExt::get_base_message(message);
    let pin = base.pin_in_chat_message.as_option()?;
    let lasts = [message, base].into_iter().find_map(|message| {
        message
            .message_context_info
            .as_option()?
            .message_add_on_duration_in_secs
    });
    Some(Pin {
        message: pin.key.as_option()?.id.as_deref()?,
        pinned: match pin.r#type? {
            Type::PinForAll => true,
            Type::UnpinForAll => false,
            _ => return None,
        },
        at: pin.sender_timestamp_ms.unwrap_or(0),
        lasts: lasts.filter(|lasts| *lasts > 0).unwrap_or(USUAL),
    })
}

/// The pin that the phone's history has beside the pinned message.
pub(crate) fn beside<'a>(id: &'a str, info: &wa::WebMessageInfo) -> Option<Pin<'a>> {
    use wa::pin_in_chat::Type;
    let pin = info.pin_in_chat.as_option()?;
    Some(Pin {
        message: id,
        pinned: match pin.r#type? {
            Type::PinForAll => true,
            Type::UnpinForAll => false,
            _ => return None,
        },
        at: pin
            .server_timestamp_ms
            .or(pin.sender_timestamp_ms)
            .unwrap_or(0),
        lasts: pin
            .message_add_on_context_info
            .as_option()
            .and_then(|context| context.message_add_on_duration_in_secs)
            .filter(|lasts| *lasts > 0)
            .unwrap_or(USUAL),
    })
}

/// Keeps a pin; false when a newer one is known. `ts` stands in for a time
/// it does not give.
pub(crate) fn keep(db: &Db<'_>, chat: &str, pin: &Pin<'_>, ts: i64) -> rusqlite::Result<bool> {
    let at = if pin.at > 0 { pin.at } else { ts * 1000 };
    let until = at / 1000 + i64::from(pin.lasts);
    db.set_pin(chat, pin.message, pin.pinned.then_some(until), at)
}

impl WhatsApp {
    /// The chat's pinned messages, the newest pin first.
    pub fn pinned_messages(&self, chat_id: &str) -> Result<Vec<Message>, Error> {
        self.inner
            .store
            .read(|db| {
                let Some(chat) = db.chat(chat_id)? else {
                    return Ok(Vec::new());
                };
                let mut messages = Vec::new();
                for id in db.pins(chat_id, view::now())?.into_iter().take(MOST) {
                    if let Some(row) = db.message(chat_id, &id)? {
                        messages.push(view::message(db, &row, chat.kind)?);
                    }
                }
                Ok(messages)
            })
            .map_err(store_error)
    }

    /// Pins a message for everyone in the chat, or takes its pin off.
    pub async fn set_message_pinned(
        &self,
        chat_id: &str,
        message_id: &str,
        pinned: bool,
    ) -> Result<(), Error> {
        self.inner.may_send(Some(chat_id))?;
        let client = self.ready_client().await?;
        let row = self.message_row(chat_id, message_id)?;
        let chat = parse_chat(chat_id)?;
        let sender = match row.sender.as_str() {
            "" => None,
            sender => {
                Some(ids::parse(sender).ok_or_else(|| Error::NoMessage(message_id.to_owned()))?)
            }
        };
        let target = MessageRef::new(
            &chat,
            MessageId::new(message_id).map_err(wa_error)?,
            sender.as_ref(),
            row.from_me,
        )
        .map_err(wa_error)?;
        let sent = if pinned {
            client.pin_message(&target, OURS.0).await
        } else {
            client.unpin_message(&target).await
        }
        .map_err(wa_error)?;
        let now = view::now();
        let updates = self
            .inner
            .store
            .write(|db| {
                db.set_pin(
                    chat_id,
                    message_id,
                    pinned.then_some(now + OURS.1),
                    now * 1000,
                )?;
                let mut updates = vec![Update::Pinned {
                    chat_id: chat_id.to_owned(),
                    message_id: message_id.to_owned(),
                    pinned,
                }];
                let Some(chat) = db.chat(chat_id)?.filter(|_| pinned) else {
                    return Ok(updates);
                };
                let line = service::Line {
                    id: format!("pin:{}", sent.message_id),
                    by: db.meta("account")?.as_deref().and_then(ids::parse),
                    ts: now,
                    event: ServiceEvent::Pinned {
                        message_id: message_id.to_owned(),
                    },
                };
                updates.extend(service::told(db, chat_id, chat.kind, &line)?);
                updates.extend(chat_update(db, chat_id)?);
                Ok(updates)
            })
            .map_err(store_error)?;
        for update in updates {
            self.inner.emit(update);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ChatKind;
    use crate::store::Store;
    use whatsapp_rust::waproto::protobuf::MessageField;

    const CHAT: &str = "15550001111@s.whatsapp.net";

    fn pin(id: &str, pinned: bool, at: i64, lasts: Option<u32>) -> wa::Message {
        use wa::message::pin_in_chat_message::Type;
        let mut key = wa::MessageKey::default();
        key.id = Some(id.into());
        let mut pin = wa::message::PinInChatMessage::default();
        pin.key = MessageField::some(key);
        pin.r#type = Some(if pinned {
            Type::PinForAll
        } else {
            Type::UnpinForAll
        });
        pin.sender_timestamp_ms = Some(at);
        let mut context = wa::MessageContextInfo::default();
        context.message_add_on_duration_in_secs = lasts;
        let mut message = wa::Message::default();
        message.pin_in_chat_message = MessageField::some(pin);
        message.message_context_info = MessageField::some(context);
        message
    }

    #[test]
    fn a_pin_says_which_message_and_for_how_long() {
        let message = pin("A", true, 5_000, Some(86_400));
        let read = of(&message).unwrap();
        assert_eq!((read.message, read.pinned, read.lasts), ("A", true, 86_400));
        let message = pin("A", false, 5_000, None);
        assert!(!of(&message).unwrap().pinned);
        assert!(of(&wa::Message::default()).is_none());
    }

    #[test]
    fn pins_end_by_themselves_and_an_older_one_changes_nothing() {
        Store::memory()
            .write(|db| {
                db.ensure_chat(CHAT, ChatKind::Dialog)?;
                let set = |id: &str, pinned, at: i64, lasts| {
                    keep(
                        db,
                        CHAT,
                        &of(&pin(id, pinned, at * 1000, lasts)).unwrap(),
                        at,
                    )
                };
                assert!(set("A", true, 10, Some(100))?);
                assert!(set("B", true, 20, Some(1_000))?);
                assert_eq!(db.pins(CHAT, 50)?, ["B", "A"]);
                assert_eq!(db.pins(CHAT, 200)?, ["B"]);
                assert!(set("B", false, 30, None)?);
                assert!(!set("B", true, 20, Some(1_000))?);
                assert_eq!(db.pins(CHAT, 50)?, ["A"]);
                Ok(())
            })
            .unwrap();
    }
}
