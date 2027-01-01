//! Stickers and sticker packs.

use serde::{Deserialize, Serialize};

/// One sticker: its file (WebP, WebM or Lottie TGS), a still thumbnail
/// when Telegram has one, and its emoji.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StickerItem {
    pub file_id: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumb_file_id: Option<i32>,
    pub emoji: String,
    /// What its network calls it, to search by; "" where stickers have no
    /// names.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub mime: String,
    pub width: i32,
    pub height: i32,
    /// Its pack; "" for one that has none.
    pub set_id: String,
}

/// A sticker pack. `stickers` is empty in the list of installed packs,
/// which shows `cover` only; an opened pack has them all.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StickerPack {
    pub id: String,
    pub title: String,
    pub name: String,
    pub installed: bool,
    pub archived: bool,
    pub official: bool,
    pub count: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover: Option<StickerItem>,
    pub stickers: Vec<StickerItem>,
}

/// The file formats stickers come in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StickerFormat {
    Webp,
    /// Lottie, gzipped (Telegram).
    Tgs,
    /// Lottie as it is (Discord).
    Lottie,
    /// VP9 with transparency (Telegram's video stickers).
    Webm,
    /// Also APNG.
    Png,
    Gif,
}

impl StickerFormat {
    pub fn mime(self) -> &'static str {
        match self {
            Self::Webp => "image/webp",
            Self::Tgs => "application/x-tgsticker",
            Self::Lottie => "application/json",
            Self::Webm => "video/webm",
            Self::Png => "image/png",
            Self::Gif => "image/gif",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Webp => "webp",
            Self::Tgs => "tgs",
            Self::Lottie => "json",
            Self::Webm => "webm",
            Self::Png => "png",
            Self::Gif => "gif",
        }
    }
}

/// How a sticker fills the size its network wants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StickerFit {
    /// Exactly `side`×`side`, transparent where it is empty.
    Square,
    /// Its longer side is `side`.
    Side,
    /// No side longer than `side`; a small one stays small.
    Within,
}

/// What a network takes as a sticker (`crates/stickers` converts to it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StickerSpec {
    /// Formats sent as they are, when the size and length are right.
    pub takes: &'static [StickerFormat],
    /// What a still and a moving sticker of another format become.
    pub still: StickerFormat,
    pub moving: StickerFormat,
    pub fit: StickerFit,
    pub side: u32,
    pub still_bytes: usize,
    pub moving_bytes: usize,
    /// The longest animation, in milliseconds; the rest is cut.
    pub longest: u32,
    pub frames_per_second: u32,
}

impl StickerSpec {
    /// Telegram's own rules for static, animated and video stickers
    /// (core.telegram.org/stickers).
    pub const TELEGRAM: Self = Self {
        takes: &[StickerFormat::Webp, StickerFormat::Tgs, StickerFormat::Webm],
        still: StickerFormat::Webp,
        moving: StickerFormat::Webm,
        fit: StickerFit::Side,
        side: 512,
        still_bytes: 512 * 1024,
        moving_bytes: 256 * 1024,
        longest: 3_000,
        frames_per_second: 30,
    };

    /// WhatsApp's rules for sticker apps (github.com/WhatsApp/stickers).
    pub const WHATSAPP: Self = Self {
        takes: &[StickerFormat::Webp],
        still: StickerFormat::Webp,
        moving: StickerFormat::Webp,
        fit: StickerFit::Square,
        side: 512,
        still_bytes: 100 * 1024,
        moving_bytes: 500 * 1024,
        longest: 10_000,
        frames_per_second: 15,
    };

    /// What Signal's apps make stickers of, sent as a picture without a
    /// frame: it is in no pack.
    pub const SIGNAL: Self = Self {
        side: 512,
        still_bytes: 300 * 1024,
        ..Self::PICTURE
    };

    /// A picture in place of a sticker, for networks that take none: a
    /// transparent PNG or GIF.
    pub const PICTURE: Self = Self {
        takes: &[StickerFormat::Png, StickerFormat::Gif],
        still: StickerFormat::Png,
        moving: StickerFormat::Gif,
        fit: StickerFit::Within,
        side: 320,
        still_bytes: 1024 * 1024,
        moving_bytes: 6 * 1024 * 1024,
        longest: 6_000,
        frames_per_second: 15,
    };

    /// A still picture also of a moving sticker, for a network that takes a
    /// GIF only as a file to download.
    pub const STILL_PICTURE: Self = Self {
        takes: &[StickerFormat::Png],
        moving: StickerFormat::Png,
        ..Self::PICTURE
    };
}
