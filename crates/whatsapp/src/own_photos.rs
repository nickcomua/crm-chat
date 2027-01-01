//! This account's own profile picture, and a group's (`ownPhotos`).
//!
//! WhatsApp keeps one picture: setting it replaces it, removing it leaves
//! none, and there are no older ones to make current again. The picture is
//! a JPEG (`w:profile:picture`, `<picture type="image">`); WhatsApp's own
//! clients send a square one, which the page makes. A group's is the same
//! query sent to the group, which only its admins may do; WhatsApp's
//! refusal is passed on. Through whatsapp-rust 0.8 (MIT):
//! `profile().set_profile_picture` / `remove_profile_picture`, and
//! `groups()` alike.

use crm_chat_core as core;
use whatsapp_rust::prelude::Jid;

use crate::page::{base64_decode, local, part_path, Accounts};
use crate::{channels, ids};

/// A JPEG's first bytes.
const JPEG: [u8; 3] = [0xFF, 0xD8, 0xFF];

/// WhatsApp keeps no older pictures to make current.
const ONE_PICTURE: &str = "WhatsApp keeps one profile picture: add a new one instead";

fn jpeg(bytes: Vec<u8>) -> Result<Vec<u8>, String> {
    if bytes.starts_with(&JPEG) {
        Ok(bytes)
    } else {
        Err("WhatsApp takes a JPEG photo".to_owned())
    }
}

/// A group chat's address; anyone else's picture is theirs to change.
fn group(jid: Option<Jid>) -> Result<Jid, String> {
    jid.filter(|jid| jid.to_string().ends_with("@g.us"))
        .ok_or_else(|| "Only a group's picture can be changed here".to_owned())
}

impl Accounts {
    /// The photo's bytes, from the part the page streamed or the upload
    /// itself; the part is gone afterwards either way.
    async fn photo_bytes(&self, id: &str, photo: &core::Upload) -> Result<Vec<u8>, String> {
        if photo.kind != core::MediaKind::Photo {
            return Err("A WhatsApp picture is a photo".into());
        }
        let bytes = match &photo.part {
            Some(part) => {
                let path = part_path(&self.dir(id), part)?;
                let read = tokio::fs::read(&path).await;
                let _ = tokio::fs::remove_file(&path).await;
                read.map_err(|error| error.to_string())?
            }
            None => base64_decode(&photo.data).ok_or("FILE_INVALID")?,
        };
        jpeg(bytes)
    }

    async fn photo_client(
        &self,
        id: &str,
    ) -> Result<std::sync::Arc<whatsapp_rust::prelude::Client>, String> {
        self.connected_client(id)
            .await
            .ok_or_else(|| "WhatsApp is not connected".to_owned())
    }

    async fn own_page(&self, id: &str) -> Result<core::PhotoPage, String> {
        let me = self.own_user_id(id).await?;
        self.profile_photos(id, &me, None).await
    }

    /// Makes the photo the profile's picture.
    pub async fn add_own_photo(
        &self,
        id: &str,
        photo: core::Upload,
    ) -> Result<core::PhotoPage, String> {
        let bytes = self.photo_bytes(id, &photo).await?;
        self.photo_client(id)
            .await?
            .profile()
            .set_profile_picture(bytes)
            .await
            .map_err(|error| error.to_string())?;
        self.own_page(id).await
    }

    pub async fn set_own_photo(&self, _: &str, _: &str) -> Result<core::PhotoPage, String> {
        Err(ONE_PICTURE.into())
    }

    /// Removes the profile's picture (there is only the one).
    pub async fn delete_own_photo(&self, id: &str, _: &str) -> Result<core::PhotoPage, String> {
        self.photo_client(id)
            .await?
            .profile()
            .remove_profile_picture()
            .await
            .map_err(|error| error.to_string())?;
        self.own_page(id).await
    }

    /// Makes the photo a group's picture; only its admins may.
    pub async fn add_chat_photo(
        &self,
        id: &str,
        chat_id: &str,
        photo: core::Upload,
    ) -> Result<core::PhotoPage, String> {
        let jid = ids::parse(local(id, chat_id)?);
        let bytes = self.photo_bytes(id, &photo).await?;
        if let Some(channel) = jid.as_ref().filter(|jid| channels::is(&jid.to_string())) {
            self.photo_client(id)
                .await?
                .newsletter()
                .set_picture(channel, &bytes)
                .await
                .map_err(|error| error.to_string())?;
            return self.chat_photos(id, chat_id, None).await;
        }
        let jid = group(jid)?;
        self.photo_client(id)
            .await?
            .groups()
            .set_profile_picture(jid, bytes)
            .await
            .map_err(|error| error.to_string())?;
        self.chat_photos(id, chat_id, None).await
    }

    /// Removes a group's picture; only its admins may.
    pub async fn delete_chat_photo(
        &self,
        id: &str,
        chat_id: &str,
        _: &str,
    ) -> Result<core::PhotoPage, String> {
        let jid = ids::parse(local(id, chat_id)?);
        if let Some(channel) = jid.as_ref().filter(|jid| channels::is(&jid.to_string())) {
            self.photo_client(id)
                .await?
                .newsletter()
                .remove_picture(channel)
                .await
                .map_err(|error| error.to_string())?;
            return self.chat_photos(id, chat_id, None).await;
        }
        let jid = group(jid)?;
        self.photo_client(id)
            .await?
            .groups()
            .remove_profile_picture(jid)
            .await
            .map_err(|error| error.to_string())?;
        self.chat_photos(id, chat_id, None).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_jpeg_is_a_picture() {
        assert!(jpeg(vec![0xFF, 0xD8, 0xFF, 0xE0, 0]).is_ok());
        assert!(jpeg(b"\x89PNG\r\n".to_vec()).is_err());
        assert!(jpeg(Vec::new()).is_err());
    }

    #[test]
    fn only_a_group_has_its_picture_changed_here() {
        assert!(group(ids::parse("123-456@g.us")).is_ok());
        assert!(group(ids::parse("31600000000@s.whatsapp.net")).is_err());
        assert!(group(None).is_err());
    }
}
