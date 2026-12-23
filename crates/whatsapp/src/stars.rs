//! Starred messages: a mark of this account's alone, the same on all its
//! devices. WhatsApp keeps the stars with the account's settings, and tells
//! them to a new device before the messages themselves may be here.

use whatsapp_rust::prelude::{Jid, MessageId, MessageRef};

use crm_chat_core::FoundMessage;

use crate::model::Update;
use crate::page::{local, namespaced, Accounts};
use crate::session::Inner;
use crate::{ids, parse_chat, store_error, view, wa_error, ChatKind, Error, Message, WhatsApp};

/// The most the list has.
const MOST: usize = 500;

/// A star put on or taken off on another device, or here.
pub(crate) fn keep(inner: &Inner, chat: &Jid, message: &str, starred: bool) -> Result<(), Error> {
    let update = inner
        .store
        .write(|db| {
            let chat_id = view::chat_key(db, chat)?;
            db.set_star(&chat_id, message, starred)?;
            // Of a message that is not here nobody needs to hear.
            Ok(db.message(&chat_id, message)?.map(|row| Update::Starred {
                chat_id: row.chat,
                message_id: row.id,
                starred,
            }))
        })
        .map_err(store_error)?;
    if let Some(update) = update {
        inner.emit(update);
    }
    Ok(())
}

impl WhatsApp {
    /// Stars a message, or takes its star off, on every device of the
    /// account. Nobody else sees it.
    pub async fn set_starred(
        &self,
        chat_id: &str,
        message_id: &str,
        starred: bool,
    ) -> Result<(), Error> {
        let row = self.message_row(chat_id, message_id)?;
        let chat = parse_chat(chat_id)?;
        if ids::chat_kind(&chat, &self.inner.own().jids()) == Some(ChatKind::Channel) {
            return Err(Error::Unsupported(
                "WhatsApp has no stars for a channel's posts".into(),
            ));
        }
        let client = self.ready_client().await?;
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
        let actions = client.chat_actions();
        if starred {
            actions.star_message(&target).await
        } else {
            actions.unstar_message(&target).await
        }
        .map_err(wa_error)?;
        keep(&self.inner, &chat, message_id, starred)
    }

    /// The starred messages this device has, the newest first.
    pub fn starred(&self) -> Result<Vec<Message>, Error> {
        self.inner
            .store
            .read(|db| {
                let mut messages = Vec::new();
                for (chat, id) in db.stars(MOST)? {
                    let kept = db.chat(&chat)?.filter(|chat| !chat.is_community);
                    if let (Some(chat), Some(row)) = (kept, db.message(&chat, &id)?) {
                        messages.push(view::message(db, &row, chat.kind)?);
                    }
                }
                Ok(messages)
            })
            .map_err(store_error)
    }
}

impl Accounts {
    pub async fn set_starred(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
        starred: bool,
    ) -> Result<(), String> {
        let live = self.live(id).await?;
        live.whatsapp
            .set_starred(local(id, chat_id)?, message_id, starred)
            .await
            .map_err(|error| error.to_string())
    }

    pub async fn starred(&self, id: &str) -> Result<Vec<FoundMessage>, String> {
        let live = self.live(id).await?;
        live.whatsapp
            .starred()
            .map_err(|error| error.to_string())?
            .iter()
            .map(|message| {
                Ok(FoundMessage {
                    chat_id: namespaced(id, &message.chat_id),
                    message: live.message(message)?,
                })
            })
            .collect()
    }
}
