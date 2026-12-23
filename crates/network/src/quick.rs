//! Words kept to be sent again and again.

use async_trait::async_trait;
use crm_chat_core::QuickReply;

use crate::{MaybeSendSync, Result};

/// The account's quick replies (`quickReplies`). The page asks for them each
/// time a "/" begins a message, so they come from what is kept here.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait QuickReplies: MaybeSendSync {
    /// By their shortcuts.
    async fn quick_replies(&self, id: &str) -> Result<Vec<QuickReply>>;

    /// Changes the reply of that id, or makes one when it has none. No two
    /// have the same shortcut.
    async fn save_quick_reply(&self, id: &str, reply: &QuickReply) -> Result<()>;

    async fn delete_quick_reply(&self, id: &str, reply: &str) -> Result<()>;
}
