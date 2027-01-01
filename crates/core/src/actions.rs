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
    /// The other messages of the chat that go when this one is deleted, as
    /// the network has them all as one it can only delete whole (someone
    /// else's message with several files, on Discord). Empty for most.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub goes_with: Vec<String>,
    /// Its picture or file can be replaced (`Edits::replace_media`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub can_replace: bool,
    /// The network says who has read it (`Readers`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub can_see_readers: bool,
    /// The emoji reactions the message takes, or the ones offered first where
    /// the network takes any (`Network::any_reaction`).
    pub reactions: Vec<String>,
    /// `reactions` is all this message takes, also on a network that takes any
    /// emoji elsewhere.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub only_listed_reactions: bool,
}

/// A message's text in another language.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Translation {
    pub text: String,
}
