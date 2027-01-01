//! What a message's text carries besides its characters: formatting,
//! custom emoji, and the animation for a message that is one emoji.

use serde::{Deserialize, Serialize};

/// A run of a message's text that Telegram marks (`textEntity`). Offsets
/// and lengths count UTF-16 code units, as JavaScript strings do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entity {
    pub offset: i32,
    pub length: i32,
    #[serde(flatten)]
    pub kind: EntityKind,
}

/// What an entity makes of its run. Mentions, hashtags, e-mail addresses
/// and the like show as links; kinds the page has no use for are left out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum EntityKind {
    Bold,
    Italic,
    Underline,
    Strike,
    Spoiler,
    Code,
    Pre,
    Quote,
    /// A link in the text itself.
    Url,
    /// A link behind other text.
    #[serde(rename_all = "camelCase")]
    TextUrl {
        url: String,
    },
    /// Telegram's @username, #hashtag, $cashtag or /command. A username is a
    /// link to its t.me page: other networks' mentions are `MentionName`s.
    Mention,
    /// Somebody's name, which is no address. No `user_id` (""): a channel,
    /// or everybody.
    #[serde(rename_all = "camelCase")]
    MentionName {
        user_id: String,
    },
    Email,
    Phone,
    /// A custom emoji (`getCustomEmojiStickers` has its sticker). Its run is
    /// the ordinary emoji to show without it.
    #[serde(rename_all = "camelCase")]
    CustomEmoji {
        id: String,
    },
}

/// Telegram's animation for a message that is one emoji
/// (`messageAnimatedEmoji`), shown big in place of the text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BigEmoji {
    pub file_id: i32,
    pub mime: String,
    pub width: i32,
    pub height: i32,
}

/// Custom emoji of one place, to write with.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmojiPack {
    pub id: String,
    pub title: String,
    pub emoji: Vec<PackEmoji>,
}

/// One of an [`EmojiPack`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackEmoji {
    pub emoji: CustomEmoji,
    /// What it is searched by.
    pub name: String,
    /// The text that writes it in a message.
    pub insert: String,
}

/// A custom emoji's sticker, for drawing it inline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomEmoji {
    pub id: String,
    pub file_id: i32,
    pub mime: String,
    /// A still (WebP) for an animated one, when Telegram has it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumb_file_id: Option<i32>,
    /// The ordinary emoji it stands for.
    pub emoji: String,
}
