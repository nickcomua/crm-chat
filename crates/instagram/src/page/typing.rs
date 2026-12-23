//! "typing…" for the page, and this account's own to the others.

use std::collections::HashSet;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use crm_chat_core as core;

use super::list::Reading;
use super::{local, lock, namespaced, shown, Accounts, ChatKind, Live};
use crate::typing::Typed;
use crate::{Client, Error};

/// The pause before listening, once a connection stands; and before
/// listening again, twice as long each time it fails, up to the longest.
const SOON: Duration = Duration::from_secs(2);
const LONGEST: Duration = Duration::from_secs(15 * 60);

/// Who types now, as chat and user id.
pub(super) type Typists = Mutex<HashSet<(String, String)>>;

/// Listens for others typing for as long as the answer is held. A chat
/// client works without it: its failures end nothing else.
pub(super) fn listen(live: Weak<Live>, client: Arc<Client>) -> Reading {
    Reading(tokio::spawn(async move {
        let mut pause = SOON;
        loop {
            let Some(account) = live.upgrade() else {
                return;
            };
            let paced = account.pause(pause);
            drop(account);
            tokio::time::sleep(paced).await;
            match hear(&live, &client).await {
                Ok(()) => pause = SOON,
                // The session's own socket says it to the person.
                Err(Error::LoggedOut(_) | Error::Checkpoint(_)) => return,
                Err(error) => {
                    diag!("listening for typing: {}", error.kind());
                    pause = (pause * 2).min(LONGEST);
                }
            }
        }
    }))
}

/// One socket, from its opening to its end: an error when it ended without
/// a word heard.
async fn hear(live: &Weak<Live>, client: &Client) -> Result<(), Error> {
    let mut heard = client.hear_typing().await?;
    let mut any = false;
    loop {
        match heard.next().await {
            Ok(Some(typed)) => {
                any = true;
                let Some(account) = live.upgrade() else {
                    return Ok(());
                };
                for typed in typed {
                    account.push(account.typed(typed));
                }
            }
            Ok(None) | Err(_) if any => return Ok(()),
            Ok(None) => return Err(Error::Http("the typing stream closed".into())),
            Err(error) => return Err(error),
        }
    }
}

impl Live {
    fn activity(&self, chat: &str, user: &str, action: core::Activity) -> core::LiveEvent {
        let overview = lock(&self.overview);
        let group = overview
            .chats
            .iter()
            .any(|row| row.id == chat && row.kind == ChatKind::Group);
        core::LiveEvent::Activity(core::ChatActivity {
            chat_id: namespaced(&self.id, chat),
            name: if group {
                overview.name_of(user)
            } else {
                String::new()
            },
            sender_id: user.to_owned(),
            action,
        })
    }

    /// Someone else's typing, in a chat of the list.
    fn typed(&self, typed: Typed) -> Option<core::LiveEvent> {
        let chat = {
            let overview = lock(&self.overview);
            if typed.user == overview.user_id {
                return None;
            }
            let mut chats = overview.chats.iter();
            chats
                .find(|chat| chat.legacy_id == typed.thread)?
                .id
                .clone()
        };
        let who = (chat, typed.user);
        let action = if typed.typing {
            core::Activity::Typing
        } else {
            core::Activity::Cancel
        };
        let event = self.activity(&who.0, &who.1, action);
        if typed.typing {
            lock(&self.typists).insert(who);
        } else {
            lock(&self.typists).remove(&who);
        }
        Some(event)
    }

    /// What someone was typing is here: they stopped.
    pub(super) fn wrote(&self, chat: &str, user: &str) -> Option<core::LiveEvent> {
        let who = (chat.to_owned(), user.to_owned());
        lock(&self.typists)
            .remove(&who)
            .then(|| self.activity(chat, user, core::Activity::Cancel))
    }
}

impl Accounts {
    /// Tells a chat that this account types, or stopped.
    pub async fn chat_action(&self, id: &str, chat_id: &str, typing: bool) -> Result<(), String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        let told = live.client()?.tell_typing(chat, typing).await;
        told.map_err(shown)
    }
}
