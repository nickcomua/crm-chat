//! What this device keeps of an account, to show it before Messenger is
//! reached: who it is, its chat list and people's names as they last stood
//! (`overview.json`), and the encrypted chats' messages. Reading it asks
//! nothing of the network.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::e2ee::history::{History, Recent};
use crate::types::{Chat, ChatId, ChatKind, HistoryCursor, HistoryPage, Message, Transport};
use crate::Error;

const FILE: &str = "overview.json";

/// The account as the mailbox last had it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Overview {
    pub user_id: String,
    pub name: String,
    /// The chats the server told of, the encrypted ones too.
    pub chats: Vec<Chat>,
    /// People's names, by user id.
    pub names: HashMap<String, String>,
}

impl Overview {
    pub fn save(&self, dir: &Path) -> Result<(), Error> {
        let bytes = serde_json::to_vec(self).expect("an overview serializes");
        crate::store::write_private(&dir.join(FILE), &bytes)
    }

    /// `user_id`'s overview in `dir`; an empty one when there is none.
    pub fn load(dir: &Path, user_id: &str) -> Self {
        std::fs::read(dir.join(FILE))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Self>(&bytes).ok())
            .filter(|overview| overview.user_id == user_id)
            .unwrap_or_else(|| Self {
                user_id: user_id.to_owned(),
                ..Self::default()
            })
    }
}

/// An account as this device keeps it.
pub(crate) struct Kept {
    pub overview: Overview,
    history: History,
    dir: PathBuf,
}

impl Kept {
    pub fn open(dir: &Path, user_id: &str) -> Result<Self, Error> {
        Ok(Self {
            overview: Overview::load(dir, user_id),
            history: History::open(dir)?,
            dir: dir.to_owned(),
        })
    }

    /// The encrypted chats' messages.
    pub fn encrypted(&self) -> &History {
        &self.history
    }

    pub fn chats(&self) -> Vec<Chat> {
        chat_list(self.overview.chats.clone(), self.history.recent(), |id| {
            self.overview.names.get(id).cloned()
        })
    }

    /// A page of an encrypted chat. The mailbox's messages are not kept.
    pub fn history(
        &self,
        chat: &ChatId,
        before: Option<&HistoryCursor>,
        limit: usize,
    ) -> Result<HistoryPage, Error> {
        match chat.transport() {
            Transport::Encrypted => {
                readable(chat)?;
                let page = self.history.page(chat, before, limit);
                let older = before.is_some() && page.messages.is_empty();
                if older && self.backup_has_more(chat) {
                    return Err(Error::Http(
                        "Older messages show once Messenger is connected.".to_owned(),
                    ));
                }
                Ok(page)
            }
            Transport::Mailbox => Err(Error::Http(
                "this chat's messages show once Messenger is connected".to_owned(),
            )),
        }
    }
}

impl Kept {
    /// The restored backup was not read to this chat's beginning.
    fn backup_has_more(&self, chat: &ChatId) -> bool {
        crate::backup::ready_device(&self.dir)
            .is_some_and(|device| !self.history.reach(chat, &device).done)
    }
}

/// Says so for an encrypted group: its messages are not read yet, and an
/// empty chat would pass for one nobody wrote in.
pub(crate) fn readable(chat: &ChatId) -> Result<(), Error> {
    if chat.encrypted_user().is_some() {
        return Ok(());
    }
    Err(Error::Protocol(
        "encrypted groups cannot be read here yet".to_owned(),
    ))
}

/// Somebody else's message without a word of their own.
fn passes_on(message: &Message) -> bool {
    !message.outgoing && (message.shared || crm_chat_core::only_links(&message.text))
}

/// The chat list: the chats the server told of, and the encrypted dialogs
/// with their newest message and unread count on this device (the server
/// has neither), newest first.
pub(crate) fn chat_list(
    mut chats: Vec<Chat>,
    encrypted: Vec<Recent>,
    name_of: impl Fn(&str) -> Option<String>,
) -> Vec<Chat> {
    for Recent {
        chat: chat_id,
        last,
        unread,
    } in encrypted
    {
        if let Some(chat) = chats.iter_mut().find(|chat| chat.id == chat_id) {
            chat.last_activity_ms = chat.last_activity_ms.max(last.timestamp_ms);
            chat.last_outgoing = last.outgoing;
            chat.shared = passes_on(&last);
            chat.snippet = last.text;
            chat.label = false;
            chat.service_line = last.service;
            // Counted here: the server does not know what was read.
            chat.unread = unread;
            continue;
        }
        let peer = chat_id.encrypted_user().unwrap_or_default().to_owned();
        chats.push(Chat {
            id: chat_id,
            kind: ChatKind::Dialog,
            title: name_of(&peer).unwrap_or_else(|| peer.clone()),
            picture_url: None,
            last_activity_ms: last.timestamp_ms,
            snippet: last.text.clone(),
            unread,
            muted: false,
            peer_id: Some(peer),
            last_outgoing: last.outgoing,
            last_by: String::new(),
            last_by_id: String::new(),
            archived: false,
            marked_unread: false,
            service_line: last.service,
            shared: passes_on(&last),
            label: false,
        });
    }
    chats.sort_by_key(|c| std::cmp::Reverse(c.last_activity_ms));
    chats
}

/// Runs `undo` when dropped before `done`: what a connect opened closes when
/// a later step of it fails or is given up.
pub(crate) struct Undo<F: FnMut()> {
    undo: F,
    armed: bool,
}

impl<F: FnMut()> Undo<F> {
    pub fn new(undo: F) -> Self {
        Self { undo, armed: true }
    }

    pub fn done(mut self) {
        self.armed = false;
    }
}

impl<F: FnMut()> Drop for Undo<F> {
    fn drop(&mut self) {
        if self.armed {
            (self.undo)();
        }
    }
}
