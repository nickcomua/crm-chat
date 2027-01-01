//! Reading the chat list from Instagram: its newest page when a connection
//! cannot continue from where the last one stopped, and the older chats
//! once, behind the connection.

use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Weak};

use crm_chat_core as core;
use tokio::sync::mpsc;

use super::{lock, Live, CHAT_PAGE, CHAT_PAGES, PAGE_SPACING};
use crate::resume::{reaches_known, Position};
use crate::{Client, Error, Viewer};

/// The pause before each page of older chats nobody asked for: 500 chats
/// take about seven minutes, once in an account's life here.
const OLDER_SPACING: std::time::Duration = std::time::Duration::from_secs(40);

/// How soon the person wants the older chats.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Wanted {
    /// Nobody asked: at the slow pace.
    #[default]
    Whenever,
    /// The person reached the end of the list: a page now.
    Page,
    /// The person searches the list: all of it, a page after another.
    All,
}

impl Live {
    pub(super) fn position(&self) -> Option<Position> {
        lock(&self.overview).position
    }

    /// The changes up to `seq_id` are in the chat list.
    pub(super) fn reached(&self, seq_id: i64) {
        if let Some(position) = lock(&self.overview).position.as_mut() {
            position.seq_id = seq_id;
        }
        self.applying.store(false, Ordering::Release);
        self.save(false);
    }

    /// Instagram cannot continue from the position: the list is read again.
    pub(super) fn forget_position(&self) {
        lock(&self.overview).position = None;
        self.save(true);
    }

    /// Who the account is, from Instagram's page.
    pub(super) fn identify(&self, viewer: &Viewer) {
        let mut overview = lock(&self.overview);
        overview.user_id = viewer.user_id.clone();
        overview.username = viewer.username.clone();
        overview.name = viewer.name.clone();
    }

    /// Tells a client that has not read the chat list what the kept one
    /// knows.
    pub(super) fn teach(&self, client: &Client) {
        let overview = lock(&self.overview);
        client.remember(
            &overview.me,
            &overview.mailbox,
            overview
                .chats
                .iter()
                .map(|chat| (chat.id.as_str(), chat.legacy_id.as_str())),
        );
        client.recall(overview.chats.iter().flat_map(|chat| &chat.members));
    }

    /// Reads the newest chats: the first page, and further back only until
    /// a chat that is known and has not changed (at most `CHAT_PAGES`
    /// pages; what lies between is read as older chats). A list never read
    /// before is its first page. The position the live session starts from
    /// comes with it. Returns each chat's date as it was, for `catch_up`.
    pub(super) async fn read_newest(&self, client: &Client) -> Result<HashMap<String, i64>, Error> {
        let before = lock(&self.overview).dates();
        let mut chats = Vec::new();
        let mut cursor: Option<String> = None;
        let mut position = None;
        let mut reached = false;
        for at in 0..CHAT_PAGES {
            if at > 0 {
                tokio::time::sleep(self.pause(PAGE_SPACING)).await;
            }
            let page = client.chats(cursor.as_deref(), CHAT_PAGE).await?;
            if at == 0 {
                position = page.position;
            }
            reached = reaches_known(&page.chats, |id| before.get(id).copied());
            chats.extend(page.chats);
            cursor = page.cursor;
            if cursor.is_none() || reached || before.is_empty() {
                break;
            }
        }
        let listed = chats.len();
        let oldest = chats.iter().filter(|c| !c.pinned).map(|c| c.date).min();
        let (me, mailbox) = client.learned();
        {
            let mut overview = lock(&self.overview);
            overview.position = position;
            overview.me = me;
            overview.mailbox = mailbox;
            if cursor.is_none() {
                // The whole list: what is not on it is gone.
                overview.replace_chats(chats);
                overview.older.cursor = None;
                overview.older.complete = true;
            } else {
                overview.merge_chats(chats);
                if !reached {
                    // Chats between these and the known ones are missing.
                    overview.older.cursor = cursor;
                    overview.older.complete = false;
                } else if overview.older.complete {
                    // Read before; but a chat kept as unread below this
                    // page may have been read elsewhere since.
                    if overview.unread_before(oldest) {
                        overview.older.cursor = cursor;
                    }
                } else if overview.older.cursor.is_none() {
                    overview.older.cursor = cursor;
                }
            }
        }
        self.count_unread(client, &before).await;
        self.save(true);
        diag!("{listed} chats listed");
        Ok(before)
    }

    /// Reads one page of older chats and shows them. Whether there are more
    /// to read.
    async fn older_page(&self, client: &Client) -> Result<bool, Error> {
        let older = lock(&self.overview).older.clone();
        if !older.due() {
            return Ok(false);
        }
        let page = match client.chats(older.cursor.as_deref(), CHAT_PAGE).await {
            Err(error @ Error::Protocol(_)) => {
                lock(&self.overview).older.refused();
                self.save(true);
                return Err(error);
            }
            page => page?,
        };
        let ids: Vec<String> = page.chats.iter().map(|chat| chat.id.clone()).collect();
        let oldest = page
            .chats
            .iter()
            .filter(|c| !c.pinned)
            .map(|c| c.date)
            .min();
        let more = {
            let mut overview = lock(&self.overview);
            overview.merge_chats(page.chats);
            if page.cursor.is_none() {
                overview.older.complete = true;
            }
            overview.older.cursor = page.cursor;
            if overview.older.complete && !overview.unread_before(oldest) {
                overview.older.cursor = None;
            }
            overview.older.due()
        };
        self.save(true);
        let rows: Vec<core::LiveEvent> = ids.iter().filter_map(|id| self.preview_of(id)).collect();
        self.push(rows);
        Ok(more)
    }

    /// The person wants more of the chat list than is here.
    pub(super) fn want(&self, wanted: Wanted) {
        {
            let mut now = lock(&self.wanted);
            *now = (*now).max(wanted);
        }
        self.more.notify_one();
    }
}

/// Reading the older chats, for as long as this is held.
pub(super) struct Reading(pub(super) tokio::task::JoinHandle<()>);

impl Drop for Reading {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Reads the older chats behind a connection, a page at a time. Only what
/// ends the connection too is told to `failed`.
pub(super) fn read_older(
    live: Weak<Live>,
    client: Arc<Client>,
    failed: mpsc::UnboundedSender<Error>,
) -> Reading {
    Reading(tokio::spawn(async move {
        loop {
            let Some(account) = live.upgrade() else {
                return;
            };
            if !lock(&account.overview).older.due() {
                return;
            }
            let more = account.more.clone();
            let soon = account.pause(PAGE_SPACING);
            let slow = account.pause(OLDER_SPACING);
            let wanted = *lock(&account.wanted);
            drop(account);
            if wanted == Wanted::Whenever {
                tokio::select! {
                    () = tokio::time::sleep(slow) => {}
                    () = more.notified() => {}
                }
            } else {
                tokio::time::sleep(soon).await;
            }
            let Some(account) = live.upgrade() else {
                return;
            };
            let read = account.older_page(&client).await;
            {
                let mut wanted = lock(&account.wanted);
                if *wanted == Wanted::Page {
                    *wanted = Wanted::Whenever;
                }
            }
            match read {
                Ok(true) => {}
                Ok(false) => {
                    diag!("the older chats are read");
                    return;
                }
                Err(error @ (Error::LoggedOut(_) | Error::Checkpoint(_))) => {
                    let _ = failed.send(error);
                    return;
                }
                Err(error) => {
                    diag!("reading older chats failed: {}", error.kind());
                    // Not at once again, whatever the person does.
                    *lock(&account.wanted) = Wanted::Whenever;
                    drop(account);
                    tokio::time::sleep(slow).await;
                }
            }
        }
    }))
}
