//! Direct's sticker panel: the tray of stickers and sending one. Names,
//! `doc_id`s and variables as mautrix-meta's `instameow` has them (2026-12);
//! *unverified* here until a live run says otherwise. The panel's GIF search
//! is not among what is known.

use serde::{Deserialize, Serialize};

use super::{Connection, SentMessage};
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

/// The web client asks for the tray with nothing set.
#[derive(Serialize)]
pub struct TrayVariables {}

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
    pub send_data: SendData<'a>,
}

#[derive(Serialize)]
pub struct StickerData<'a> {
    pub sticker_id: &'a str,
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

#[derive(Debug, Deserialize)]
pub struct SentData {
    pub direct_store_sticker_send_with_slide_response: SentMessage,
}
