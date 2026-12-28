//! The account's settings on its network: where it is logged in, its own
//! name, whom it blocked, and chats that are spam.

use crm_chat_core::{BlockedPage, ChatPreview, DetailChange, DeviceList, OwnDetails, PersonAction};
use crm_chat_network::{
    async_trait, user_id, BlockedList, Devices, OwnProfile, Result, SpamReports,
};

use crate::accounts::{local, Accounts};
use crate::protocol::Protocol;

#[async_trait]
impl<P: Protocol> Devices for Accounts<P> {
    async fn devices(&self, id: &str) -> Result<DeviceList> {
        let mut list = self.live(id)?.client.devices().await?;
        list.devices
            .sort_by_key(|device| std::cmp::Reverse((device.current, device.active)));
        Ok(list)
    }

    async fn end_device(&self, id: &str, device: &str) -> Result<()> {
        self.live(id)?.client.end_device(device).await
    }
}

#[async_trait]
impl<P: Protocol> OwnProfile for Accounts<P> {
    fn own_username(&self) -> bool {
        self.protocol.features().own_username
    }

    async fn own_details(&self, id: &str) -> Result<OwnDetails> {
        self.live(id)?.client.own_details().await
    }

    async fn change_details(&self, id: &str, change: DetailChange) -> Result<OwnDetails> {
        self.live(id)?.client.change_details(change).await
    }
}

#[async_trait]
impl<P: Protocol> BlockedList for Accounts<P> {
    async fn blocked(&self, id: &str, _from: Option<&str>) -> Result<BlockedPage> {
        let mut blocked = self.live(id)?.client.blocked().await?;
        blocked.sort_by_key(|person| person.name.to_lowercase());
        Ok(BlockedPage {
            blocked,
            next: None,
        })
    }

    async fn unblock(&self, id: &str, user: &str) -> Result<()> {
        let client = self.live(id)?.client.clone();
        client
            .relate(user_id(user), PersonAction::Unblock, "")
            .await
            .map(drop)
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
