//! What each chat's row says, kept across starts. Discord's chat list names a
//! chat's newest message but not its words, so without this a row would say
//! nothing after a start, until its chat is opened.

use std::collections::HashMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::{base_id, dmodel, number_of, AccountInner};
use crate::files::write_whole;

const FILE: &str = "last-lines.json";

/// A chat's newest message, as its row shows it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct LastLine {
    id: String,
    pub text: String,
    /// `text` is the app's own words, not what somebody wrote.
    #[serde(default)]
    pub label: bool,
    pub outgoing: bool,
    /// Who wrote it; None for a line about the chat, which nobody wrote.
    #[serde(default)]
    pub sender: Option<String>,
    /// Their id, as a message's `Sender::id`.
    #[serde(default)]
    pub sender_id: String,
    /// The newest message Discord named when this was the newest there was:
    /// not `id` where that one is deleted, or nothing may be read there.
    #[serde(default)]
    upto: u64,
}

pub(super) type LastLines = HashMap<String, LastLine>;

pub(super) async fn load(dir: &Path) -> LastLines {
    let Ok(bytes) = tokio::fs::read(dir.join(FILE)).await else {
        return LastLines::new();
    };
    serde_json::from_slice(&bytes).unwrap_or_default()
}

pub(super) async fn save(dir: &Path, lines: &LastLines) -> std::io::Result<()> {
    let data = serde_json::to_vec(lines)?;
    write_whole(&dir.join(FILE), async { Some(data) }).await
}

/// The channel a server's newest message is in; None for another chat. A
/// channel of posts has no messages of its own.
pub(super) fn newest_topic(chat: &dmodel::ChatPreview) -> Option<&dmodel::Topic> {
    let topics = chat.topics.iter();
    topics
        .filter(|topic| topic.kind != dmodel::TopicKind::Posts)
        .filter(|topic| number_of(topic.last_message_id.as_deref()) > 0)
        .max_by_key(|topic| number_of(topic.last_message_id.as_deref()))
}

/// The newest message Discord names of a chat, or of a server's channel; 0
/// for none.
pub(super) fn line_end(chat: &dmodel::ChatPreview, topic: Option<&str>) -> u64 {
    number_of(match topic {
        Some(id) => {
            let topic = chat.topics.iter().find(|topic| topic.id == id);
            topic.and_then(|topic| topic.last_message_id.as_deref())
        }
        None => chat.last_message_id.as_deref(),
    })
}

impl AccountInner {
    /// The chat's newest message: one seen in this run, else the one kept
    /// from an earlier run while the chat has none newer. A server's is that
    /// of its newest channel. Without words where it is known that there is
    /// nothing to read; None when nobody looked.
    pub(super) fn last_line(&self, chat: &dmodel::ChatPreview) -> Option<LastLine> {
        let forum = chat.kind == dmodel::ChatKind::Forum;
        let topic = newest_topic(chat).map(|topic| topic.id.as_str());
        if forum && topic.is_none() {
            return None;
        }
        let (key, end) = (topic.unwrap_or(&chat.id), line_end(chat, topic));
        let read = self.read_upto.get(key).copied().unwrap_or(0);
        let last = self.last_messages.get(key);
        let seen = last.map_or(0, |last| number_of(Some(base_id(&last.id))));
        // A channel may have gone on while the account was offline.
        let current = !forum || seen >= end || read >= end;
        if let Some(last) = last.filter(|_| current) {
            return Some(LastLine {
                upto: if seen >= end { seen } else { read },
                id: base_id(&last.id).to_owned(),
                text: last.text.clone(),
                label: last.label,
                outgoing: last.outgoing,
                sender: last.service.is_none().then(|| {
                    let sender = last.sender.as_ref();
                    sender.map(|sender| sender.name.clone()).unwrap_or_default()
                }),
                sender_id: last
                    .sender
                    .as_ref()
                    .filter(|_| last.service.is_none())
                    .map(|sender| sender.id.clone())
                    .unwrap_or_default(),
            });
        }
        if end > 0 && read >= end {
            return Some(LastLine {
                upto: read,
                ..LastLine::default()
            });
        }
        let kept = self.kept_lines.get(&chat.id)?;
        (end > 0 && (number_of(Some(&kept.id)) == end || kept.upto == end)).then(|| kept.clone())
    }

    /// The rows' lines, when they are others than those last written.
    pub(super) fn changed_lines(&mut self, chats: &[dmodel::ChatPreview]) -> Option<LastLines> {
        let lines: LastLines = chats
            .iter()
            .filter_map(|chat| Some((chat.id.clone(), self.last_line(chat)?)))
            .collect();
        (lines != self.kept_lines).then(|| {
            self.kept_lines.clone_from(&lines);
            lines
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::page::Message;

    fn chat(id: &str, last: &str) -> dmodel::ChatPreview {
        dmodel::ChatPreview {
            id: id.into(),
            title: String::new(),
            kind: dmodel::ChatKind::Dialog,
            last_message_id: Some(last.into()),
            last_read_message_id: None,
            date: 0,
            unread: false,
            mentions: 0,
            muted: false,
            icon_url: None,
            recipient_ids: Vec::new(),
            owner_id: None,
            bot: false,
            topics: Vec::new(),
        }
    }

    #[test]
    fn a_rows_words_are_written_once_and_outlast_a_start() {
        let mut inner = AccountInner::new(BTreeMap::new());
        inner.last_messages.insert(
            "100".into(),
            Message {
                id: "11#2".into(),
                text: "hello".into(),
                outgoing: true,
                ..Message::default()
            },
        );
        let chats = [chat("100", "11"), chat("200", "5")];
        let lines = inner.changed_lines(&chats).expect("new");
        assert_eq!(lines.len(), 1);
        assert_eq!(inner.changed_lines(&chats), None);

        let mut next = AccountInner::new(BTreeMap::new());
        next.kept_lines = lines;
        let line = next.last_line(&chats[0]).expect("kept");
        assert_eq!((line.text.as_str(), line.outgoing), ("hello", true));
        assert_eq!(next.last_line(&chat("100", "12")), None, "a newer one came");
    }

    /// The newest message is deleted, or nothing may be read: known once, and
    /// not looked up at every start.
    #[test]
    fn a_line_older_than_the_named_message_is_kept() {
        let mut inner = AccountInner::new(BTreeMap::new());
        let message = Message {
            id: "10".into(),
            text: "left".into(),
            ..Message::default()
        };
        inner.last_messages.insert("100".into(), message);
        inner
            .read_upto
            .extend([("100".into(), 11), ("200".into(), 5)]);
        let chats = [chat("100", "11"), chat("200", "5")];
        let lines = inner.changed_lines(&chats).expect("new");

        let mut next = AccountInner::new(BTreeMap::new());
        next.kept_lines = lines;
        let said = |chat| next.last_line(chat).map(|line| line.text);
        assert_eq!(said(&chats[0]).as_deref(), Some("left"));
        assert_eq!(said(&chats[1]).as_deref(), Some(""));
        assert_eq!(said(&chat("100", "12")), None);
    }
}
