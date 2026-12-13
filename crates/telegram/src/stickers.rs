//! Sticker packs, as Telegram's apps have them: the account's installed
//! packs and recent stickers for the composer's sticker panel, a pack
//! opened from a sticker in a chat (with Add or Remove), and sending one.

use serde::{Deserialize, Serialize};
use tdlib_rs::enums::{self, StickerType};
use tdlib_rs::{functions, types};

use super::{chat_tdlib_id, enrich, message_from_td, public_error, reply_target, Client, Message};

/// Recent stickers shown at most.
const RECENT: usize = 30;

/// One sticker: its file (WebP, WebM or Lottie TGS), a still thumbnail
/// when Telegram has one, and its emoji.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StickerItem {
    pub file_id: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumb_file_id: Option<i32>,
    pub emoji: String,
    pub mime: String,
    pub width: i32,
    pub height: i32,
    pub set_id: String,
}

/// A sticker pack. `stickers` is empty in the list of installed packs,
/// which shows `cover` only; an opened pack has them all.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StickerPack {
    pub id: String,
    pub title: String,
    pub name: String,
    pub installed: bool,
    pub archived: bool,
    pub official: bool,
    pub count: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover: Option<StickerItem>,
    pub stickers: Vec<StickerItem>,
}

/// The media type of a sticker file.
pub fn sticker_mime(format: &enums::StickerFormat) -> &'static str {
    match format {
        enums::StickerFormat::Webp => "image/webp",
        enums::StickerFormat::Webm => "video/webm",
        enums::StickerFormat::Tgs => "application/x-tgsticker",
    }
}

/// A thumbnail the page can show as a picture (some are animations).
pub fn still(thumbnail: Option<&types::Thumbnail>) -> Option<i32> {
    thumbnail
        .filter(|thumb| {
            matches!(
                thumb.format,
                enums::ThumbnailFormat::Webp
                    | enums::ThumbnailFormat::Jpeg
                    | enums::ThumbnailFormat::Png
            )
        })
        .map(|thumb| thumb.file.id)
}

fn item(sticker: &types::Sticker) -> StickerItem {
    StickerItem {
        file_id: sticker.sticker.id,
        thumb_file_id: still(sticker.thumbnail.as_ref()),
        emoji: sticker.emoji.clone(),
        mime: sticker_mime(&sticker.format).to_owned(),
        width: sticker.width,
        height: sticker.height,
        set_id: sticker.set_id.to_string(),
    }
}

fn set_id(set: &str) -> Result<i64, String> {
    set.parse::<i64>()
        .map_err(|_| "sticker set id is not a Telegram id".to_owned())
}

impl Client {
    /// The account's installed sticker packs, in its own order.
    pub async fn sticker_packs(&self, id: &str) -> Result<Vec<StickerPack>, String> {
        let client_id = self.ready_client(id)?;
        let enums::StickerSets::StickerSets(sets) =
            functions::get_installed_sticker_sets(StickerType::Regular, client_id)
                .await
                .map_err(public_error)?;
        Ok(sets
            .sets
            .into_iter()
            .map(|set| StickerPack {
                id: set.id.to_string(),
                title: set.title,
                name: set.name,
                installed: set.is_installed,
                archived: set.is_archived,
                official: set.is_official,
                count: set.size,
                cover: set.covers.first().map(item),
                stickers: Vec::new(),
            })
            .collect())
    }

    /// One pack with every sticker in it.
    pub async fn sticker_pack(&self, id: &str, set: &str) -> Result<StickerPack, String> {
        let client_id = self.ready_client(id)?;
        let enums::StickerSet::StickerSet(set) =
            functions::get_sticker_set(set_id(set)?, client_id)
                .await
                .map_err(public_error)?;
        let stickers = set.stickers.iter().map(item).collect::<Vec<_>>();
        Ok(StickerPack {
            id: set.id.to_string(),
            title: set.title,
            name: set.name,
            installed: set.is_installed,
            archived: set.is_archived,
            official: set.is_official,
            count: i32::try_from(stickers.len()).unwrap_or(i32::MAX),
            cover: stickers.first().cloned(),
            stickers,
        })
    }

    /// A public pack by its short name (the end of a t.me/addstickers link).
    pub async fn sticker_pack_named(&self, id: &str, name: &str) -> Result<StickerPack, String> {
        let client_id = self.ready_client(id)?;
        let enums::StickerSet::StickerSet(set) =
            functions::search_sticker_set(name.to_owned(), false, client_id)
                .await
                .map_err(public_error)?;
        self.sticker_pack(id, &set.id.to_string()).await
    }

    /// Stickers the account sent lately, newest first.
    pub async fn recent_stickers(&self, id: &str) -> Result<Vec<StickerItem>, String> {
        let client_id = self.ready_client(id)?;
        let enums::Stickers::Stickers(stickers) = functions::get_recent_stickers(false, client_id)
            .await
            .map_err(public_error)?;
        Ok(stickers.stickers.iter().take(RECENT).map(item).collect())
    }

    /// Adds a pack to the account's stickers, or removes it.
    pub async fn set_sticker_pack_installed(
        &self,
        id: &str,
        set: &str,
        installed: bool,
    ) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        functions::change_sticker_set(set_id(set)?, installed, false, client_id)
            .await
            .map_err(public_error)
    }

    /// Sends a sticker Telegram already has (from a pack or recent ones).
    pub async fn send_sticker(
        &self,
        id: &str,
        chat_id: &str,
        sticker: StickerItem,
        reply_to: Option<&str>,
    ) -> Result<Message, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        functions::get_chat(td_chat_id, client_id)
            .await
            .map_err(public_error)?;
        let content = enums::InputMessageContent::InputMessageSticker(types::InputMessageSticker {
            sticker: types::InputSticker {
                sticker: enums::InputFile::Id(types::InputFileId {
                    id: sticker.file_id,
                }),
                thumbnail: None,
                width: sticker.width,
                height: sticker.height,
            },
            emoji: sticker.emoji,
        });
        let enums::Message::Message(sent) = functions::send_message(
            td_chat_id,
            crate::threads::topic_of(chat_id),
            reply_target(reply_to)?,
            None,
            content,
            client_id,
        )
        .await
        .map_err(public_error)?;
        let mut sent = vec![message_from_td(sent)];
        enrich::enrich(&mut sent, td_chat_id, client_id).await;
        sent.pop().ok_or_else(|| "REQUEST_FAILED".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::{sticker_mime, StickerItem};
    use tdlib_rs::enums::StickerFormat;

    #[test]
    fn sticker_files_have_their_media_types() {
        assert_eq!(sticker_mime(&StickerFormat::Webp), "image/webp");
        assert_eq!(sticker_mime(&StickerFormat::Webm), "video/webm");
        assert_eq!(sticker_mime(&StickerFormat::Tgs), "application/x-tgsticker");
    }

    #[test]
    fn a_sticker_round_trips_from_the_page() {
        let sticker: StickerItem = serde_json::from_value(serde_json::json!({
            "fileId": 4, "emoji": "😀", "mime": "image/webp",
            "width": 512, "height": 512, "setId": "77"
        }))
        .expect("sticker");
        assert_eq!(sticker.thumb_file_id, None);
        assert_eq!(sticker.set_id, "77");
    }
}
