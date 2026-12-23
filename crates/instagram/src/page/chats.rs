//! What the person does in a chat beyond writing in it: pinned messages.

use crm_chat_core as core;

use super::{base_id, local, lock, namespaced, shown, Accounts, Live, HISTORY_LIMIT};
use crate::api::chats::MOST_PINS;
use crate::model::Message;

/// A pinned message; without its text until somebody asks for it.
#[derive(Debug, Clone)]
pub(super) struct Pin {
    id: String,
    message: Option<core::Message>,
}

impl Live {
    /// Takes a chat's pins as Instagram lists them, and those of `messages`
    /// that are pinned.
    pub(super) fn keep_pins(&self, chat: &str, ids: &[String], messages: &[Message]) {
        let mut pins: Vec<Pin> = ids
            .iter()
            .map(|id| Pin {
                id: id.clone(),
                message: None,
            })
            .collect();
        self.fill_pins(&mut pins, messages);
        lock(&self.pins).insert(chat.to_owned(), pins);
    }

    fn fill_pins(&self, pins: &mut [Pin], messages: &[Message]) {
        for pin in pins.iter_mut().filter(|pin| pin.message.is_none()) {
            let message = messages.iter().find(|message| message.id == pin.id);
            let parts = message.and_then(|message| self.page_messages(message).ok());
            pin.message = parts.into_iter().flatten().next().map(|mut message| {
                message.pinned = true;
                message
            });
        }
    }

    /// Whether a message is pinned in its chat, as far as this run knows.
    pub(super) fn is_pinned(&self, chat: &str, message: &str) -> bool {
        let pins = lock(&self.pins);
        let mut pins = pins.get(chat).into_iter().flatten();
        pins.any(|pin| pin.id == message)
    }

    /// Pins were put on or taken off; the page is told of each.
    pub(super) fn pins_changed(
        &self,
        chat: &str,
        pinned: &[String],
        unpinned: &[String],
    ) -> Vec<core::LiveEvent> {
        // A chat not read yet brings its pins when it is.
        if let Some(pins) = lock(&self.pins).get_mut(chat) {
            pins.retain(|pin| !unpinned.contains(&pin.id) && !pinned.contains(&pin.id));
            for id in pinned {
                let pin = Pin {
                    id: id.clone(),
                    message: None,
                };
                pins.insert(0, pin);
            }
        }
        let told = |ids: &[String], pinned: bool| -> Vec<core::LiveEvent> {
            ids.iter()
                .map(|id| core::LiveEvent::Pinned {
                    chat_id: namespaced(&self.id, chat),
                    message_id: id.clone(),
                    pinned,
                })
                .collect()
        };
        let mut events = told(unpinned, false);
        events.extend(told(pinned, true));
        events
    }

    /// A message was edited: its pin reads it again.
    pub(super) fn pin_edited(&self, chat: &str, message: &str) {
        if let Some(pins) = lock(&self.pins).get_mut(chat) {
            for pin in pins.iter_mut().filter(|pin| pin.id == message) {
                pin.message = None;
            }
        }
    }

    /// A message is gone, and its pin with it.
    pub(super) fn pin_gone(&self, chat: &str, message: &str) {
        if let Some(pins) = lock(&self.pins).get_mut(chat) {
            pins.retain(|pin| pin.id != message);
        }
    }
}

impl Accounts {
    /// The chat's pinned messages, the newest pin first: from what the
    /// chat's newest page brought, or read now.
    pub async fn pinned_messages(
        &self,
        id: &str,
        chat_id: &str,
    ) -> Result<Vec<core::Message>, String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        let _reading = live.reading.lock().await;
        let known = lock(&live.pins).get(chat).cloned();
        let mut pins = match known {
            Some(pins) => pins,
            None => {
                let client = live.client()?;
                let page = client.history(chat, None, HISTORY_LIMIT).await;
                let page = page.map_err(shown)?;
                live.keep_pins(
                    chat,
                    page.pinned.as_deref().unwrap_or_default(),
                    &page.messages,
                );
                lock(&live.pins).get(chat).cloned().unwrap_or_default()
            }
        };
        let missing = pins.iter().filter(|pin| pin.message.is_none());
        let missing: Vec<String> = missing.map(|pin| pin.id.clone()).collect();
        if !missing.is_empty() {
            let found = live.client()?.find_messages(chat, &missing).await;
            live.fill_pins(&mut pins, &found.map_err(shown)?);
            if let Some(kept) = lock(&live.pins).get_mut(chat) {
                for pin in kept.iter_mut().filter(|pin| pin.message.is_none()) {
                    let filled = pins.iter().find(|filled| filled.id == pin.id);
                    pin.message = filled.and_then(|filled| filled.message.clone());
                }
            }
        }
        Ok(pins.into_iter().filter_map(|pin| pin.message).collect())
    }

    /// Pins a message for everyone in the chat, or takes its pin off. With
    /// three pinned already the oldest pin goes.
    pub async fn set_message_pinned(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        pinned: bool,
    ) -> Result<(), String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        let message = base_id(message).to_owned();
        if pinned {
            // How many there are decides whether one makes room.
            self.pinned_messages(id, chat_id).await?;
        }
        let oldest = {
            let pins = lock(&live.pins);
            let pins = pins.get(chat).map(Vec::as_slice).unwrap_or_default();
            let full =
                pinned && pins.len() >= MOST_PINS && !pins.iter().any(|pin| pin.id == message);
            pins.last().filter(|_| full).map(|pin| pin.id.clone())
        };
        live.client()?
            .pin_message(chat, &message, pinned, oldest.is_some())
            .await
            .map_err(shown)?;
        let events = if pinned {
            let gone: Vec<String> = oldest.into_iter().collect();
            live.pins_changed(chat, &[message], &gone)
        } else {
            live.pins_changed(chat, &[], &[message])
        };
        live.push(events);
        Ok(())
    }
}
