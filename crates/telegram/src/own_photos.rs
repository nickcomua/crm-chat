//! This account's own profile photos, and a group's or channel's
//! (`ownPhotos`).
//!
//! TDLib facts (td_api.tl): `setProfilePhoto` adds a photo and makes it the
//! current one (an `inputChatPhotoPrevious` makes an older one current
//! again); `deleteProfilePhoto` takes one away by the id
//! `getUserProfilePhotos` gives. A group's or channel's current photo is
//! `setChatPhoto` (none takes it away); its older ones are the "changed the
//! photo" messages, deleted as messages, as Telegram's apps do. Where the
//! account may not change a chat's photo, TDLib answers an error
//! (`CHAT_ADMIN_REQUIRED`, …), which is passed on.

use std::path::PathBuf;

use crm_chat_core::{MediaKind, PhotoPage, Upload};
use tdlib_rs::{enums, functions, types};

use crate::{public_error, Client};

/// How many of a chat's "changed the photo" messages are looked through for
/// the one that set a photo.
const SETTING: i32 = 100;

/// A group's photo as [`Client::chat_photos`] names it: the current one
/// (`photo<Telegram's id>`), or an older one by the message that set it.
#[derive(Debug, PartialEq, Eq)]
enum ChatPhoto {
    Current(i64),
    Message(i64),
}

fn chat_photo(photo: &str) -> Result<ChatPhoto, String> {
    let (id, of): (&str, fn(i64) -> ChatPhoto) = match photo.strip_prefix("photo") {
        Some(id) => (id, ChatPhoto::Current),
        None => (photo, ChatPhoto::Message),
    };
    id.parse::<i64>()
        .map(of)
        .map_err(|_| "not one of this chat's photos".to_owned())
}

/// One of the profile's photos, by the id its page gives.
fn profile_photo(photo: &str) -> Result<i64, String> {
    photo
        .parse::<i64>()
        .map_err(|_| "not one of this profile's photos".to_owned())
}

/// What TDLib takes: a video or GIF becomes an animated photo.
fn input_photo(kind: MediaKind, path: String) -> Result<enums::InputChatPhoto, String> {
    let file = enums::InputFile::Local(types::InputFileLocal { path });
    match kind {
        MediaKind::Photo => Ok(enums::InputChatPhoto::Static(types::InputChatPhotoStatic {
            photo: file,
        })),
        MediaKind::Video | MediaKind::Animation => Ok(enums::InputChatPhoto::Animation(
            types::InputChatPhotoAnimation {
                animation: file,
                main_frame_timestamp: 0.0,
            },
        )),
        _ => Err("a profile photo is a photo or a short video".to_owned()),
    }
}

/// Forgets a staged photo's copy.
async fn forget(dir: PathBuf) {
    let _ = crate::rt::blocking(move || std::fs::remove_dir_all(dir)).await;
}

impl Client {
    /// The photo staged where TDLib reads it, as TDLib takes it, and the
    /// staged copy's directory, to forget once TDLib answers (it answers
    /// once it has uploaded it). A part that was not moved is dropped.
    async fn staged_input(
        &self,
        id: &str,
        photo: Upload,
    ) -> Result<(enums::InputChatPhoto, PathBuf), String> {
        let kind = photo.kind;
        let part = photo.part.clone();
        let staged = match crate::media::stage(photo, &self.root.join(id)).await {
            Ok(staged) => staged,
            Err(error) => {
                self.drop_parts(id, part.as_slice()).await;
                return Err(error);
            }
        };
        let path = staged.dir.join(&staged.file).display().to_string();
        match input_photo(kind, path) {
            Ok(input) => Ok((input, staged.dir)),
            Err(error) => {
                forget(staged.dir).await;
                Err(error)
            }
        }
    }

    async fn own_photo_page(&self, id: &str) -> Result<PhotoPage, String> {
        let (me, _) = self.me(id).await?;
        self.profile_photos(id, &crate::places::user_ref(me), None)
            .await
    }

    /// Adds a photo to the profile as its current one.
    pub async fn add_own_photo(&self, id: &str, photo: Upload) -> Result<PhotoPage, String> {
        let client_id = self.ready_client(id)?;
        let (input, staged) = self.staged_input(id, photo).await?;
        let set = functions::set_profile_photo(input, false, client_id).await;
        forget(staged).await;
        set.map_err(public_error)?;
        self.own_photo_page(id).await
    }

    /// Makes an older photo of the profile current again.
    pub async fn set_own_photo(&self, id: &str, photo: &str) -> Result<PhotoPage, String> {
        let client_id = self.ready_client(id)?;
        let previous = enums::InputChatPhoto::Previous(types::InputChatPhotoPrevious {
            chat_photo_id: profile_photo(photo)?,
        });
        functions::set_profile_photo(previous, false, client_id)
            .await
            .map_err(public_error)?;
        self.own_photo_page(id).await
    }

    /// Deletes a photo of the profile.
    pub async fn delete_own_photo(&self, id: &str, photo: &str) -> Result<PhotoPage, String> {
        let client_id = self.ready_client(id)?;
        functions::delete_profile_photo(profile_photo(photo)?, client_id)
            .await
            .map_err(public_error)?;
        self.own_photo_page(id).await
    }

    /// Makes a photo a group's or channel's current one.
    pub async fn add_chat_photo(
        &self,
        id: &str,
        chat_id: &str,
        photo: Upload,
    ) -> Result<PhotoPage, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = crate::chat_tdlib_id(id, chat_id)?;
        let (input, staged) = self.staged_input(id, photo).await?;
        let set = functions::set_chat_photo(td_chat_id, Some(input), client_id).await;
        forget(staged).await;
        set.map_err(public_error)?;
        self.chat_photos(id, chat_id, None).await
    }

    /// The messages that set a group's or channel's photo `photo` (an id of
    /// Telegram's), among its last ones.
    async fn messages_setting(
        &self,
        client_id: i32,
        td_chat_id: i64,
        photo: i64,
    ) -> Result<Vec<i64>, String> {
        let enums::FoundChatMessages::FoundChatMessages(found) = functions::search_chat_messages(
            td_chat_id,
            None,
            String::new(),
            None,
            0,
            0,
            SETTING,
            Some(enums::SearchMessagesFilter::ChatPhoto),
            client_id,
        )
        .await
        .map_err(public_error)?;
        Ok(found
            .messages
            .iter()
            .filter(|message| {
                matches!(
                    &message.content,
                    enums::MessageContent::MessageChatChangePhoto(change)
                        if change.photo.id == photo
                )
            })
            .map(|message| message.id)
            .collect())
    }

    /// Deletes a group's or channel's photo: the current one leaves it with
    /// none and goes with the message that set it, or the page would list it
    /// among the older ones; an older one goes with its message too.
    pub async fn delete_chat_photo(
        &self,
        id: &str,
        chat_id: &str,
        photo: &str,
    ) -> Result<PhotoPage, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = crate::chat_tdlib_id(id, chat_id)?;
        match chat_photo(photo)? {
            ChatPhoto::Current(current) => {
                let messages = self
                    .messages_setting(client_id, td_chat_id, current)
                    .await?;
                functions::set_chat_photo(td_chat_id, None, client_id)
                    .await
                    .map_err(public_error)?;
                if messages.is_empty() {
                    Ok(())
                } else {
                    functions::delete_messages(td_chat_id, messages, true, client_id).await
                }
            }
            ChatPhoto::Message(message) => {
                functions::delete_messages(td_chat_id, vec![message], true, client_id).await
            }
        }
        .map_err(public_error)?;
        self.chat_photos(id, chat_id, None).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_groups_photos_are_named_as_its_page_names_them() {
        assert_eq!(chat_photo("photo123"), Ok(ChatPhoto::Current(123)));
        assert!(chat_photo("photo").is_err());
        assert_eq!(chat_photo("4194304"), Ok(ChatPhoto::Message(4_194_304)));
        assert!(chat_photo("someone").is_err());
        assert_eq!(profile_photo("77"), Ok(77));
        assert!(profile_photo("photo77").is_err());
    }

    #[test]
    fn a_video_becomes_an_animated_photo() {
        assert!(matches!(
            input_photo(MediaKind::Photo, "a.jpg".into()),
            Ok(enums::InputChatPhoto::Static(_))
        ));
        assert!(matches!(
            input_photo(MediaKind::Video, "a.mp4".into()),
            Ok(enums::InputChatPhoto::Animation(_))
        ));
        assert!(input_photo(MediaKind::Document, "a.txt".into()).is_err());
    }
}
