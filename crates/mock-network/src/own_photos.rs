//! A's own profile photos, and a group's or channel's (`ownPhotos`), as a
//! network that keeps several does: a new photo is the current one, an
//! older one can be made current again, and deleting the current one leaves
//! the one before it. Only a chat A owns has its photo changed by A; any
//! other answers the error a network gives an account without the right.
//!
//! The photos are kept beside the world, for as long as the mock runs: the
//! files themselves are the world's, so the page downloads them as any.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use crm_chat_core::{ChatKind, MediaKind, Message, PhotoPage, Upload};
use crm_chat_network::{Error, OwnPhotos, Result};

use crate::network::MockNetwork;
use crate::samples;
use crate::world::{State, A};

/// Whose photos: A's profile, or a chat by its key.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Whose {
    Own,
    Chat(String),
}

/// Each mock's photos, newest first, by the mock (its shared world).
type Photos = HashMap<usize, BTreeMap<Whose, Vec<Message>>>;
static PHOTOS: Mutex<Option<Photos>> = Mutex::new(None);
/// Photo ids, unique in the process.
static NEXT: Mutex<u64> = Mutex::new(0);

const NOT_ALLOWED: &str = "Only the group's admins may change its photo";

fn photos<T>(change: impl FnOnce(&mut Photos) -> T) -> T {
    let mut photos = PHOTOS.lock().unwrap_or_else(PoisonError::into_inner);
    change(photos.get_or_insert_with(HashMap::new))
}

/// Puts the photo newest, or makes it newest again.
fn add(list: &mut Vec<Message>, photo: Message) {
    list.retain(|known| known.id != photo.id);
    list.insert(0, photo);
}

/// Takes a photo away; an unknown one is an error, as a network says.
fn remove(list: &mut Vec<Message>, photo: &str) -> Result<()> {
    let before = list.len();
    list.retain(|known| known.id != photo);
    if list.len() == before {
        return Err(Error::new("There is no such photo"));
    }
    Ok(())
}

fn page(list: &[Message]) -> PhotoPage {
    PhotoPage {
        photos: list.to_vec(),
        next: None,
    }
}

impl MockNetwork {
    fn key(&self) -> usize {
        Arc::as_ptr(&self.inner) as usize
    }

    /// The upload as one of the world's files, shown as a photo message.
    fn photo_message(&self, id: &str, photo: &Upload) -> Result<Message> {
        if !matches!(photo.kind, MediaKind::Photo | MediaKind::Video) {
            return Err(Error::new("A profile photo is a photo or a short video"));
        }
        self.write(|state| {
            MockNetwork::signed_in(state, id)?;
            let mime = samples::mime_of(&photo.name, photo.kind);
            let file_id = match &photo.part {
                Some(part) => state.store_part(part, &photo.name, &mime)?,
                None => {
                    let bytes = base64::Engine::decode(
                        &base64::engine::general_purpose::STANDARD,
                        &photo.data,
                    )
                    .map_err(|_| Error::new("The file is not base64"))?;
                    state.store_bytes(&photo.name, &mime, &bytes)
                }
            };
            let mut media = state.media_for(photo.kind, file_id);
            media.width = photo.width;
            media.height = photo.height;
            let mut next = NEXT.lock().unwrap_or_else(PoisonError::into_inner);
            *next += 1;
            Ok(Message {
                id: format!("photo{next}"),
                date: state.now(),
                media: Some(media),
                ..Message::default()
            })
        })
    }

    /// The chat's key, where A may change its photo.
    fn photo_chat(&self, id: &str, chat_id: &str) -> Result<Whose> {
        let (key, _) = self.chat(id, chat_id)?;
        self.read(|state: &State| {
            let chat = state
                .world
                .chats
                .get(&key)
                .ok_or_else(|| Error::new("There is no such chat"))?;
            if chat.kind == ChatKind::Dialog {
                return Err(Error::new("Only a group's photo can be changed here"));
            }
            if chat.owner != A {
                return Err(Error::new(NOT_ALLOWED));
            }
            Ok(Whose::Chat(key.clone()))
        })
    }

    fn signed(&self, id: &str) -> Result<()> {
        self.read(|state| MockNetwork::signed_in(state, id))
    }

    fn change(
        &self,
        whose: Whose,
        change: impl FnOnce(&mut Vec<Message>) -> Result<()>,
    ) -> Result<PhotoPage> {
        let mock = self.key();
        photos(|all| {
            let list = all.entry(mock).or_default().entry(whose).or_default();
            change(list)?;
            Ok(page(list))
        })
    }
}

#[async_trait]
impl OwnPhotos for MockNetwork {
    async fn add_own_photo(&self, id: &str, photo: Upload) -> Result<PhotoPage> {
        let message = self.photo_message(id, &photo)?;
        self.change(Whose::Own, |list| {
            add(list, message);
            Ok(())
        })
    }

    async fn set_own_photo(&self, id: &str, photo: &str) -> Result<PhotoPage> {
        self.signed(id)?;
        self.change(Whose::Own, |list| {
            let found = list
                .iter()
                .find(|known| known.id == photo)
                .cloned()
                .ok_or_else(|| Error::new("There is no such photo"))?;
            add(list, found);
            Ok(())
        })
    }

    async fn delete_own_photo(&self, id: &str, photo: &str) -> Result<PhotoPage> {
        self.signed(id)?;
        self.change(Whose::Own, |list| remove(list, photo))
    }

    async fn add_chat_photo(&self, id: &str, chat_id: &str, photo: Upload) -> Result<PhotoPage> {
        let whose = self.photo_chat(id, chat_id)?;
        let message = self.photo_message(id, &photo)?;
        self.change(whose, |list| {
            add(list, message);
            Ok(())
        })
    }

    async fn delete_chat_photo(&self, id: &str, chat_id: &str, photo: &str) -> Result<PhotoPage> {
        let whose = self.photo_chat(id, chat_id)?;
        self.change(whose, |list| remove(list, photo))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crm_chat_network::{GroupAdmin, Network};

    fn upload(name: &str) -> Upload {
        serde_json::from_value(serde_json::json!({
            "kind": "photo",
            "name": name,
            "data": "aGk=",
        }))
        .expect("an upload")
    }

    #[tokio::test]
    async fn a_sets_changes_and_deletes_own_and_group_photos() {
        let root =
            std::env::temp_dir().join(format!("crm-chat-mock-own-photos-{}", std::process::id()));
        let network = MockNetwork::new(root.clone());
        network.restore().await.expect("restored");
        let own = network.own_photos().expect("ownPhotos");
        let first = own
            .add_own_photo("a", upload("one.jpg"))
            .await
            .expect("added");
        let second = own
            .add_own_photo("a", upload("two.jpg"))
            .await
            .expect("added");
        assert_eq!(second.photos.len(), 2);
        assert_eq!(second.photos[1].id, first.photos[0].id);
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
        assert_eq!(left.photos.len(), 1);
        assert_eq!(left.photos[0].id, second.photos[0].id);
        // B owns "Test group", and a dialog has no photo of its own.
        let refused = own.add_chat_photo("a", "a:g", upload("g.jpg")).await;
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
        let gone = own
            .delete_chat_photo("a", &made.id, &set.photos[0].id)
            .await
            .expect("deleted");
        assert!(gone.photos.is_empty());
        let _ = std::fs::remove_dir_all(root);
    }

    fn photo(id: &str) -> Message {
        Message {
            id: id.into(),
            ..Message::default()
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
}
