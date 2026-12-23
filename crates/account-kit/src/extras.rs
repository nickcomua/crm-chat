//! Buttons under messages ([`crm_chat_network::Bots`]). The kit's networks
//! have no keyboards, no commands and nothing to start: only buttons that
//! come with a message, and the network's word when one is pressed.

use crm_chat_core::{BotMenu, ButtonAnswer, ButtonDoes, ChatKeyboard, Message};
use crm_chat_network::{async_trait, vocabulary as v, Bots, Error, Result};

use crate::accounts::{local, Accounts};
use crate::protocol::Protocol;

#[async_trait]
impl<P: Protocol> Bots for Accounts<P> {
    async fn press_button(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        button: &str,
    ) -> Result<ButtonAnswer> {
        let live = self.live(id)?;
        let wanted = [message.to_owned()];
        let kept = Self::wanted(&live, local(id, chat_id)?, &wanted)?.remove(0);
        // Only one that is there now, and only one that tells the network.
        let there = kept
            .buttons
            .iter()
            .flatten()
            .any(|one| one.id == button && one.does == ButtonDoes::Answer);
        if !there {
            return Err(Error::new("This button is not there any more"));
        }
        live.client.press(&kept, button).await
    }

    async fn bot_menu(&self, _: &str, _: &str) -> Result<BotMenu> {
        Ok(BotMenu::default())
    }

    async fn chat_keyboard(&self, _: &str, _: &str) -> Result<Option<ChatKeyboard>> {
        Ok(None)
    }

    async fn start_bot(&self, _: &str, _: &str, _: &str) -> Result<Message> {
        Err(Error::unsupported(v::BOTS))
    }
}
