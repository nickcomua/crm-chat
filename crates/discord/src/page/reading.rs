//! Reading chats, and servers with all their channels. Nobody else ever sees
//! an ack on Discord, so ghost mode holds none back.

use super::{base_id, dmodel, snowflake, strip_account_prefix, AccountRuntime, Accounts, Arc};

impl AccountRuntime {
    /// Takes the hand-made unread mark off a chat or server.
    fn unmark(&self, chat: &str) {
        let mut inner = self.inner.lock().expect("discord account lock");
        inner.marked.remove(chat);
    }

    /// Shows channels of a chat as read, whatever Discord still says of it.
    async fn show_read(self: &Arc<Self>, chat: &str, channels: Vec<String>) {
        {
            let mut inner = self.inner.lock().expect("discord account lock");
            for channel in &channels {
                inner.unread.remove(channel);
                inner.nothing_new.remove(channel);
            }
        }
        self.handle_gateway_event(dmodel::LiveEvent::TopicRows {
            chat_id: chat.to_owned(),
            topic_ids: channels,
        })
        .await;
    }
}

impl Accounts {
    /// Marks the chat read up to the newest of `message_ids`; with none, up
    /// to the deleted message it is still unread for.
    pub async fn mark_read(
        &self,
        id: &str,
        chat_id: &str,
        message_ids: &[String],
    ) -> Result<(), String> {
        let rt = self.active(id).await?;
        let target = rt.resolve_target(chat_id)?;
        let newest = message_ids
            .iter()
            .map(|mid| base_id(mid))
            .filter_map(|mid| snowflake::parse_id(mid).ok().map(|n| (n, mid)))
            .max_by_key(|(n, _)| *n)
            .map(|(_, s)| s);
        if let Ok(chat) = strip_account_prefix(id, chat_id) {
            rt.unmark(chat);
        }
        let client = rt.connected().await?;
        match newest {
            Some(newest) => client.ack(&target.discord_target, newest).await,
            None => client.ack_deleted(&target.discord_target).await,
        }
        .map_err(|err| err.to_string())?;
        let channels = target.forum_topic.map(|(_, channel)| channel);
        let channels = vec![channels.unwrap_or_else(|| target.raw_chat_id.clone())];
        rt.show_read(&target.raw_chat_id, channels).await;
        Ok(())
    }

    /// Reads up to the newest of `message_ids`; with none, all of a chat, a
    /// channel, or a server.
    pub async fn read_privately(
        &self,
        id: &str,
        chat_id: &str,
        message_ids: &[String],
    ) -> Result<(), String> {
        if !message_ids.is_empty() {
            return self.mark_read(id, chat_id, message_ids).await;
        }
        let rt = self.active(id).await?;
        let target = rt.resolve_target(chat_id)?;
        let client = rt.connected().await?;
        let channel = target.forum_topic.map(|(_, channel)| channel);
        let ends = client
            .unread_ends(&target.raw_chat_id, channel.as_deref())
            .await;
        client.ack_all(&ends).await.map_err(|err| err.to_string())?;
        if channel.is_none() {
            rt.unmark(&target.raw_chat_id);
        }
        let channels = ends.into_iter().map(|(channel, _)| channel).collect();
        rt.show_read(&target.raw_chat_id, channels).await;
        Ok(())
    }

    /// "Mark As Read", or "Mark Unread". Discord marks no server unread, so
    /// such a mark stays on this device.
    pub async fn set_chat_read(&self, id: &str, chat_id: &str, read: bool) -> Result<(), String> {
        if read {
            return self.read_privately(id, chat_id, &[]).await;
        }
        let rt = self.active(id).await?;
        let chat = strip_account_prefix(id, chat_id)?.to_owned();
        let client = rt.client()?.clone();
        if !client.state().read().await.forums.contains_key(&chat) {
            client
                .mark_unread(&chat)
                .await
                .map_err(|err| err.to_string())?;
        }
        {
            let mut inner = rt.inner.lock().expect("discord account lock");
            inner.marked.insert(chat.clone());
        }
        rt.show_read(&chat, Vec::new()).await;
        Ok(())
    }
}
