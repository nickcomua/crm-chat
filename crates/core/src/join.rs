//! Joining a chat: membership, what an invite link leads to, and what a
//! link opens.

use serde::Serialize;

use crate::{ChatKind, ChatPreview};

/// Whether the account is in a chat, and whether it may join it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Membership {
    /// In the chat, or a chat with nothing to join (a private chat).
    pub member: bool,
    /// Not in it, and Telegram lets the account join (a public group or
    /// channel it was not banned from).
    pub can_join: bool,
    /// Joining sends a request the chat's admins approve.
    pub request: bool,
    /// Only members write here; a discussion group may let anyone comment.
    pub join_to_send: bool,
}

impl Default for Membership {
    fn default() -> Self {
        Self {
            member: true,
            can_join: false,
            request: false,
            join_to_send: true,
        }
    }
}

/// What an invite link leads to, before joining (`checkChatInviteLink`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InviteInfo {
    /// The link, as `joinByInvite` takes it.
    pub link: String,
    pub title: String,
    /// `Group` or `Channel`.
    pub kind: ChatKind,
    pub description: String,
    pub members: i32,
    /// The chat photo's small file, and a tiny inline JPEG (base64).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub photo: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mini: Option<String>,
    /// Joining sends a request the chat's admins approve.
    pub request: bool,
    /// The account is in the chat already: the link opens it.
    pub member: bool,
}

/// What a link opens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "_tag")]
pub enum LinkTarget {
    /// An invite link: what it leads to, and the chat when the account can
    /// see it already (it is in it, or the chat is public).
    Invite {
        invite: InviteInfo,
        #[serde(skip_serializing_if = "Option::is_none")]
        chat: Option<ChatPreview>,
    },
    /// A chat, as a list row (one the account is not in opens as a
    /// preview, with Join).
    Chat {
        chat: ChatPreview,
        membership: Membership,
    },
    /// A chat on the history around a message.
    Message {
        chat: ChatPreview,
        membership: Membership,
        #[serde(rename = "messageId")]
        message_id: String,
    },
    /// A bot's chat, with the word its link starts it with ("" for none):
    /// the page offers Start (`Bots::start_bot`).
    Bot { chat: ChatPreview, start: String },
    /// Not a link to a chat: the page opens it outside the app.
    External,
    /// Nothing to open, and why.
    Notice { reason: String },
}

/// Joining's outcome.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "_tag")]
pub enum Joined {
    /// In the chat now: its row.
    Joined { chat: Box<ChatPreview> },
    /// A request went to the chat's admins.
    Requested,
}
