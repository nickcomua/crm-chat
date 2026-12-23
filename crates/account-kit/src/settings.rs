//! The account's settings on its network: where it is logged in, its own
//! name, and whom it blocked.

use crm_chat_core::{BlockedPage, DetailChange, DeviceList, OwnDetails, PersonAction};
use crm_chat_network::{async_trait, BlockedList, Devices, OwnProfile, Result};

use crate::accounts::Accounts;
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
    async fn own_details(&self, id: &str) -> Result<OwnDetails> {
        self.live(id)?.client.own_details().await
    }

    async fn change_details(&self, id: &str, change: DetailChange) -> Result<OwnDetails> {
        self.live(id)?.client.change_details(change).await
    }

    fn birthdays(&self) -> bool {
        false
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
            .relate(user, PersonAction::Unblock, "")
            .await
            .map(drop)
    }
}
