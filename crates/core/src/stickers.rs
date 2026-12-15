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
    pub mime: String,
    pub width: i32,
    pub height: i32,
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
