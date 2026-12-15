//! Where a forwarded message came from, and where a tap on it goes.

use serde::{Deserialize, Serialize};

use crate::ChatPreview;

/// What a forwarded message's origin is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ForwardOrigin {
    /// A user Telegram names.
    #[default]
    User,
    /// A user who hides their account in forwards: only a name.
    Hidden,
    /// A chat that posted as itself (a group's anonymous admin).
    Chat,
    /// A channel's post.
    Channel,
}

/// Where a tap on "Forwarded from" goes. `chat` is a list row, so a chat the
/// account is not in (a public channel) can open too.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "_tag")]
pub enum ForwardTarget {
    /// The chat, on the history around this message.
    Message {
        chat: ChatPreview,
        #[serde(rename = "messageId")]
        message_id: String,
    },
    /// The chat at its newest: a user's chat, or the message is gone.
    Chat { chat: ChatPreview },
    /// Nothing to open, and why.
    Notice { reason: String },
}
