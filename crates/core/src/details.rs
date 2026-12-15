//! A message's details, as the Details dialog shows them.

use serde::Serialize;

/// Who sent a message, or whom a forward is from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetailsPeer {
    /// `user:<id>` or `chat:<id>`, as `Sender` has it.
    pub id: String,
    /// Telegram's id: a user's, or a chat's as its links and bots number it.
    pub number: String,
    pub name: String,
    /// The first active username, without the @; "" when there is none.
    pub username: String,
}

/// Where a forwarded message came from, and when it was first sent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetailsForward {
    /// A known sender; absent for an account hidden in forwards.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<DetailsPeer>,
    /// The name Telegram gives: a hidden account's, or a post's signature.
    pub name: String,
    pub date: i32,
}

/// A message's file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetailsFile {
    pub name: String,
    pub size: i64,
    pub mime: String,
    pub width: i32,
    pub height: i32,
    /// Seconds.
    pub duration: i32,
    /// On this device already.
    pub downloaded: bool,
}

/// What "Details" shows about a message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageDetails {
    /// TDLib's id, as the page knows the message.
    pub id: String,
    /// Telegram's own number for it, as in its links; "" while it is being
    /// sent, and in a secret chat.
    pub message_id: String,
    /// The chat's id as Telegram's links and bots number it.
    pub chat_id: String,
    /// Unix seconds; `edit_date` is 0 when never edited.
    pub date: i32,
    pub edit_date: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sender: Option<DetailsPeer>,
    /// A channel post's author, when the channel signs posts.
    pub signature: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub forward: Option<DetailsForward>,
    pub views: i32,
    pub forwards: i32,
    pub replies: i32,
    /// Seconds from opening to destruction (0: once viewed), for
    /// self-destructing media.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub self_destruct: Option<i32>,
    /// Seconds until the chat's auto-delete removes it; 0 when it will not.
    pub auto_delete_in: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<DetailsFile>,
    /// A link to the message ("" where Telegram gives none), and whether
    /// anyone can open it (a public chat's) or only its members.
    pub link: String,
    pub link_public: bool,
}
