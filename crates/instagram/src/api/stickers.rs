//! Direct's sticker panel: the tray of stickers and sending one. Names,
//! `doc_id`s and variables are those of Instagram's own public page code
//! (2026-12-23).

use serde::{Deserialize, Serialize};

use super::Connection;
use crate::meta::graphql::Operation;

pub const TRAY: Operation = Operation {
    name: "IGDComposerRichContentStickersV2Query",
    doc_id: "27793508156903587",
};
pub const SEND: Operation = Operation {
    name: "IGDirectStoreStickerSendMutation",
    doc_id: "29499963042934119",
};

/// The tray's sections that hold Instagram's own stickers, which are sent by
/// their id. The others (avatars, cut out photos) are made on the phone.
pub const OWN_STICKERS: &str = "FIRST_PARTY_STICKER";

/// What is searched for; "" for the panel as it opens. Left out, Instagram
/// answers "missing_required_variable_value" (live, 2026-12-23).
#[derive(Serialize)]
pub struct TrayVariables<'a> {
    pub search_query: &'a str,
}

#[derive(Debug, Deserialize)]
pub struct TrayData {
    #[serde(default)]
    pub xig_igd_stickers_query: Option<Tray>,
}

#[derive(Debug, Deserialize)]
pub struct Tray {
    pub sections: Connection<Option<Section>>,
}

/// A row of the panel: stickers under one heading.
#[derive(Debug, Clone, Deserialize)]
pub struct Section {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default, rename = "type")]
    pub kind: Option<String>,
    #[serde(default)]
    pub stickers: Option<Connection<Option<Sticker>>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Sticker {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub alt_text: Option<String>,
    #[serde(default)]
    pub animated_info: Option<Animated>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Animated {
    #[serde(default)]
    pub webp: Option<Webp>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Webp {
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub width: Option<f64>,
    #[serde(default)]
    pub height: Option<f64>,
}

#[derive(Serialize)]
pub struct SendVariables<'a> {
    pub data: StickerData<'a>,
    pub send_data: StickerSendData<'a>,
}

#[derive(Serialize)]
pub struct StickerData<'a> {
    /// Also the thread's `thread_fbid`, whatever the name says.
    pub ig_thread_igid: &'a str,
    pub offline_threading_id: &'a str,
    pub sticker_id: &'a str,
}

#[derive(Serialize)]
pub struct StickerSendData<'a> {
    pub offline_threading_id: &'a str,
    pub reply_to_message_id: Option<&'a str>,
    /// The thread's `thread_fbid`.
    pub thread_id: &'a str,
}

#[derive(Serialize)]
pub struct SendData<'a> {
    /// The thread's `thread_fbid`.
    pub thread_id: &'a str,
    pub offline_threading_id: &'a str,
    pub reply_to_message_id: Option<&'a str>,
    pub recipient_users: Option<&'a str>,
    pub forwarded_from_thread_id: Option<&'a str>,
    pub is_forwarded_from_own_message: Option<bool>,
}

/// A sticker or GIF that was sent. Unlike a text's, the answer has no time
/// (a GIF's, live, 2026-12-23).
#[derive(Debug, Deserialize)]
pub struct Sent {
    pub message_id: String,
}

#[derive(Debug, Deserialize)]
pub struct SentData {
    pub direct_store_sticker_send_with_slide_response: Sent,
}

/// The panel's GIFs: what its search finds, or those in fashion for no
/// words, thirty at once and no more. This call and the next are as
/// Instagram's own public page code has them (2026-12-23).
pub const GIFS: Operation = Operation {
    name: "IGDComposerRichContentGifsV2Query",
    doc_id: "26614196041607789",
};
pub const SEND_GIF: Operation = Operation {
    name: "IGDirectAnimatedMediaSendMutation",
    doc_id: "28875993872054115",
};

#[derive(Serialize)]
pub struct GifVariables<'a> {
    pub search_query: &'a str,
}

#[derive(Debug, Deserialize)]
pub struct GifData {
    #[serde(default)]
    pub xig_igd_stickers_query: Option<GifTray>,
}

#[derive(Debug, Deserialize)]
pub struct GifTray {
    pub sections: Connection<Option<GifSection>>,
}

#[derive(Debug, Deserialize)]
pub struct GifSection {
    #[serde(default)]
    pub stickers: Option<Connection<Option<Gif>>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Gif {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub animated_info: Option<Moving>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Moving {
    #[serde(default)]
    pub mp4: Option<Webp>,
}

#[derive(Serialize)]
pub struct SendGifVariables<'a> {
    pub data: GifToSend<'a>,
    pub send_data: SendGifData<'a>,
}

#[derive(Serialize)]
pub struct GifToSend<'a> {
    pub is_random: bool,
    pub is_sticker: bool,
    pub reply_to_message_id: Option<&'a str>,
    pub sticker_id: &'a str,
}

#[derive(Serialize)]
pub struct SendGifData<'a> {
    #[serde(flatten)]
    pub common: SendData<'a>,
    pub send_attribution: &'a str,
}

#[derive(Debug, Deserialize)]
pub struct SentGifData {
    pub direct_animated_media_send: Sent,
}
