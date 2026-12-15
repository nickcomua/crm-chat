//! Typing status: what someone is doing in a chat right now.

use serde::{Deserialize, Serialize};

/// What someone is doing in a chat (TDLib's `ChatAction`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Activity {
    Typing,
    RecordingVideo,
    UploadingVideo,
    RecordingVoice,
    UploadingVoice,
    UploadingPhoto,
    UploadingDocument,
    ChoosingSticker,
    ChoosingLocation,
    ChoosingContact,
    PlayingGame,
    RecordingVideoNote,
    UploadingVideoNote,
    /// Stopped.
    Cancel,
}

/// Someone's activity in a chat, for the page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatActivity {
    pub chat_id: String,
    /// Who is doing it, as a message's author is named: `user:<id>` or
    /// `chat:<id>`.
    pub sender_id: String,
    /// Their first name (a chat's title), for a group's "Ann is typing…";
    /// empty in a private chat, which needs none.
    pub name: String,
    pub action: Activity,
}
