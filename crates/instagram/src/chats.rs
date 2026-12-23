//! What this account does in a chat beyond sending to it (`api::chats` names
//! the calls). Every call here is one tap of the person's.

use std::collections::HashSet;

use crate::api::chats as api;
use crate::model::Message;
use crate::{Client, Error};

/// How far back an older message is looked for: so many pages of so many.
const LOOK_BACK: (usize, u32) = (3, 50);

impl Client {
    /// Pins a message for everyone in the chat, or takes its pin off. With
    /// `replace` the oldest pin goes for it.
    pub async fn pin_message(
        &self,
        chat_id: &str,
        message_id: &str,
        pinned: bool,
        replace: bool,
    ) -> Result<(), Error> {
        let operation = if pinned {
            api::PIN_MESSAGE
        } else {
            api::UNPIN_MESSAGE
        };
        let _: serde_json::Value = self
            .graphql(
                operation,
                &api::PinMessageVariables {
                    thread_fbid: chat_id,
                    message_id,
                    should_replace_oldest_pin: pinned.then_some(replace),
                },
            )
            .await?;
        Ok(())
    }

    /// These messages of a chat, as far as they are among its newer ones.
    pub(crate) async fn find_messages(
        &self,
        chat_id: &str,
        ids: &[String],
    ) -> Result<Vec<Message>, Error> {
        let (pages, size) = LOOK_BACK;
        let mut missing: HashSet<&String> = ids.iter().collect();
        let mut found = Vec::new();
        let mut cursor: Option<String> = None;
        for _ in 0..=pages {
            if missing.is_empty() {
                break;
            }
            let page = self.history(chat_id, cursor.as_deref(), size).await?;
            for message in page.messages {
                if missing.remove(&message.id) {
                    found.push(message);
                }
            }
            cursor = page.cursor;
            if cursor.is_none() {
                break;
            }
        }
        Ok(found)
    }
}
