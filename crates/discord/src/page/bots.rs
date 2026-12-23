//! Bots in a chat: pressing what is under their messages, and their slash
//! commands (`crate::bots`).

use crm_chat_core::{BotMenu, ButtonAnswer, ChatKeyboard, Message};
use crm_chat_network::{Bots, Error, Result};

use super::{base_id, AccountRuntime, Accounts, ResolvedTarget};
use crate::bots::{menu_of, Place};

fn said(error: crate::Error) -> Error {
    Error::new(error.to_string())
}

impl AccountRuntime {
    fn bot_place(target: &ResolvedTarget) -> Place {
        match &target.forum_topic {
            Some((server, channel)) => Place {
                channel: channel.clone(),
                server: Some(server.clone()),
            },
            None => Place {
                channel: target.raw_chat_id.clone(),
                server: None,
            },
        }
    }
}

#[crm_chat_network::async_trait]
impl Bots for Accounts {
    async fn press_button(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        button: &str,
    ) -> Result<ButtonAnswer> {
        let rt = self.active(id).await?;
        let target = rt.resolve_target(chat_id)?;
        let message = base_id(message);
        rt.know_message(&target, message).await?;
        let app = {
            let inner = rt.inner.lock().expect("discord account lock");
            let meta = inner.message_meta.get(message);
            meta.and_then(|meta| meta.app.clone())
        };
        let app = app.ok_or_else(|| Error::new("The button is gone"))?;
        let place = AccountRuntime::bot_place(&target);
        let client = rt.client()?;
        client
            .press(&place, message, &app, button)
            .await
            .map_err(said)?;
        Ok(ButtonAnswer::default())
    }

    async fn bot_menu(&self, id: &str, chat_id: &str) -> Result<BotMenu> {
        let rt = self.active(id).await?;
        let place = AccountRuntime::bot_place(&rt.resolve_target(chat_id)?);
        let commands = rt.client()?.commands(&place).await.map_err(said)?;
        Ok(menu_of(&commands))
    }

    /// Discord's bots have none.
    async fn chat_keyboard(&self, _id: &str, _chat_id: &str) -> Result<Option<ChatKeyboard>> {
        Ok(None)
    }

    async fn start_bot(&self, _id: &str, _chat_id: &str, _start: &str) -> Result<Message> {
        Err(Error::new("A Discord bot needs no start"))
    }

    fn starts(&self) -> bool {
        false
    }

    fn runs_commands(&self) -> bool {
        true
    }

    async fn run_command(&self, id: &str, chat_id: &str, text: &str) -> Result<ButtonAnswer> {
        let rt = self.active(id).await?;
        let place = AccountRuntime::bot_place(&rt.resolve_target(chat_id)?);
        let text = rt.spelled(text.trim());
        let client = rt.client()?;
        client.run_command(&place, &text).await.map_err(said)?;
        Ok(ButtonAnswer::default())
    }
}
