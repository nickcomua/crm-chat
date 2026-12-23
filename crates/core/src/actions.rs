//! What may be done to a message, and a message's translation.

use serde::Serialize;

/// What can be done to one message, as Telegram allows it, and the emoji
/// reactions the chat takes (most used first).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageActions {
    pub can_edit: bool,
    pub can_delete_for_all: bool,
    pub can_delete_for_self: bool,
    pub can_reply: bool,
    pub can_translate: bool,
    pub can_pin: bool,
    /// Its picture or file can be replaced (`Edits::replace_media`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub can_replace: bool,
    /// The network says who has read it (`Readers`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub can_see_readers: bool,
    pub reactions: Vec<String>,
}

/// A message's text in another language.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Translation {
    pub text: String,
}
