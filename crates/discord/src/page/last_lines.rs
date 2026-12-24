//! What each chat's row says, kept across starts. Discord's chat list names a
//! chat's newest message but not its words, so without this a row would say
//! nothing after a start, until its chat is opened.

use std::collections::HashMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::{base_id, dmodel, AccountInner};
use crate::files::write_whole;

const FILE: &str = "last-lines.json";

/// A chat's newest message, as its row shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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

impl AccountInner {
    /// The chat's newest message: one seen in this run, else the one kept
    /// from an earlier run while the chat has none newer.
    pub(super) fn last_line(&self, chat: &dmodel::ChatPreview) -> Option<LastLine> {
        if let Some(last) = self.last_messages.get(&chat.id) {
            return Some(LastLine {
                id: base_id(&last.id).to_owned(),
                text: last.text.clone(),
                label: last.label,
                outgoing: last.outgoing,
                sender: last.service.is_none().then(|| {
                    let sender = last.sender.as_ref();
                    sender.map(|sender| sender.name.clone()).unwrap_or_default()
                }),
            });
        }
        let kept = self.kept_lines.get(&chat.id)?;
        (chat.last_message_id.as_deref() == Some(kept.id.as_str())).then(|| kept.clone())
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
}
