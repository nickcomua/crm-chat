//! Search results: chats by name, and messages with their chat.

use serde::Serialize;

use crate::{ChatPreview, Message};

/// A chat a name search found: a row for the list, and whether it is only
/// Telegram's (a public chat the account has not joined).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FoundChat {
    #[serde(flatten)]
    pub row: ChatPreview,
    pub global: bool,
}

/// A message a search found, with its chat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundMessage {
    pub chat_id: String,
    pub message: Message,
}
