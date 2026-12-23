//! The account's settings: its logins, its name and picture, and those it
//! blocked.

use crm_chat_core::{
    BlockedPage, DetailChange, DetailKey, DeviceList, Named, OwnDetails, PhotoPage, Upload,
};
use crm_chat_network::{BlockedList, Devices, Error, OwnPhotos, OwnProfile, Result};

use super::{read_upload_bytes, Accounts};
use crate::account::NAME_LENGTH;
use crate::client::Client;

const ONE_PICTURE: &str = "Discord keeps only the current picture";

fn said(error: crate::Error) -> Error {
    Error::new(error.to_string())
}

async fn details(client: &Client) -> Result<OwnDetails> {
    let me = client.current_user_id().await;
    let own = client.known_user(&me).await;
    let own = own.ok_or_else(|| Error::new("Discord did not say yet who this is"))?;
    Ok(OwnDetails {
        name: own.name,
        username: own.username,
        can: vec![DetailKey::Name],
        name_limit: u32::try_from(NAME_LENGTH).ok(),
        note: "Discord asks for your password to change the username: do that in Discord itself"
            .to_owned(),
        ..OwnDetails::default()
    })
}

#[crm_chat_network::async_trait]
impl Devices for Accounts {
    async fn devices(&self, id: &str) -> Result<DeviceList> {
        let rt = self.active(id).await?;
        rt.client()?.logins().await.map_err(said)
    }

    async fn end_device(&self, id: &str, device: &str) -> Result<()> {
        let rt = self.active(id).await?;
        let ended = rt.client()?.end_logins(&[device.to_owned()]).await;
        ended.map_err(said)
    }

    async fn end_other_devices(&self, id: &str) -> Result<()> {
        let rt = self.active(id).await?;
        let client = rt.client()?;
        let list = client.logins().await.map_err(said)?;
        if !list.ends_others {
            return Err(Error::new(
                "Discord did not say which login is this app: nothing was done",
            ));
        }
        let others = list.devices.into_iter().filter(|device| device.can_end);
        let others: Vec<String> = others.map(|device| device.id).collect();
        client.end_logins(&others).await.map_err(said)
    }
}

#[crm_chat_network::async_trait]
impl OwnProfile for Accounts {
    async fn own_details(&self, id: &str) -> Result<OwnDetails> {
        let rt = self.active(id).await?;
        details(rt.client()?).await
    }

    async fn change_details(&self, id: &str, change: DetailChange) -> Result<OwnDetails> {
        let DetailChange::Name { name, .. } = change else {
            return Err(Error::new("This is changed in Discord itself"));
        };
        let rt = self.active(id).await?;
        let client = rt.client()?;
        client.set_display_name(&name).await.map_err(said)?;
        details(client).await
    }
}

#[crm_chat_network::async_trait]
impl BlockedList for Accounts {
    /// All of them at once: they came with the connection.
    async fn blocked(&self, id: &str, _from: Option<&str>) -> Result<BlockedPage> {
        let rt = self.active(id).await?;
        let people = rt.client()?.blocked_people().await;
        let blocked = people.into_iter().map(|person| Named {
            user: person.id,
            name: person.name,
        });
        Ok(BlockedPage {
            blocked: blocked.collect(),
            next: None,
        })
    }

    async fn unblock(&self, id: &str, user: &str) -> Result<()> {
        let rt = self.active(id).await?;
        let client = rt.client()?;
        // The same call ends a friendship.
        if client.relationship(user).await != 2 {
            return Ok(());
        }
        client.end_relationship(user).await.map_err(said)
    }
}

#[crm_chat_network::async_trait]
impl OwnPhotos for Accounts {
    async fn add_own_photo(&self, id: &str, photo: Upload) -> Result<PhotoPage> {
        let rt = self.active(id).await?;
        let bytes = read_upload_bytes(&rt.dir, &photo).await?;
        let client = rt.client()?;
        client.set_picture(Some(&bytes)).await.map_err(said)?;
        let me = client.current_user_id().await;
        Ok(Accounts::profile_photos(self, id, &me).await?)
    }

    async fn set_own_photo(&self, _id: &str, _photo: &str) -> Result<PhotoPage> {
        Err(Error::new(ONE_PICTURE))
    }

    async fn delete_own_photo(&self, id: &str, _photo: &str) -> Result<PhotoPage> {
        let rt = self.active(id).await?;
        rt.client()?.set_picture(None).await.map_err(said)?;
        Ok(PhotoPage::default())
    }

    async fn add_chat_photo(&self, id: &str, chat_id: &str, photo: Upload) -> Result<PhotoPage> {
        let rt = self.active(id).await?;
        let channel = self.group_channel(&rt, id, chat_id).await?;
        let bytes = read_upload_bytes(&rt.dir, &photo).await?;
        let set = rt.client()?.set_group_picture(&channel, Some(&bytes)).await;
        set.map_err(said)?;
        Ok(Accounts::chat_photos(self, id, chat_id).await?)
    }

    async fn delete_chat_photo(&self, id: &str, chat_id: &str, _photo: &str) -> Result<PhotoPage> {
        let rt = self.active(id).await?;
        let channel = self.group_channel(&rt, id, chat_id).await?;
        let set = rt.client()?.set_group_picture(&channel, None).await;
        set.map_err(said)?;
        Ok(Accounts::chat_photos(self, id, chat_id).await?)
    }
}
