//! The encrypted chats' messages this device has seen, kept on disk: the
//! server forgets an encrypted message once it is delivered, so what is not
//! written here is gone.
//!
//! `messages.jsonl` is a log, one message a line as it stood when it came or
//! changed; a message's last line counts. It is written anew, one line per
//! message, each time it is opened. Lines of another kind say how far back a
//! chat was restored from the backup (`src/backup/`), and up to where the
//! person has read each chat (`{"read_chat": …, "until_ms": …}`): the
//! encrypted chats' unread counts, which the server does not keep.
//!
//! A chat's read mark moves forward only: when the person marks messages
//! read here, when they send (from here or another of their devices), and
//! when another of their devices says it read the chat. The unread messages
//! are those from others, not deleted and not service lines, after the mark.
//! A log from before there were marks (no `{"read_marks": …}` line) gives
//! every chat a mark at its newest message on opening, so old messages do
//! not turn unread.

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

/// Up to where the person has read a chat, as a line of the log: the
/// messages sent until `until_ms`; of those sent at that very millisecond
/// (times are often whole seconds) only the ones in `at`, which were here
/// when the mark was put.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct ReadLine {
    read_chat: ChatId,
    until_ms: i64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    at: Vec<String>,
}

impl ReadLine {
    /// Whether the person has read `message`.
    fn covers(&self, message: &Message) -> bool {
        message.timestamp_ms < self.until_ms
            || (message.timestamp_ms == self.until_ms && self.at.contains(&message.id))
    }
}

/// A chat the person deleted, as a line of the log: what came before is
/// gone from this device; what comes after it is a new start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct ForgetLine {
    forgotten_chat: ChatId,
}

/// Says the log keeps read marks, so that a chat without one was never read
/// (rather than kept from before there were marks).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct MarksLine {
    read_marks: u8,
}

/// The read marks' version in [`MarksLine`].
const READ_MARKS: u8 = 1;

/// An encrypted chat for the chat list: its newest message here, and how
/// many messages the person has not read ([`History::unread`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Recent {
    pub chat: ChatId,
    pub last: Message,
    pub unread: i64,
}

pub struct History {
    chats: HashMap<ChatId, BTreeMap<String, Message>>,
    reaches: HashMap<ChatId, ReachLine>,
    reads: HashMap<ChatId, ReadLine>,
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
        let mut reads = HashMap::new();
        let mut marked = false;
        for text in text.lines() {
            if let Ok(message) = serde_json::from_str::<Message>(text) {
                chats
                    .entry(message.chat_id.clone())
                    .or_default()
                    .insert(message.id.clone(), message);
            } else if let Ok(reach) = serde_json::from_str::<ReachLine>(text) {
                reaches.insert(reach.restored_chat.clone(), reach);
            } else if let Ok(read) = serde_json::from_str::<ReadLine>(text) {
                reads.insert(read.read_chat.clone(), read);
            } else if let Ok(forget) = serde_json::from_str::<ForgetLine>(text) {
                chats.remove(&forget.forgotten_chat);
                reaches.remove(&forget.forgotten_chat);
                reads.remove(&forget.forgotten_chat);
            } else if serde_json::from_str::<MarksLine>(text).is_ok() {
                marked = true;
            }
        }
        if !marked {
            // Kept before there were marks: what is here counts as read.
            for (chat, messages) in &chats {
                if let Some(until_ms) = messages.values().map(|m| m.timestamp_ms).max() {
                    reads.insert(chat.clone(), mark_at(chat, messages, until_ms, None));
                }
            }
        }
        let messages = chats.values().flat_map(BTreeMap::values).flat_map(line);
        let compact: Vec<u8> = messages
            .chain(reaches.values().flat_map(line))
            .chain(reads.values().flat_map(line))
            .chain(line(&MarksLine {
                read_marks: READ_MARKS,
            }))
            .collect();
        crate::store::write_private(&path, &compact)?;
        let log = std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .map_err(io)?;
        Ok(Self {
            chats,
            reaches,
            reads,
            log,
        })
    }

    fn write(log: &mut File, entry: &impl Serialize) {
        if let Err(e) = log.write_all(&line(entry)) {
            tracing::warn!("could not keep a message: {e}");
        }
    }

    /// Keeps a message. One the person sent (here or on another of their
    /// devices) says they have read the chat up to it.
    pub fn insert(&mut self, message: Message) {
        Self::write(&mut self.log, &message);
        let (chat, timestamp_ms, outgoing) = (
            message.chat_id.clone(),
            message.timestamp_ms,
            message.outgoing,
        );
        self.chats
            .entry(chat.clone())
            .or_default()
            .insert(message.id.clone(), message);
        if outgoing {
            self.read_until(&chat, timestamp_ms);
        }
    }

    /// The person has read a chat up to the newest of these messages (of
    /// those this device has). Answers whether its mark moved.
    pub fn read_up_to(&mut self, chat: &ChatId, ids: &[String]) -> bool {
        let newest = self.chats.get(chat).and_then(|messages| {
            ids.iter()
                .filter_map(|id| messages.get(id))
                .map(|m| m.timestamp_ms)
                .max()
        });
        newest.is_some_and(|until_ms| self.read_until(chat, until_ms))
    }

    /// Moves a chat's read mark to `until_ms`, with every message here sent
    /// at that time, unless it is as far already. Answers whether it moved.
    fn read_until(&mut self, chat: &ChatId, until_ms: i64) -> bool {
        let Some(messages) = self.chats.get(chat) else {
            return false;
        };
        let old = self.reads.get(chat);
        if old.is_some_and(|old| old.until_ms > until_ms) {
            return false;
        }
        let mark = mark_at(chat, messages, until_ms, old);
        if old == Some(&mark) {
            return false;
        }
        Self::write(&mut self.log, &mark);
        self.reads.insert(chat.clone(), mark);
        true
    }

    /// The chat a message is in, when this device has it.
    pub fn chat_of(&self, id: &str) -> Option<ChatId> {
        self.chats
            .iter()
            .find(|(_, messages)| messages.contains_key(id))
            .map(|(chat, _)| chat.clone())
    }

    /// How many messages from others the person has not read in a chat:
    /// those after its read mark, not deleted and not service lines. A chat
    /// without a mark was never read.
    pub fn unread(&self, chat: &ChatId) -> i64 {
        let mark = self.reads.get(chat);
        let unread = self
            .chats
            .get(chat)
            .into_iter()
            .flat_map(BTreeMap::values)
            .filter(|m| !m.outgoing && !m.deleted && !m.service)
            .filter(|m| !mark.is_some_and(|mark| mark.covers(m)))
            .count();
        i64::try_from(unread).unwrap_or(i64::MAX)
    }

    /// Forgets a chat the person deleted: its messages, its read mark and
    /// how far it was restored.
    pub fn forget(&mut self, chat: &ChatId) {
        Self::write(
            &mut self.log,
            &ForgetLine {
                forgotten_chat: chat.clone(),
            },
        );
        self.chats.remove(chat);
        self.reaches.remove(chat);
        self.reads.remove(chat);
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
    ///
    /// A chat this device had no read mark for is read up to the newest
    /// message the backup brought: as far as anyone can tell, it was read
    /// on the devices it came from.
    pub fn restore(&mut self, chat: &ChatId, device: &str, messages: Vec<Message>, reach: Reach) {
        let unmarked = !self.reads.contains_key(chat);
        let mut newest = None;
        for message in messages {
            let timestamp_ms = message.timestamp_ms;
            if self.restore_one(chat, message) {
                newest = newest.max(Some(timestamp_ms));
            }
        }
        if let Some(until_ms) = newest.filter(|_| unmarked) {
            self.read_until(chat, until_ms);
        }
        let line = ReachLine {
            restored_chat: chat.clone(),
            device: device.to_owned(),
            reach,
        };
        Self::write(&mut self.log, &line);
        self.reaches.insert(chat.clone(), line);
    }

    /// Answers whether the message is new here.
    fn restore_one(&mut self, chat: &ChatId, restored: Message) -> bool {
        match self.get(chat, &restored.id) {
            // An unsent message is not brought back, not even its place.
            None if restored.deleted => {}
            None => {
                self.insert(restored);
                return true;
            }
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
        false
    }

    /// When a chat's oldest message here was sent.
    pub fn oldest_ms(&self, chat: &ChatId) -> Option<i64> {
        self.chats
            .get(chat)?
            .values()
            .map(|message| message.timestamp_ms)
            .min()
    }

    /// Each chat with its newest message and how many are unread.
    pub fn recent(&self) -> Vec<Recent> {
        self.chats
            .iter()
            .filter_map(|(chat, messages)| {
                messages
                    .values()
                    // What this account unsent is gone.
                    .filter(|m| !(m.outgoing && m.deleted))
                    .max_by_key(|m| m.timestamp_ms)
                    .map(|m| Recent {
                        chat: chat.clone(),
                        last: m.clone(),
                        unread: self.unread(chat),
                    })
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

    /// The newest messages holding `text`, newest first; in one chat, from
    /// one person, when given.
    pub fn holding(
        &self,
        text: &str,
        chat: Option<&ChatId>,
        sender: Option<&str>,
        limit: usize,
    ) -> Vec<Message> {
        let mut found: Vec<&Message> = self
            .chats
            .iter()
            .filter(|(id, _)| chat.is_none_or(|chat| chat == *id))
            .flat_map(|(_, messages)| messages.values())
            .filter(|m| !m.deleted && !m.service && !m.unreadable && !m.text.is_empty())
            .filter(|m| sender.is_none_or(|sender| m.sender_id == sender))
            .filter(|m| crm_chat_network::holds(&m.text, text))
            .collect();
        found.sort_by_key(|m| std::cmp::Reverse((m.timestamp_ms, &m.id)));
        found.truncate(limit);
        found.into_iter().map(|m| self.with_quote(m)).collect()
    }

    /// Everyone who wrote in a chat.
    pub fn writers(&self, chat: &ChatId) -> std::collections::BTreeSet<String> {
        let messages = self.chats.get(chat).into_iter().flat_map(BTreeMap::values);
        messages
            .filter(|m| !m.sender_id.is_empty())
            .map(|m| m.sender_id.clone())
            .collect()
    }

    /// The message, with the text it answers when that came only later.
    fn with_quote(&self, message: &Message) -> Message {
        let mut message = message.clone();
        if let Some(reply) = message.reply_to.as_mut().filter(|r| r.text.is_none()) {
            let quoted = self.get(&message.chat_id, &reply.message_id);
            if let Some(quoted) = quoted.filter(|quoted| !quoted.unreadable) {
                reply.text = Some(quoted.text.clone()).filter(|text| !text.is_empty());
                reply
                    .sender_id
                    .get_or_insert_with(|| quoted.sender_id.clone());
            }
        }
        message
    }
}

/// A read mark at `until_ms` with the messages here sent then, and those an
/// `old` mark at the same time already had.
fn mark_at(
    chat: &ChatId,
    messages: &BTreeMap<String, Message>,
    until_ms: i64,
    old: Option<&ReadLine>,
) -> ReadLine {
    let mut at: Vec<String> = messages
        .values()
        .filter(|m| m.timestamp_ms == until_ms)
        .map(|m| m.id.clone())
        .collect();
    if let Some(old) = old.filter(|old| old.until_ms == until_ms) {
        at.extend(old.at.iter().cloned());
    }
    at.sort();
    at.dedup();
    ReadLine {
        read_chat: chat.clone(),
        until_ms,
        at,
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
            shared: false,
            location: None,
            contacts: Vec::new(),
        }
    }

    #[test]
    fn a_text_is_found_whatever_its_case_newest_first() {
        let dir = temp();
        let mut history = History::open(&dir).unwrap();
        for (id, at, text) in [("a", 1, "Кава о 9"), ("b", 2, "чай"), ("c", 3, "КАВА?")]
        {
            history.insert(Message {
                text: text.into(),
                ..message(id, at)
            });
        }
        let chat = message("a", 1).chat_id;
        let found = |text: &str, chat: Option<&ChatId>, sender: Option<&str>| {
            let found = history.holding(text, chat, sender, 9);
            found.into_iter().map(|m| m.id).collect::<Vec<_>>()
        };
        assert_eq!(found("кава", None, None), ["c", "a"]);
        assert_eq!(found("кава", Some(&chat), Some("nobody")).len(), 0);
        let sender = history.writers(&chat).into_iter().next().unwrap();
        assert_eq!(found("", Some(&chat), Some(&sender)), ["c", "b", "a"]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_deleted_chat_is_gone_and_what_came_after_stays() {
        let dir = std::env::temp_dir().join(format!("crm-chat-history-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let chat = ChatId::encrypted_dialog("7");
        let mut history = History::open(&dir).unwrap();
        history.insert(message("a", 1_000));
        history.forget(&chat);
        assert!(history.recent().is_empty());
        history.insert(message("b", 2_000));
        drop(history);
        let history = History::open(&dir).unwrap();
        let ids: Vec<String> = history
            .page(&chat, None, 10)
            .messages
            .into_iter()
            .map(|m| m.id)
            .collect();
        assert_eq!(ids, ["b"]);
        assert_eq!(history.unread(&chat), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn restored_messages_join_what_is_here() {
        let dir = temp();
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
                shared: false,
                location: None,
                contacts: Vec::new(),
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
                    shared: false,
                    location: None,
                    contacts: Vec::new(),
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
        assert_eq!(
            (page[2].text.as_str(), page[2].timestamp_ms),
            ("edited", 20)
        );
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
        let dir = temp();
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
        assert_eq!(lines, 3, "one line per message once opened, and the marks");
        std::fs::remove_dir_all(&dir).expect("cleans up");
    }

    fn temp() -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("crm-chat-history-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("a folder");
        dir
    }

    fn mine(id: &str, timestamp_ms: i64) -> Message {
        Message {
            sender_id: "1".to_owned(),
            outgoing: true,
            ..message(id, timestamp_ms)
        }
    }

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|id| (*id).to_owned()).collect()
    }

    #[test]
    fn unread_is_what_came_from_others_after_the_mark() {
        let dir = temp();
        let chat = ChatId::encrypted_dialog("7");
        let mut history = History::open(&dir).expect("opens");
        // Never read: everything from the other person counts.
        history.insert(message("a", 1000));
        history.insert(message("b", 2000));
        assert_eq!(history.unread(&chat), 2);
        // Deleted and service lines do not.
        history.insert(Message {
            deleted: true,
            ..message("c", 3000)
        });
        history.insert(Message {
            service: true,
            ..message("d", 3000)
        });
        assert_eq!(history.unread(&chat), 2);
        assert_eq!(history.unread(&ChatId::encrypted_dialog("8")), 0);
        let recent = history.recent();
        assert_eq!(recent.len(), 1);
        assert_eq!(
            (recent[0].chat.clone(), recent[0].unread),
            (chat.clone(), 2)
        );
        assert_eq!(history.chat_of("b"), Some(chat));
        assert_eq!(history.chat_of("nowhere"), None);
        std::fs::remove_dir_all(&dir).expect("cleans up");
    }

    #[test]
    fn marking_read_moves_the_mark_to_the_newest_of_the_messages() {
        let dir = temp();
        let chat = ChatId::encrypted_dialog("7");
        let mut history = History::open(&dir).expect("opens");
        for (id, at) in [("a", 1000), ("b", 2000), ("c", 3000)] {
            history.insert(message(id, at));
        }
        assert!(history.read_up_to(&chat, &ids(&["a", "b"])));
        assert_eq!(history.unread(&chat), 1);
        // Never back, and unknown messages say nothing.
        assert!(!history.read_up_to(&chat, &ids(&["a"])));
        assert!(!history.read_up_to(&chat, &ids(&["unknown"])));
        assert!(!history.read_up_to(&ChatId::encrypted_dialog("8"), &ids(&["c"])));
        assert_eq!(history.unread(&chat), 1);
        // One that came in the same second as the newest read is not read.
        history.insert(message("b2", 2000));
        assert_eq!(history.unread(&chat), 2);
        assert!(history.read_up_to(&chat, &ids(&["b2"])));
        assert_eq!(history.unread(&chat), 1);
        assert!(history.read_up_to(&chat, &ids(&["c"])));
        assert_eq!(history.unread(&chat), 0);
        // The mark is kept.
        history.insert(message("d", 4000));
        drop(history);
        let history = History::open(&dir).expect("opens again");
        assert_eq!(history.unread(&chat), 1);
        std::fs::remove_dir_all(&dir).expect("cleans up");
    }

    #[test]
    fn sending_reads_the_chat() {
        let dir = temp();
        let chat = ChatId::encrypted_dialog("7");
        let mut history = History::open(&dir).expect("opens");
        history.insert(message("a", 1000));
        history.insert(message("b", 2000));
        // Sent from here or from another of the person's devices alike.
        history.insert(mine("mine", 2000));
        assert_eq!(history.unread(&chat), 0);
        history.insert(message("c", 3000));
        assert_eq!(history.unread(&chat), 1);
        // A message of theirs older than the person's answer was read.
        history.insert(mine("later", 5000));
        history.insert(message("late", 4000));
        assert_eq!(history.unread(&chat), 0);
        drop(history);
        assert_eq!(History::open(&dir).expect("opens").unread(&chat), 0);
        std::fs::remove_dir_all(&dir).expect("cleans up");
    }

    #[test]
    fn a_log_from_before_the_marks_is_read_once() {
        let dir = temp();
        let chat = ChatId::encrypted_dialog("7");
        std::fs::create_dir_all(&dir).expect("a folder");
        let old: Vec<u8> = [message("a", 1000), message("b", 2000), message("c", 2000)]
            .iter()
            .flat_map(line)
            .collect();
        std::fs::write(dir.join(FILE), old).expect("an old log");
        let mut history = History::open(&dir).expect("opens");
        assert_eq!(history.unread(&chat), 0, "old messages stay read");
        history.insert(message("d", 3000));
        drop(history);
        // Opened again, the new one stays unread.
        let history = History::open(&dir).expect("opens again");
        assert_eq!(history.unread(&chat), 1);
        drop(history);
        // A chat that first came after the upgrade was never read.
        let mut history = History::open(&dir).expect("opens again");
        history.insert(message("x", 1000));
        let other = Message {
            chat_id: ChatId::encrypted_dialog("8"),
            ..message("y", 1000)
        };
        history.insert(other);
        drop(history);
        let history = History::open(&dir).expect("opens again");
        assert_eq!(history.unread(&ChatId::encrypted_dialog("8")), 1);
        assert_eq!(history.unread(&chat), 1);
        std::fs::remove_dir_all(&dir).expect("cleans up");
    }

    #[test]
    fn a_restored_chat_is_read_up_to_what_the_backup_brought() {
        let dir = temp();
        let chat = ChatId::encrypted_dialog("7");
        let reach = Reach {
            before_ms: Some(1),
            done: true,
        };
        let mut history = History::open(&dir).expect("opens");
        history.restore(
            &chat,
            "device",
            vec![message("a", 1000), message("b", 2000)],
            reach,
        );
        assert_eq!(history.unread(&chat), 0);
        history.insert(message("c", 3000));
        assert_eq!(history.unread(&chat), 1);
        // A chat with a mark keeps it: older messages come in read, the new
        // one stays unread.
        history.restore(&chat, "device", vec![message("old", 500)], reach);
        assert_eq!(history.unread(&chat), 1);
        std::fs::remove_dir_all(&dir).expect("cleans up");
    }
}
