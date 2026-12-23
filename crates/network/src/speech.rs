//! A network's own speech recogniser.

use async_trait::async_trait;
use crm_chat_core::{SpeechAllowance, Transcript};

use crate::{MaybeSendSync, Result};

/// Voice and round video messages turned into text by the network's own
/// servers (`speechToText`). The app's own way is on the device
/// (`crates/speech`), for every network; this is the second choice, off
/// until the person picks it, since the network then works on the recording.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait SpeechToText: MaybeSendSync {
    /// What the message says; waits until the network has all of it. A
    /// refusal (none left, too long, a secret chat) is said in words.
    async fn transcribe(&self, id: &str, chat_id: &str, message_id: &str) -> Result<Transcript>;

    /// What the account may still have recognised. Asks nothing of the
    /// network that a client of its own would not know already.
    async fn speech_allowance(&self, id: &str) -> Result<SpeechAllowance>;
}
