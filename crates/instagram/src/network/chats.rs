//! What Instagram offers in a chat, behind the network contract: pinned
//! messages.

use crm_chat_core::{Message, SharedPage};
use crm_chat_network::{MessagePins, Result};

use crate::page::Accounts;

/// Up to three, for everyone in the chat.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl MessagePins for Accounts {
    async fn pinned_message(&self, id: &str, chat_id: &str) -> Result<Option<Message>> {
        let pinned = Accounts::pinned_messages(self, id, chat_id).await?;
        Ok(pinned.into_iter().next())
    }

    async fn set_message_pinned(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        pinned: bool,
    ) -> Result<()> {
        Ok(Accounts::set_message_pinned(self, id, chat_id, message, pinned).await?)
    }

    async fn pinned_messages(
        &self,
        id: &str,
        chat_id: &str,
        from: Option<&str>,
    ) -> Result<SharedPage> {
        Ok(SharedPage {
            messages: match from {
                Some(_) => Vec::new(),
                None => Accounts::pinned_messages(self, id, chat_id).await?,
            },
            next: None,
        })
    }

    fn many_pins(&self) -> bool {
        true
    }
}
