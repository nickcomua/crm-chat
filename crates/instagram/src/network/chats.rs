//! What Instagram offers in a chat, behind the network contract: pinned
//! messages, messages sent on, people to name, and typing.

use crm_chat_core::{
    Activity, Forward, ForwardTarget, Mentionable, Message, OwnStatus, Presence, SharedPage,
    Translation,
};
use crm_chat_network::{
    Error, Forwards, MessagePins, NamePeople, OnlineStatus, Result, Translate, Typing,
};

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

/// Only typing: the web client tells nothing else one does.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Typing for Accounts {
    async fn chat_action(&self, id: &str, chat_id: &str, action: Activity) -> Result<()> {
        match action {
            Activity::Typing => Ok(Accounts::chat_action(self, id, chat_id, true).await?),
            Activity::Cancel => Ok(Accounts::chat_action(self, id, chat_id, false).await?),
            _ => Ok(()),
        }
    }
}

/// A group's members, from the chat list: nobody is asked.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl NamePeople for Accounts {
    async fn mentionable(&self, id: &str, chat_id: &str, query: &str) -> Result<Vec<Mentionable>> {
        Ok(Accounts::mentionable(self, id, chat_id, query).await?)
    }
}

/// As Instagram's own "Forward": the message is marked, not whose it was.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Forwards for Accounts {
    async fn forward_messages(
        &self,
        id: &str,
        from_chat_id: &str,
        message_ids: &[String],
        to_chat_id: &str,
    ) -> Result<Vec<Message>> {
        let sent = Accounts::forward_messages(self, id, from_chat_id, message_ids, to_chat_id);
        Ok(sent.await?)
    }

    async fn forwards_itself(&self, id: &str, chat_id: &str, message_id: &str) -> Result<bool> {
        Ok(Accounts::forwards_itself(self, id, chat_id, message_id).await?)
    }

    async fn forward_target(&self, _: &str, _: &Forward) -> Result<ForwardTarget> {
        Err(Error::new("Instagram does not say where this came from."))
    }

    fn names_origin(&self) -> bool {
        false
    }
}

/// Instagram's own translator, as under a message of its web client.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Translate for Accounts {
    async fn translate(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        language: &str,
    ) -> Result<Translation> {
        Ok(Accounts::translate(self, id, chat_id, message, language).await?)
    }
}

/// "Active now". An account whose activity status is off (`settings.rs` turns
/// it on) shows its own to nobody and has nobody's shown to it: all are `Off`.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl OnlineStatus for Accounts {
    async fn presence(&self, id: &str, chat_id: &str) -> Result<Presence> {
        Ok(Accounts::presence(self, id, chat_id).await?)
    }

    async fn set_online(&self, id: &str, online: bool) -> Result<()> {
        Ok(Accounts::set_online(self, id, online).await?)
    }

    /// Their note of today.
    async fn status_text(&self, id: &str, chat_id: &str) -> Result<String> {
        Ok(Accounts::note_of(self, id, chat_id).await?)
    }

    fn notes(&self) -> bool {
        true
    }

    async fn own_status(&self, id: &str) -> Result<OwnStatus> {
        Ok(OwnStatus {
            text: Accounts::own_note(self, id).await?,
            ..OwnStatus::default()
        })
    }

    async fn set_own_status(&self, id: &str, status: &OwnStatus) -> Result<()> {
        Ok(Accounts::set_own_note(self, id, &status.text).await?)
    }
}
