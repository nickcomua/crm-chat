//! An account's client while its network wants the person first
//! ([`crate::End::ActionRequired`]): nothing the page asks reaches the
//! network until that is over.

use std::sync::Arc;

use crm_chat_core::Activity;
use crm_chat_network::pace::{paused_text, Pacer};
use crm_chat_network::{Error, Result};

use crate::model::Message;
use crate::protocol::{async_trait, Client, End, Outgoing, Sent};

pub(crate) struct Guard {
    pub client: Arc<dyn Client>,
    pub pacer: Arc<Pacer>,
    pub network: &'static str,
}

impl Guard {
    fn client(&self) -> Result<&dyn Client> {
        if self.pacer.look(|pace, _| pace.action().is_some()) {
            return Err(Error::new(paused_text(self.network)));
        }
        Ok(&*self.client)
    }
}

#[async_trait]
impl Client for Guard {
    async fn run(&self) -> End {
        self.client.run().await
    }

    async fn send(&self, message: Outgoing) -> Result<Sent> {
        self.client()?.send(message).await
    }

    async fn read(&self, chat: &str, newest: &Message, read: &[Message]) -> Result<()> {
        self.client()?.read(chat, newest, read).await
    }

    async fn react(&self, message: &Message, emoji: &str, add: bool) -> Result<()> {
        self.client()?.react(message, emoji, add).await
    }

    async fn edit(&self, message: &Message, text: &str) -> Result<()> {
        self.client()?.edit(message, text).await
    }

    async fn delete(&self, messages: &[Message], everyone: bool) -> Result<()> {
        self.client()?.delete(messages, everyone).await
    }

    async fn typing(&self, chat: &str, activity: Activity) -> Result<()> {
        self.client()?.typing(chat, activity).await
    }

    async fn set_muted(&self, chat: &str, muted: bool) -> Result<()> {
        self.client()?.set_muted(chat, muted).await
    }

    async fn set_archived(&self, chat: &str, archived: bool) -> Result<()> {
        self.client()?.set_archived(chat, archived).await
    }

    async fn history(&self, chat: &str, before: Option<&Message>) -> Result<bool> {
        self.client()?.history(chat, before).await
    }

    async fn download(&self, source: &serde_json::Value) -> Result<Vec<u8>> {
        self.client()?.download(source).await
    }

    /// The person's own wish; asked even then.
    async fn logout(&self) -> Result<()> {
        self.client.logout().await
    }

    async fn close(&self) {
        self.client.close().await;
    }
}
