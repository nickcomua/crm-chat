//! How a message is sent: without sound, when, and what of another message
//! it answers.

use serde::{Deserialize, Serialize};

/// How a message is sent: without a notification, and when.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SendOptions {
    /// Recipients get no sound or vibration ("Send without sound").
    #[serde(default)]
    pub silent: bool,
    /// When Telegram sends it; at once when absent.
    #[serde(default)]
    pub schedule: Option<Schedule>,
    /// The part of the message it replies to that it answers. A network
    /// without `quoteReplies` answers the whole message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote: Option<Quote>,
    /// The chat of the message it replies to, when that is another one
    /// (`replyElsewhere`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_chat: Option<String>,
    /// The link's card under a text; the network's usual one when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<crate::LinkCard>,
    /// An effect, by [`MessageEffect::id`](crate::MessageEffect::id).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effect: Option<String>,
}

/// Part of a message's text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Quote {
    pub text: String,
    /// Where it starts in the message's text, in UTF-16 code units.
    #[serde(default)]
    pub position: i32,
}

/// When a scheduled message goes out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "_tag")]
pub enum Schedule {
    /// At this time (Unix seconds), at most 367 days ahead.
    At { date: i32 },
    /// Once the other user is online: private chats whose user's last
    /// seen is shared.
    WhenOnline,
}
