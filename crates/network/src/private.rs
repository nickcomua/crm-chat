//! Reading that nobody else is told of (`privateReading`): what ghost mode
//! leaves of it.

use crate::{async_trait, MaybeSendSync, Result};

/// Marks messages read for this account alone. Ghost mode hides the person
/// from others, not from themselves: there the shell asks for this in place
/// of [`mark_read`](crate::Network::mark_read), and it is never held back by
/// the ghost rules.
///
/// A network has it when no one else learns of it and the row stays read
/// after a restart: its marks are private anyway (Discord, Slack), or the
/// client keeps the count itself. Where the network can tell the account's
/// other devices and only them, it does. For a network without it the page
/// keeps by itself what was read.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait PrivateReading: MaybeSendSync {
    /// Reads a chat, or one topic of it, up to the newest of `message_ids`;
    /// with none, the whole chat with every topic, a hand-made unread mark
    /// too.
    async fn read_privately(&self, id: &str, chat_id: &str, message_ids: &[String]) -> Result<()>;

    /// The account's other devices show the chat read as well
    /// (`privateReadingSync`); else it is read on this one alone.
    fn syncs(&self) -> bool {
        false
    }
}
