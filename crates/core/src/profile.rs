//! A chat's profile: who or what it is, and what was shared in it.

use serde::{Deserialize, Serialize};

use crate::{MediaKind, Message};

/// A tab of shared media, as Telegram's profile has them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SharedKind {
    /// Photos and videos.
    Media,
    Files,
    Links,
    Music,
    /// Voice and round video messages.
    Voice,
    Gifs,
}

impl SharedKind {
    pub const ALL: [SharedKind; 6] = [
        SharedKind::Media,
        SharedKind::Files,
        SharedKind::Links,
        SharedKind::Music,
        SharedKind::Voice,
        SharedKind::Gifs,
    ];

    /// Whether a message with this media and text is in the tab, for a
    /// client that sorts its own messages.
    pub fn holds(self, media: Option<MediaKind>, text: &str) -> bool {
        match self {
            SharedKind::Media => matches!(media, Some(MediaKind::Photo | MediaKind::Video)),
            SharedKind::Files => media == Some(MediaKind::Document),
            SharedKind::Links => text.contains("https://") || text.contains("http://"),
            SharedKind::Music => media == Some(MediaKind::Audio),
            SharedKind::Voice => matches!(media, Some(MediaKind::Voice | MediaKind::VideoNote)),
            SharedKind::Gifs => media == Some(MediaKind::Animation),
        }
    }
}

/// A page of a shared media tab, newest first, and where the next starts.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SharedPage {
    pub messages: Vec<Message>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

/// How many messages a tab has.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SharedCount {
    pub kind: SharedKind,
    pub count: i32,
}

/// A chat Saved Messages has messages from (a Saved Messages topic).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedTopic {
    pub id: String,
    pub title: String,
    /// `notes` (one's own), `hidden` (from someone who hides their
    /// account when forwarded) or `chat`.
    pub kind: String,
    /// The small photo of the chat it is from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub photo: Option<i32>,
    pub text: String,
    pub date: i32,
    pub pinned: bool,
    /// Telegram's sort key, a decimal string.
    pub order: String,
}

/// What a business says of itself. What it leaves out is empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Shop {
    pub about: String,
    pub address: String,
    /// In words, a line for each day.
    pub hours: Vec<String>,
    pub email: String,
    pub websites: Vec<String>,
    /// The network's own page of what it sells. It may be there for a
    /// business that sells nothing by it.
    pub catalogue: String,
}

/// Who or what a chat is, beyond its title.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatProfile {
    pub username: String,
    pub phone: String,
    /// A user's bio or a group's or channel's description.
    pub bio: String,
    /// Members of a group or subscribers of a channel; 0 for a person.
    pub members: i32,
    /// How many of them are online; 0 where the network does not say.
    #[serde(skip_serializing_if = "none")]
    pub online: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub badge: Option<crate::Badge>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub birthday: Option<crate::Birthday>,
    /// What this account wrote about the person, for itself (`Related`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// The groups this account and the person are both in.
    #[serde(skip_serializing_if = "none")]
    pub common: i32,
    /// For a business.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shop: Option<Shop>,
}

fn none(count: &i32) -> bool {
    *count == 0
}
