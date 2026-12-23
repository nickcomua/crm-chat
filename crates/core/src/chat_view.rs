//! What the open chat shows besides its messages: people and files that are
//! asked for while reading and typing.

use serde::{Deserialize, Serialize};

/// What someone did to this account in a chat that it has not seen yet: the
/// buttons over the chat that go there ("@" and the heart).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UnseenKind {
    /// The message mentions the account, or answers it.
    Mention,
    /// A reaction to a message of the account's.
    Reaction,
}

impl UnseenKind {
    pub const ALL: [UnseenKind; 2] = [UnseenKind::Mention, UnseenKind::Reaction];
}

/// Someone to name in a message being written.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Mentionable {
    pub user: String,
    pub name: String,
    /// Their handle without the "@", "" when they have none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub username: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub photo: Option<i32>,
    /// The text that names them in a message, in the marks the network's
    /// texts are sent with: `@ann`, or a link where there is no handle.
    pub insert: String,
}

/// Someone who reacted to a message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reactor {
    /// `user:<id>` or `chat:<id>`, as [`Sender`](crate::Sender)'s.
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub photo: Option<i32>,
    /// "" for a custom emoji (`custom`).
    pub emoji: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom: Option<String>,
    /// Unix seconds; 0 where the network does not say.
    #[serde(default)]
    pub date: i32,
}

/// Who reacted, newest first, a page at a time.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReactorPage {
    pub total: i32,
    pub people: Vec<Reactor>,
    /// Where the next page starts; absent on the last.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

/// A GIF to send again: one the account saved, or one found by a search.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GifItem {
    /// How the network finds it again to send or save it; opaque here.
    pub id: String,
    pub file_id: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumb_file_id: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mini: Option<String>,
    pub mime: String,
    pub width: i32,
    pub height: i32,
    #[serde(default)]
    pub duration: i32,
    #[serde(default)]
    pub size: i64,
}

/// GIFs found by a search, a page at a time.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GifPage {
    pub gifs: Vec<GifItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

/// One of the sizes the network keeps a video in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoQuality {
    pub file_id: i32,
    pub width: i32,
    pub height: i32,
    /// Bytes; 0 when unknown.
    pub size: i64,
    pub mime: String,
}
