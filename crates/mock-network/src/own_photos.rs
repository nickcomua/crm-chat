//! A's own profile photos, and a group's or channel's (`ownPhotos`), as a
//! network that keeps several does: a new photo is the current one, an
//! older one can be made current again, and deleting the current one leaves
//! the one before it. Any member changes a group's photo (Telegram's
//! default for members); only a channel's owner changes the channel's, and
//! any other account gets the error a network gives one without the right.
//!
//! The photos are the world's own (`stories.rs`, `Social::photos`: A's
//! under `a`, a chat's under `chat:<key>`), so `profilePhotos` shows what
//! was set here, B's side sees it, and it lasts as the world does.

use async_trait::async_trait;
use crm_chat_core::{ChatKind, MediaKind, PhotoPage, Upload};
use crm_chat_network::{Error, OwnPhotos, Result};

use crate::network::MockNetwork;
use crate::samples;
use crate::stories::PhotoData;
use crate::world::{State, A};

const NOT_ALLOWED: &str = "Only the channel's admins may change its photo";
const NO_SUCH_PHOTO: &str = "There is no such photo";

/// Puts the photo newest, or makes it newest again.
fn add(list: &mut Vec<PhotoData>, photo: PhotoData) {
    list.retain(|known| known.id != photo.id);
    list.insert(0, photo);
}

/// Takes a photo away; an unknown one is an error, as a network says.
fn remove(list: &mut Vec<PhotoData>, photo: &str) -> Result<()> {
    let before = list.len();
    list.retain(|known| known.id != photo);
    if list.len() == before {
        return Err(Error::new(NO_SUCH_PHOTO));
    }
    Ok(())
}

/// The upload as one of the world's files, a new photo of `owner`'s.
fn new_photo(state: &mut State, owner: &str, photo: &Upload) -> Result<PhotoData> {
    if !matches!(photo.kind, MediaKind::Photo | MediaKind::Video) {
        return Err(Error::new("A profile photo is a photo or a short video"));
    }
    let mime = samples::mime_of(&photo.name, photo.kind);
    let file_id = match &photo.part {
        Some(part) => state.store_part(part, &photo.name, &mime)?,
        None => {
            let bytes =
                base64::Engine::decode(&base64::engine::general_purpose::STANDARD, &photo.data)
                    .map_err(|_| Error::new("The file is not base64"))?;
            state.store_bytes(&photo.name, &mime, &bytes)
        }
    };
    let mut media = state.media_for(photo.kind, file_id);
    media.width = photo.width;
    media.height = photo.height;
    let n = state.social_id();
    Ok(PhotoData {
        id: format!("photo:{owner}:{n}"),
        date: state.now(),
        media: Some(media),
    })
}

/// The photos' owner for a chat, where A may change its photo.
fn chat_owner(state: &State, key: &str) -> Result<String> {
    let chat = state.chat(key)?;
    if chat.kind == ChatKind::Dialog {
        return Err(Error::new("Only a group's photo can be changed here"));
    }
    if chat.kind == ChatKind::Channel && chat.owner != A {
        return Err(Error::new(NOT_ALLOWED));
    }
    Ok(format!("chat:{key}"))
}

impl MockNetwork {
    /// Changes `owner`'s photos (`None`: A's own) and answers them.
    fn change_photos(
        &self,
        id: &str,
        chat_id: Option<&str>,
        change: impl FnOnce(&mut State, &str) -> Result<()>,
    ) -> Result<PhotoPage> {
        let key = chat_id.map(|chat| self.chat(id, chat)).transpose()?;
        self.write(|state| {
            MockNetwork::signed_in(state, id)?;
            let owner = match &key {
                Some((key, _)) => chat_owner(state, key)?,
                None => A.to_owned(),
            };
            change(state, &owner)?;
            state.photos_changed(&owner);
            Ok(state.photo_page(&owner))
        })
    }
}

fn photos_of<'a>(state: &'a mut State, owner: &str) -> &'a mut Vec<PhotoData> {
    state
        .world
        .social
        .photos
        .entry(owner.to_owned())
        .or_default()
}

#[async_trait]
impl OwnPhotos for MockNetwork {
    async fn add_own_photo(&self, id: &str, photo: Upload) -> Result<PhotoPage> {
        self.change_photos(id, None, |state, owner| {
            let new = new_photo(state, owner, &photo)?;
            add(photos_of(state, owner), new);
            Ok(())
        })
    }

    async fn set_own_photo(&self, id: &str, photo: &str) -> Result<PhotoPage> {
        self.change_photos(id, None, |state, owner| {
            let list = photos_of(state, owner);
            let found = list
                .iter()
                .find(|known| known.id == photo)
                .cloned()
                .ok_or_else(|| Error::new(NO_SUCH_PHOTO))?;
            add(list, found);
            Ok(())
        })
    }

    async fn delete_own_photo(&self, id: &str, photo: &str) -> Result<PhotoPage> {
        self.change_photos(id, None, |state, owner| {
            remove(photos_of(state, owner), photo)
        })
    }

    async fn add_chat_photo(&self, id: &str, chat_id: &str, photo: Upload) -> Result<PhotoPage> {
        self.change_photos(id, Some(chat_id), |state, owner| {
            let new = new_photo(state, owner, &photo)?;
            add(photos_of(state, owner), new);
            Ok(())
        })
    }

    async fn delete_chat_photo(&self, id: &str, chat_id: &str, photo: &str) -> Result<PhotoPage> {
        self.change_photos(id, Some(chat_id), |state, owner| {
            remove(photos_of(state, owner), photo)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crm_chat_network::{GroupAdmin, Network, ProfilePhotos};

    fn upload(name: &str) -> Upload {
        serde_json::from_value(serde_json::json!({
            "kind": "photo",
            "name": name,
            "data": "aGk=",
        }))
        .expect("an upload")
    }

    /// The photo's file on a chat's row.
    async fn row_photo(network: &MockNetwork, chat: &str) -> Option<i32> {
        let rows = network.chat_previews("a").await.expect("rows");
        rows.into_iter().find(|row| row.id == chat)?.photo
    }

    fn photo(id: &str) -> PhotoData {
        PhotoData {
            id: id.into(),
            ..PhotoData::default()
        }
    }

    #[test]
    fn the_newest_photo_is_current_and_deleting_it_leaves_the_one_before() {
        let mut list = Vec::new();
        add(&mut list, photo("1"));
        add(&mut list, photo("2"));
        assert_eq!(list[0].id, "2");
        add(&mut list, photo("1"));
        assert_eq!(
            list.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
            ["1", "2"]
        );
        remove(&mut list, "1").expect("deleted");
        assert_eq!(list[0].id, "2");
        assert!(remove(&mut list, "9").is_err());
    }

    #[tokio::test]
    async fn a_sets_changes_and_deletes_own_and_group_photos() {
        let root =
            std::env::temp_dir().join(format!("crm-chat-mock-own-photos-{}", std::process::id()));
        let network = MockNetwork::new(root.clone());
        network.restore().await.expect("restored");
        let own = network.own_photos().expect("ownPhotos");
        let seeded = network
            .profile_photos("a", "a", None)
            .await
            .expect("photos");
        let first = own
            .add_own_photo("a", upload("one.jpg"))
            .await
            .expect("added");
        let second = own
            .add_own_photo("a", upload("two.jpg"))
            .await
            .expect("added");
        assert_eq!(second.photos.len(), seeded.photos.len() + 2);
        assert_eq!(second.photos[1].id, first.photos[0].id);
        // What was set is A's profile photos too, and its file is there.
        let shown = network
            .profile_photos("a", "a", None)
            .await
            .expect("photos");
        assert_eq!(shown, second);
        let media = second.photos[0].media.as_ref().expect("a photo");
        assert!(network.file("a", media.file_id).await.is_ok());
        let again = own
            .set_own_photo("a", &first.photos[0].id)
            .await
            .expect("made current");
        assert_eq!(again.photos[0].id, first.photos[0].id);
        let left = own
            .delete_own_photo("a", &first.photos[0].id)
            .await
            .expect("deleted");
        assert_eq!(left.photos.len(), seeded.photos.len() + 1);
        assert_eq!(left.photos[0].id, second.photos[0].id);
        // B owns "Test channel", and a dialog has no photo of its own.
        let refused = own.add_chat_photo("a", "a:ch", upload("c.jpg")).await;
        assert!(refused.is_err_and(|error| error.to_string().contains("admins")));
        assert!(own
            .add_chat_photo("a", "a:b", upload("b.jpg"))
            .await
            .is_err());
        let made = network
            .create_group("a", "Photo group", &["user:b".into()])
            .await
            .expect("a group of A's");
        let set = own
            .add_chat_photo("a", &made.id, upload("g.jpg"))
            .await
            .expect("set");
        assert_eq!(set.photos.len(), 1);
        // The chat list shows it.
        let shown = set.photos[0].media.as_ref().map(|media| media.file_id);
        assert_eq!(row_photo(&network, &made.id).await, shown);
        assert_eq!(
            network
                .chat_photos("a", &made.id, None)
                .await
                .expect("photos"),
            set
        );
        let gone = own
            .delete_chat_photo("a", &made.id, &set.photos[0].id)
            .await
            .expect("deleted");
        assert!(gone.photos.is_empty());
        assert_eq!(row_photo(&network, &made.id).await, None);
        let _ = std::fs::remove_dir_all(root);
    }
}
