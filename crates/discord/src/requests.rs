//! Message requests: the first messages of someone the account shares no
//! more than a server with, which Discord keeps apart until they are
//! accepted. The channel says so itself (`is_message_request`), and stops
//! saying it once accepted.

use http::Method;
use serde_json::json;

use crate::client::Client;
use crate::model::{ChatPreview, ClientStateCache};
use crate::proto::gateway::WirePrivateChannel;
use crate::snowflake;

impl ClientStateCache {
    pub fn hear_request(&mut self, channel: &WirePrivateChannel) {
        if channel.is_message_request {
            self.requests.insert(channel.id.clone());
        } else {
            self.requests.remove(&channel.id);
        }
    }

    /// The waiting chats, newest first.
    pub fn waiting(&self) -> Vec<ChatPreview> {
        let mut chats: Vec<ChatPreview> = self
            .dialogs_and_groups
            .values()
            .filter(|chat| self.requests.contains(&chat.id))
            .cloned()
            .collect();
        chats.sort_by_key(|chat| std::cmp::Reverse(chat.date));
        chats
    }
}

impl Client {
    pub async fn message_requests(&self) -> Vec<ChatPreview> {
        self.state().read().await.waiting()
    }

    /// Accepts a request, or turns it down: the chat goes, and Discord does
    /// not tell its sender.
    pub async fn answer_request(&self, channel: &str, accept: bool) -> crate::Result<()> {
        let channel = snowflake::parse_id(channel)?.to_string();
        let path = format!("/channels/{channel}/recipients/@me");
        let (method, body) = if accept {
            // 2: accepted.
            (Method::PUT, Some(json!({ "consent_status": 2 })))
        } else {
            (Method::DELETE, None)
        };
        self.rest()
            .request_empty(
                method.clone(),
                &format!("{method} /channels/{channel}/recipients/@me"),
                &path,
                body.as_ref(),
                true,
            )
            .await?;
        let mut state = self.state().write().await;
        state.requests.remove(&channel);
        if !accept {
            state.dialogs_and_groups.remove(&channel);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::model::ClientStateCache;
    use crate::proto::gateway::WirePrivateChannel;
    use serde_json::json;

    #[test]
    fn a_request_waits_apart_until_it_is_accepted() {
        let channel = |waits: bool| -> WirePrivateChannel {
            serde_json::from_value(json!({"id": "5", "type": 1, "is_message_request": waits,
                "last_message_id": "4194304000",
                "recipients": [{"id": "7", "username": "eve", "discriminator": "0", "avatar": null}]}))
            .expect("a channel")
        };
        let mut cache = ClientStateCache::default();
        cache.merge_private_channels(&[channel(true)]);
        assert_eq!(cache.all_chats().len(), 0);
        assert_eq!(cache.waiting()[0].title, "eve");
        cache.merge_private_channels(&[channel(false)]);
        assert_eq!(cache.all_chats().len(), 1);
        assert_eq!(cache.waiting().len(), 0);
    }
}
