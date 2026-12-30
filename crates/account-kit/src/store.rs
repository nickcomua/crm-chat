//! What this device keeps of an account: `chats.db`.

use std::path::Path;

use crm_chat_core::Sending;
use crm_chat_network::{holds, Result};
use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::files::failed;
use crate::model::{Chat, Message};

pub(crate) struct Store {
    db: Connection,
}

/// A file a message or chat names: how the protocol gets it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FileRow {
    pub name: String,
    pub source: serde_json::Value,
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS chats (id TEXT PRIMARY KEY, body TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS messages (
  chat TEXT NOT NULL, id TEXT NOT NULL, at INTEGER NOT NULL,
  outgoing INTEGER NOT NULL, text TEXT NOT NULL, sender TEXT NOT NULL,
  gone INTEGER NOT NULL DEFAULT 0, body TEXT NOT NULL,
  PRIMARY KEY (chat, id));
CREATE INDEX IF NOT EXISTS messages_at ON messages (chat, at, id);
CREATE TABLE IF NOT EXISTS people (id TEXT PRIMARY KEY, name TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS files (
  id INTEGER PRIMARY KEY AUTOINCREMENT, key TEXT NOT NULL UNIQUE,
  name TEXT NOT NULL, source TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS kept (key TEXT PRIMARY KEY, value TEXT NOT NULL);
";

fn sql(error: rusqlite::Error) -> crm_chat_network::Error {
    failed("The account's chats cannot be read", error)
}

fn message(row: &Row<'_>) -> rusqlite::Result<Option<Message>> {
    let body: String = row.get(0)?;
    Ok(serde_json::from_str(&body).ok())
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        Self::on(Connection::open(path).map_err(sql)?)
    }

    fn on(db: Connection) -> Result<Self> {
        db.pragma_update(None, "journal_mode", "WAL").map_err(sql)?;
        db.pragma_update(None, "synchronous", "NORMAL")
            .map_err(sql)?;
        db.execute_batch(SCHEMA).map_err(sql)?;
        Ok(Self { db })
    }

    #[cfg(test)]
    pub fn in_memory() -> Self {
        Self::on(Connection::open_in_memory().expect("memory")).expect("schema")
    }

    /// Begins one write; [`Store::end`] ends it.
    pub fn begin(&self) -> Result<()> {
        self.db.execute_batch("BEGIN").map_err(sql)
    }

    /// Keeps what was written since [`Store::begin`], or takes it back.
    pub fn end(&self, keep: bool) -> Result<()> {
        self.db
            .execute_batch(if keep { "COMMIT" } else { "ROLLBACK" })
            .map_err(sql)
    }

    pub fn chats(&self) -> Result<Vec<Chat>> {
        let mut query = self
            .db
            .prepare_cached("SELECT body FROM chats")
            .map_err(sql)?;
        let rows = query
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(sql)?;
        let mut chats = Vec::new();
        for body in rows {
            if let Ok(chat) = serde_json::from_str(&body.map_err(sql)?) {
                chats.push(chat);
            }
        }
        Ok(chats)
    }

    pub fn chat(&self, id: &str) -> Result<Option<Chat>> {
        let body: Option<String> = self
            .db
            .prepare_cached("SELECT body FROM chats WHERE id = ?1")
            .and_then(|mut query| query.query_row([id], |row| row.get(0)).optional())
            .map_err(sql)?;
        Ok(body.and_then(|body| serde_json::from_str(&body).ok()))
    }

    pub fn put_chat(&self, chat: &Chat) -> Result<()> {
        let body = serde_json::to_string(chat).map_err(|e| failed("A chat cannot be kept", e))?;
        self.db
            .prepare_cached("INSERT OR REPLACE INTO chats (id, body) VALUES (?1, ?2)")
            .and_then(|mut query| query.execute(params![chat.id, body]))
            .map_err(sql)?;
        Ok(())
    }

    pub fn message(&self, chat: &str, id: &str) -> Result<Option<Message>> {
        self.db
            .prepare_cached("SELECT body FROM messages WHERE chat = ?1 AND id = ?2 AND gone = 0")
            .and_then(|mut query| query.query_row([chat, id], message).optional())
            .map(Option::flatten)
            .map_err(sql)
    }

    /// Whether the message was deleted here: history must not bring it back.
    pub fn gone(&self, chat: &str, id: &str) -> Result<bool> {
        self.db
            .prepare_cached("SELECT gone FROM messages WHERE chat = ?1 AND id = ?2")
            .and_then(|mut query| query.query_row([chat, id], |row| row.get(0)).optional())
            .map(Option::unwrap_or_default)
            .map_err(sql)
    }

    /// Finds a message by its id alone (some networks name no chat).
    pub fn anywhere(&self, id: &str) -> Result<Option<Message>> {
        self.db
            .prepare_cached("SELECT body FROM messages WHERE id = ?1 AND gone = 0 LIMIT 1")
            .and_then(|mut query| query.query_row([id], message).optional())
            .map(Option::flatten)
            .map_err(sql)
    }

    pub fn put_message(&self, message: &Message) -> Result<()> {
        let body =
            serde_json::to_string(message).map_err(|e| failed("A message cannot be kept", e))?;
        self.db
            .prepare_cached(
                "INSERT OR REPLACE INTO messages (chat, id, at, outgoing, text, sender, gone, body)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7)",
            )
            .and_then(|mut query| {
                query.execute(params![
                    message.chat,
                    message.id,
                    message.at,
                    message.outgoing,
                    message.text,
                    message.sender,
                    body
                ])
            })
            .map_err(sql)?;
        Ok(())
    }

    /// Takes a row away for good (a temporary one that got its real id).
    pub fn forget_message(&self, chat: &str, id: &str) -> Result<()> {
        self.db
            .prepare_cached("DELETE FROM messages WHERE chat = ?1 AND id = ?2")
            .and_then(|mut query| query.execute([chat, id]))
            .map_err(sql)?;
        Ok(())
    }

    /// Marks messages deleted, keeping only their ids. Answers those that
    /// were there. An id never seen is remembered too: its message may still
    /// come with older history.
    pub fn delete_messages(&self, chat: &str, ids: &[String]) -> Result<Vec<String>> {
        let mut deleted = Vec::new();
        for id in ids {
            if self.message(chat, id)?.is_some() {
                deleted.push(id.clone());
            }
            self.db
                .prepare_cached(
                    "INSERT INTO messages (chat, id, at, outgoing, text, sender, gone, body)
                     VALUES (?1, ?2, 0, 0, '', '', 1, '')
                     ON CONFLICT (chat, id) DO UPDATE SET gone = 1, text = '', body = ''",
                )
                .and_then(|mut query| query.execute([chat, id]))
                .map_err(sql)?;
        }
        Ok(deleted)
    }

    /// Forgets every message of a chat but its id, which stays gone when
    /// older history comes again.
    pub fn clear_chat(&self, chat: &str) -> Result<()> {
        self.db
            .prepare_cached("UPDATE messages SET gone = 1, text = '', body = '' WHERE chat = ?1")
            .and_then(|mut query| query.execute([chat]))
            .map_err(sql)?;
        Ok(())
    }

    /// Every message held of a chat, the newest first.
    pub fn newest_first(&self, chat: &str) -> Result<Vec<Message>> {
        self.list(
            "SELECT body FROM messages WHERE chat = ?1 AND gone = 0 ORDER BY at DESC, id DESC",
            [chat],
        )
    }

    /// Whether this account wrote something in a chat that was deleted here.
    pub fn wrote_and_deleted(&self, chat: &str) -> Result<bool> {
        self.db
            .prepare_cached(
                "SELECT EXISTS(SELECT 1 FROM messages
                 WHERE chat = ?1 AND gone = 1 AND outgoing = 1)",
            )
            .and_then(|mut query| query.query_row([chat], |row| row.get(0)))
            .map_err(sql)
    }

    /// At most `limit` messages older than `before` (all when `None`),
    /// oldest first.
    pub fn page(
        &self,
        chat: &str,
        before: Option<(i64, &str)>,
        limit: usize,
    ) -> Result<Vec<Message>> {
        let (at, id) = before.unwrap_or((i64::MAX, ""));
        let mut messages = self.list(
            "SELECT body FROM messages
             WHERE chat = ?1 AND gone = 0 AND (at, id) < (?2, ?3)
             ORDER BY at DESC, id DESC LIMIT ?4",
            params![chat, at, id, limit as i64],
        )?;
        messages.reverse();
        Ok(messages)
    }

    /// At most `limit` messages newer than `after`, oldest first.
    pub fn page_after(&self, chat: &str, after: (i64, &str), limit: usize) -> Result<Vec<Message>> {
        self.list(
            "SELECT body FROM messages
             WHERE chat = ?1 AND gone = 0 AND (at, id) > (?2, ?3)
             ORDER BY at, id LIMIT ?4",
            params![chat, after.0, after.1, limit as i64],
        )
    }

    pub fn last(&self, chat: &str) -> Result<Option<Message>> {
        Ok(self.page(chat, None, 1)?.pop())
    }

    /// The rows of one album, in order.
    pub fn album(&self, chat: &str, album: &str) -> Result<Vec<Message>> {
        let mut rows = self.list(
            "SELECT body FROM messages
             WHERE chat = ?1 AND gone = 0 AND json_extract(body, '$.album') = ?2",
            params![chat, album],
        )?;
        rows.sort_by_key(|row| (row.id.len(), row.id.clone()));
        Ok(rows)
    }

    /// How many received messages are newer than `read`, an album being one.
    /// Of the grey lines only a missed call waits to be seen.
    pub fn unread(&self, chat: &str, read: i64) -> Result<i32> {
        self.db
            .prepare_cached(
                "SELECT count(*) FROM messages
                 WHERE chat = ?1 AND gone = 0 AND outgoing = 0 AND at > ?2
                   AND coalesce(json_extract(body, '$.album'), id) = id
                   AND coalesce(json_extract(body, '$.service._tag'), 'Call') = 'Call'",
            )
            .and_then(|mut query| query.query_row(params![chat, read], |row| row.get(0)))
            .map_err(sql)
    }

    /// The received messages newer than `read`, oldest first.
    pub fn received_after(&self, chat: &str, read: i64) -> Result<Vec<Message>> {
        self.list(
            "SELECT body FROM messages
             WHERE chat = ?1 AND gone = 0 AND outgoing = 0 AND at > ?2 ORDER BY at, id",
            params![chat, read],
        )
    }

    /// How many received messages newer than `read` mention `me`.
    pub fn mentions(&self, chat: &str, read: i64, me: &str) -> Result<i32> {
        let unread = self.list(
            "SELECT body FROM messages
             WHERE chat = ?1 AND gone = 0 AND outgoing = 0 AND at > ?2
               AND body LIKE '%mentionName%'",
            params![chat, read],
        )?;
        let mine = unread.iter().filter(|message| message.mentions(me));
        Ok(i32::try_from(mine.count()).unwrap_or(i32::MAX))
    }

    /// The newest messages holding `text`, newest first; in one chat, from
    /// one sender, when given.
    pub fn search(
        &self,
        text: &str,
        chat: Option<&str>,
        sender: Option<&str>,
        limit: usize,
    ) -> Result<Vec<Message>> {
        let mut query = self
            .db
            .prepare_cached(
                "SELECT body, text FROM messages
                 WHERE gone = 0 AND (?1 IS NULL OR chat = ?1) AND (?2 IS NULL OR sender = ?2)
                 ORDER BY at DESC, id DESC",
            )
            .map_err(sql)?;
        let mut rows = query.query(params![chat, sender]).map_err(sql)?;
        let mut found = Vec::new();
        while let Some(row) = rows.next().map_err(sql)? {
            let words = row.get_ref(1).map_err(sql)?;
            if words.as_str().is_ok_and(|words| holds(words, text)) {
                found.extend(message(row).map_err(sql)?);
            }
            if found.len() == limit {
                break;
            }
        }
        Ok(found)
    }

    /// Everyone who wrote in a chat.
    pub fn senders(&self, chat: &str) -> Result<Vec<String>> {
        let mut query = self
            .db
            .prepare_cached("SELECT DISTINCT sender FROM messages WHERE chat = ?1 AND gone = 0")
            .map_err(sql)?;
        let rows = query.query_map([chat], |row| row.get(0)).map_err(sql)?;
        rows.collect::<rusqlite::Result<_>>().map_err(sql)
    }

    fn list(&self, query: &str, values: impl rusqlite::Params) -> Result<Vec<Message>> {
        let mut query = self.db.prepare_cached(query).map_err(sql)?;
        let rows = query.query_map(values, message).map_err(sql)?;
        let mut messages = Vec::new();
        for row in rows {
            messages.extend(row.map_err(sql)?);
        }
        Ok(messages)
    }

    /// Messages still marked as being sent from the last run: whether they
    /// went out is not known.
    pub fn unfinished(&self) -> Result<Vec<Message>> {
        let all = self.list(
            "SELECT body FROM messages WHERE gone = 0 AND outgoing = 1 AND id LIKE 'local-%'",
            [],
        )?;
        Ok(all
            .into_iter()
            .filter(|message| message.sending == Some(Sending::Pending))
            .collect())
    }

    pub fn name(&self, person: &str) -> Result<Option<String>> {
        self.db
            .prepare_cached("SELECT name FROM people WHERE id = ?1")
            .and_then(|mut query| query.query_row([person], |row| row.get(0)).optional())
            .map_err(sql)
    }

    pub fn put_name(&self, person: &str, name: &str) -> Result<()> {
        self.db
            .prepare_cached("INSERT OR REPLACE INTO people (id, name) VALUES (?1, ?2)")
            .and_then(|mut query| query.execute([person, name]))
            .map_err(sql)?;
        Ok(())
    }

    /// The number of the file `key` names, made on first sight. A later
    /// `source` (a fresh link to the same file) replaces the earlier one.
    pub fn file(&self, key: &str, name: &str, source: &serde_json::Value) -> Result<i32> {
        self.db
            .prepare_cached(
                "INSERT INTO files (key, name, source) VALUES (?1, ?2, ?3)
                 ON CONFLICT (key) DO UPDATE SET source = excluded.source
                 RETURNING id",
            )
            .and_then(|mut query| {
                query.query_row(params![key, name, source.to_string()], |row| row.get(0))
            })
            .map_err(sql)
    }

    /// The number of the file with this key, if one was named.
    pub fn find_file(&self, key: &str) -> Result<Option<i32>> {
        self.db
            .prepare_cached("SELECT id FROM files WHERE key = ?1")
            .and_then(|mut query| query.query_row([key], |row| row.get(0)).optional())
            .map_err(sql)
    }

    pub fn file_row(&self, id: i32) -> Result<Option<FileRow>> {
        self.db
            .prepare_cached("SELECT name, source FROM files WHERE id = ?1")
            .and_then(|mut query| {
                query
                    .query_row([id], |row| {
                        let source: String = row.get(1)?;
                        Ok(FileRow {
                            name: row.get(0)?,
                            source: serde_json::from_str(&source).unwrap_or_default(),
                        })
                    })
                    .optional()
            })
            .map_err(sql)
    }

    pub fn kept(&self, key: &str) -> Result<Option<String>> {
        self.db
            .prepare_cached("SELECT value FROM kept WHERE key = ?1")
            .and_then(|mut query| query.query_row([key], |row| row.get(0)).optional())
            .map_err(sql)
    }

    pub fn keep(&self, key: &str, value: &str) -> Result<()> {
        self.db
            .prepare_cached("INSERT OR REPLACE INTO kept (key, value) VALUES (?1, ?2)")
            .and_then(|mut query| query.execute([key, value]))
            .map_err(sql)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(store: &Store, id: &str, at: i64, text: &str) {
        store
            .put_message(&Message {
                id: id.into(),
                chat: "c".into(),
                at,
                text: text.into(),
                sender: "ann".into(),
                ..Message::default()
            })
            .expect("kept");
    }

    fn ids(messages: Vec<Message>) -> Vec<String> {
        messages.into_iter().map(|m| m.id).collect()
    }

    #[test]
    fn pages_go_back_in_time_and_lose_nothing_at_equal_times() {
        let store = Store::in_memory();
        for (id, at) in [("a", 1), ("b", 2), ("c", 2), ("d", 3)] {
            put(&store, id, at, id);
        }
        assert_eq!(ids(store.page("c", None, 2).unwrap()), ["c", "d"]);
        assert_eq!(ids(store.page("c", Some((2, "c")), 2).unwrap()), ["a", "b"]);
        assert_eq!(ids(store.page_after("c", (2, "b"), 9).unwrap()), ["c", "d"]);
    }

    #[test]
    fn a_deleted_message_stays_deleted() {
        let store = Store::in_memory();
        put(&store, "a", 1, "secret");
        let ids = ["a".to_owned(), "never seen".to_owned()];
        assert_eq!(store.delete_messages("c", &ids).unwrap(), ["a"]);
        assert!(store.gone("c", "a").unwrap() && store.gone("c", "never seen").unwrap());
        assert!(store.page("c", None, 9).unwrap().is_empty());
        assert!(store.search("secret", None, None, 9).unwrap().is_empty());
    }

    #[test]
    fn search_takes_what_was_typed_literally() {
        let store = Store::in_memory();
        put(&store, "a", 1, "100% sure");
        put(&store, "b", 2, "100 sure");
        put(&store, "c", 3, "Привет");
        assert_eq!(ids(store.search("0%", None, None, 9).unwrap()), ["a"]);
        assert_eq!(ids(store.search("привет", None, None, 9).unwrap()), ["c"]);
        assert_eq!(ids(store.search("", None, None, 2).unwrap()), ["c", "b"]);
        assert_eq!(
            ids(store.search("sure", Some("c"), Some("ann"), 9).unwrap()),
            ["b", "a"]
        );
        assert!(store
            .search("sure", None, Some("bob"), 9)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn a_file_keeps_its_number_when_its_link_changes() {
        let store = Store::in_memory();
        let first = store.file("k", "a.jpg", &1.into()).unwrap();
        assert_eq!(store.file("k", "a.jpg", &2.into()).unwrap(), first);
        assert_eq!(store.file_row(first).unwrap().unwrap().source, 2);
        assert_ne!(store.file("other", "a.jpg", &1.into()).unwrap(), first);
    }
}
