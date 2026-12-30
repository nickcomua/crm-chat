//! Forum topics and a channel post's comments.

use serde::{Deserialize, Serialize};

use crate::Message;

/// A forum topic's name, icon and state (TDLib's `forumTopicInfo`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TopicInfo {
    pub id: i32,
    pub name: String,
    /// The icon's colour, RGB.
    pub color: i32,
    /// The icon's custom emoji, "" for none.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub emoji: String,
    /// The General topic, which every forum has.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub general: bool,
    /// Only admins and its creator may post.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub closed: bool,
    /// The General topic, hidden from the list.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    /// It has no messages of its own but holds posts, which `forum_topics`
    /// of its chat id lists.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub posts: bool,
    /// People talk in it too, and what is here is only its text chat.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub voice: bool,
    /// The name of the group of topics it is in ([`TopicGroup`]), "" for
    /// none.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub group: String,
}

/// What a new topic is for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TopicKind {
    #[default]
    Text,
    /// It holds posts, each with its own messages ([`TopicInfo::posts`]).
    Posts,
    /// [`TopicInfo::voice`].
    Voice,
}

/// A topic to be made.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewTopic {
    pub name: String,
    #[serde(default)]
    pub kind: TopicKind,
    /// The id of the [`TopicGroup`] it goes into, "" for none.
    #[serde(default)]
    pub group: String,
}

/// What this account may do in a forum it can run (`RunForums`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForumRule {
    /// Make, rename and delete topics and their groups.
    pub topics: bool,
    /// See, make and end the links into it.
    pub links: bool,
    /// Take it down: it is this account's own.
    pub delete: bool,
}

/// A heading some of a forum's topics stand under.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopicGroup {
    pub id: String,
    pub name: String,
}

/// What `updateForumTopic` says of a topic: pinned, read up to which
/// message, unread mentions, muted. The unread count is there where
/// it is known: else the page counts new messages, and a topic read up to its
/// newest has none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TopicState {
    pub pinned: bool,
    pub read_inbox: String,
    pub mentions: i32,
    pub muted: bool,
    /// As [`ForumTopic::follows_mute`].
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub follows_mute: bool,
    /// The row of its forum does not count what is unread here, as of a muted
    /// channel of a server.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub uncounted: bool,
    /// The unread count, where the network's client knows it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unread: Option<i32>,
    /// As [`ForumTopic::unread_at_least`].
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub unread_at_least: bool,
}

/// A row of a forum's topic list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ForumTopic {
    #[serde(flatten)]
    pub info: TopicInfo,
    pub pinned: bool,
    pub unread: i32,
    /// As [`ChatPreview::unread_at_least`](crate::ChatPreview).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub unread_at_least: bool,
    /// Unread messages that mention this account or reply to it.
    pub mentions: i32,
    /// Telegram's sort key, larger first; a decimal string, as it does not
    /// fit a JavaScript number.
    pub order: String,
    /// The topic's newest message.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last: Option<Message>,
    /// How far this account has read the topic, as
    /// [`ChatPreview::read_inbox`](crate::ChatPreview): it opens at the first
    /// message past it. "" where the network does not say.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub read_inbox: String,
    /// The newest of this account's messages someone has read.
    pub read_outbox: String,
    /// The topic's unsent draft, "" for none.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub draft: String,
    pub muted: bool,
    /// It has no word of its own on that, and is as quiet as its forum:
    /// `muted` is then not so by itself.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub follows_mute: bool,
    /// The row of its forum does not count what is unread here, as of a muted
    /// channel of a server.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub uncounted: bool,
}

/// A page of a forum's topics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TopicPage {
    pub topics: Vec<ForumTopic>,
    /// About how many topics the forum has.
    pub total: i32,
    /// Where the next page starts (`forum_topics`'s `next`); absent after
    /// the last.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

/// A channel post's comments, opened: the thread's chat id (the
/// discussion group's, with the thread), the group's title, how many
/// comments there are and how many this account has not read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommentThread {
    pub chat_id: String,
    pub title: String,
    pub count: i32,
    pub unread: i32,
}
