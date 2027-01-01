//! Searching the messages on this device, and opening a chat at one of
//! them. A linked device has the messages itself and WhatsApp's servers
//! have none to search in, so WhatsApp's own Web client does the same.

use crm_chat_core::{self as core, FoundChat, FoundMessage};
use crm_chat_network::{chats_named, holds};
use whatsapp_rust::waproto::codec;

use crate::content;
use crate::model::Message;
use crate::page::{local, namespaced, Accounts};
use crate::people::STATUS_CHAT;
use crate::session::store_error;
use crate::store::{Db, MessageRow};
use crate::{mentions, view, Error, WhatsApp};

/// The most a search answers.
const FOUND: usize = 100;
/// Messages gone through at a time: the store is free in between.
const AT_ONCE: usize = 2_000;
/// Messages on each side of the one a chat is opened at.
const AROUND: usize = 40;

/// What the person wrote, as it reads without its marks: `text`, from `sender` (their JID, or `me`).
fn is_it(db: &Db<'_>, row: &MessageRow, text: &str) -> rusqlite::Result<bool> {
    let written = match &row.edited_text {
        Some(edited) => mentions::shown(db, edited, None)?,
        None => match codec::message_decode(&row.body) {
            Ok(body) => {
                let listed = mentions::listed(&body);
                mentions::shown(db, &content::text_of(&body), Some(&listed))?
            }
            Err(_) => return Ok(false),
        },
    };
    Ok(holds(&written.0, text))
}

impl WhatsApp {
    async fn search(
        &self,
        text: &str,
        chat: Option<&str>,
        sender: Option<&str>,
    ) -> Result<Vec<Message>, Error> {
        let mut found = Vec::new();
        if text.trim().is_empty() && sender.is_none() {
            return Ok(found);
        }
        let mine = match sender {
            None => false,
            Some(view::ME) => true,
            Some(sender) => self
                .inner
                .store
                .read(|db| Ok([db.meta("account")?, db.meta("lid")?]))
                .map_err(store_error)?
                .iter()
                .any(|own| own.as_deref() == Some(sender)),
        };
        let mut before = None;
        loop {
            let (next, hits) = self
                .inner
                .store
                .read(|db| {
                    let rows = db.older(chat, before, AT_ONCE)?;
                    let next = rows.last().map(|(at, _)| *at);
                    let mut hits = Vec::new();
                    for (_, row) in rows {
                        if row.chat == STATUS_CHAT || !is_it(db, &row, text)? {
                            continue;
                        }
                        let from = match sender {
                            None => true,
                            Some(_) if mine || row.from_me => mine && row.from_me,
                            Some(sender) => view::person_key(db, &row.sender)? == sender,
                        };
                        let Some(found) = db.chat(&row.chat)?.filter(|chat| !chat.is_community)
                        else {
                            continue;
                        };
                        // One only looked into is searched when asked for.
                        if chat.is_none() && crate::channels::is_hidden(db, &found)? {
                            continue;
                        }
                        if from {
                            hits.push(view::message(db, &row, found.kind)?);
                        }
                    }
                    Ok((next, hits))
                })
                .map_err(store_error)?;
            found.extend(hits);
            if next.is_none() || found.len() >= FOUND {
                found.truncate(FOUND);
                return Ok(found);
            }
            before = next;
            tokio::task::yield_now().await;
        }
    }

    /// Up to `limit` messages after `message`, oldest first.
    fn after(&self, chat: &str, message: &str, limit: usize) -> Result<Vec<Message>, Error> {
        self.inner
            .store
            .read(|db| {
                let Some(row) = db.chat(chat)? else {
                    return Ok(Vec::new());
                };
                db.page_after(chat, message, limit)?
                    .iter()
                    .map(|message| view::message(db, message, row.kind))
                    .collect()
            })
            .map_err(store_error)
    }

    fn around(&self, chat: &str, message: &str) -> Result<Vec<Message>, Error> {
        let mut messages = self.history(chat, Some(message), AROUND)?;
        messages.reverse();
        let middle = self
            .inner
            .store
            .read(|db| {
                let (Some(row), Some(message)) = (db.chat(chat)?, db.message(chat, message)?)
                else {
                    return Ok(None);
                };
                view::message(db, &message, row.kind).map(Some)
            })
            .map_err(store_error)?;
        messages.push(middle.ok_or_else(|| Error::NoMessage(message.to_owned()))?);
        messages.extend(self.after(chat, message, AROUND)?);
        Ok(messages)
    }
}

impl Accounts {
    /// Chats whose name matches, then the channels anyone may follow.
    pub async fn search_chats(&self, id: &str, query: &str) -> Result<Vec<FoundChat>, String> {
        let mut found = chats_named(self.chat_previews(id).await?, query);
        found.extend(self.found_channels(id, query).await);
        Ok(found)
    }

    pub async fn search_messages(
        &self,
        id: &str,
        query: &str,
    ) -> Result<Vec<FoundMessage>, String> {
        let live = self.live(id).await?;
        let found = live.whatsapp.search(query, None, None).await;
        found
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

    /// A chat's messages holding `query`, from `sender` when given.
    pub async fn search_chat_from(
        &self,
        id: &str,
        chat_id: &str,
        query: &str,
        sender: Option<&str>,
    ) -> Result<Vec<core::Message>, String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        let found = live.whatsapp.search(query, Some(chat), sender).await;
        found
            .map_err(|error| error.to_string())?
            .iter()
            .map(|message| live.message(message))
            .collect()
    }

    /// A group's members whose name matches.
    pub async fn search_members(
        &self,
        id: &str,
        chat_id: &str,
        query: &str,
    ) -> Result<Vec<core::Sender>, String> {
        let members = self.group_members(id, chat_id).await?.members;
        Ok(members
            .into_iter()
            .map(|member| core::Sender {
                id: member.person.user,
                name: member.person.name,
            })
            .filter(|member| holds(&member.name, query))
            .collect())
    }

    pub async fn messages_around(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
    ) -> Result<Vec<core::Message>, String> {
        let live = self.live(id).await?;
        let found = live.whatsapp.around(local(id, chat_id)?, message);
        found
            .map_err(|error| error.to_string())?
            .iter()
            .map(|message| live.message(message))
            .collect()
    }

    pub async fn messages_after(
        &self,
        id: &str,
        chat_id: &str,
        after: &str,
    ) -> Result<Vec<core::Message>, String> {
        let live = self.live(id).await?;
        let found = live.whatsapp.after(local(id, chat_id)?, after, AROUND);
        found
            .map_err(|error| error.to_string())?
            .iter()
            .map(|message| live.message(message))
            .collect()
    }
}
