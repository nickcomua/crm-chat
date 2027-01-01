//! Stickers of any network on any other: the ones kept in the app
//! ([`Shelf`]), and converting one to what a network takes ([`convert`]).
//!
//! The browser build keeps stickers but does not convert them: it has
//! Telegram only, which takes what it gave.

#[cfg(not(target_family = "wasm"))]
mod convert;
#[cfg(not(target_family = "wasm"))]
mod frames;
#[cfg(not(target_family = "wasm"))]
mod lottie;
mod shelf;
#[cfg(not(target_family = "wasm"))]
mod vp9;
#[cfg(not(target_family = "wasm"))]
mod webm;

use std::fmt;

use crm_chat_core::StickerFormat;

#[cfg(not(target_family = "wasm"))]
pub use convert::convert;
pub use shelf::{Kept, Shelf, Sticker};

/// A sticker ready for its network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Converted {
    pub bytes: Vec<u8>,
    pub format: StickerFormat,
    pub width: u32,
    pub height: u32,
    /// Its length in milliseconds; 0 for a still one.
    pub lasts: u32,
}

/// Why a sticker could not be read, converted or kept: words for the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(String);

impl Error {
    pub(crate) fn new(why: impl Into<String>) -> Self {
        Self(why.into())
    }

    #[cfg_attr(target_family = "wasm", allow(dead_code))]
    pub(crate) fn unreadable() -> Self {
        Self::new("this sticker's file cannot be read")
    }
}

impl fmt::Display for Error {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        to.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

/// The format of a sticker's file, from its bytes: names and types that
/// networks give are often wrong or missing.
pub fn format(bytes: &[u8]) -> Option<StickerFormat> {
    if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        return Some(StickerFormat::Webp);
    }
    if bytes.starts_with(&[0x1F, 0x8B]) {
        return Some(StickerFormat::Tgs);
    }
    if bytes.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
        return Some(StickerFormat::Webm);
    }
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some(StickerFormat::Png);
    }
    if bytes.starts_with(b"GIF8") {
        return Some(StickerFormat::Gif);
    }
    let text = bytes.trim_ascii_start();
    (text.starts_with(b"{") && text.windows(8).take(65_536).any(|at| at == b"\"layers\""))
        .then_some(StickerFormat::Lottie)
}
