//! What lets a connection continue instead of starting over: the point in
//! Instagram's stream of changes the chat list stands at, and how far back
//! the list has been read.
//!
//! Both are kept with the chat list (`overview.json`), in one write: a
//! position newer than the list would lose messages, an older one only
//! brings some again, which the list then counts from the same point.

use serde::{Deserialize, Serialize};

use crate::model::Chat;

/// A point in the account's stream of changes (Direct's `uq_seq_id`), and
/// when the chat list that belongs to it was read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Position {
    pub seq_id: i64,
    /// The `snapshot_at_ms` the resume request repeats.
    pub snapshot_at_ms: i64,
}

impl Position {
    /// The position of a chat list read just now.
    pub fn now(seq_id: i64) -> Self {
        let elapsed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        Self {
            seq_id,
            snapshot_at_ms: i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX),
        }
    }
}

/// How often Instagram may turn down where the older chats go on before
/// they count as read.
const REFUSALS: u32 = 3;

/// How far back the chat list has been read. The list's first page is read
/// when a connection cannot continue from a position; the chats before it
/// are read once, slowly, across restarts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Older {
    /// Where the next page starts. `None`: after the first page.
    pub cursor: Option<String>,
    /// The oldest chat has been reached.
    pub complete: bool,
    /// How often Instagram turned the cursor down.
    pub refusals: u32,
}

impl Older {
    /// Whether older chats are still to be read.
    pub fn due(&self) -> bool {
        !self.complete || self.cursor.is_some()
    }

    /// Instagram did not take the cursor: the next try starts after the
    /// first page again, and the last one gives up.
    pub fn refused(&mut self) {
        self.cursor = None;
        self.refusals += 1;
        self.complete |= self.refusals >= REFUSALS;
    }
}

/// Whether a page of the chat list (newest first) reaches a chat that is
/// `known` with the same date: what comes after it is as it was. Pinned
/// chats come first whatever their date, so they say nothing.
pub fn reaches_known(page: &[Chat], known: impl Fn(&str) -> Option<i64>) -> bool {
    page.iter()
        .filter(|chat| !chat.pinned)
        .any(|chat| known(&chat.id) == Some(chat.date))
}
