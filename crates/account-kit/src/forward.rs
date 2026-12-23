//! Forwarding within an account, and the chat with oneself. These networks
//! have no forwarding of their own: the message goes again, with its files
//! and formatting, marked as forwarded where the network has a mark.

use crm_chat_core::{self as core, Forward, ForwardTarget, Message};
use crm_chat_network::{async_trait, Error, Forwards, Result, SavedMessages};

use crate::accounts::{local, Accounts, Draft};
use crate::protocol::Protocol;

#[async_trait]
impl<P: Protocol> Forwards for Accounts<P> {
    async fn forward_messages(
        &self,
        id: &str,
        from_chat_id: &str,
        message_ids: &[String],
        to_chat_id: &str,
    ) -> Result<Vec<Message>> {
        let live = self.live(id)?;
        let (from, to) = (local(id, from_chat_id)?, local(id, to_chat_id)?);
        let mut left = Self::wanted(&live, from, message_ids)?;
        if left.iter().any(|message| !self.forwardable(message)) {
            return Err(Error::new("This message cannot be forwarded"));
        }
        let mut sent = Vec::new();
        while !left.is_empty() {
            let first = left.remove(0);
            let mut together = vec![first];
            // What was chosen of an album stays together.
            if let Some(album) = &together[0].album.clone() {
                let same = |message: &crate::model::Message| message.album.as_ref() == Some(album);
                let (more, others) = left.into_iter().partition(same);
                together.extend::<Vec<_>>(more);
                left = others;
            }
            let files = self.out_files(&live, &together).await?;
            let first = together.swap_remove(0);
            let draft = Draft {
                text: first.text,
                entities: first.entities,
                reply_to: None,
                files,
                forwarded: true,
                contacts: first.contacts,
                poll: None,
                once: false,
            };
            sent.extend(self.send(&live, to, draft).await?);
        }
        Ok(sent)
    }

    async fn forwards_itself(&self, id: &str, chat_id: &str, message_id: &str) -> Result<bool> {
        let live = self.live(id)?;
        let message = live.hub.find_message(local(id, chat_id)?, message_id)?;
        Ok(message.is_some_and(|message| self.forwardable(&message)))
    }

    fn names_origin(&self) -> bool {
        false
    }

    async fn forward_target(&self, _id: &str, _forward: &Forward) -> Result<ForwardTarget> {
        Ok(ForwardTarget::Notice {
            reason: "This network does not say where a message was forwarded from".to_owned(),
        })
    }
}

impl<P: Protocol> Accounts<P> {
    /// Whether it can go again as it is. What was sent to be seen once is
    /// still the person's: the app sends that as a new message.
    fn forwardable(&self, message: &crate::model::Message) -> bool {
        let sendable = self.protocol.features().sendable;
        let media = message.media.as_ref();
        message.service.is_none()
            && message.unshown.is_none()
            && message.poll.is_none()
            && !message.once
            && media.is_none_or(|media| sendable.contains(&media.kind))
    }
}

#[async_trait]
impl<P: Protocol> SavedMessages for Accounts<P> {
    async fn saved_messages(&self, id: &str) -> Result<core::Chat> {
        let live = self.live(id)?;
        let chat = live.client.saved_chat().await?;
        let row = live.hub.find_chat(&chat)?;
        let row = row.ok_or_else(|| Error::new("The chat with yourself is not here"))?;
        Ok(core::Chat {
            id: format!("{id}:{}", row.id),
            kind: row.kind(),
            title: row.title,
        })
    }
}
