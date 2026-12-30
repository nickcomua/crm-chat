//! A chat-list row: the chat's last message and where it sits.

use serde::Serialize;

use crate::{Carriage, ChatKind, Closed, SimCard};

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
    /// `text` is this app's own words, as [`crate::Message::label`].
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub label: bool,
    /// Who wrote that newest message, where the row names them: a group's
    /// member, or [`ChatPreview::ME`] for this account. None in a chat of
    /// two and a channel, for a grey line, and when the network does not
    /// say.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    /// That member's [`crate::Sender::id`], as their messages have it: the page
    /// shows the name the person gave them. "" for this account, and where
    /// the network does not say.
    #[serde(rename = "byId", skip_serializing_if = "String::is_empty")]
    pub by_id: String,
    pub date: i32,
    pub unread: i32,
    /// `unread` is only how many there are at least: the network does not
    /// say the number, and nobody counted to the end. The page shows "100+",
    /// or for a 1 a dot.
    #[serde(rename = "unreadAtLeast", skip_serializing_if = "std::ops::Not::not")]
    pub unread_at_least: bool,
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
    /// How far the other side has read this account's messages: the
    /// thread's double checks. Written and read by [`ReadMark`]: the newest
    /// read message's id where the network's ids are numbers in sending
    /// order (TDLib's `last_read_outbox_message_id`), else `@` and the time
    /// in Unix seconds up to which they have read. "" when unknown.
    #[serde(rename = "readOutbox")]
    pub read_outbox: String,
    /// How far this account has read the chat, as [`ReadMark`]: it opens at
    /// the first message past it. "" where the network does not say; the
    /// page then counts `unread` messages back from the newest.
    #[serde(rename = "readInbox", skip_serializing_if = "String::is_empty")]
    pub read_inbox: String,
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
    /// That topic's name, for a row whose topics nobody has asked for yet.
    #[serde(rename = "threadName", skip_serializing_if = "Option::is_none")]
    pub thread_name: Option<String>,
    /// The chat has scheduled messages (TDLib's `has_scheduled_messages`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub scheduled: bool,
    /// How many of the unread messages mention this account (TDLib's
    /// `unread_mention_count`): the row's "@". 0 where the network does not
    /// say.
    #[serde(skip_serializing_if = "none")]
    pub mentions: i32,
    /// How many of this account's messages here have reactions it has not
    /// seen (TDLib's `unread_reaction_count`): the row's heart.
    #[serde(skip_serializing_if = "none")]
    pub reactions: i32,
    /// The way what is written here goes, where the network has more than
    /// one (`carriage.rs`). It may change while the chat is open.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub carriage: Option<Carriage>,
    /// Why nothing can be written here now.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub closed: Option<Closed>,
    /// What stands after its name: checked, paying, a warning.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub badge: Option<crate::Badge>,
    /// The SIM card what is written here goes by, where the phone has more
    /// than one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sim: Option<SimCard>,
    /// What is written here now goes end-to-end encrypted, as the network
    /// says of this chat. Only where some chats do and others do not, and
    /// nothing about what was written before.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub encrypted: bool,
    /// The other side is a bot, as the network says, not a person.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub bot: bool,
    /// A mute here never ends by itself, though the network's other chats
    /// can be muted for a time (`muteFor`): WhatsApp's channels.
    #[serde(rename = "muteForGood", skip_serializing_if = "std::ops::Not::not")]
    pub mute_for_good: bool,
    /// The newest message is the network's own line and nothing anybody did
    /// ("You are now friends", "Ann joined Telegram"), as the network says
    /// by a flag or a kind, never by its words. A chat that may hold nothing
    /// else is looked at ([`crate::Talk`]); a call is no such line.
    #[serde(rename = "serviceLine", skip_serializing_if = "std::ops::Not::not")]
    pub service_line: bool,
    /// The newest message is somebody else's and has no word of their own
    /// ([`crate::Message::is_shared`]); false where the network's list does
    /// not say.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub shared: bool,
    /// What the chat is for every member (`one.rs`): the same chat of
    /// another own account is known by it. None where the network's ids are
    /// this account's alone.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub one: Option<crate::One>,
}

impl ChatPreview {
    /// [`ChatPreview::by`] of a message of this account.
    pub const ME: &str = "You";

    /// [`ChatPreview::by`] for a chat's newest message: who wrote it is
    /// named in a group alone.
    pub fn by(kind: &ChatKind, outgoing: bool, name: impl FnOnce() -> String) -> Option<String> {
        match kind {
            ChatKind::Group if outgoing => Some(Self::ME.to_owned()),
            ChatKind::Group => Some(name()).filter(|name| !name.is_empty()),
            _ => None,
        }
    }

    /// [`ChatPreview::by_id`] for a chat's newest message.
    pub fn by_id(kind: &ChatKind, outgoing: bool, id: impl FnOnce() -> String) -> String {
        match kind {
            ChatKind::Group if !outgoing => id(),
            _ => String::new(),
        }
    }
}

fn none(count: &i32) -> bool {
    *count == 0
}

/// What a chat's `readOutbox` says, as the page reads it (`isRead` in
/// `web/src/threadView.ts`).
///
/// A message id only says how far the other side has read where ids are
/// numbers given in sending order (Telegram, the mock). Elsewhere ids carry
/// no order (WhatsApp's `3EB0…`; Messenger's end-to-end ids are random
/// 64-bit numbers) and the network gives the time instead, written
/// `@<seconds>` so that it is never taken for an id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadMark {
    /// Nothing known read.
    Unknown,
    /// Every message up to this id (ids in sending order).
    UpToId(i64),
    /// Every message sent at or before this Unix time, in seconds.
    Until(i64),
}

impl ReadMark {
    /// The mark as `readOutbox` carries it.
    #[must_use]
    pub fn write(self) -> String {
        match self {
            Self::Unknown => String::new(),
            Self::UpToId(id) => id.to_string(),
            Self::Until(seconds) if seconds > 0 => format!("@{seconds}"),
            Self::Until(_) => String::new(),
        }
    }

    /// A time mark, or "" when no time is known (0 or less).
    #[must_use]
    pub fn until(seconds: i64) -> String {
        Self::Until(seconds).write()
    }

    #[must_use]
    pub fn parse(mark: &str) -> Self {
        if let Some(seconds) = mark.strip_prefix('@') {
            return seconds.parse().map_or(Self::Unknown, Self::Until);
        }
        mark.parse().map_or(Self::Unknown, Self::UpToId)
    }

    /// Whether the message with this id, sent at `date` (Unix seconds, 0
    /// when not known), is read. A bare number against an id that is no
    /// number is taken as a time, as such marks were written before `@`.
    #[must_use]
    pub fn covers(self, id: &str, date: i64) -> bool {
        match self {
            Self::Unknown => false,
            Self::Until(seconds) => date > 0 && date <= seconds,
            Self::UpToId(mark) => match id.parse::<i64>() {
                Ok(id) => id <= mark,
                Err(_) => date > 0 && date <= mark,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ChatPreview, ReadMark};
    use crate::ChatKind;

    #[test]
    fn ids_in_order_compare_as_ids() {
        let mark = ReadMark::parse("1048576");
        assert_eq!(mark, ReadMark::UpToId(1_048_576));
        assert!(mark.covers("1048576", 0));
        assert!(!mark.covers("2097152", 1_700_000_000));
    }

    #[test]
    fn a_time_never_compares_with_an_id() {
        // Messenger: random 64-bit ids, read up to a time.
        let mark = ReadMark::parse(&ReadMark::until(1_700_000_000));
        assert_eq!(mark, ReadMark::Until(1_700_000_000));
        assert!(mark.covers("7311986400125235112", 1_699_999_999));
        assert!(mark.covers("12", 1_700_000_000));
        assert!(!mark.covers("12", 1_700_000_001));
        assert!(!mark.covers("12", 0));
    }

    #[test]
    fn a_row_names_who_wrote_in_a_group_alone() {
        let by = |kind, outgoing, name: &str| ChatPreview::by(&kind, outgoing, || name.to_owned());
        assert_eq!(by(ChatKind::Group, false, "Ann").as_deref(), Some("Ann"));
        assert_eq!(by(ChatKind::Group, true, "Me").as_deref(), Some("You"));
        assert_eq!(by(ChatKind::Group, false, ""), None);
        assert_eq!(by(ChatKind::Dialog, true, "Me"), None);
        assert_eq!(by(ChatKind::Channel, false, "Ann"), None);
    }

    #[test]
    fn nothing_read_is_empty() {
        assert_eq!(ReadMark::until(0), "");
        assert_eq!(ReadMark::parse(""), ReadMark::Unknown);
        assert_eq!(ReadMark::parse("@x"), ReadMark::Unknown);
        assert!(!ReadMark::Unknown.covers("1", 1));
    }

    #[test]
    fn a_bare_number_against_a_word_id_is_a_time() {
        assert!(ReadMark::parse("1700000000").covers("3EB0AB", 1_700_000_000));
    }
}
