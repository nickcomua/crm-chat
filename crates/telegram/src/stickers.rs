//! Sticker packs, as Telegram's apps have them: the account's installed
//! packs and recent stickers for the composer's sticker panel, a pack
//! opened from a sticker in a chat (with Add or Remove), and sending one.

use tdlib_rs::enums::{self, StickerType};
use tdlib_rs::{functions, types};

pub use crm_chat_core::{StickerItem, StickerPack};

use super::{
    chat_tdlib_id, enrich, message_from_td, public_error, Client, Message, SendOptions,
};

/// Recent stickers shown at most.
const RECENT: usize = 30;

/// The id of the favourites, which stand in the place of a pack.
const FAVORITES: &str = "favorites";

/// Found stickers asked for at most.
const FOUND: i32 = 60;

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
        name: String::new(),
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
    /// The favourites, in the place of a pack.
    async fn favorite_stickers(&self, client_id: i32) -> Result<StickerPack, String> {
        let enums::Stickers::Stickers(found) = functions::get_favorite_stickers(client_id)
            .await
            .map_err(public_error)?;
        let stickers = found.stickers.iter().map(item).collect::<Vec<_>>();
        Ok(StickerPack {
            id: FAVORITES.to_owned(),
            title: "Favourites".to_owned(),
            name: String::new(),
            installed: true,
            archived: false,
            official: false,
            count: i32::try_from(stickers.len()).unwrap_or(i32::MAX),
            cover: stickers.first().cloned(),
            stickers,
        })
    }

    /// The account's own stickers with this emoji, or whose emoji these
    /// words mean, as Telegram knows it; then those of packs so titled.
    pub async fn search_stickers(
        &self,
        id: &str,
        query: &str,
    ) -> Result<Vec<StickerItem>, String> {
        let client_id = self.ready_client(id)?;
        let query = query.trim().to_owned();
        if query.is_empty() {
            return Ok(Vec::new());
        }
        let enums::Stickers::Stickers(found) =
            functions::get_stickers(StickerType::Regular, query.clone(), FOUND, 0, client_id)
                .await
                .map_err(public_error)?;
        let mut stickers: Vec<StickerItem> = found.stickers.iter().map(item).collect();
        let enums::StickerSets::StickerSets(sets) =
            functions::search_installed_sticker_sets(StickerType::Regular, query, 5, client_id)
                .await
                .map_err(public_error)?;
        for set in sets.sets {
            let pack = self.sticker_pack(id, &set.id.to_string()).await?;
            stickers.extend(pack.stickers);
        }
        let mut seen = std::collections::HashSet::new();
        stickers.retain(|sticker| seen.insert(sticker.file_id));
        Ok(stickers)
    }

    /// The account's installed sticker packs, in its own order.
    pub async fn sticker_packs(&self, id: &str) -> Result<Vec<StickerPack>, String> {
        let client_id = self.ready_client(id)?;
        let enums::StickerSets::StickerSets(sets) =
            functions::get_installed_sticker_sets(StickerType::Regular, client_id)
                .await
                .map_err(public_error)?;
        let favorites = self.favorite_stickers(client_id).await?;
        let first = (favorites.count > 0).then(|| StickerPack {
            stickers: Vec::new(),
            ..favorites
        });
        let packs = sets.sets.into_iter().map(|set| StickerPack {
            id: set.id.to_string(),
            title: set.title,
            name: set.name,
            installed: set.is_installed,
            archived: set.is_archived,
            official: set.is_official,
            count: set.size,
            cover: set.covers.first().map(item),
            stickers: Vec::new(),
        });
        Ok(first.into_iter().chain(packs).collect())
    }

    /// One pack with every sticker in it.
    pub async fn sticker_pack(&self, id: &str, set: &str) -> Result<StickerPack, String> {
        let client_id = self.ready_client(id)?;
        if set == FAVORITES {
            return self.favorite_stickers(client_id).await;
        }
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
        options: &SendOptions,
    ) -> Result<Message, String> {
        let client_id = self.ready_client(id)?;
        let reply = self.reply_target(id, chat_id, reply_to, options).await?;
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
            reply,
            crate::schedule::send_options(options),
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
