//! Messenger's chats and messages in the page's words (`GLOSSARY.md`):
//! a one-to-one thread is a dialog, a group thread a group.

use serde::{Deserialize, Serialize};

/// Which part of Messenger a chat lives in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Transport {
    /// The mailbox (Lightspeed): groups and older unencrypted chats.
    Mailbox,
    /// End-to-end encrypted chats, on the WhatsApp protocol.
    Encrypted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ChatKind {
    Dialog,
    Group,
    Channel,
}

/// A chat's id: `m:<thread key>` for the mailbox, `e:<user id>` for an
/// encrypted dialog, `eg:<group id>` for an encrypted group.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ChatId(pub String);

impl ChatId {
    pub fn mailbox(thread_key: i64) -> Self {
        Self(format!("m:{thread_key}"))
    }

    pub fn encrypted_dialog(user_id: &str) -> Self {
        Self(format!("e:{user_id}"))
    }

    pub fn encrypted_group(group_id: &str) -> Self {
        Self(format!("eg:{group_id}"))
    }

    pub fn thread_key(&self) -> Option<i64> {
        self.0.strip_prefix("m:")?.parse().ok()
    }

    /// The other person of an encrypted dialog.
    pub fn encrypted_user(&self) -> Option<&str> {
        self.0.strip_prefix("e:")
    }

    pub fn transport(&self) -> Transport {
        if self.0.starts_with("m:") {
            Transport::Mailbox
        } else {
            Transport::Encrypted
        }
    }
}

impl std::fmt::Display for ChatId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::str::FromStr for ChatId {
    type Err = crate::Error;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        if text.starts_with("m:") || text.starts_with("e:") || text.starts_with("eg:") {
            Ok(Self(text.to_owned()))
        } else {
            Err(crate::Error::Protocol(format!(
                "not a Messenger chat id: {text}"
            )))
        }
    }
}

/// One chat-list row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Chat {
    pub id: ChatId,
    pub kind: ChatKind,
    pub title: String,
    pub picture_url: Option<String>,
    /// The last message's time, Unix milliseconds.
    pub last_activity_ms: i64,
    pub snippet: String,
    pub unread: i64,
    pub muted: bool,
    /// The other person of a dialog.
    pub peer_id: Option<String>,
    /// The last message is this account's own (its tick shows in the
    /// row).
    #[serde(default)]
    pub last_outgoing: bool,
    /// Who else wrote it ("" when unknown).
    #[serde(default)]
    pub last_by: String,
    /// Their id.
    #[serde(default)]
    pub last_by_id: String,
    /// In the archive rather than the inbox.
    #[serde(default)]
    pub archived: bool,
    /// Marked unread by hand ("Mark as unread").
    #[serde(default)]
    pub marked_unread: bool,
    /// The newest message is Messenger's own line ("You are now friends").
    #[serde(default)]
    pub service_line: bool,
    /// It is somebody else's, without a word of their own: a post, a story,
    /// a link, a message sent on.
    #[serde(default)]
    pub shared: bool,
    /// `snippet` is this app's own word for what the message is.
    #[serde(default)]
    pub label: bool,
}

/// What a message's file is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MediaKind {
    Photo,
    Video,
    /// A GIF or other animation.
    Animation,
    Sticker,
    /// A voice message.
    Voice,
    Audio,
    Document,
}

/// Where a file's bytes are.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "_tag")]
pub enum MediaSource {
    /// A CDN URL that serves the file as it is.
    Url { url: String },
    /// An encrypted chat's file: encrypted on Meta's media servers, with
    /// the key that came in the message.
    Encrypted(crate::e2ee::media::EncryptedMedia),
}

/// A file on a message.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Media {
    pub kind: MediaKind,
    pub source: MediaSource,
    pub mime: String,
    pub name: String,
    pub size: i64,
    pub width: i64,
    pub height: i64,
    pub duration_ms: i64,
    /// A small preview image's URL, when the mailbox has one.
    pub preview_url: Option<String>,
}

/// The message a reply answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplyTo {
    pub message_id: String,
    pub sender_id: Option<String>,
    pub text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reaction {
    pub emoji: String,
    pub sender_id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Message {
    pub id: String,
    pub chat_id: ChatId,
    pub sender_id: String,
    pub outgoing: bool,
    /// Unix milliseconds.
    pub timestamp_ms: i64,
    pub text: String,
    pub media: Vec<Media>,
    pub reply_to: Option<ReplyTo>,
    pub reactions: Vec<Reaction>,
    pub edited: bool,
    /// Unsent by its sender.
    pub deleted: bool,
    /// A service line ("You are now friends").
    pub service: bool,
    /// It only passes something on: a post, a reel, a story, a link, another
    /// chat's message. Without a word of the sender's own.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shared: bool,
    /// Restored from the backup, but not readable by this version: `text`
    /// says so. Without a `sender_id`, it is not known whose it is.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unreadable: bool,
    /// A shared place; a live one as its last known point.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<crm_chat_core::Location>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub contacts: Vec<crm_chat_core::Contact>,
}

/// A page of a chat's history, newest first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HistoryPage {
    pub messages: Vec<Message>,
    /// Pass to the next call for older messages; `None` at the start.
    pub before: Option<HistoryCursor>,
}

/// Where the next page of history starts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryCursor {
    pub timestamp_ms: i64,
    pub message_id: String,
}

/// A change the account sees.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "_tag")]
pub enum Event {
    /// A new message, incoming or sent from any device.
    Message {
        message: Message,
    },
    Edited {
        chat_id: ChatId,
        message_id: String,
        text: String,
    },
    Deleted {
        chat_id: ChatId,
        message_id: String,
    },
    /// `emoji` is `None` when the reaction was taken back.
    Reaction {
        chat_id: ChatId,
        message_id: String,
        sender_id: String,
        emoji: Option<String>,
    },
    /// `reader` read the chat up to this time.
    Read {
        chat_id: ChatId,
        reader_id: String,
        up_to_ms: i64,
    },
    /// Someone types in the chat, or stopped.
    Typing {
        chat_id: ChatId,
        sender_id: String,
        typing: bool,
    },
    /// A chat appeared or its row changed.
    Chat {
        chat: Chat,
    },
    /// The connection to Messenger.
    Connection {
        state: ConnectionState,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "_tag")]
pub enum ConnectionState {
    Connecting,
    Connected,
    /// Facebook no longer accepts the login.
    LoggedOut {
        reason: String,
    },
    Disconnected {
        reason: String,
    },
}
