//! Groups and channels as places to look after: who is in one, its invite
//! links and those who ask to come in, what its admins did, and the
//! folders chats are sorted into.

use serde::{Deserialize, Serialize};

use crate::{ChatKind, Role, Sender};

/// Which of a chat's people are asked for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum MemberFilter {
    #[default]
    All,
    Admins,
    /// In the chat, without some of its rights.
    Restricted,
    Banned,
}

/// Someone in a group or channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Member {
    pub user: Sender,
    pub role: Role,
    /// The words beside the name ("founder"), "" for none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub tag: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub online: bool,
    /// The small photo's file, and a tiny inline JPEG.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub photo: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mini: Option<String>,
    /// This account.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub own: bool,
}

/// A page of a chat's people as its admins see them: what each may do,
/// their tag, who is banned. Who is in a group, for anyone on any network, is
/// [`MemberPage`](crate::MemberPage).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Roster {
    pub members: Vec<Member>,
    pub total: i32,
    /// Where the next page starts; absent after the last.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

/// A link that lets people into a chat.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct InviteLink {
    pub link: String,
    pub name: String,
    /// Unix seconds; 0: it does not end by itself.
    pub expires: i64,
    /// How many may come by it; 0: any number.
    pub limit: i32,
    pub used: i32,
    /// An admin lets each one in.
    pub asks: bool,
    pub waiting: i32,
    pub ended: bool,
    /// The chat's lasting link: ending it makes another.
    pub main: bool,
}

/// What a new or changed link is to be.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LinkRules {
    pub name: String,
    pub expires: i64,
    pub limit: i32,
    pub asks: bool,
}

/// Someone who asks to come in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JoinAsk {
    pub user: Sender,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub about: String,
    pub date: i64,
}

/// What an admin did lately, in words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminAction {
    pub id: String,
    pub date: i64,
    pub who: Sender,
    /// After the name: "removed Bob".
    pub text: String,
}

/// A page of [`AdminAction`]s, newest first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdminLog {
    pub actions: Vec<AdminAction>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

/// What a folder shows.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FolderRules {
    pub title: String,
    pub icon: String,
    /// Chats always in it, and never in it, by chat id.
    pub chats: Vec<String>,
    pub without: Vec<String>,
    /// Whole kinds of chat.
    pub contacts: bool,
    pub others: bool,
    pub groups: bool,
    pub channels: bool,
    pub bots: bool,
    /// Left out of those kinds.
    pub no_muted: bool,
    pub no_read: bool,
    pub no_archived: bool,
}

/// What a name's badge says of its owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Badge {
    /// The network checked who it is.
    Verified,
    /// A paying account.
    Premium,
    /// The network warns of it.
    Scam,
    /// It passes itself off as someone else.
    Fake,
}

/// What an account may do with a chat's history (`ClearHistory`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ClearRule {
    /// For this account.
    pub own: bool,
    /// For everyone in it.
    pub everyone: bool,
    /// A range of days, not only all of it.
    pub days: bool,
    /// A range of days for everyone in it too, where `everyone` is.
    pub days_everyone: bool,
}

/// A chat named in another's profile: a group both are in, a channel like
/// this one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NamedChat {
    pub id: String,
    pub title: String,
    pub kind: ChatKind,
    /// Its members or subscribers; 0 where the network does not say.
    #[serde(default)]
    pub members: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub photo: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mini: Option<String>,
}

/// A page of [`NamedChat`]s.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NamedChats {
    pub chats: Vec<NamedChat>,
    pub total: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

/// A picture a forum topic may have.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopicIcon {
    /// As `TopicInfo::emoji` names it.
    pub id: String,
    /// The emoji it stands for.
    pub emoji: String,
}

/// What this account may change of a group or channel (`EditChat`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct EditRule {
    pub title: bool,
    pub description: bool,
    /// The public name after the network's address.
    pub public_name: bool,
    pub photo: bool,
}
