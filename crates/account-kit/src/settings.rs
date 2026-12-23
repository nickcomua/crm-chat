//! Those the account blocked and chats that are spam
//! ([`crm_chat_network::BlockedList`], [`crm_chat_network::SpamReports`]).

use crm_chat_core::{BlockedPage, ChatPreview, PersonAction};
use crm_chat_network::{async_trait, user_id, BlockedList, Result, SpamReports};

use crate::accounts::{local, Accounts};
use crate::protocol::Protocol;

#[async_trait]
impl<P: Protocol> BlockedList for Accounts<P> {
    async fn blocked(&self, id: &str, _: Option<&str>) -> Result<BlockedPage> {
        let live = self.live(id)?;
        Ok(BlockedPage {
            blocked: live.client.blocked().await?,
            next: None,
        })
    }

    async fn unblock(&self, id: &str, user: &str) -> Result<()> {
        let live = self.live(id)?;
        let unblock = PersonAction::Unblock;
        live.client.relate(user_id(user), unblock, "").await?;
        Ok(())
    }
}

#[async_trait]
impl<P: Protocol> SpamReports for Accounts<P> {
    async fn report_spam(&self, id: &str, chat_id: &str) -> Result<()> {
        let live = self.live(id)?;
        live.client.report_spam(local(id, chat_id)?).await
    }

    async fn spam_chats(&self, id: &str) -> Result<Vec<ChatPreview>> {
        let live = self.live(id)?;
        let spam = live.client.spam_chats().await?;
        let state = live.hub.state();
        let mut rows = Vec::new();
        for chat in state.store.chats()? {
            if spam.contains(&chat.id) {
                rows.push(live.hub.preview(&state, &chat)?);
            }
        }
        rows.sort_by_key(|row| std::cmp::Reverse(row.date));
        Ok(rows)
    }

    async fn not_spam(&self, id: &str, chat_id: &str) -> Result<()> {
        let live = self.live(id)?;
        live.client.not_spam(local(id, chat_id)?).await
    }
}
