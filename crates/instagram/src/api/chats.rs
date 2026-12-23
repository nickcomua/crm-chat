//! What Direct's web client can do in a chat beyond sending to it: the
//! messages pinned there. Names, `doc_id`s and variables as mautrix-meta's
//! `instameow` has them (2026-12); *unverified* here until a live run says
//! otherwise.

use serde::{Deserialize, Serialize};

use crate::meta::graphql::Operation;

/// As many messages as a chat can have pinned.
pub const MOST_PINS: usize = 3;

pub const PIN_MESSAGE: Operation = Operation {
    name: "useIGDPinMessageOffMsysMutation",
    doc_id: "27027218840244998",
};
pub const UNPIN_MESSAGE: Operation = Operation {
    name: "useIGDUnpinMessageOffMsysMutation",
    doc_id: "26919110827778778",
};

#[derive(Serialize)]
pub struct PinMessageVariables<'a> {
    pub thread_fbid: &'a str,
    pub message_id: &'a str,
    /// Only when pinning: with three pinned, the oldest makes room.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub should_replace_oldest_pin: Option<bool>,
}

/// A pinned message, as a thread and the pin calls name it.
#[derive(Debug, Clone, Deserialize)]
pub struct PinnedMessage {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub message_id: Option<String>,
}

impl PinnedMessage {
    pub fn mid(&self) -> Option<&str> {
        self.message_id.as_deref().or(self.id.as_deref())
    }
}

/// Reads a text in another language, as the web client's "Translate" under a
/// message does. Name, `doc_id` and variables are those of Instagram's own
/// public page code (2026-12-23); *unverified* here until a live run.
pub const TRANSLATE: Operation = Operation {
    name: "IGDMessageTranslationStoreQuery",
    doc_id: "27167970989506587",
};

/// The error taken to say that the text is in that language already. The
/// page shows the text as it is for this one and for 10, and says of neither
/// what it means; 10 came live for a German text to be read in English, so
/// here it is a failure.
pub const NOTHING_TO_TRANSLATE: i64 = 9;

#[derive(Serialize)]
pub struct TranslateVariables<'a> {
    pub content: &'a str,
    pub message_id: &'a str,
    /// A browser's language with an underscore: `en_US`, `pt_BR`, `uk`.
    pub target_dialect_code: &'a str,
}

#[derive(Debug, Deserialize)]
pub struct TranslateData {
    #[serde(default)]
    pub igd_detect_and_translate_text_content_query: Option<Vec<Option<Translated>>>,
}

#[derive(Debug, Deserialize)]
pub struct Translated {
    #[serde(default)]
    pub error_code: Option<i64>,
    #[serde(default)]
    pub translated_text: Option<String>,
}
