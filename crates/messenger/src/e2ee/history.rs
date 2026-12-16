//! The encrypted chats' messages this device has seen, kept on disk: the
//! server forgets an encrypted message once it is delivered, so what is not
//! written here is gone.
//!
//! `messages.jsonl` is a log, one message a line as it stood when it came or
//! changed; a message's last line counts. It is written anew, one line per
//! message, each time it is opened.

use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::Write;
use std::path::Path;

use crate::types::{ChatId, HistoryCursor, HistoryPage, Message, Reaction};
use crate::Error;

const FILE: &str = "messages.jsonl";

pub struct History {
    chats: HashMap<ChatId, BTreeMap<String, Message>>,
    log: File,
}

impl History {
    /// The messages kept in `dir`. A line cut short (the app ended while
    /// writing it) is skipped.
    pub fn open(dir: &Path) -> Result<Self, Error> {
        let path = dir.join(FILE);
        let io = |e: std::io::Error| Error::Io(format!("{}: {e}", path.display()));
        let text = match std::fs::read(&path) {
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(io(e)),
        };
        let mut chats: HashMap<ChatId, BTreeMap<String, Message>> = HashMap::new();
        for message in text
            .lines()
            .filter_map(|line| serde_json::from_str::<Message>(line).ok())
        {
            chats
                .entry(message.chat_id.clone())
                .or_default()
                .insert(message.id.clone(), message);
        }
        let compact: Vec<u8> = chats
            .values()
            .flat_map(BTreeMap::values)
            .flat_map(line)
            .collect();
        crate::store::write_private(&path, &compact)?;
        let log = std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .map_err(io)?;
        Ok(Self { chats, log })
    }

    fn write(log: &mut File, message: &Message) {
        if let Err(e) = log.write_all(&line(message)) {
            tracing::warn!("could not keep a message: {e}");
        }
    }

    /// Keeps a message.
    pub fn insert(&mut self, message: Message) {
        Self::write(&mut self.log, &message);
        self.chats
            .entry(message.chat_id.clone())
            .or_default()
            .insert(message.id.clone(), message);
    }

    /// Changes a message, when this device has it.
    pub fn change(&mut self, chat: &ChatId, id: &str, change: impl FnOnce(&mut Message)) {
        if let Some(message) = self.chats.get_mut(chat).and_then(|m| m.get_mut(id)) {
            change(message);
            Self::write(&mut self.log, message);
        }
    }

    /// Puts `sender_id`'s reaction on a message in place of their last one;
    /// none takes it back.
    pub fn react(&mut self, chat: &ChatId, id: &str, sender_id: &str, emoji: Option<&str>) {
        self.change(chat, id, |message| {
            message.reactions.retain(|r| r.sender_id != sender_id);
            if let Some(emoji) = emoji.filter(|emoji| !emoji.is_empty()) {
                message.reactions.push(Reaction {
                    emoji: emoji.to_owned(),
                    sender_id: sender_id.to_owned(),
                });
            }
        });
    }

    pub fn get(&self, chat: &ChatId, id: &str) -> Option<&Message> {
        self.chats.get(chat)?.get(id)
    }

    /// Each chat with its newest message.
    pub fn recent(&self) -> Vec<(ChatId, Message)> {
        self.chats
            .iter()
            .filter_map(|(chat, messages)| {
                messages
                    .values()
                    .max_by_key(|m| m.timestamp_ms)
                    .map(|m| (chat.clone(), m.clone()))
            })
            .collect()
    }

    /// A chat's messages older than `before`, newest first.
    pub fn page(&self, chat: &ChatId, before: Option<&HistoryCursor>, limit: usize) -> HistoryPage {
        let mut messages: Vec<&Message> = self
            .chats
            .get(chat)
            .map(|m| m.values().collect())
            .unwrap_or_default();
        messages.sort_by_key(|m| std::cmp::Reverse((m.timestamp_ms, &m.id)));
        HistoryPage {
            messages: messages
                .into_iter()
                .filter(|m| {
                    before.is_none_or(|b| {
                        (m.timestamp_ms, m.id.as_str()) < (b.timestamp_ms, b.message_id.as_str())
                    })
                })
                .take(limit)
                .cloned()
                .collect(),
            before: None,
        }
    }
}

fn line(message: &Message) -> Vec<u8> {
    let mut line = serde_json::to_vec(message).expect("a message serializes");
    line.push(b'\n');
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(id: &str, timestamp_ms: i64) -> Message {
        Message {
            id: id.to_owned(),
            chat_id: ChatId::encrypted_dialog("7"),
            sender_id: "7".to_owned(),
            outgoing: false,
            timestamp_ms,
            text: format!("text {id}"),
            media: Vec::new(),
            reply_to: None,
            reactions: Vec::new(),
            edited: false,
            deleted: false,
            service: false,
        }
    }

    #[test]
    fn messages_outlive_the_client() {
        let dir = std::env::temp_dir().join(format!("crm-chat-history-{}", uuid::Uuid::new_v4()));
        let chat = ChatId::encrypted_dialog("7");
        {
            let mut history = History::open(&dir).expect("opens");
            history.insert(message("a", 1));
            history.insert(message("b", 2));
            history.react(&chat, "a", "9", Some("👍"));
            history.react(&chat, "a", "9", Some("❤"));
            history.change(&chat, "b", |m| m.deleted = true);
        }
        // The app ended in the middle of a line.
        let path = dir.join(FILE);
        let mut log = std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .expect("log");
        log.write_all(b"{\"id\":\"c").expect("writes");
        drop(log);
        let history = History::open(&dir).expect("opens again");
        let page = history.page(&chat, None, 10);
        assert_eq!(
            page.messages
                .iter()
                .map(|m| m.id.as_str())
                .collect::<Vec<_>>(),
            ["b", "a"]
        );
        assert!(page.messages[0].deleted);
        assert_eq!(page.messages[1].reactions.len(), 1);
        assert_eq!(page.messages[1].reactions[0].emoji, "❤");
        let older = history.page(
            &chat,
            Some(&HistoryCursor {
                timestamp_ms: 2,
                message_id: "b".to_owned(),
            }),
            10,
        );
        assert_eq!(older.messages.len(), 1);
        let lines = std::fs::read_to_string(&path).expect("log").lines().count();
        assert_eq!(lines, 2, "one line per message once opened");
        std::fs::remove_dir_all(&dir).expect("cleans up");
    }
}
