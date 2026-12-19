//! A chat-list row: the chat's last message and where it sits.

use serde::Serialize;

use crate::ChatKind;

/// Whether the other side has read an outgoing message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Receipt {
    None,
    Sent,
    /// It reached the other side's device, not yet read: two grey ticks.
    /// Serialised `"delivered"`; only networks with delivery receipts
    /// (WhatsApp) answer it. The page must accept and draw it before any
    /// network does.
    Delivered,
    Read,
}

/// A chat-list row's last message: text, time, unread count, read receipt,
/// and the chat's unsent draft text ("" when there is none). With the chat's
/// title and kind, so a chat new to the page can join its list, and where
/// it sits: pinned, archived, and Telegram's order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChatPreview {
    pub id: String,
    pub text: String,
    pub date: i32,
    pub unread: i32,
    pub receipt: Receipt,
    pub draft: String,
    /// The chat photo's small file, for the avatar.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub photo: Option<i32>,
    /// A tiny inline JPEG (base64) of the chat photo, shown until it loads.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mini: Option<String>,
    pub title: String,
    pub kind: ChatKind,
    /// Pinned to the top of its list.
    pub pinned: bool,
    /// In the Archive rather than the main list.
    pub archived: bool,
    /// Telegram's sort key in its list, larger first; a decimal string, as
    /// it does not fit a JavaScript number. "0" when in no list.
    pub order: String,
    /// Notifications are off.
    pub muted: bool,
    /// The account's Telegram folders the chat is in.
    pub folders: Vec<i32>,
    /// Marked unread by hand ("Mark as unread"), whatever its count.
    #[serde(rename = "markedUnread")]
    pub marked_unread: bool,
    /// The newest of this account's messages the other side has read
    /// (TDLib's `last_read_outbox_message_id`): the thread's double checks.
    #[serde(rename = "readOutbox")]
    pub read_outbox: String,
    /// Seconds after which new messages are deleted (TDLib's
    /// `message_auto_delete_time`); 0 when off.
    #[serde(rename = "autoDelete")]
    pub auto_delete: i32,
    /// "Delete chat" may delete it for the other side too.
    #[serde(rename = "canDeleteForAll")]
    pub can_delete_for_all: bool,
    /// A forum shown as topics, as Telegram's apps open it (TDLib's
    /// `view_as_topics`): it opens to its topic list (`threads.rs`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub forum: bool,
    /// The forum topic of the last message (`Message::thread`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread: Option<String>,
    /// The chat has scheduled messages (TDLib's `has_scheduled_messages`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub scheduled: bool,
}
