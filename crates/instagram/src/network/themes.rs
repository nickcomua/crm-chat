//! Instagram's chat themes behind the network contract.

use crm_chat_core::ChatTheme;
use crm_chat_network::{ChatThemes, Result};

use crate::page::Accounts;

/// Its colours only; the pictures some have are not shown.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl ChatThemes for Accounts {
    async fn chat_themes(&self, id: &str) -> Result<Vec<ChatTheme>> {
        Ok(Accounts::chat_themes(self, id).await?)
    }

    async fn chat_theme(&self, id: &str, chat_id: &str) -> Result<Option<String>> {
        Ok(Accounts::chat_theme(self, id, chat_id).await?)
    }

    async fn set_chat_theme(&self, id: &str, chat_id: &str, theme: Option<&str>) -> Result<()> {
        Ok(Accounts::set_chat_theme(self, id, chat_id, theme).await?)
    }
}
