//! What the person does in a chat beyond writing in it: pinned messages,
//! and messages sent on to another chat.

use crm_chat_core as core;

use super::{base_id, local, lock, namespaced, shown, Accounts, Live, HISTORY_LIMIT};
use crate::api::chats::MOST_PINS;
use crate::client::{offline_threading_id, Origin, Outgoing};
use crate::model::{MediaKind, Message};

/// The pause between two messages sent on together.
const BETWEEN: std::time::Duration = std::time::Duration::from_secs(1);

/// What a message is sent on as.
#[derive(Debug, Clone, Default)]
pub(super) struct Body {
    text: String,
    /// It has files, which go on by this one's id: Instagram sends on a
    /// photo or video that is alone in its message, and no other file.
    file: Option<String>,
    own: bool,
    /// Instagram's own words about the chat.
    service: bool,
}

impl Body {
    pub(super) fn of(message: &Message) -> Self {
        let file = message.media.first().map(|media| {
            let goes = matches!(media.kind, MediaKind::Photo | MediaKind::Video);
            let goes = goes && message.media.len() == 1;
            if goes {
                media.attachment.clone()
            } else {
                Default::default()
            }
        });
        Self {
            text: message.text.clone(),
            file,
            own: message.outgoing,
            service: message.service.is_some(),
        }
    }

    /// Whether it has words of someone else's to read in another language.
    pub(super) fn translates(&self) -> bool {
        !self.own && !self.service && !self.text.trim().is_empty()
    }

    /// A text this account just sent.
    pub(super) fn written(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            own: true,
            ..Self::default()
        }
    }

    /// The page message's own file, or the text; `None` when Instagram has
    /// no way known here to send it on (a sticker, a post's card alone).
    fn part(&self) -> Option<What<'_>> {
        if self.service {
            return None;
        }
        match self.file.as_deref() {
            None => (!self.text.is_empty()).then_some(What::Text(&self.text)),
            Some("") => None,
            Some(file) => Some(What::File(file)),
        }
    }
}

enum What<'a> {
    Text(&'a str),
    File(&'a str),
}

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

    /// A message's text is another now.
    pub(super) fn body_edited(&self, message: &str, text: &str) {
        if let Some(body) = lock(&self.bodies).get_mut(message) {
            body.text = text.to_owned();
        }
    }

    /// What a message is sent on as, looked for in its chat when this run
    /// has not shown it.
    async fn body(&self, chat: &str, message_id: &str) -> Result<Body, String> {
        let message = base_id(message_id);
        if let Some(body) = lock(&self.bodies).get(message).cloned() {
            return Ok(body);
        }
        let ids = [message.to_owned()];
        let found = self.client()?.find_messages(chat, &ids).await;
        let found = found.map_err(shown)?.into_iter().next();
        let found = found.ok_or("Instagram does not show this message any more")?;
        let body = Body::of(&found);
        lock(&self.bodies).insert(found.id, body.clone());
        Ok(body)
    }

    /// A message is gone, and its pin with it.
    pub(super) fn pin_gone(&self, chat: &str, message: &str) {
        if let Some(pins) = lock(&self.pins).get_mut(chat) {
            pins.retain(|pin| pin.id != message);
        }
    }
}

impl Accounts {
    /// Whether Instagram itself sends a message on: texts, and a photo or
    /// video alone. The app sends the others again as new ones.
    pub async fn forwards_itself(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
    ) -> Result<bool, String> {
        let live = self.live(id).await?;
        let body = live.body(local(id, chat_id)?, message_id).await?;
        Ok(body.part().is_some())
    }

    /// A message's text in another language, by Instagram's translator.
    pub async fn translate(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
        language: &str,
    ) -> Result<core::Translation, String> {
        let live = self.live(id).await?;
        let body = live.body(local(id, chat_id)?, message_id).await?;
        if body.text.trim().is_empty() {
            return Err("There is no text to translate".into());
        }
        let client = live.client()?;
        let text = client.translate(base_id(message_id), &body.text, language);
        Ok(core::Translation {
            text: text.await.map_err(shown)?,
        })
    }

    /// Sends messages on to another chat, one after another, each marked as
    /// forwarded.
    pub async fn forward_messages(
        &self,
        id: &str,
        from_chat_id: &str,
        message_ids: &[String],
        to_chat_id: &str,
    ) -> Result<Vec<core::Message>, String> {
        let live = self.live(id).await?;
        let (from, to) = (local(id, from_chat_id)?, local(id, to_chat_id)?);
        let client = live.client()?;
        let thread = client.legacy_id(from).await.map_err(shown)?;
        let mut sent: Vec<core::Message> = Vec::with_capacity(message_ids.len());
        let mut files = Vec::new();
        for (at, message_id) in message_ids.iter().enumerate() {
            if at > 0 {
                tokio::time::sleep(live.pause(BETWEEN)).await;
            }
            let body = live.body(from, message_id).await?;
            let origin = Origin {
                thread: &thread,
                own: body.own,
            };
            let mut message = match body.part() {
                Some(What::Text(text)) => {
                    let written = Outgoing {
                        from: Some(origin),
                        ..Outgoing::text(text)
                    };
                    let otid = offline_threading_id();
                    let sent = client.send_text_as(&otid, to, &written).await;
                    live.sent(&sent.map_err(shown)?, text, None)
                }
                Some(What::File(file)) => {
                    let whole = base_id(message_id);
                    let sent = client.forward_media(to, file, whole, origin).await;
                    let sent = sent.map_err(shown)?;
                    files.push(sent.clone());
                    live.sent(&sent, "", None)
                }
                None => return Err("Instagram cannot send this message on".into()),
            };
            message.forward = Some(core::Forward::default());
            sent.push(message);
        }
        if !files.is_empty() {
            // The files' addresses are in the chat they went to.
            let found = client.find_messages(to, &files).await;
            for message in found.unwrap_or_default() {
                let shown = live.page_messages(&message)?.into_iter().next();
                let at = sent.iter().position(|sent| sent.id == message.id);
                if let (Some(shown), Some(at)) = (shown, at) {
                    sent[at] = shown;
                }
            }
        }
        Ok(sent)
    }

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
