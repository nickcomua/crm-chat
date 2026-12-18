//! The encrypted chats' messages this device has seen, kept on disk: the
//! server forgets an encrypted message once it is delivered, so what is not
//! written here is gone.
//!
//! `messages.jsonl` is a log, one message a line as it stood when it came or
//! changed; a message's last line counts. It is written anew, one line per
//! message, each time it is opened. Lines of another kind say how far back a
//! chat was restored from the backup (`src/backup/`).

use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::Write;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::types::{ChatId, HistoryCursor, HistoryPage, Message, Reaction};
use crate::Error;

const FILE: &str = "messages.jsonl";

/// How far back a chat was restored from the backup.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reach {
    /// The messages before this time (ms) are still to come; none were
    /// asked for yet when there is none.
    pub before_ms: Option<i64>,
    /// The backup has nothing older.
    pub done: bool,
}

/// [`Reach`] as a line of the log. It counts for one device of the backup:
/// after another restore the chats are read anew.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct ReachLine {
    restored_chat: ChatId,
    device: String,
    reach: Reach,
}

pub struct History {
    chats: HashMap<ChatId, BTreeMap<String, Message>>,
    reaches: HashMap<ChatId, ReachLine>,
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
        let mut reaches = HashMap::new();
        for text in text.lines() {
            if let Ok(message) = serde_json::from_str::<Message>(text) {
                chats
                    .entry(message.chat_id.clone())
                    .or_default()
                    .insert(message.id.clone(), message);
            } else if let Ok(reach) = serde_json::from_str::<ReachLine>(text) {
                reaches.insert(reach.restored_chat.clone(), reach);
            }
        }
        let messages = chats.values().flat_map(BTreeMap::values).flat_map(line);
        let compact: Vec<u8> = messages.chain(reaches.values().flat_map(line)).collect();
        crate::store::write_private(&path, &compact)?;
        let log = std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .map_err(io)?;
        Ok(Self {
            chats,
            reaches,
            log,
        })
    }

    fn write(log: &mut File, entry: &impl Serialize) {
        if let Err(e) = log.write_all(&line(entry)) {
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

    /// How far back `device` of the backup has restored a chat.
    pub fn reach(&self, chat: &ChatId, device: &str) -> Reach {
        self.reaches
            .get(chat)
            .filter(|line| line.device == device)
            .map(|line| line.reach)
            .unwrap_or_default()
    }

    /// Adds restored messages, and how far back they now reach. What this
    /// device already has of a message stays; the restored one only adds
    /// what happened to it later.
    pub fn restore(&mut self, chat: &ChatId, device: &str, messages: Vec<Message>, reach: Reach) {
        for message in messages {
            self.restore_one(chat, message);
        }
        let line = ReachLine {
            restored_chat: chat.clone(),
            device: device.to_owned(),
            reach,
        };
        Self::write(&mut self.log, &line);
        self.reaches.insert(chat.clone(), line);
    }

    fn restore_one(&mut self, chat: &ChatId, restored: Message) {
        match self.get(chat, &restored.id) {
            // An unsent message is not brought back, not even its place.
            None if restored.deleted => {}
            None => self.insert(restored),
            Some(local) if local.unreadable => {
                if !restored.unreadable && !restored.deleted {
                    self.insert(restored);
                }
            }
            Some(_) if restored.unreadable => {}
            Some(local) => {
                let mut merged = local.clone();
                merged.deleted |= restored.deleted;
                if restored.edited && !merged.edited {
                    merged.text = restored.text;
                    merged.edited = true;
                }
                if merged.reactions.is_empty() {
                    merged.reactions = restored.reactions;
                }
                if merged != *local {
                    self.insert(merged);
                }
            }
        }
    }

    /// When a chat's oldest message here was sent.
    pub fn oldest_ms(&self, chat: &ChatId) -> Option<i64> {
        self.chats
            .get(chat)?
            .values()
            .map(|message| message.timestamp_ms)
            .min()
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
                .map(|message| self.with_quote(message))
                .collect(),
            before: None,
        }
    }

    /// The message, with the text it answers when that came only later.
    fn with_quote(&self, message: &Message) -> Message {
        let mut message = message.clone();
        if let Some(reply) = message.reply_to.as_mut().filter(|r| r.text.is_none()) {
            let quoted = self.get(&message.chat_id, &reply.message_id);
            if let Some(quoted) = quoted.filter(|quoted| !quoted.unreadable) {
                reply.text = Some(quoted.text.clone()).filter(|text| !text.is_empty());
                reply.sender_id.get_or_insert_with(|| quoted.sender_id.clone());
            }
        }
        message
    }
}

fn line(entry: &impl Serialize) -> Vec<u8> {
    let mut line = serde_json::to_vec(entry).expect("a message serializes");
    line.push(b'\n');
    line
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::ReplyTo;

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
            unreadable: false,
        }
    }

    #[test]
    fn restored_messages_join_what_is_here() {
        let dir = std::env::temp_dir().join(format!("crm-chat-history-{}", uuid::Uuid::new_v4()));
        let chat = ChatId::encrypted_dialog("7");
        let reaction = |emoji: &str| Reaction {
            emoji: emoji.to_owned(),
            sender_id: "9".to_owned(),
        };
        let reach = Reach {
            before_ms: Some(5),
            done: false,
        };
        {
            let mut history = History::open(&dir).expect("opens");
            history.insert(message("b", 20));
            history.insert(message("c", 30));
            history.react(&chat, "c", "9", Some("👍"));
            history.insert(Message {
                unreadable: true,
                ..message("d", 40)
            });
            let restored = vec![
                Message {
                    reply_to: Some(ReplyTo {
                        message_id: "a".to_owned(),
                        sender_id: None,
                        text: None,
                    }),
                    ..message("e", 11)
                },
                message("a", 10),
                // Edited and reacted to since it came here.
                Message {
                    text: "edited".to_owned(),
                    edited: true,
                    reactions: vec![reaction("❤")],
                    ..message("b", 21)
                },
                // Unsent since; the reaction here is the newer.
                Message {
                    text: String::new(),
                    deleted: true,
                    reactions: vec![reaction("❤")],
                    ..message("c", 30)
                },
                // Read now, and not again unreadable.
                message("d", 40),
                Message {
                    unreadable: true,
                    ..message("b", 20)
                },
                Message {
                    deleted: true,
                    ..message("gone", 12)
                },
            ];
            history.restore(&chat, "device", restored.clone(), reach);
            history.restore(&chat, "device", restored, reach);
        }
        let mut history = History::open(&dir).expect("opens again");
        assert_eq!(history.reach(&chat, "device"), reach);
        assert_eq!(history.reach(&chat, "another"), Reach::default());
        assert_eq!(history.oldest_ms(&chat), Some(10));
        let page = history.page(&chat, None, 10).messages;
        let ids: Vec<&str> = page.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["d", "c", "b", "e", "a"], "once each, newest first");
        assert!(page.iter().all(|m| !m.unreadable));
        assert_eq!((page[1].text.as_str(), page[1].deleted), ("text c", true));
        assert_eq!(page[1].reactions, [reaction("👍")]);
        assert_eq!((page[2].text.as_str(), page[2].timestamp_ms), ("edited", 20));
        assert_eq!(page[2].reactions, [reaction("❤")]);
        let quoted = page[3].reply_to.as_ref().expect("a reply");
        assert_eq!(quoted.text.as_deref(), Some("text a"));
        assert_eq!(quoted.sender_id.as_deref(), Some("7"));
        // A later reach replaces the first.
        let done = Reach {
            before_ms: Some(1),
            done: true,
        };
        history.restore(&chat, "device", Vec::new(), done);
        drop(history);
        let history = History::open(&dir).expect("opens again");
        assert_eq!(history.reach(&chat, "device"), done);
        std::fs::remove_dir_all(&dir).expect("cleans up");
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
