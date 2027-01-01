//! A link's preview card, as Telegram draws it under a text message, and
//! the media this client downloaded from a link (`crates/linkmedia`).

use serde::{Deserialize, Serialize};

use crate::Media;

/// TDLib's `linkPreview`: the site's name, title and description, and the
/// picture or media Telegram fetched for it. Its files download like any
/// message's (`Media::file_id`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkPreview {
    pub url: String,
    /// The link as the card shows it: no scheme, maybe shortened.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub display_url: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub site: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub author: String,
    /// The card's picture or media; several for an album preview.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub media: Vec<Media>,
    /// Show the media full width rather than as a small picture beside the
    /// text.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub large: bool,
    /// The card can be of the other size too (`LinkCards::layouts`): some
    /// pages have one size alone.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub resizable: bool,
    /// Put the media above the title and description.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub media_above: bool,
    /// Put the whole card above the message's text.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub above_text: bool,
    /// The page reads as an article in the app (`Articles::article`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub article: bool,
}

/// A TikTok, Instagram or YouTube link's video, photos or music, which
/// the person downloaded with the link's play or download button. Kept
/// with its message; the files are this client's own (negative file ids,
/// as kept secret media's), so they show, play and save like any media.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkMedia {
    pub url: String,
    /// `tikTok`, `instagram`, `youTube` or `youTubeMusic` (as
    /// `crates/linkmedia`'s `Site` names them).
    pub site: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub author: String,
    /// One video or track, or a post's photos and videos in order.
    pub media: Vec<Media>,
}
