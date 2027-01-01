//! Media in messages, and a file the page chose to send.

use serde::{Deserialize, Serialize};

/// The eight media kinds a message can carry and the page can send.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MediaKind {
    Photo,
    Video,
    Animation,
    Sticker,
    Voice,
    VideoNote,
    Audio,
    Document,
}

/// A message's media. `file_id` is the full file, `thumb_file_id` a small
/// preview image when Telegram has one, and `mini` a tiny inline JPEG
/// (base64) to blur in while either downloads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Media {
    pub kind: MediaKind,
    pub file_id: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thumb_file_id: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mini: Option<String>,
    pub width: i32,
    pub height: i32,
    /// Seconds, for video, animation, voice, video notes and audio.
    pub duration: i32,
    /// File name, or "performer – title" for audio.
    pub name: String,
    pub mime: String,
    pub size: i64,
    /// Caption text; "" when there is none.
    pub caption: String,
    /// Self-destructing ("secret") media: shown only after a tap.
    pub secret: bool,
    /// Sent with a spoiler.
    pub spoiler: bool,
    /// Self-destruct timer of secret media.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub destruct: Option<Destruct>,
    /// This client saved its own copy (`file_id` is then the copy's).
    #[serde(default)]
    pub kept: bool,
    /// A voice note's loudness over time, 0–31 per sample, as Telegram
    /// clients draw it. Empty when the sender sent none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waveform: Vec<u8>,
    /// Telegram destroyed it; only this client's copy is left.
    #[serde(default)]
    pub destroyed: bool,
    /// A sticker's pack, to open it from the sticker.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set_id: Option<String>,
    /// A voice or round video message someone has played: for an incoming
    /// one this account, for an outgoing one the other side.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub listened: bool,
}

/// A secret message's self-destruct timer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Destruct {
    /// Seconds from opening to destruction; 0 means once viewed.
    pub after: i32,
    /// Seconds left once opened and counting; 0 before that.
    pub left: i32,
}

/// A file the page chose to send.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Upload {
    pub kind: MediaKind,
    pub name: String,
    /// The file's bytes, base64, when they come in this call.
    #[serde(default)]
    pub data: String,
    /// The part the page streamed the file's bytes to beforehand
    /// (`telegram_upload_part`, see `parts.rs`), instead of `data`.
    #[serde(default)]
    pub part: Option<String>,
    #[serde(default)]
    pub caption: String,
    #[serde(default)]
    pub width: i32,
    #[serde(default)]
    pub height: i32,
    #[serde(default)]
    pub duration: i32,
    /// Sends it as secret media: destroyed this many seconds after the
    /// recipient opens it (0 = once viewed). Photos, videos, voice and
    /// video notes only.
    #[serde(default)]
    pub self_destruct: Option<i32>,
    /// Covered until it is tapped. Photos, videos and GIFs only.
    #[serde(default)]
    pub spoiler: bool,
    /// A voice note's waveform, Telegram's packed base64 (see
    /// `encode_waveform`); empty for none.
    #[serde(default)]
    pub waveform: String,
    /// A JPEG still for a video, round video or GIF, as Telegram clients
    /// send one: without it the video shows as an empty box. A music
    /// file's cover.
    #[serde(default)]
    pub thumbnail: Option<UploadThumbnail>,
    /// A music file's title and artist, from its tags (web/src/songTags.ts);
    /// its `thumbnail` is the cover.
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub performer: String,
    /// The message this one replies to, in the same chat.
    #[serde(default)]
    pub reply_to: Option<String>,
    /// Without sound, or scheduled (`schedule.rs`); an album's first
    /// upload's apply to it all.
    #[serde(default)]
    pub options: crate::SendOptions,
}

/// A voice note's loudness out of its packed form (an [`Upload`]'s
/// `waveform`, base64 taken off): samples of 0–31, five bits each, the lowest
/// bit first.
pub fn waveform_samples(packed: &[u8]) -> Vec<u8> {
    let bit = |at: usize| {
        packed
            .get(at / 8)
            .is_some_and(|byte| byte >> (at % 8) & 1 == 1)
    };
    (0..packed.len() * 8 / 5)
        .map(|sample| (0..5).fold(0, |value, at| value | u8::from(bit(sample * 5 + at)) << at))
        .collect()
}

/// A thumbnail the page made for an upload.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct UploadThumbnail {
    /// JPEG bytes, base64.
    pub data: String,
    pub width: i32,
    pub height: i32,
}
