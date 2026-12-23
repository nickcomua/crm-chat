//! The texts of the messages this device was given, for networks whose
//! client keeps no messages of its own: `texts.db` in the account's
//! directory, gone with it at logout. Search looks here when the network
//! has no search a client like this one can ask
//! ([`Search::whole`](crate::Search::whole)).
//!
//! Only what can be found by its text is kept: no files, and nothing that
//! was to disappear.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crm_chat_core::{FoundMessage, LiveEvent, Message, Sender};
use rusqlite::{params, Connection};

use crate::{holds, Error, Result};

/// The most a search answers.
pub const FOUND: usize = 100;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS texts (
  chat TEXT NOT NULL, id TEXT NOT NULL, at INTEGER NOT NULL,
  sender TEXT NOT NULL, text TEXT NOT NULL, body TEXT NOT NULL,
  PRIMARY KEY (chat, id));
CREATE INDEX IF NOT EXISTS texts_at ON texts (at);
";

fn sql(error: rusqlite::Error) -> Error {
    Error::new(format!("The kept messages cannot be read: {error}"))
}

/// One account's kept texts. The file is opened when first needed.
#[derive(Debug)]
pub struct KeptTexts {
    path: PathBuf,
    db: Mutex<Option<Connection>>,
}

impl KeptTexts {
    /// Those in an account's directory, which need not be there yet.
    pub fn of(account: &Path) -> Self {
        Self {
            path: account.join("texts.db"),
            db: Mutex::default(),
        }
    }

    fn with<T>(&self, ask: impl FnOnce(&mut Connection) -> rusqlite::Result<T>) -> Result<T> {
        let mut db = self.db.lock().unwrap_or_else(|poison| poison.into_inner());
        if db.is_none() {
            *db = Some(open(&self.path)?);
        }
        let db = db
            .as_mut()
            .ok_or_else(|| Error::new("The kept messages are not open"))?;
        ask(db).map_err(sql)
    }

    /// Keeps the texts of a chat's messages, as the network now gives them.
    pub fn keep<'a>(
        &self,
        chat_id: &str,
        messages: impl IntoIterator<Item = &'a Message>,
    ) -> Result<()> {
        let messages: Vec<&Message> = messages.into_iter().collect();
        if messages.is_empty() {
            return Ok(());
        }
        self.with(|db| {
            let all = db.transaction()?;
            for message in messages {
                put(&all, chat_id, message)?;
            }
            all.commit()
        })
    }

    /// Keeps the texts of a page of a chat's history, whole as the network
    /// gives it, oldest first: a kept one it no longer has within that page
    /// was deleted while this device was not told.
    pub fn keep_page(&self, chat_id: &str, page: &[Message]) -> Result<()> {
        let mut sent = page.iter().filter(|message| message.sending.is_none());
        let Some(first) = sent.next() else {
            return Ok(());
        };
        let last = sent.next_back().unwrap_or(first);
        let within: Vec<String> = self.with(|db| {
            db.prepare_cached("SELECT id FROM texts WHERE chat = ?1 AND at > ?2 AND at < ?3")?
                .query_map(params![chat_id, first.date, last.date], |row| row.get(0))?
                .collect()
        })?;
        let gone: Vec<String> = within
            .into_iter()
            .filter(|id| !page.iter().any(|message| message.id == *id))
            .collect();
        self.forget(chat_id, &gone)?;
        self.keep(chat_id, page)
    }

    /// Follows what happened to the messages since.
    pub fn apply<'a>(&self, events: impl IntoIterator<Item = &'a LiveEvent>) -> Result<()> {
        for event in events {
            match event {
                LiveEvent::Message { chat_id, message } => self.keep(chat_id, [message])?,
                LiveEvent::Sent {
                    chat_id,
                    old_id,
                    message,
                } => {
                    if *old_id != message.id {
                        self.forget(chat_id, std::slice::from_ref(old_id))?;
                    }
                    self.keep(chat_id, [message])?;
                }
                LiveEvent::Edited {
                    chat_id,
                    message_id,
                    text,
                    entities,
                    ..
                } => {
                    let Some(mut message) = self.message(chat_id, message_id)? else {
                        continue;
                    };
                    message.text.clone_from(text);
                    message.entities.clone_from(entities);
                    self.keep(chat_id, [&message])?;
                }
                LiveEvent::Deleted {
                    chat_id,
                    message_ids,
                    ..
                } => self.forget(chat_id, message_ids)?,
                _ => {}
            }
        }
        Ok(())
    }

    fn message(&self, chat_id: &str, id: &str) -> Result<Option<Message>> {
        self.with(|db| {
            db.prepare_cached("SELECT body FROM texts WHERE chat = ?1 AND id = ?2")?
                .query_map([chat_id, id], |row| row.get::<_, String>(0))?
                .next()
                .transpose()
        })
        .map(|body| body.and_then(|body| serde_json::from_str(&body).ok()))
    }

    fn forget(&self, chat_id: &str, ids: &[String]) -> Result<()> {
        self.with(|db| {
            for id in ids {
                db.prepare_cached("DELETE FROM texts WHERE chat = ?1 AND id = ?2")?
                    .execute([chat_id, id.as_str()])?;
            }
            Ok(())
        })
    }

    /// Forgets a chat that was deleted.
    pub fn forget_chat(&self, chat_id: &str) -> Result<()> {
        self.with(|db| {
            db.execute("DELETE FROM texts WHERE chat = ?1", [chat_id])
                .map(drop)
        })
    }

    /// The newest messages holding `text`, newest first; in one chat, from
    /// one sender (a [`Sender::id`]), when given. Without a text only a
    /// sender's messages are looked for.
    pub fn search(
        &self,
        text: &str,
        chat_id: Option<&str>,
        sender: Option<&str>,
    ) -> Result<Vec<FoundMessage>> {
        if text.trim().is_empty() && sender.is_none() {
            return Ok(Vec::new());
        }
        self.with(|db| {
            let mut query = db.prepare_cached(
                "SELECT chat, text, body FROM texts
                 WHERE (?1 IS NULL OR chat = ?1) AND (?2 IS NULL OR sender = ?2)
                 ORDER BY at DESC, rowid DESC",
            )?;
            let mut rows = query.query(params![chat_id, sender])?;
            let mut found = Vec::new();
            while let Some(row) = rows.next()? {
                if !holds(row.get_ref(1)?.as_str()?, text) {
                    continue;
                }
                if let Ok(message) = serde_json::from_str(row.get_ref(2)?.as_str()?) {
                    found.push(FoundMessage {
                        chat_id: row.get(0)?,
                        message,
                    });
                }
                if found.len() == FOUND {
                    break;
                }
            }
            Ok(found)
        })
    }

    /// Who wrote in a chat and has `query` in their name.
    pub fn senders(&self, chat_id: &str, query: &str) -> Result<Vec<Sender>> {
        let mut senders: Vec<Sender> = Vec::new();
        self.with(|db| {
            let mut texts =
                db.prepare_cached("SELECT body FROM texts WHERE chat = ?1 ORDER BY at DESC")?;
            let mut rows = texts.query([chat_id])?;
            while let Some(row) = rows.next()? {
                let message = serde_json::from_str::<Message>(row.get_ref(0)?.as_str()?);
                let Some(sender) = message.ok().and_then(|message| message.sender) else {
                    continue;
                };
                // The newest name counts.
                if !senders.iter().any(|known| known.id == sender.id) {
                    senders.push(sender);
                }
            }
            Ok(())
        })?;
        senders.retain(|sender| !sender.name.is_empty() && holds(&sender.name, query));
        Ok(senders)
    }
}

fn open(path: &Path) -> Result<Connection> {
    // Made here first: only this account's user reads it, and SQLite gives
    // its other files the same rights.
    let mut options = std::fs::OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
        .open(path)
        .map_err(|error| Error::new(format!("The kept messages cannot be opened: {error}")))?;
    let db = Connection::open(path).map_err(sql)?;
    db.pragma_update(None, "journal_mode", "WAL").map_err(sql)?;
    db.pragma_update(None, "synchronous", "NORMAL")
        .map_err(sql)?;
    db.execute_batch(SCHEMA).map_err(sql)?;
    Ok(db)
}

fn put(db: &Connection, chat_id: &str, message: &Message) -> rusqlite::Result<()> {
    // One on its way has no id of the network's yet.
    if message.sending.is_some() {
        return Ok(());
    }
    let passing = message.expires.is_some() || message.expired || message.deleted;
    if passing || message.text.trim().is_empty() {
        return db
            .prepare_cached("DELETE FROM texts WHERE chat = ?1 AND id = ?2")?
            .execute([chat_id, &message.id])
            .map(drop);
    }
    let body = serde_json::to_string(&Message {
        // A file's number does not outlive the run.
        media: None,
        link_media: None,
        ..message.clone()
    })
    .map_err(|error| rusqlite::Error::ToSqlConversionFailure(error.into()))?;
    let sender = message.sender.as_ref().map_or("", |sender| &sender.id);
    db.prepare_cached(
        "INSERT INTO texts (chat, id, at, sender, text, body) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT (chat, id) DO UPDATE
         SET at = ?3, sender = ?4, text = ?5, body = ?6",
    )?
    .execute(params![
        chat_id,
        message.id,
        message.date,
        sender,
        message.text,
        body
    ])
    .map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(id: &str, date: i32, text: &str, sender: &str) -> Message {
        Message {
            id: id.into(),
            date,
            text: text.into(),
            sender: Some(Sender {
                id: format!("user:{sender}"),
                name: sender.into(),
            }),
            ..Message::default()
        }
    }

    fn kept(name: &str) -> (PathBuf, KeptTexts) {
        let dir = std::env::temp_dir().join(format!("kept-texts-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let texts = KeptTexts::of(&dir);
        (dir, texts)
    }

    fn ids(found: &[FoundMessage]) -> Vec<&str> {
        found
            .iter()
            .map(|found| found.message.id.as_str())
            .collect()
    }

    #[test]
    fn a_text_is_found_whatever_its_case_newest_first() {
        let (dir, texts) = kept("case");
        texts
            .keep(
                "a:1",
                &[
                    line("1", 10, "Привет, Аня", "Ann"),
                    line("2", 20, "100% ПРИВЕТ", "Bob"),
                    line("3", 30, "bye", "Bob"),
                ],
            )
            .unwrap();
        texts.keep("a:2", &[line("9", 15, "привет", "Cy")]).unwrap();
        assert_eq!(
            ids(&texts.search(" привет", None, None).unwrap()),
            ["2", "9", "1"]
        );
        assert_eq!(ids(&texts.search("0%", None, None).unwrap()), ["2"]);
        let bob = texts.search("", Some("a:1"), Some("user:Bob")).unwrap();
        assert_eq!(ids(&bob), ["3", "2"]);
        assert!(texts.search(" ", Some("a:1"), None).unwrap().is_empty());
        // Read again, the second is gone from the chat.
        let page = [
            line("1", 10, "Привет, Аня", "Ann"),
            line("3", 30, "bye", "Bob"),
        ];
        texts.keep_page("a:1", &page).unwrap();
        assert!(texts.search("0%", None, None).unwrap().is_empty());
        let named = texts.senders("a:1", "bo").unwrap();
        assert_eq!(named.len(), 1);
        assert_eq!(named[0].id, "user:Bob");
        // The next run finds them too.
        let again = KeptTexts::of(&dir);
        assert_eq!(ids(&again.search("bye", None, None).unwrap()), ["3"]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn it_follows_edits_deletions_and_new_ids() {
        let (dir, texts) = kept("follow");
        let chat_id = String::from("a:1");
        texts
            .apply(&[
                LiveEvent::Message {
                    chat_id: chat_id.clone(),
                    message: line("1", 1, "first", "Ann"),
                },
                LiveEvent::Sent {
                    chat_id: chat_id.clone(),
                    old_id: "local".into(),
                    message: line("2", 2, "second", "Ann"),
                },
                LiveEvent::Edited {
                    chat_id: chat_id.clone(),
                    message_id: "1".into(),
                    text: "changed".into(),
                    entities: Vec::new(),
                    media: None,
                    poll: None,
                    link_preview: None,
                },
                LiveEvent::Deleted {
                    chat_id: chat_id.clone(),
                    message_ids: vec!["2".into()],
                    kept: Vec::new(),
                    expired: Vec::new(),
                },
            ])
            .unwrap();
        assert!(texts.search("first", None, None).unwrap().is_empty());
        assert!(texts.search("second", None, None).unwrap().is_empty());
        assert_eq!(ids(&texts.search("change", None, None).unwrap()), ["1"]);
        texts.forget_chat(&chat_id).unwrap();
        assert!(texts.search("change", None, None).unwrap().is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn what_disappears_or_is_on_its_way_is_not_kept() {
        let (dir, texts) = kept("passing");
        let passing = Message {
            expires: Some(99),
            ..line("1", 1, "secret", "Ann")
        };
        let going = Message {
            sending: Some(crm_chat_core::Sending::Pending),
            ..line("2", 2, "secret", "Ann")
        };
        texts.keep("a:1", &[passing, going]).unwrap();
        assert!(texts.search("secret", None, None).unwrap().is_empty());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dir.join("texts.db"))
                .unwrap()
                .permissions();
            assert_eq!(mode.mode() & 0o077, 0);
        }
        std::fs::remove_dir_all(&dir).unwrap();
        // Nothing is made where the account's directory is gone.
        let line = line("1", 1, "x", "Ann");
        assert!(KeptTexts::of(&dir).keep("a:1", &[line]).is_err());
        assert!(!dir.exists());
    }
}
