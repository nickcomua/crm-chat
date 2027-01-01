//! This client's own copy of an account's chats and messages, in SQLite
//! next to the session (`messages.db` in the account's directory).
//!
//! WhatsApp keeps no history on its servers: a linked device gets the
//! phone's recent history once, after linking, and live messages after
//! that. Everything shown is therefore kept here. A message is kept as its
//! WhatsApp protobuf (`body`), which also holds what downloading its media
//! needs (the CDN path and the media key).

use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use crm_chat_core::ServiceEvent;
use rusqlite::{params, Connection, OptionalExtension};
use whatsapp_rust::serde_json;

use crate::model::{ChatKind, Receipt};
use crate::rooms::Place;

/// Older versions of this schema are not migrated: a changed schema means
/// linking the device again (the project is early; see the owner's rule on
/// migrations).
const SCHEMA: &str = r#"
PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
CREATE TABLE IF NOT EXISTS chat (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    title TEXT NOT NULL DEFAULT '',
    last_ts INTEGER NOT NULL DEFAULT 0,
    unread INTEGER NOT NULL DEFAULT 0,
    marked_unread INTEGER NOT NULL DEFAULT 0,
    pinned INTEGER NOT NULL DEFAULT 0,
    archived INTEGER NOT NULL DEFAULT 0,
    muted_until INTEGER NOT NULL DEFAULT 0,
    community TEXT,
    is_community INTEGER NOT NULL DEFAULT 0,
    history_complete INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS message (
    chat TEXT NOT NULL,
    id TEXT NOT NULL,
    sender TEXT NOT NULL DEFAULT '',
    from_me INTEGER NOT NULL,
    ts INTEGER NOT NULL,
    receipt INTEGER NOT NULL DEFAULT 0,
    edited_text TEXT,
    deleted INTEGER NOT NULL DEFAULT 0,
    server_id INTEGER,
    body BLOB NOT NULL,
    PRIMARY KEY (chat, id)
);
CREATE INDEX IF NOT EXISTS message_by_time ON message (chat, ts, id);
-- Same-second messages in the order they came (an index ends in the row id).
CREATE INDEX IF NOT EXISTS message_by_arrival ON message (chat, ts);
-- Every chat's messages, the newest first (`search.rs`).
CREATE INDEX IF NOT EXISTS message_everywhere ON message (ts);
CREATE TABLE IF NOT EXISTS reaction (
    chat TEXT NOT NULL,
    message TEXT NOT NULL,
    sender TEXT NOT NULL,
    emoji TEXT NOT NULL,
    ts INTEGER NOT NULL,
    PRIMARY KEY (chat, message, sender)
);
-- Poll votes: each voter's last, as the chosen options' hashes in hex,
-- joined by spaces ("" when taken back); `at` in milliseconds.
CREATE TABLE IF NOT EXISTS vote (
    chat TEXT NOT NULL,
    message TEXT NOT NULL,
    voter TEXT NOT NULL,
    options TEXT NOT NULL,
    at INTEGER NOT NULL,
    PRIMARY KEY (chat, message, voter)
);
CREATE TABLE IF NOT EXISTS name (
    jid TEXT PRIMARY KEY,
    contact TEXT NOT NULL DEFAULT '',
    push TEXT NOT NULL DEFAULT ''
);
CREATE TABLE IF NOT EXISTS alias (
    lid TEXT PRIMARY KEY,
    pn TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS alias_by_pn ON alias (pn);
CREATE TABLE IF NOT EXISTS meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS draft (
    chat TEXT PRIMARY KEY,
    text TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS file (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    chat TEXT NOT NULL,
    message TEXT NOT NULL,
    UNIQUE (chat, message)
);
-- Disappearing messages: when the timer ends (Unix seconds), whether it did
-- (`over`: the message is kept, marked deleted), and whether its file is
-- still to be fetched.
CREATE TABLE IF NOT EXISTS timer (
    chat TEXT NOT NULL,
    message TEXT NOT NULL,
    ends INTEGER NOT NULL,
    over INTEGER NOT NULL DEFAULT 0,
    fetch INTEGER NOT NULL DEFAULT 0,
    tries INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (chat, message)
);
CREATE INDEX IF NOT EXISTS timer_by_end ON timer (over, ends);
-- A chat's disappearing-messages setting: how long a new message stays
-- (seconds, 0 for ever), and when that was set (Unix seconds, 0 when it was
-- not said). No row: not known.
CREATE TABLE IF NOT EXISTS chat_timer (
    chat TEXT PRIMARY KEY,
    seconds INTEGER NOT NULL,
    at INTEGER NOT NULL
);
-- Chats' pictures: WhatsApp's id of the current one ('' for none, NULL when
-- not known), as of when, and how often it changed (`pictures.rs`).
CREATE TABLE IF NOT EXISTS picture (
    chat TEXT PRIMARY KEY,
    id TEXT,
    at INTEGER NOT NULL,
    change INTEGER NOT NULL DEFAULT 0
);
-- Messages that name this account (`mentions.rs`).
CREATE TABLE IF NOT EXISTS mention (
    chat TEXT NOT NULL,
    message TEXT NOT NULL,
    PRIMARY KEY (chat, message)
) WITHOUT ROWID;
-- The last pin of each message that had one: until when it stands (Unix
-- seconds, 0: taken off), and when that was said (milliseconds).
CREATE TABLE IF NOT EXISTS pin (
    chat TEXT NOT NULL,
    message TEXT NOT NULL,
    until INTEGER NOT NULL,
    at INTEGER NOT NULL,
    PRIMARY KEY (chat, message)
) WITHOUT ROWID;
-- Who read (or played) this account's messages, and when first (Unix
-- seconds).
CREATE TABLE IF NOT EXISTS reader (
    chat TEXT NOT NULL,
    message TEXT NOT NULL,
    person TEXT NOT NULL,
    at INTEGER NOT NULL,
    PRIMARY KEY (chat, message, person)
) WITHOUT ROWID;
-- Messages this account starred, which may not be here (yet).
CREATE TABLE IF NOT EXISTS star (
    chat TEXT NOT NULL,
    message TEXT NOT NULL,
    PRIMARY KEY (chat, message)
) WITHOUT ROWID;
-- Groups: whether only admins write in one (`quiet`), and what this account
-- is there (`rooms.rs`: 1 a member, 2 an admin, 3 out of it).
CREATE TABLE IF NOT EXISTS room (
    chat TEXT PRIMARY KEY,
    quiet INTEGER NOT NULL,
    place INTEGER NOT NULL
) WITHOUT ROWID;
-- A channel's posts (`channels.rs`): the id each was sent under, for those
-- kept by the server's number, and the server's counts.
CREATE TABLE IF NOT EXISTS post (
    chat TEXT NOT NULL,
    message TEXT NOT NULL,
    sent_as TEXT NOT NULL,
    PRIMARY KEY (chat, message)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS tally (
    chat TEXT NOT NULL,
    message TEXT NOT NULL,
    what TEXT NOT NULL,
    count INTEGER NOT NULL,
    PRIMARY KEY (chat, message, what)
) WITHOUT ROWID;
-- What happened, for the messages without a body (`service.rs`), as JSON;
-- `loud` where it is the chat's last message.
CREATE TABLE IF NOT EXISTS service (
    chat TEXT NOT NULL,
    message TEXT NOT NULL,
    event TEXT NOT NULL,
    loud INTEGER NOT NULL,
    PRIMARY KEY (chat, message)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS sticker (
    hash TEXT PRIMARY KEY,
    ts INTEGER NOT NULL,
    favorite INTEGER NOT NULL DEFAULT 0,
    received INTEGER NOT NULL DEFAULT 0,
    body BLOB NOT NULL
);
-- Sticker packs (`packs.rs`): `at` when it was last read, `added` when this
-- device added it (NULL: only seen), `body` the message it came as (NULL:
-- one of WhatsApp's own).
CREATE TABLE IF NOT EXISTS sticker_pack (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    at INTEGER NOT NULL,
    added INTEGER,
    body BLOB
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS pack_sticker (
    pack TEXT NOT NULL,
    place INTEGER NOT NULL,
    hash TEXT NOT NULL,
    emoji TEXT NOT NULL,
    PRIMARY KEY (pack, place)
) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS pack_sticker_by_hash ON pack_sticker (hash);
-- The pack a sticker's own file names, '' for none.
CREATE TABLE IF NOT EXISTS sticker_from (
    hash TEXT PRIMARY KEY,
    pack TEXT NOT NULL
) WITHOUT ROWID;
-- Every label WhatsApp told of (`lists.rs`), by its own id: a `LabelEditAction`.
CREATE TABLE IF NOT EXISTS label (
    number INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    body BLOB NOT NULL
);
-- The chats with a label, by the label's own id.
CREATE TABLE IF NOT EXISTS labelled (
    label TEXT NOT NULL,
    chat TEXT NOT NULL,
    PRIMARY KEY (label, chat)
) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS labelled_by_chat ON labelled (chat);
-- Words kept for answers (`quick.rs`), each a `QuickReplyAction`.
CREATE TABLE IF NOT EXISTS quick_reply (
    id TEXT PRIMARY KEY,
    body BLOB NOT NULL
) WITHOUT ROWID;
"#;

/// A sticker pack as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackRow {
    pub id: String,
    pub title: String,
    pub at: i64,
    pub added: bool,
    /// The message it came as; none for one of WhatsApp's own.
    pub body: Option<Vec<u8>>,
}

fn pack_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<PackRow> {
    Ok(PackRow {
        id: row.get(0)?,
        title: row.get(1)?,
        at: row.get(2)?,
        added: row.get(3)?,
        body: row.get(4)?,
    })
}

/// One chat as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatRow {
    pub id: String,
    pub kind: ChatKind,
    pub title: String,
    pub last_ts: i64,
    pub unread: u32,
    pub marked_unread: bool,
    /// When it was pinned (Unix seconds); 0 when not pinned.
    pub pinned: i64,
    pub archived: bool,
    /// Muted until this time (Unix seconds); -1 for ever, 0 when not muted.
    pub muted_until: i64,
    pub community: Option<String>,
    pub is_community: bool,
    /// The phone said it has no older messages for this chat.
    pub history_complete: bool,
}

impl ChatRow {
    pub fn new(id: &str, kind: ChatKind) -> Self {
        Self {
            id: id.to_owned(),
            kind,
            title: String::new(),
            last_ts: 0,
            unread: 0,
            marked_unread: false,
            pinned: 0,
            archived: false,
            muted_until: 0,
            community: None,
            is_community: false,
            history_complete: false,
        }
    }
}

/// One message as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageRow {
    pub chat: String,
    pub id: String,
    /// The author's JID as WhatsApp addressed it (a group participant's LID
    /// or phone number); "" for a dialog's other side.
    pub sender: String,
    pub from_me: bool,
    pub ts: i64,
    pub receipt: Receipt,
    /// The text (or caption) an edit gave it; `None` when never edited. The
    /// body keeps the original, so an edited caption keeps its media.
    pub edited_text: Option<String>,
    pub deleted: bool,
    /// A channel post's server id: what channel history pages by.
    pub server_id: Option<i64>,
    /// The `wa::Message` protobuf.
    pub body: Vec<u8>,
}

pub struct Store {
    conn: Mutex<Connection>,
}

impl Store {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        let conn = Connection::open(path)?;
        conn.execute_batch(SCHEMA)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    #[cfg(test)]
    pub fn memory() -> Self {
        let conn = Connection::open_in_memory().expect("in-memory database");
        conn.execute_batch(SCHEMA).expect("schema");
        Self {
            conn: Mutex::new(conn),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Connection> {
        // A panic while holding the lock leaves SQLite consistent (every
        // write is a statement or a transaction), so a poisoned lock is
        // still usable.
        self.conn
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    /// Runs `work` in one transaction.
    pub fn write<T>(
        &self,
        work: impl FnOnce(&Db<'_>) -> rusqlite::Result<T>,
    ) -> rusqlite::Result<T> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        let result = work(&Db(&tx))?;
        tx.commit()?;
        Ok(result)
    }

    pub fn read<T>(
        &self,
        work: impl FnOnce(&Db<'_>) -> rusqlite::Result<T>,
    ) -> rusqlite::Result<T> {
        let conn = self.lock();
        work(&Db(&conn))
    }
}

/// A chat's picture as this device knows it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Picture {
    /// WhatsApp's id of it; empty when the chat has none, `None` when not
    /// known.
    pub id: Option<String>,
    /// As of when (Unix seconds).
    pub at: i64,
    /// How often it became another one.
    pub change: i64,
}

/// The store's operations, inside one lock (and, for writes, one
/// transaction).
pub struct Db<'a>(&'a Connection);

fn kind_name(kind: ChatKind) -> &'static str {
    match kind {
        ChatKind::Dialog => "dialog",
        ChatKind::Group => "group",
        ChatKind::Channel => "channel",
        ChatKind::Saved => "saved",
    }
}

fn kind_from(name: &str) -> ChatKind {
    match name {
        "group" => ChatKind::Group,
        "channel" => ChatKind::Channel,
        "saved" => ChatKind::Saved,
        _ => ChatKind::Dialog,
    }
}

const CHAT_COLUMNS: &str = "id, kind, title, last_ts, unread, marked_unread, pinned, archived, \
     muted_until, community, is_community, history_complete";

fn chat_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ChatRow> {
    Ok(ChatRow {
        id: row.get(0)?,
        kind: kind_from(&row.get::<_, String>(1)?),
        title: row.get(2)?,
        last_ts: row.get(3)?,
        unread: row.get(4)?,
        marked_unread: row.get(5)?,
        pinned: row.get(6)?,
        archived: row.get(7)?,
        muted_until: row.get(8)?,
        community: row.get(9)?,
        is_community: row.get(10)?,
        history_complete: row.get(11)?,
    })
}

const MESSAGE_COLUMNS: &str =
    "chat, id, sender, from_me, ts, receipt, edited_text, deleted, server_id, body";

fn message_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<MessageRow> {
    Ok(MessageRow {
        chat: row.get(0)?,
        id: row.get(1)?,
        sender: row.get(2)?,
        from_me: row.get(3)?,
        ts: row.get(4)?,
        receipt: Receipt::from_code(row.get(5)?),
        edited_text: row.get(6)?,
        deleted: row.get(7)?,
        server_id: row.get(8)?,
        body: row.get(9)?,
    })
}

impl Db<'_> {
    // --- Chats ---

    pub fn chat(&self, id: &str) -> rusqlite::Result<Option<ChatRow>> {
        self.0
            .query_row(
                &format!("SELECT {CHAT_COLUMNS} FROM chat WHERE id = ?1"),
                [id],
                chat_row,
            )
            .optional()
    }

    /// Every chat, pinned first (latest pin first), then by last activity.
    /// WhatsApp dates to the second: of chats last active in the same one,
    /// the one whose newest message came here last is first.
    pub fn chats(&self) -> rusqlite::Result<Vec<ChatRow>> {
        let mut statement = self.0.prepare(&format!(
            "SELECT {CHAT_COLUMNS} FROM chat ORDER BY pinned DESC, last_ts DESC, \
             (SELECT m.rowid FROM message m WHERE m.chat = chat.id \
              ORDER BY m.ts DESC, m.rowid DESC LIMIT 1) DESC, id"
        ))?;
        let rows = statement.query_map([], chat_row)?;
        rows.collect()
    }

    /// Writes a chat row whole.
    pub fn put_chat(&self, chat: &ChatRow) -> rusqlite::Result<()> {
        self.0.execute(
            "INSERT INTO chat (id, kind, title, last_ts, unread, marked_unread, pinned, archived, \
                 muted_until, community, is_community, history_complete) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12) \
             ON CONFLICT (id) DO UPDATE SET kind = ?2, title = ?3, last_ts = ?4, unread = ?5, \
                 marked_unread = ?6, pinned = ?7, archived = ?8, muted_until = ?9, \
                 community = ?10, is_community = ?11, history_complete = ?12",
            params![
                chat.id,
                kind_name(chat.kind),
                chat.title,
                chat.last_ts,
                chat.unread,
                chat.marked_unread,
                chat.pinned,
                chat.archived,
                chat.muted_until,
                chat.community,
                chat.is_community,
                chat.history_complete,
            ],
        )?;
        Ok(())
    }

    /// The chat's row, made if it is new. The bool says it is new.
    pub fn ensure_chat(&self, id: &str, kind: ChatKind) -> rusqlite::Result<(ChatRow, bool)> {
        if let Some(chat) = self.chat(id)? {
            return Ok((chat, false));
        }
        let chat = ChatRow::new(id, kind);
        self.put_chat(&chat)?;
        Ok((chat, true))
    }

    /// Its disappearing-messages setting stays: deleting a chat does not
    /// turn it off.
    pub fn delete_chat(&self, id: &str) -> rusqlite::Result<()> {
        self.0.execute("DELETE FROM draft WHERE chat = ?1", [id])?;
        self.0.execute("DELETE FROM timer WHERE chat = ?1", [id])?;
        self.0
            .execute("DELETE FROM mention WHERE chat = ?1", [id])?;
        self.0
            .execute("DELETE FROM service WHERE chat = ?1", [id])?;
        self.0.execute("DELETE FROM pin WHERE chat = ?1", [id])?;
        self.0.execute("DELETE FROM room WHERE chat = ?1", [id])?;
        self.0.execute("DELETE FROM reader WHERE chat = ?1", [id])?;
        self.0.execute("DELETE FROM star WHERE chat = ?1", [id])?;
        self.0.execute("DELETE FROM post WHERE chat = ?1", [id])?;
        self.0.execute("DELETE FROM tally WHERE chat = ?1", [id])?;
        self.0
            .execute("DELETE FROM labelled WHERE chat = ?1", [id])?;
        self.0
            .execute("DELETE FROM reaction WHERE chat = ?1", [id])?;
        self.0
            .execute("DELETE FROM message WHERE chat = ?1", [id])?;
        self.0.execute("DELETE FROM chat WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Moves everything of chat `from` into chat `into` (the same person
    /// under their LID and their phone number) and drops `from`.
    pub fn merge_chat(&self, from: &str, into: &str) -> rusqlite::Result<()> {
        let Some(old) = self.chat(from)? else {
            return Ok(());
        };
        let (mut new, _) = self.ensure_chat(into, old.kind)?;
        self.0.execute(
            "UPDATE OR IGNORE message SET chat = ?2 WHERE chat = ?1",
            params![from, into],
        )?;
        self.0.execute(
            "UPDATE OR IGNORE reaction SET chat = ?2 WHERE chat = ?1",
            params![from, into],
        )?;
        for table in [
            "draft", "file", "vote", "timer", "picture", "mention", "service", "pin", "reader",
            "star", "labelled",
        ] {
            self.0.execute(
                &format!("UPDATE OR IGNORE {table} SET chat = ?2 WHERE chat = ?1"),
                params![from, into],
            )?;
        }
        if let Some((seconds, at)) = self.chat_timer(from)? {
            self.learn_chat_timer(into, seconds, at)?;
        }
        self.0
            .execute("DELETE FROM chat_timer WHERE chat = ?1", [from])?;
        new.last_ts = new.last_ts.max(old.last_ts);
        new.unread += old.unread;
        new.marked_unread |= old.marked_unread;
        new.pinned = new.pinned.max(old.pinned);
        new.archived |= old.archived;
        if new.muted_until == 0 {
            new.muted_until = old.muted_until;
        }
        if new.title.is_empty() {
            new.title = old.title;
        }
        self.put_chat(&new)?;
        self.delete_chat(from)
    }

    // --- Messages ---

    /// Stores a message unless it is already there. True when it was new.
    pub fn insert_message(&self, message: &MessageRow) -> rusqlite::Result<bool> {
        let changed = self.0.execute(
            "INSERT OR IGNORE INTO message (chat, id, sender, from_me, ts, receipt, edited_text, \
                 deleted, server_id, body) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                message.chat,
                message.id,
                message.sender,
                message.from_me,
                message.ts,
                message.receipt.code(),
                message.edited_text,
                message.deleted,
                message.server_id,
                message.body,
            ],
        )?;
        if changed > 0 {
            crate::timers::note(self, message)?;
            crate::mentions::note(self, message)?;
            self.0.execute(
                "UPDATE chat SET last_ts = max(last_ts, ?2) WHERE id = ?1",
                params![message.chat, message.ts],
            )?;
        }
        Ok(changed > 0)
    }

    pub fn message(&self, chat: &str, id: &str) -> rusqlite::Result<Option<MessageRow>> {
        self.0
            .query_row(
                &format!("SELECT {MESSAGE_COLUMNS} FROM message WHERE chat = ?1 AND id = ?2"),
                [chat, id],
                message_row,
            )
            .optional()
    }

    /// A chat's messages from `ts` (Unix seconds) on, oldest first: the
    /// status updates still up (`people.rs`).
    pub fn messages_since(&self, chat: &str, ts: i64) -> rusqlite::Result<Vec<MessageRow>> {
        let mut statement = self.0.prepare(&format!(
            "SELECT {MESSAGE_COLUMNS} FROM message WHERE chat = ?1 AND ts >= ?2 \
             ORDER BY ts, rowid"
        ))?;
        let rows = statement.query_map(params![chat, ts], message_row)?;
        rows.collect()
    }

    /// Drops a chat's messages older than `ts`; answers how many went.
    pub fn forget_before(&self, chat: &str, ts: i64) -> rusqlite::Result<usize> {
        self.0.execute(
            "DELETE FROM reaction WHERE chat = ?1 AND message IN \
             (SELECT id FROM message WHERE chat = ?1 AND ts < ?2)",
            params![chat, ts],
        )?;
        self.0.execute(
            "DELETE FROM reader WHERE chat = ?1 AND message IN \
             (SELECT id FROM message WHERE chat = ?1 AND ts < ?2)",
            params![chat, ts],
        )?;
        // Whom a status went to (`statuses.rs`).
        self.0.execute(
            "DELETE FROM meta WHERE key IN \
             (SELECT 'status-to:' || id FROM message WHERE chat = ?1 AND ts < ?2)",
            params![chat, ts],
        )?;
        self.0.execute(
            "DELETE FROM message WHERE chat = ?1 AND ts < ?2",
            params![chat, ts],
        )
    }

    /// Up to `limit` messages older than `before` (or the newest ones),
    /// newest first. Messages of the same second are in the order they
    /// were stored (their row id): WhatsApp's ids are random, and several
    /// messages often share a second.
    pub fn page(
        &self,
        chat: &str,
        before: Option<&str>,
        limit: usize,
    ) -> rusqlite::Result<Vec<MessageRow>> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let cursor: Option<(i64, i64)> = match before {
            Some(id) => match self
                .0
                .query_row(
                    "SELECT ts, rowid FROM message WHERE chat = ?1 AND id = ?2",
                    [chat, id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()?
            {
                Some(cursor) => Some(cursor),
                None => return Ok(Vec::new()),
            },
            None => None,
        };
        let rows = match cursor {
            Some((ts, rowid)) => {
                let mut statement = self.0.prepare(&format!(
                    "SELECT {MESSAGE_COLUMNS} FROM message WHERE chat = ?1 \
                     AND (ts < ?2 OR (ts = ?2 AND rowid < ?3)) \
                     ORDER BY ts DESC, rowid DESC LIMIT ?4"
                ))?;
                let rows = statement.query_map(params![chat, ts, rowid, limit], message_row)?;
                rows.collect::<rusqlite::Result<Vec<_>>>()?
            }
            None => {
                let mut statement = self.0.prepare(&format!(
                    "SELECT {MESSAGE_COLUMNS} FROM message WHERE chat = ?1 \
                     ORDER BY ts DESC, rowid DESC LIMIT ?2"
                ))?;
                let rows = statement.query_map(params![chat, limit], message_row)?;
                rows.collect::<rusqlite::Result<Vec<_>>>()?
            }
        };
        Ok(rows)
    }

    /// Up to `limit` messages of `chat` (of every chat when `None`) that are
    /// not deleted, older than `before`, newest first, each with its place
    /// in that order.
    pub fn older(
        &self,
        chat: Option<&str>,
        before: Option<(i64, i64)>,
        limit: usize,
    ) -> rusqlite::Result<Vec<((i64, i64), MessageRow)>> {
        let (ts, rowid) = before.unwrap_or((i64::MAX, i64::MAX));
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let of = chat.map_or("?1 IS NULL", |_| "chat = ?1");
        let mut statement = self.0.prepare(&format!(
            "SELECT {MESSAGE_COLUMNS}, rowid FROM message \
             WHERE {of} AND deleted = 0 AND length(body) > 0 AND (ts, rowid) < (?2, ?3) \
             ORDER BY ts DESC, rowid DESC LIMIT ?4"
        ))?;
        let rows = statement.query_map(params![chat, ts, rowid, limit], |row| {
            let message = message_row(row)?;
            Ok(((message.ts, row.get(10)?), message))
        })?;
        rows.collect()
    }

    /// Up to `limit` messages after `after`, oldest first; none when it is
    /// not here.
    pub fn page_after(
        &self,
        chat: &str,
        after: &str,
        limit: usize,
    ) -> rusqlite::Result<Vec<MessageRow>> {
        let mut statement = self.0.prepare(&format!(
            "SELECT {MESSAGE_COLUMNS} FROM message WHERE chat = ?1 AND (ts, rowid) > \
             (SELECT ts, rowid FROM message WHERE chat = ?1 AND id = ?2) \
             ORDER BY ts, rowid LIMIT ?3"
        ))?;
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let rows = statement.query_map(params![chat, after, limit], message_row)?;
        rows.collect()
    }

    pub fn last_message(&self, chat: &str) -> rusqlite::Result<Option<MessageRow>> {
        Ok(self.page(chat, None, 1)?.pop())
    }

    /// The message the chat list shows: the newest that is no quiet line
    /// ([`put_service`](Self::put_service)).
    pub fn last_shown(&self, chat: &str) -> rusqlite::Result<Option<MessageRow>> {
        self.0
            .query_row(
                &format!(
                    "SELECT {MESSAGE_COLUMNS} FROM message WHERE chat = ?1 AND (length(body) > 0 \
                     OR EXISTS (SELECT 1 FROM service WHERE service.chat = message.chat \
                         AND service.message = message.id AND loud)) \
                     ORDER BY ts DESC, rowid DESC LIMIT 1"
                ),
                [chat],
                message_row,
            )
            .optional()
    }

    /// Keeps a grey line, or what it says now; a `loud` one moves the chat
    /// up.
    pub fn put_service(
        &self,
        row: &MessageRow,
        event: &ServiceEvent,
        loud: bool,
    ) -> rusqlite::Result<()> {
        self.0.execute(
            "INSERT OR IGNORE INTO message (chat, id, sender, from_me, ts, receipt, deleted, body) \
             VALUES (?1, ?2, ?3, ?4, ?5, 0, 0, x'')",
            params![row.chat, row.id, row.sender, row.from_me, row.ts],
        )?;
        let event = serde_json::to_string(event)
            .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
        self.0.execute(
            "INSERT OR REPLACE INTO service (chat, message, event, loud) VALUES (?1, ?2, ?3, ?4)",
            params![row.chat, row.id, event, loud],
        )?;
        if loud {
            self.0.execute(
                "UPDATE chat SET last_ts = max(last_ts, ?2) WHERE id = ?1",
                params![row.chat, row.ts],
            )?;
        }
        Ok(())
    }

    /// What a grey line says; `None` when this version cannot read it.
    pub fn service(&self, chat: &str, message: &str) -> rusqlite::Result<Option<ServiceEvent>> {
        let event: Option<String> = self
            .0
            .prepare_cached("SELECT event FROM service WHERE chat = ?1 AND message = ?2")?
            .query_row([chat, message], |row| row.get(0))
            .optional()?;
        Ok(event.and_then(|event| serde_json::from_str(&event).ok()))
    }

    /// The grey lines within `span` seconds of `ts`, by message id.
    pub fn services_near(
        &self,
        chat: &str,
        ts: i64,
        span: i64,
    ) -> rusqlite::Result<Vec<(String, ServiceEvent)>> {
        let mut statement = self.0.prepare_cached(
            "SELECT service.message, event FROM message JOIN service \
             ON service.chat = message.chat AND service.message = message.id \
             WHERE message.chat = ?1 AND ts BETWEEN ?2 AND ?3",
        )?;
        let rows = statement.query_map(params![chat, ts - span, ts + span], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut found = Vec::new();
        for row in rows {
            let (id, event) = row?;
            if let Ok(event) = serde_json::from_str(&event) {
                found.push((id, event));
            }
        }
        Ok(found)
    }

    pub fn oldest_message(&self, chat: &str) -> rusqlite::Result<Option<MessageRow>> {
        self.0
            .query_row(
                &format!(
                    "SELECT {MESSAGE_COLUMNS} FROM message WHERE chat = ?1 AND length(body) > 0 \
                     ORDER BY ts ASC, rowid ASC LIMIT 1"
                ),
                [chat],
                message_row,
            )
            .optional()
    }

    #[cfg(test)]
    pub fn count_messages(&self, chat: &str) -> rusqlite::Result<u64> {
        self.0
            .query_row(
                "SELECT count(*) FROM message WHERE chat = ?1",
                [chat],
                |row| row.get::<_, i64>(0),
            )
            .map(|count| u64::try_from(count).unwrap_or(0))
    }

    /// Gives a message the text (or caption) an edit carries. False when
    /// the message is not here.
    pub fn edit_message(&self, chat: &str, id: &str, text: &str) -> rusqlite::Result<bool> {
        Ok(self.0.execute(
            "UPDATE message SET edited_text = ?3 WHERE chat = ?1 AND id = ?2",
            params![chat, id, text],
        )? > 0)
    }

    /// Another content for a message, which does not count as an edit.
    /// Whether the message is here.
    pub fn set_body(&self, chat: &str, id: &str, body: &[u8]) -> rusqlite::Result<bool> {
        Ok(self.0.execute(
            "UPDATE message SET body = ?3 WHERE chat = ?1 AND id = ?2",
            params![chat, id, body],
        )? > 0)
    }

    /// Marks messages deleted, keeping what was received. Returns the ids
    /// that were here.
    pub fn mark_deleted(&self, chat: &str, ids: &[String]) -> rusqlite::Result<Vec<String>> {
        let mut found = Vec::new();
        for id in ids {
            if self.0.execute(
                "UPDATE message SET deleted = 1 WHERE chat = ?1 AND id = ?2",
                params![chat, id],
            )? > 0
            {
                found.push(id.clone());
            }
        }
        Ok(found)
    }

    /// Raises outgoing messages' receipts (never lowers them). Returns the
    /// ids that changed.
    pub fn raise_receipt(
        &self,
        chat: &str,
        ids: &[String],
        receipt: Receipt,
    ) -> rusqlite::Result<Vec<String>> {
        let mut changed = Vec::new();
        for id in ids {
            if self.0.execute(
                "UPDATE message SET receipt = ?3 \
                 WHERE chat = ?1 AND id = ?2 AND from_me = 1 AND receipt < ?3",
                params![chat, id, receipt.code()],
            )? > 0
            {
                changed.push(id.clone());
            }
        }
        Ok(changed)
    }

    /// Someone read these messages of this account's; the first time told
    /// stands.
    pub fn read_by(
        &self,
        chat: &str,
        ids: &[String],
        person: &str,
        at: i64,
    ) -> rusqlite::Result<()> {
        for id in ids {
            self.0.execute(
                "INSERT INTO reader (chat, message, person, at) VALUES (?1, ?2, ?3, ?4) \
                 ON CONFLICT DO UPDATE SET at = MIN(at, ?4)",
                params![chat, id, person, at],
            )?;
        }
        Ok(())
    }

    /// Who read a message, the first one first.
    pub fn readers(&self, chat: &str, message: &str) -> rusqlite::Result<Vec<(String, i64)>> {
        let mut statement = self.0.prepare_cached(
            "SELECT person, at FROM reader WHERE chat = ?1 AND message = ?2 ORDER BY at, person",
        )?;
        let rows =
            statement.query_map(params![chat, message], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.collect()
    }

    /// A star put on a message, or taken off.
    pub fn set_star(&self, chat: &str, message: &str, starred: bool) -> rusqlite::Result<()> {
        let change = if starred {
            "INSERT OR IGNORE INTO star (chat, message) VALUES (?1, ?2)"
        } else {
            "DELETE FROM star WHERE chat = ?1 AND message = ?2"
        };
        self.0.execute(change, params![chat, message])?;
        Ok(())
    }

    pub fn starred(&self, chat: &str, message: &str) -> rusqlite::Result<bool> {
        self.0
            .prepare_cached("SELECT 1 FROM star WHERE chat = ?1 AND message = ?2")?
            .exists(params![chat, message])
    }

    /// The starred messages that are here (chat and id), the newest first.
    pub fn stars(&self, limit: usize) -> rusqlite::Result<Vec<(String, String)>> {
        let mut statement = self.0.prepare_cached(
            "SELECT star.chat, star.message FROM star JOIN message \
             ON message.chat = star.chat AND message.id = star.message \
             WHERE message.deleted = 0 ORDER BY message.ts DESC, message.id LIMIT ?1",
        )?;
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let rows = statement.query_map([limit], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.collect()
    }

    /// Messages of others were played here or on another device of the
    /// account ([`Receipt::Played`] on theirs). Returns the ids that changed.
    pub fn set_played(&self, chat: &str, ids: &[String]) -> rusqlite::Result<Vec<String>> {
        let mut changed = Vec::new();
        for id in ids {
            if self.0.execute(
                "UPDATE message SET receipt = ?3 \
                 WHERE chat = ?1 AND id = ?2 AND from_me = 0 AND receipt <> ?3",
                params![chat, id, Receipt::Played.code()],
            )? > 0
            {
                changed.push(id.clone());
            }
        }
        Ok(changed)
    }

    /// Drops messages and their reactions. Returns the ids
    /// that were here.
    pub fn remove_messages(&self, chat: &str, ids: &[String]) -> rusqlite::Result<Vec<String>> {
        let mut found = Vec::new();
        for id in ids {
            for table in [
                "timer", "reaction", "vote", "service", "pin", "mention", "reader", "star", "post",
                "tally",
            ] {
                self.0.execute(
                    &format!("DELETE FROM {table} WHERE chat = ?1 AND message = ?2"),
                    params![chat, id],
                )?;
            }
            if self.0.execute(
                "DELETE FROM message WHERE chat = ?1 AND id = ?2",
                params![chat, id],
            )? > 0
            {
                found.push(id.clone());
            }
        }
        Ok(found)
    }

    /// Drops a chat's messages up to `until`, but for those kept after
    /// someone deleted them and, unless `starred` go too, the starred ones.
    /// Returns the ids that went.
    pub fn clear_chat(
        &self,
        chat: &str,
        until: i64,
        starred: bool,
    ) -> rusqlite::Result<Vec<String>> {
        let ids = {
            let mut statement = self.0.prepare(
                "SELECT id FROM message WHERE chat = ?1 AND ts <= ?2 AND deleted = 0 \
                 AND (?3 OR id NOT IN (SELECT message FROM star WHERE chat = ?1)) \
                 ORDER BY ts, rowid",
            )?;
            let rows = statement.query_map(params![chat, until, starred], |row| row.get(0))?;
            rows.collect::<rusqlite::Result<Vec<String>>>()?
        };
        self.remove_messages(chat, &ids)
    }

    /// The messages of a chat kept after someone deleted them, newest first.
    pub fn deleted_messages(&self, chat: &str) -> rusqlite::Result<Vec<MessageRow>> {
        let mut statement = self.0.prepare(&format!(
            "SELECT {MESSAGE_COLUMNS} FROM message \
             WHERE chat = ?1 AND deleted = 1 ORDER BY ts DESC, rowid DESC"
        ))?;
        let rows = statement.query_map([chat], message_row)?;
        rows.collect()
    }

    /// The ids of a chat's newest `limit` messages from others, newest
    /// first.
    pub fn newest_incoming(&self, chat: &str, limit: i64) -> rusqlite::Result<Vec<String>> {
        let mut statement = self.0.prepare(
            "SELECT id FROM message WHERE chat = ?1 AND from_me = 0 AND length(body) > 0 \
             ORDER BY ts DESC, rowid DESC LIMIT ?2",
        )?;
        let ids = statement.query_map(params![chat, limit], |row| row.get(0))?;
        ids.collect()
    }

    /// Notes a message that names this account.
    pub fn note_mention(&self, chat: &str, message: &str) -> rusqlite::Result<()> {
        self.0.execute(
            "INSERT OR IGNORE INTO mention (chat, message) VALUES (?1, ?2)",
            [chat, message],
        )?;
        Ok(())
    }

    /// How many of a chat's `unread` newest messages from others name this
    /// account.
    pub fn unread_mentions(&self, chat: &str, unread: u32) -> rusqlite::Result<u32> {
        if unread == 0 {
            return Ok(0);
        }
        self.0.query_row(
            "SELECT count(*) FROM (SELECT id, deleted FROM message \
             WHERE chat = ?1 AND from_me = 0 AND length(body) > 0 \
             ORDER BY ts DESC, rowid DESC LIMIT ?2) AS new \
             JOIN mention ON mention.chat = ?1 AND mention.message = new.id \
             WHERE new.deleted = 0",
            params![chat, unread],
            |row| row.get(0),
        )
    }

    /// Whether the other side wrote in a chat, or nothing of it is kept here.
    pub fn answered(&self, chat: &str) -> rusqlite::Result<bool> {
        self.0.query_row(
            "SELECT NOT EXISTS (SELECT 1 FROM message WHERE chat = ?1 AND length(body) > 0) \
             OR EXISTS (SELECT 1 FROM message WHERE chat = ?1 AND from_me = 0 AND length(body) > 0)",
            [chat],
            |row| row.get(0),
        )
    }

    /// This account's messages waiting to go out
    /// ([`Receipt::Pending`]), oldest first.
    pub fn pending(&self) -> rusqlite::Result<Vec<MessageRow>> {
        let mut statement = self.0.prepare(&format!(
            "SELECT {MESSAGE_COLUMNS} FROM message \
             WHERE from_me = 1 AND receipt = ?1 ORDER BY ts, rowid"
        ))?;
        let rows = statement.query_map([Receipt::Pending.code()], message_row)?;
        rows.collect()
    }

    /// A waiting message went out (`receipt`), dated `ts`: the time the
    /// server took it, with the content that was sent. False when it was not
    /// waiting.
    pub fn went_out(
        &self,
        chat: &str,
        id: &str,
        receipt: Receipt,
        ts: i64,
        body: &[u8],
    ) -> rusqlite::Result<bool> {
        let changed = self.0.execute(
            "UPDATE message SET receipt = ?3, ts = ?4, body = ?6 \
             WHERE chat = ?1 AND id = ?2 AND from_me = 1 AND receipt = ?5",
            params![chat, id, receipt.code(), ts, Receipt::Pending.code(), body],
        )? > 0;
        if changed {
            if let Some(row) = self.message(chat, id)? {
                crate::timers::note(self, &row)?;
            }
        }
        Ok(changed)
    }

    // --- Pins ---

    /// A message was pinned until then, or its pin taken off (`None`). False
    /// when what is kept is as new.
    pub fn set_pin(
        &self,
        chat: &str,
        message: &str,
        until: Option<i64>,
        at: i64,
    ) -> rusqlite::Result<bool> {
        Ok(self.0.execute(
            "INSERT INTO pin (chat, message, until, at) VALUES (?1, ?2, ?3, ?4) \
             ON CONFLICT (chat, message) DO UPDATE SET until = ?3, at = ?4 WHERE at < ?4",
            params![chat, message, until.unwrap_or(0), at],
        )? > 0)
    }

    /// The messages pinned in a chat now, the newest pin first.
    pub fn pins(&self, chat: &str, now: i64) -> rusqlite::Result<Vec<String>> {
        let mut statement = self.0.prepare_cached(
            "SELECT message FROM pin WHERE chat = ?1 AND until > ?2 \
             AND NOT EXISTS (SELECT 1 FROM message WHERE message.chat = pin.chat \
                 AND message.id = pin.message AND deleted = 1) ORDER BY at DESC",
        )?;
        let rows = statement.query_map(params![chat, now], |row| row.get(0))?;
        rows.collect()
    }

    /// Whether only admins write in a group, and what this account is
    /// there.
    pub fn room(&self, chat: &str) -> rusqlite::Result<(bool, Place)> {
        let mut statement = self
            .0
            .prepare_cached("SELECT quiet, place FROM room WHERE chat = ?1")?;
        let kept: Option<(bool, i64)> = statement
            .query_row([chat], |row| Ok((row.get(0)?, row.get(1)?)))
            .optional()?;
        Ok(kept.map_or((false, Place::Unknown), |(quiet, place)| {
            let place = match place {
                1 => Place::Member,
                2 => Place::Admin,
                3 => Place::Out,
                _ => Place::Unknown,
            };
            (quiet, place)
        }))
    }

    pub fn set_room(&self, chat: &str, quiet: bool, place: Place) -> rusqlite::Result<()> {
        let place = match place {
            Place::Unknown => 0,
            Place::Member => 1,
            Place::Admin => 2,
            Place::Out => 3,
        };
        self.0.execute(
            "INSERT INTO room (chat, quiet, place) VALUES (?1, ?2, ?3) \
             ON CONFLICT (chat) DO UPDATE SET quiet = ?2, place = ?3",
            params![chat, quiet, place],
        )?;
        Ok(())
    }

    // --- A channel's posts ---

    /// The newest or the oldest number the server gave a post here.
    fn number(&self, chat: &str, which: &str) -> rusqlite::Result<Option<i64>> {
        self.0.query_row(
            &format!("SELECT {which}(server_id) FROM message WHERE chat = ?1"),
            [chat],
            |row| row.get(0),
        )
    }

    pub fn newest_number(&self, chat: &str) -> rusqlite::Result<Option<i64>> {
        self.number(chat, "max")
    }

    pub fn oldest_number(&self, chat: &str) -> rusqlite::Result<Option<i64>> {
        self.number(chat, "min")
    }

    /// The post with the server's number.
    pub fn numbered(&self, chat: &str, number: i64) -> rusqlite::Result<Option<String>> {
        self.0
            .query_row(
                "SELECT id FROM message WHERE chat = ?1 AND server_id = ?2",
                params![chat, number],
                |row| row.get(0),
            )
            .optional()
    }

    /// The posts here with a lower number.
    pub fn numbered_below(&self, chat: &str, number: i64) -> rusqlite::Result<Vec<String>> {
        let mut statement = self
            .0
            .prepare("SELECT id FROM message WHERE chat = ?1 AND server_id < ?2")?;
        let rows = statement.query_map(params![chat, number], |row| row.get(0))?;
        rows.collect()
    }

    pub fn set_server_id(&self, chat: &str, id: &str, number: i64) -> rusqlite::Result<()> {
        self.0.execute(
            "UPDATE message SET server_id = ?3 WHERE chat = ?1 AND id = ?2",
            params![chat, id, number],
        )?;
        Ok(())
    }

    pub fn set_sent_as(&self, chat: &str, id: &str, sent_as: &str) -> rusqlite::Result<()> {
        self.0.execute(
            "INSERT INTO post (chat, message, sent_as) VALUES (?1, ?2, ?3) \
             ON CONFLICT (chat, message) DO UPDATE SET sent_as = ?3",
            [chat, id, sent_as],
        )?;
        Ok(())
    }

    /// The id a post kept by its number was sent under.
    pub fn sent_as(&self, chat: &str, id: &str) -> rusqlite::Result<Option<String>> {
        self.0
            .query_row(
                "SELECT sent_as FROM post WHERE chat = ?1 AND message = ?2",
                [chat, id],
                |row| row.get(0),
            )
            .optional()
    }

    /// The post sent under this id.
    pub fn sent_under(&self, chat: &str, sent_as: &str) -> rusqlite::Result<Option<String>> {
        self.0
            .query_row(
                "SELECT message FROM post WHERE chat = ?1 AND sent_as = ?2",
                [chat, sent_as],
                |row| row.get(0),
            )
            .optional()
    }

    /// The server's counts of a post, in the order of their names.
    pub fn tallies(&self, chat: &str, message: &str) -> rusqlite::Result<Vec<(String, u64)>> {
        let mut statement = self.0.prepare_cached(
            "SELECT what, count FROM tally WHERE chat = ?1 AND message = ?2 ORDER BY what",
        )?;
        let rows = statement.query_map([chat, message], |row| {
            let count: i64 = row.get(1)?;
            Ok((row.get(0)?, u64::try_from(count).unwrap_or(0)))
        })?;
        rows.collect()
    }

    pub fn set_tallies(
        &self,
        chat: &str,
        message: &str,
        counts: &[(String, u64)],
    ) -> rusqlite::Result<()> {
        self.0.execute(
            "DELETE FROM tally WHERE chat = ?1 AND message = ?2",
            [chat, message],
        )?;
        for (what, count) in counts {
            let count = i64::try_from(*count).unwrap_or(i64::MAX);
            self.0.execute(
                "INSERT OR REPLACE INTO tally (chat, message, what, count) \
                 VALUES (?1, ?2, ?3, ?4)",
                params![chat, message, what, count],
            )?;
        }
        Ok(())
    }

    // --- Reactions ---

    /// One person's reaction on a message; "" takes it back. A reaction
    /// older than the one kept is ignored.
    pub fn set_reaction(
        &self,
        chat: &str,
        message: &str,
        sender: &str,
        emoji: &str,
        ts: i64,
    ) -> rusqlite::Result<()> {
        if emoji.is_empty() {
            self.0.execute(
                "DELETE FROM reaction WHERE chat = ?1 AND message = ?2 AND sender = ?3 AND ts <= ?4",
                params![chat, message, sender, ts],
            )?;
        } else {
            self.0.execute(
                "INSERT INTO reaction (chat, message, sender, emoji, ts) VALUES (?1, ?2, ?3, ?4, ?5) \
                 ON CONFLICT (chat, message, sender) DO UPDATE SET emoji = ?4, ts = ?5 \
                 WHERE ts <= ?5",
                params![chat, message, sender, emoji, ts],
            )?;
        }
        Ok(())
    }

    /// Who reacted with what, oldest first.
    pub fn reactions(&self, chat: &str, message: &str) -> rusqlite::Result<Vec<(String, String)>> {
        let mut statement = self.0.prepare(
            "SELECT sender, emoji FROM reaction WHERE chat = ?1 AND message = ?2 ORDER BY ts",
        )?;
        let rows = statement.query_map([chat, message], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.collect()
    }

    // --- Poll votes ---

    /// One person's vote in a poll, in place of an older one.
    pub fn set_vote(
        &self,
        chat: &str,
        message: &str,
        voter: &str,
        options: &[String],
        at: i64,
    ) -> rusqlite::Result<()> {
        self.0.execute(
            "INSERT INTO vote (chat, message, voter, options, at) VALUES (?1, ?2, ?3, ?4, ?5) \
             ON CONFLICT (chat, message, voter) DO UPDATE SET options = ?4, at = ?5 WHERE at <= ?5",
            params![chat, message, voter, options.join(" "), at],
        )?;
        Ok(())
    }

    /// Who voted in a poll, and for what, oldest vote first.
    pub fn votes(&self, chat: &str, message: &str) -> rusqlite::Result<Vec<(String, Vec<String>)>> {
        let mut statement = self.0.prepare(
            "SELECT voter, options FROM vote WHERE chat = ?1 AND message = ?2 ORDER BY at, voter",
        )?;
        let rows = statement.query_map([chat, message], |row| {
            let options: String = row.get(1)?;
            Ok((
                row.get(0)?,
                options.split_whitespace().map(str::to_owned).collect(),
            ))
        })?;
        rows.collect()
    }

    // --- Names ---

    /// The address book: each JID with its name there, by name.
    pub fn contacts(&self) -> rusqlite::Result<Vec<(String, String)>> {
        let mut statement = self.0.prepare(
            "SELECT jid, contact FROM name WHERE contact != '' ORDER BY contact COLLATE NOCASE, jid",
        )?;
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.collect()
    }

    /// The name from the account's address book.
    pub fn set_contact_name(&self, jid: &str, name: &str) -> rusqlite::Result<()> {
        self.0.execute(
            "INSERT INTO name (jid, contact) VALUES (?1, ?2) \
             ON CONFLICT (jid) DO UPDATE SET contact = ?2",
            params![jid, name],
        )?;
        Ok(())
    }

    /// The name a person gave themselves on WhatsApp. True when it changed.
    pub fn set_push_name(&self, jid: &str, name: &str) -> rusqlite::Result<bool> {
        if name.is_empty() {
            return Ok(false);
        }
        Ok(self.0.execute(
            "INSERT INTO name (jid, push) VALUES (?1, ?2) \
             ON CONFLICT (jid) DO UPDATE SET push = ?2 WHERE push != ?2",
            params![jid, name],
        )? > 0)
    }

    /// The address-book name and the WhatsApp name, each "" when unknown.
    pub fn names(&self, jid: &str) -> rusqlite::Result<(String, String)> {
        Ok(self
            .0
            .query_row(
                "SELECT contact, push FROM name WHERE jid = ?1",
                [jid],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?
            .unwrap_or_default())
    }

    /// The address-book name, else the WhatsApp name; "" when neither.
    pub fn name(&self, jid: &str) -> rusqlite::Result<String> {
        let names: Option<(String, String)> = self
            .0
            .query_row(
                "SELECT contact, push FROM name WHERE jid = ?1",
                [jid],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        Ok(match names {
            Some((contact, _)) if !contact.is_empty() => contact,
            Some((_, push)) => push,
            None => String::new(),
        })
    }

    // --- LID ↔ phone number ---

    /// Records that a LID belongs to a phone number. True when it is new.
    pub fn set_alias(&self, lid: &str, pn: &str) -> rusqlite::Result<bool> {
        Ok(self.0.execute(
            "INSERT INTO alias (lid, pn) VALUES (?1, ?2) \
             ON CONFLICT (lid) DO UPDATE SET pn = ?2 WHERE pn != ?2",
            params![lid, pn],
        )? > 0)
    }

    pub fn pn_for_lid(&self, lid: &str) -> rusqlite::Result<Option<String>> {
        self.0
            .query_row("SELECT pn FROM alias WHERE lid = ?1", [lid], |row| {
                row.get(0)
            })
            .optional()
    }

    pub fn lid_for_pn(&self, pn: &str) -> rusqlite::Result<Option<String>> {
        self.0
            .query_row("SELECT lid FROM alias WHERE pn = ?1 LIMIT 1", [pn], |row| {
                row.get(0)
            })
            .optional()
    }

    /// When the newest outgoing message the other side read was sent
    /// (Unix seconds); 0 when none.
    pub fn read_outbox(&self, chat: &str) -> rusqlite::Result<i64> {
        self.0.query_row(
            "SELECT coalesce(max(ts), 0) FROM message WHERE chat = ?1 AND from_me = 1 AND receipt >= ?2",
            params![chat, Receipt::Read.code()],
            |row| row.get(0),
        )
    }

    // --- Drafts (this device's only: WhatsApp keeps none) ---

    pub fn draft(&self, chat: &str) -> rusqlite::Result<String> {
        Ok(self
            .0
            .query_row("SELECT text FROM draft WHERE chat = ?1", [chat], |row| {
                row.get(0)
            })
            .optional()?
            .unwrap_or_default())
    }

    pub fn set_draft(&self, chat: &str, text: &str) -> rusqlite::Result<()> {
        if text.is_empty() {
            self.0
                .execute("DELETE FROM draft WHERE chat = ?1", [chat])?;
        } else {
            self.0.execute(
                "INSERT INTO draft (chat, text) VALUES (?1, ?2) \
                 ON CONFLICT (chat) DO UPDATE SET text = ?2",
                params![chat, text],
            )?;
        }
        Ok(())
    }

    // --- Disappearing messages (`timers.rs`) ---

    /// Notes when a message's disappearing timer ends, and whether its file
    /// is to be fetched before that.
    pub fn set_timer(
        &self,
        chat: &str,
        message: &str,
        ends: i64,
        fetch: bool,
    ) -> rusqlite::Result<()> {
        self.0.execute(
            "INSERT OR IGNORE INTO timer (chat, message, ends, fetch) VALUES (?1, ?2, ?3, ?4)",
            params![chat, message, ends, fetch],
        )?;
        Ok(())
    }

    /// A chat's disappearing-messages setting and when it was set; `None`
    /// when it is not known.
    pub fn chat_timer(&self, chat: &str) -> rusqlite::Result<Option<(u32, i64)>> {
        self.0
            .query_row(
                "SELECT seconds, at FROM chat_timer WHERE chat = ?1",
                [chat],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
    }

    /// Keeps a chat's setting as of `at`, unless a later one is known. True
    /// when the setting is another one now.
    pub fn learn_chat_timer(&self, chat: &str, seconds: u32, at: i64) -> rusqlite::Result<bool> {
        let known = self.chat_timer(chat)?;
        if known.is_some_and(|(_, set)| set > at) {
            return Ok(false);
        }
        self.0.execute(
            "INSERT INTO chat_timer (chat, seconds, at) VALUES (?1, ?2, ?3) \
             ON CONFLICT (chat) DO UPDATE SET seconds = ?2, at = ?3",
            params![chat, seconds, at],
        )?;
        Ok(known.map_or(0, |(seconds, _)| seconds) != seconds)
    }

    /// Keeps a setting that was looked up, unless one became known in the
    /// meantime. Answers the one that holds.
    pub fn found_chat_timer(&self, chat: &str, seconds: u32, at: i64) -> rusqlite::Result<u32> {
        self.0.execute(
            "INSERT OR IGNORE INTO chat_timer (chat, seconds, at) VALUES (?1, ?2, ?3)",
            params![chat, seconds, at],
        )?;
        Ok(self
            .chat_timer(chat)?
            .map_or(seconds, |(seconds, _)| seconds))
    }

    /// Takes off the mutes that ended by `now`; answers their chats.
    pub fn end_mutes(&self, now: i64) -> rusqlite::Result<Vec<String>> {
        let mut statement = self.0.prepare_cached(
            "UPDATE chat SET muted_until = 0 WHERE muted_until > 0 AND muted_until <= ?1 \
             RETURNING id",
        )?;
        let rows = statement.query_map([now], |row| row.get(0))?;
        rows.collect()
    }

    /// Marks the messages whose timer ended by `now` deleted by it. Answers
    /// them by chat; one deleted by hand before keeps that mark.
    pub fn expire(&self, now: i64) -> rusqlite::Result<Vec<(String, Vec<String>)>> {
        let due = {
            let mut statement = self.0.prepare_cached(
                "SELECT chat, message FROM timer WHERE over = 0 AND ends <= ?1 ORDER BY chat",
            )?;
            let rows = statement.query_map([now], |row| Ok((row.get(0)?, row.get(1)?)))?;
            rows.collect::<rusqlite::Result<Vec<(String, String)>>>()?
        };
        let mut over: Vec<(String, Vec<String>)> = Vec::new();
        for (chat, id) in due {
            let expired = self.0.execute(
                "UPDATE message SET deleted = 1 WHERE chat = ?1 AND id = ?2 AND deleted = 0",
                params![chat, id],
            )? > 0;
            if !expired {
                self.0.execute(
                    "DELETE FROM timer WHERE chat = ?1 AND message = ?2",
                    params![chat, id],
                )?;
                continue;
            }
            self.0.execute(
                "UPDATE timer SET over = 1 WHERE chat = ?1 AND message = ?2",
                params![chat, id],
            )?;
            match over.last_mut() {
                Some((last, ids)) if *last == chat => ids.push(id),
                _ => over.push((chat, vec![id])),
            }
        }
        Ok(over)
    }

    /// Whether a message's timer ran out before anyone deleted it.
    pub fn expired(&self, chat: &str, message: &str) -> rusqlite::Result<bool> {
        self.0.query_row(
            "SELECT EXISTS (SELECT 1 FROM timer \
             WHERE chat = ?1 AND message = ?2 AND over = 1)",
            params![chat, message],
            |row| row.get(0),
        )
    }

    /// Messages with a timer whose file is still to be fetched, those that
    /// end first before the others.
    pub fn files_to_fetch(&self) -> rusqlite::Result<Vec<(String, String)>> {
        let mut statement = self
            .0
            .prepare_cached("SELECT chat, message FROM timer WHERE fetch = 1 ORDER BY ends")?;
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.collect()
    }

    /// A file was fetched, or could not be: after `limit` failures it is
    /// asked for by a tap only.
    pub fn file_tried(
        &self,
        chat: &str,
        message: &str,
        here: bool,
        limit: u32,
    ) -> rusqlite::Result<()> {
        self.0.execute(
            "UPDATE timer SET tries = tries + 1, fetch = (?3 = 0 AND tries + 1 < ?4) \
             WHERE chat = ?1 AND message = ?2",
            params![chat, message, here, limit],
        )?;
        Ok(())
    }

    /// Every message's row, for what is read off them once.
    pub fn each_message(
        &self,
        mut look: impl FnMut(MessageRow) -> rusqlite::Result<()>,
    ) -> rusqlite::Result<()> {
        let mut statement = self
            .0
            .prepare(&format!("SELECT {MESSAGE_COLUMNS} FROM message"))?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            look(message_row(row)?)?;
        }
        Ok(())
    }

    // --- File ids: the page names media by number ---

    /// The number of a message's media, made the first time it is asked.
    pub fn file_id(&self, chat: &str, message: &str) -> rusqlite::Result<i64> {
        let known = self
            .0
            .prepare_cached("SELECT id FROM file WHERE chat = ?1 AND message = ?2")?
            .query_row(params![chat, message], |row| row.get(0))
            .optional()?;
        if let Some(id) = known {
            return Ok(id);
        }
        self.0.execute(
            "INSERT INTO file (chat, message) VALUES (?1, ?2)",
            params![chat, message],
        )?;
        Ok(self.0.last_insert_rowid())
    }

    // --- Pictures (`pictures.rs`) ---

    pub fn picture(&self, chat: &str) -> rusqlite::Result<Option<Picture>> {
        self.0
            .prepare_cached("SELECT id, at, change FROM picture WHERE chat = ?1")?
            .query_row([chat], |row| {
                Ok(Picture {
                    id: row.get(0)?,
                    at: row.get(1)?,
                    change: row.get(2)?,
                })
            })
            .optional()
    }

    /// Keeps a chat's picture as of `at` (`id` '' for none). True when its
    /// row shows another one now. `heard`: told by WhatsApp, not asked.
    pub fn keep_picture(
        &self,
        chat: &str,
        id: &str,
        at: i64,
        heard: bool,
    ) -> rusqlite::Result<bool> {
        let old = self.picture(chat)?.unwrap_or_default();
        let another = old.id.as_deref() != Some(id) && (heard || old.id.is_some());
        self.0.execute(
            "INSERT INTO picture (chat, id, at, change) VALUES (?1, ?2, ?3, ?4) \
             ON CONFLICT (chat) DO UPDATE SET id = ?2, at = ?3, change = ?4",
            params![chat, id, at, old.change + i64::from(another)],
        )?;
        // The row that asked was shown as one with a picture.
        Ok(another || (id.is_empty() && !heard))
    }

    /// Gives a chat's picture a new file number.
    pub fn renumber_picture(&self, chat: &str) -> rusqlite::Result<()> {
        self.0.execute(
            "INSERT INTO picture (chat, at, change) VALUES (?1, 0, 1) \
             ON CONFLICT (chat) DO UPDATE SET change = change + 1",
            [chat],
        )?;
        Ok(())
    }

    /// The message whose media has this number.
    pub fn file(&self, id: i64) -> rusqlite::Result<Option<(String, String)>> {
        self.0
            .query_row(
                "SELECT chat, message FROM file WHERE id = ?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
    }

    // --- Stickers (`stickers.rs`) ---

    /// Keeps a sticker, its file named by `hash`; `favorite` is left as it
    /// was when `None`.
    pub fn put_sticker(
        &self,
        hash: &str,
        ts: i64,
        favorite: Option<bool>,
        received: bool,
        body: &[u8],
    ) -> rusqlite::Result<()> {
        self.0.execute(
            "INSERT INTO sticker (hash, ts, favorite, received, body) \
             VALUES (?1, ?2, coalesce(?3, 0), ?4, ?5) \
             ON CONFLICT (hash) DO UPDATE SET ts = max(ts, ?2), \
                 favorite = coalesce(?3, favorite), received = max(received, ?4), \
                 body = CASE WHEN ?4 OR (favorite = 0 AND received = 0) \
                     THEN ?5 ELSE body END",
            params![hash, ts, favorite, received, body],
        )?;
        Ok(())
    }

    /// The newest favourite, or else received, stickers: their hashes and
    /// `wa::Message`s.
    pub fn stickers(&self, favorite: bool, limit: i64) -> rusqlite::Result<Vec<(String, Vec<u8>)>> {
        let column = if favorite { "favorite" } else { "received" };
        self.0
            .prepare(&format!(
                "SELECT hash, body FROM sticker WHERE {column} = 1 ORDER BY ts DESC LIMIT ?1"
            ))?
            .query_map([limit], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect()
    }

    pub fn sticker(&self, hash: &str) -> rusqlite::Result<Option<Vec<u8>>> {
        self.0
            .query_row("SELECT body FROM sticker WHERE hash = ?1", [hash], |row| {
                row.get(0)
            })
            .optional()
    }

    // --- Sticker packs (`packs.rs`) ---

    /// Keeps a pack as it is now, with its stickers' hashes and emoji in
    /// order; whether it is added stays.
    pub fn put_pack(
        &self,
        id: &str,
        title: &str,
        at: i64,
        body: Option<&[u8]>,
        stickers: &[(String, String)],
    ) -> rusqlite::Result<()> {
        self.0.execute(
            "INSERT INTO sticker_pack (id, title, at, body) VALUES (?1, ?2, ?3, ?4) \
             ON CONFLICT (id) DO UPDATE SET title = ?2, at = ?3, body = ?4",
            params![id, title, at, body],
        )?;
        self.0
            .execute("DELETE FROM pack_sticker WHERE pack = ?1", [id])?;
        let mut put = self.0.prepare_cached(
            "INSERT INTO pack_sticker (pack, place, hash, emoji) VALUES (?1, ?2, ?3, ?4)",
        )?;
        for (place, (hash, emoji)) in stickers.iter().enumerate() {
            put.execute(params![
                id,
                i64::try_from(place).unwrap_or(i64::MAX),
                hash,
                emoji
            ])?;
        }
        Ok(())
    }

    pub fn pack(&self, id: &str) -> rusqlite::Result<Option<PackRow>> {
        self.0
            .query_row(
                "SELECT id, title, at, added IS NOT NULL, body FROM sticker_pack WHERE id = ?1",
                [id],
                pack_row,
            )
            .optional()
    }

    /// The packs added on this device, the newest first.
    pub fn added_packs(&self) -> rusqlite::Result<Vec<PackRow>> {
        self.0
            .prepare(
                "SELECT id, title, at, 1, body FROM sticker_pack \
                 WHERE added IS NOT NULL ORDER BY added DESC, id",
            )?
            .query_map([], pack_row)?
            .collect()
    }

    /// The id of a pack here with this title.
    pub fn pack_titled(&self, title: &str) -> rusqlite::Result<Option<String>> {
        self.0
            .query_row(
                "SELECT id FROM sticker_pack WHERE title = ?1 \
                 ORDER BY added IS NULL, at DESC LIMIT 1",
                [title],
                |row| row.get(0),
            )
            .optional()
    }

    /// Adds a pack (`added`: when), or takes it off the added ones.
    pub fn set_pack_added(&self, id: &str, added: Option<i64>) -> rusqlite::Result<()> {
        self.0.execute(
            "UPDATE sticker_pack SET added = ?2 WHERE id = ?1",
            params![id, added],
        )?;
        Ok(())
    }

    /// A pack's stickers' hashes and emoji, in its order.
    pub fn pack_stickers(&self, id: &str) -> rusqlite::Result<Vec<(String, String)>> {
        self.0
            .prepare_cached("SELECT hash, emoji FROM pack_sticker WHERE pack = ?1 ORDER BY place")?
            .query_map([id], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect()
    }

    /// The pack a sticker is from: one that has it, else what its file says
    /// ("" when that names none).
    pub fn pack_of(&self, hash: &str) -> rusqlite::Result<Option<String>> {
        self.0
            .prepare_cached(
                "SELECT pack FROM (\
                     SELECT s.pack, 0 AS place FROM pack_sticker s \
                     JOIN sticker_pack p ON p.id = s.pack \
                     WHERE s.hash = ?1 AND (p.body IS NULL OR p.added IS NOT NULL) \
                     UNION ALL SELECT pack, 1 FROM sticker_from WHERE hash = ?1\
                 ) ORDER BY place LIMIT 1",
            )?
            .query_row([hash], |row| row.get(0))
            .optional()
    }

    pub fn set_pack_of(&self, hash: &str, pack: &str) -> rusqlite::Result<()> {
        self.0.execute(
            "INSERT INTO sticker_from (hash, pack) VALUES (?1, ?2) \
             ON CONFLICT (hash) DO UPDATE SET pack = ?2",
            [hash, pack],
        )?;
        Ok(())
    }

    /// A pack sent as a message that has this sticker's file.
    pub fn sent_pack_with(&self, hash: &str) -> rusqlite::Result<Option<String>> {
        self.0
            .query_row(
                "SELECT p.id FROM pack_sticker s JOIN sticker_pack p ON p.id = s.pack \
                 WHERE s.hash = ?1 AND p.body IS NOT NULL ORDER BY p.at DESC LIMIT 1",
                [hash],
                |row| row.get(0),
            )
            .optional()
    }

    /// Every message stored after row `after`: its row, time and content.
    pub fn bodies_after(
        &self,
        after: i64,
        limit: i64,
    ) -> rusqlite::Result<Vec<(i64, i64, Vec<u8>)>> {
        self.0
            .prepare(
                "SELECT rowid, ts, body FROM message WHERE rowid > ?1 ORDER BY rowid LIMIT ?2",
            )?
            .query_map([after, limit], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })?
            .collect()
    }

    // --- Labels ---

    /// Keeps a label; answers its number here, which it has from now on.
    pub fn put_label(&self, id: &str, body: &[u8]) -> rusqlite::Result<i32> {
        self.0.query_row(
            "INSERT INTO label (id, body) VALUES (?1, ?2) \
             ON CONFLICT (id) DO UPDATE SET body = ?2 RETURNING number",
            params![id, body],
            |row| row.get(0),
        )
    }

    /// Each label's number, id and body.
    pub fn labels(&self) -> rusqlite::Result<Vec<(i32, String, Vec<u8>)>> {
        let mut query = self
            .0
            .prepare_cached("SELECT number, id, body FROM label ORDER BY number")?;
        let rows = query.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
        rows.collect()
    }

    pub fn label_number(&self, id: &str) -> rusqlite::Result<Option<i32>> {
        self.0
            .query_row("SELECT number FROM label WHERE id = ?1", [id], |row| {
                row.get(0)
            })
            .optional()
    }

    /// A label may be told of after its chats are.
    pub fn set_labelled(&self, id: &str, chat: &str, has: bool) -> rusqlite::Result<()> {
        self.0.execute(
            if has {
                "INSERT OR IGNORE INTO labelled (label, chat) VALUES (?1, ?2)"
            } else {
                "DELETE FROM labelled WHERE label = ?1 AND chat = ?2"
            },
            params![id, chat],
        )?;
        Ok(())
    }

    /// The chats with the label of this number.
    pub fn labelled(&self, number: i32) -> rusqlite::Result<Vec<String>> {
        let mut query = self.0.prepare_cached(
            "SELECT chat FROM labelled JOIN label ON label.id = labelled.label \
             WHERE number = ?1 ORDER BY chat",
        )?;
        let rows = query.query_map([number], |row| row.get(0))?;
        rows.collect()
    }

    /// The numbers of a chat's labels.
    pub fn labels_of(&self, chat: &str) -> rusqlite::Result<Vec<i32>> {
        let mut query = self.0.prepare_cached(
            "SELECT number FROM labelled JOIN label ON label.id = labelled.label \
             WHERE chat = ?1",
        )?;
        let rows = query.query_map([chat], |row| row.get(0))?;
        rows.collect()
    }

    // --- Quick replies ---

    pub fn put_quick_reply(&self, id: &str, body: &[u8]) -> rusqlite::Result<()> {
        self.0.execute(
            "INSERT INTO quick_reply (id, body) VALUES (?1, ?2) \
             ON CONFLICT (id) DO UPDATE SET body = ?2",
            params![id, body],
        )?;
        Ok(())
    }

    pub fn delete_quick_reply(&self, id: &str) -> rusqlite::Result<()> {
        self.0
            .execute("DELETE FROM quick_reply WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Each one's id and body.
    pub fn quick_replies(&self) -> rusqlite::Result<Vec<(String, Vec<u8>)>> {
        let mut query = self
            .0
            .prepare_cached("SELECT id, body FROM quick_reply ORDER BY id")?;
        let rows = query.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.collect()
    }

    // --- This store's own facts ---

    pub fn meta(&self, key: &str) -> rusqlite::Result<Option<String>> {
        self.0
            .query_row("SELECT value FROM meta WHERE key = ?1", [key], |row| {
                row.get(0)
            })
            .optional()
    }

    pub fn set_meta(&self, key: &str, value: &str) -> rusqlite::Result<()> {
        self.0.execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2) \
             ON CONFLICT (key) DO UPDATE SET value = ?2",
            params![key, value],
        )?;
        Ok(())
    }

    /// Forgets every chat, message, name and alias: another account was
    /// linked in this directory.
    pub fn clear(&self) -> rusqlite::Result<()> {
        self.0.execute_batch(
            "DELETE FROM reaction; DELETE FROM vote; DELETE FROM message; DELETE FROM chat; \
             DELETE FROM name; DELETE FROM alias; DELETE FROM meta; DELETE FROM draft; \
             DELETE FROM file; DELETE FROM sticker; DELETE FROM timer; \
             DELETE FROM chat_timer; DELETE FROM picture; DELETE FROM mention; \
             DELETE FROM service; DELETE FROM pin; DELETE FROM reader; \
             DELETE FROM star; DELETE FROM room; DELETE FROM post; DELETE FROM tally; \
             DELETE FROM sticker_pack; DELETE FROM pack_sticker; DELETE FROM sticker_from; \
             DELETE FROM label; DELETE FROM labelled; \
             DELETE FROM quick_reply;",
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(chat: &str, id: &str, ts: i64) -> MessageRow {
        MessageRow {
            chat: chat.into(),
            id: id.into(),
            sender: String::new(),
            from_me: false,
            ts,
            receipt: Receipt::None,
            edited_text: None,
            deleted: false,
            server_id: None,
            body: vec![1, 2, 3],
        }
    }

    #[test]
    fn a_cleared_chat_keeps_what_others_deleted_and_what_is_newer() {
        Store::memory()
            .write(|db| {
                db.ensure_chat("c", ChatKind::Dialog)?;
                for (id, ts) in [("a", 1), ("b", 2), ("starred", 2), ("d", 3)] {
                    db.insert_message(&message("c", id, ts))?;
                }
                db.mark_deleted("c", &["a".to_owned()])?;
                db.set_star("c", "starred", true)?;
                assert_eq!(db.clear_chat("c", 2, false)?, ["b"]);
                assert!(db.chat("c")?.is_some());
                assert_eq!(db.page("c", None, 9)?.len(), 3);
                assert_eq!(db.clear_chat("c", 2, true)?, ["starred"]);
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn a_mute_ends_once_and_one_for_good_stays() {
        Store::memory()
            .write(|db| {
                for (id, until) in [("hour", 100), ("later", 200), ("always", -1)] {
                    let (mut chat, _) = db.ensure_chat(id, ChatKind::Dialog)?;
                    chat.muted_until = until;
                    db.put_chat(&chat)?;
                }
                assert!(db.end_mutes(99)?.is_empty());
                assert_eq!(db.end_mutes(100)?, ["hour"]);
                assert!(db.end_mutes(100)?.is_empty());
                assert_eq!(db.chat("always")?.unwrap().muted_until, -1);
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn stars_wait_for_their_messages_and_the_newest_is_first() {
        Store::memory()
            .write(|db| {
                db.ensure_chat("c", ChatKind::Dialog)?;
                for id in ["a", "b", "d", "later"] {
                    db.set_star("c", id, true)?;
                }
                for (id, ts) in [("a", 1), ("b", 2), ("d", 3), ("plain", 4)] {
                    db.insert_message(&message("c", id, ts))?;
                }
                db.set_star("c", "d", false)?;
                let ids = |stars: Vec<(String, String)>| {
                    stars.into_iter().map(|(_, id)| id).collect::<Vec<_>>()
                };
                assert_eq!(ids(db.stars(9)?), ["b", "a"]);
                assert!(db.starred("c", "later")? && !db.starred("c", "d")?);
                db.insert_message(&message("c", "later", 9))?;
                assert_eq!(ids(db.stars(2)?), ["later", "b"]);
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn who_read_it_is_told_in_the_order_they_did() {
        Store::memory()
            .write(|db| {
                db.read_by("c", &["m".to_owned()], "late", 20)?;
                db.read_by("c", &["m".to_owned()], "early", 10)?;
                db.read_by("c", &["m".to_owned()], "early", 30)?;
                let read = db.readers("c", "m")?;
                assert_eq!(read, [("early".to_owned(), 10), ("late".to_owned(), 20)]);
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn of_chats_active_in_one_second_the_latest_is_first() {
        let store = Store::memory();
        store
            .write(|db| {
                for (chat, kind) in [
                    ("120363@g.us", ChatKind::Group),
                    ("316@s.whatsapp.net", ChatKind::Dialog),
                ] {
                    let (mut row, _) = db.ensure_chat(chat, kind)?;
                    row.last_ts = 100;
                    db.put_chat(&row)?;
                }
                db.insert_message(&message("120363@g.us", "g", 100))?;
                db.insert_message(&message("316@s.whatsapp.net", "d", 100))?;
                let order: Vec<String> = db.chats()?.into_iter().map(|chat| chat.id).collect();
                assert_eq!(order, ["316@s.whatsapp.net", "120363@g.us"]);
                db.insert_message(&message("120363@g.us", "g2", 100))?;
                let order: Vec<String> = db.chats()?.into_iter().map(|chat| chat.id).collect();
                assert_eq!(order, ["120363@g.us", "316@s.whatsapp.net"]);
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn pages_newest_first() {
        let store = Store::memory();
        store
            .write(|db| {
                db.ensure_chat("a@s.whatsapp.net", ChatKind::Dialog)?;
                for (id, ts) in [("m1", 10), ("m2", 20), ("m3", 20), ("m4", 30)] {
                    assert!(db.insert_message(&message("a@s.whatsapp.net", id, ts))?);
                }
                assert!(!db.insert_message(&message("a@s.whatsapp.net", "m1", 10))?);
                Ok(())
            })
            .unwrap();
        let ids = |rows: Vec<MessageRow>| rows.into_iter().map(|r| r.id).collect::<Vec<_>>();
        store
            .read(|db| {
                assert_eq!(ids(db.page("a@s.whatsapp.net", None, 2)?), ["m4", "m3"]);
                assert_eq!(
                    ids(db.page("a@s.whatsapp.net", Some("m3"), 10)?),
                    ["m2", "m1"]
                );
                assert_eq!(
                    ids(db.page("a@s.whatsapp.net", Some("m1"), 10)?),
                    Vec::<String>::new()
                );
                assert_eq!(ids(db.page_after("a@s.whatsapp.net", "m2", 1)?), ["m3"]);
                assert_eq!(ids(db.page_after("a@s.whatsapp.net", "m4", 9)?).len(), 0);
                assert_eq!(ids(db.page_after("a@s.whatsapp.net", "gone", 9)?).len(), 0);
                for chat in [None, Some("a@s.whatsapp.net")] {
                    let first = db.older(chat, None, 2)?;
                    let next = db.older(chat, first.last().map(|(at, _)| *at), 9)?;
                    let of =
                        |rows: Vec<(_, MessageRow)>| ids(rows.into_iter().map(|r| r.1).collect());
                    assert_eq!(
                        (of(first), of(next)),
                        (
                            vec!["m4".into(), "m3".into()],
                            vec!["m2".into(), "m1".into()]
                        )
                    );
                }
                assert_eq!(db.chat("a@s.whatsapp.net")?.unwrap().last_ts, 30);
                assert_eq!(db.oldest_message("a@s.whatsapp.net")?.unwrap().id, "m1");
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn messages_of_one_second_keep_the_order_they_came_in() {
        let store = Store::memory();
        let chat = "a@s.whatsapp.net";
        let ids = |rows: Vec<MessageRow>| rows.into_iter().map(|r| r.id).collect::<Vec<_>>();
        store
            .write(|db| {
                db.ensure_chat(chat, ChatKind::Dialog)?;
                // WhatsApp's ids are random: the last to come sorts first.
                for id in ["3EB0C", "3EB0B", "3EB0A"] {
                    db.insert_message(&message(chat, id, 50))?;
                }
                Ok(())
            })
            .unwrap();
        store
            .read(|db| {
                assert_eq!(db.last_message(chat)?.unwrap().id, "3EB0A");
                assert_eq!(ids(db.page(chat, None, 10)?), ["3EB0A", "3EB0B", "3EB0C"]);
                assert_eq!(ids(db.page(chat, Some("3EB0B"), 10)?), ["3EB0C"]);
                assert_eq!(db.oldest_message(chat)?.unwrap().id, "3EB0C");
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn receipts_rise_only() {
        let store = Store::memory();
        store
            .write(|db| {
                let mut mine = message("c", "x", 1);
                mine.from_me = true;
                mine.receipt = Receipt::Sent;
                db.insert_message(&mine)?;
                let ids = vec!["x".to_owned()];
                assert_eq!(db.raise_receipt("c", &ids, Receipt::Read)?, ids);
                assert!(db.raise_receipt("c", &ids, Receipt::Delivered)?.is_empty());
                assert_eq!(db.message("c", "x")?.unwrap().receipt, Receipt::Read);
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn what_was_played_here_is_marked_once() {
        Store::memory()
            .write(|db| {
                db.insert_message(&message("c", "x", 1))?;
                let ids = vec!["x".to_owned(), "gone".to_owned()];
                assert_eq!(db.set_played("c", &ids)?, ["x"]);
                assert!(db.set_played("c", &ids)?.is_empty());
                assert_eq!(db.message("c", "x")?.unwrap().receipt, Receipt::Played);
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn waiting_messages_go_out_oldest_first_and_once() {
        let store = Store::memory();
        store
            .write(|db| {
                for (id, ts, receipt) in [
                    ("later", 20, Receipt::Pending),
                    ("sent", 5, Receipt::Sent),
                    ("first", 10, Receipt::Pending),
                ] {
                    let mut mine = message("c", id, ts);
                    mine.from_me = true;
                    mine.receipt = receipt;
                    db.insert_message(&mine)?;
                }
                let waiting: Vec<String> = db.pending()?.into_iter().map(|row| row.id).collect();
                assert_eq!(waiting, ["first", "later"]);
                assert!(db.went_out("c", "first", Receipt::Sent, 30, b"")?);
                assert!(!db.went_out("c", "first", Receipt::Sent, 40, b"")?, "once");
                assert!(!db.went_out("c", "sent", Receipt::Sent, 40, b"")?);
                let first = db.message("c", "first")?.unwrap();
                assert_eq!((first.receipt, first.ts), (Receipt::Sent, 30));
                let waiting: Vec<String> = db.pending()?.into_iter().map(|row| row.id).collect();
                assert_eq!(waiting, ["later"]);
                // A receipt that comes first still says it went out.
                let ids = vec!["later".to_owned()];
                assert_eq!(db.raise_receipt("c", &ids, Receipt::Delivered)?, ids);
                assert!(db.pending()?.is_empty());
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn reactions_and_names() {
        let store = Store::memory();
        store
            .write(|db| {
                db.set_reaction("c", "x", "p1", "👍", 5)?;
                db.set_reaction("c", "x", "p2", "❤️", 6)?;
                db.set_reaction("c", "x", "p1", "😂", 4)?;
                assert_eq!(
                    db.reactions("c", "x")?,
                    [
                        ("p1".to_owned(), "👍".to_owned()),
                        ("p2".into(), "❤️".into())
                    ]
                );
                db.set_reaction("c", "x", "p1", "", 7)?;
                assert_eq!(db.reactions("c", "x")?.len(), 1);

                assert!(db.set_push_name("p1", "Pat")?);
                assert!(!db.set_push_name("p1", "Pat")?);
                assert_eq!(db.name("p1")?, "Pat");
                db.set_contact_name("p1", "Patricia")?;
                assert_eq!(db.name("p1")?, "Patricia");
                assert_eq!(db.name("nobody")?, "");
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn edits_keep_the_body_and_clear_forgets() {
        let store = Store::memory();
        store
            .write(|db| {
                db.insert_message(&message("c", "x", 1))?;
                assert!(db.edit_message("c", "x", "new caption")?);
                assert!(!db.edit_message("c", "nope", "text")?);
                let row = db.message("c", "x")?.unwrap();
                assert_eq!(row.edited_text.as_deref(), Some("new caption"));
                assert_eq!(row.body, [1, 2, 3]);
                db.set_meta("account", "5@s.whatsapp.net")?;
                assert_eq!(db.meta("account")?.as_deref(), Some("5@s.whatsapp.net"));
                db.clear()?;
                assert!(db.message("c", "x")?.is_none());
                assert_eq!(db.meta("account")?, None);
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn drafts_file_ids_and_read_outbox() {
        let store = Store::memory();
        store
            .write(|db| {
                assert_eq!(db.draft("c")?, "");
                db.set_draft("c", "half a thought")?;
                assert_eq!(db.draft("c")?, "half a thought");
                db.set_draft("c", "")?;
                assert_eq!(db.draft("c")?, "");

                let first = db.file_id("c", "m1")?;
                assert_eq!(db.file_id("c", "m1")?, first);
                let second = db.file_id("c", "m2")?;
                assert_ne!(first, second);
                assert_eq!(db.file(second)?, Some(("c".to_owned(), "m2".to_owned())));
                assert_eq!(db.file(9999)?, None);

                assert_eq!(db.read_outbox("c")?, 0);
                for (id, ts, receipt) in [("a", 10, Receipt::Read), ("b", 20, Receipt::Delivered)] {
                    let mut mine = message("c", id, ts);
                    mine.from_me = true;
                    mine.receipt = receipt;
                    db.insert_message(&mine)?;
                }
                assert_eq!(db.read_outbox("c")?, 10);
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn merges_a_lid_chat_into_the_phone_chat() {
        let store = Store::memory();
        store
            .write(|db| {
                let (mut lid, _) = db.ensure_chat("9@lid", ChatKind::Dialog)?;
                lid.unread = 2;
                lid.title = "Sam".into();
                db.put_chat(&lid)?;
                db.insert_message(&message("9@lid", "a", 1))?;
                db.set_reaction("9@lid", "a", "me", "👍", 1)?;
                db.ensure_chat("5@s.whatsapp.net", ChatKind::Dialog)?;
                db.insert_message(&message("5@s.whatsapp.net", "b", 2))?;
                assert!(db.set_alias("9", "5")?);
                db.merge_chat("9@lid", "5@s.whatsapp.net")?;
                assert!(db.chat("9@lid")?.is_none());
                let chat = db.chat("5@s.whatsapp.net")?.unwrap();
                assert_eq!((chat.unread, chat.title.as_str()), (2, "Sam"));
                assert_eq!(db.count_messages("5@s.whatsapp.net")?, 2);
                assert_eq!(db.reactions("5@s.whatsapp.net", "a")?.len(), 1);
                assert_eq!(db.pn_for_lid("9")?.as_deref(), Some("5"));
                assert_eq!(db.lid_for_pn("5")?.as_deref(), Some("9"));
                Ok(())
            })
            .unwrap();
    }
}
