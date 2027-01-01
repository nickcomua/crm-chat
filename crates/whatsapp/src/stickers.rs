//! Stickers: the account's favourites (WhatsApp's app state), those it was
//! sent or used lately (its messages and the phone's history), sending one,
//! and forwarding a message as WhatsApp does.
//!
//! The page gets the two lists as packs, before the added packs
//! (`packs.rs`). A sticker is kept as the message it would
//! be sent in, by the hash of its file.

use whatsapp_rust::prelude::MessageBuilderExt;
use whatsapp_rust::proto_helpers::MessageExt;
use whatsapp_rust::wacore::download::MediaType;
use whatsapp_rust::waproto::protobuf::MessageField;
use whatsapp_rust::waproto::whatsapp as wa;

use crate::model::Message;
use crate::session::store_error;
use crate::store::Db;
use crate::{codec, wa_error, Error, WhatsApp};

/// In a file's number (`Db::file_id`), what stands for the chat of a sticker
/// of these lists.
pub(crate) const CHAT: &str = "stickers";

/// The two lists' ids and titles.
pub(crate) const FAVORITES: (&str, &str) = ("favorites", "Favourites");
pub(crate) const RECEIVED: (&str, &str) = ("received", "Received");

/// The most one list shows.
const SHOWN: i64 = 200;

/// Where the search for stickers among the stored messages got to.
const SEEN: &str = "stickers_and_packs_seen";
const BATCH: i64 = 500;

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub(crate) fn message_with(sticker: wa::message::StickerMessage) -> wa::Message {
    let mut message = wa::Message::default();
    message.sticker_message = MessageField::some(sticker);
    message
}

/// A sticker message's sticker alone, by its file's hash. Lottie stickers
/// come in a format of WhatsApp's own that nothing here draws.
fn sticker_in(body: &[u8]) -> Option<(String, Vec<u8>)> {
    let message = codec::message_decode(body).ok()?;
    let mut sticker = message
        .get_base_message()
        .sticker_message
        .as_option()?
        .clone();
    if sticker.is_lottie == Some(true) {
        return None;
    }
    let hash = hex(sticker
        .file_sha256
        .as_deref()
        .filter(|hash| !hash.is_empty())?);
    sticker.context_info = MessageField::default();
    Some((hash, codec::message_to_vec(&message_with(sticker))))
}

/// A sticker favoured, or no longer, on another device.
pub(crate) fn favorite(
    db: &Db<'_>,
    file_hash: &str,
    at: i64,
    action: &wa::sync_action_value::StickerAction,
) -> rusqlite::Result<()> {
    use base64::Engine;
    let Ok(hash) = base64::engine::general_purpose::STANDARD.decode(file_hash) else {
        return Ok(());
    };
    if action.is_lottie == Some(true) {
        return Ok(());
    }
    let mut sticker = wa::message::StickerMessage::default();
    sticker.url = action.url.clone();
    sticker.direct_path = action.direct_path.clone();
    sticker.media_key = action.media_key.clone();
    sticker.file_enc_sha256 = action.file_enc_sha256.clone();
    sticker.file_length = action.file_length;
    sticker.mimetype = action.mimetype.clone();
    sticker.width = action.width;
    sticker.height = action.height;
    sticker.file_sha256 = Some(hash.clone());
    db.put_sticker(
        &hex(&hash),
        at,
        Some(action.is_favorite.unwrap_or(false)),
        false,
        &codec::message_to_vec(&message_with(sticker)),
    )
}

/// The stickers the phone used lately, from its history.
pub(crate) fn recent(db: &Db<'_>, stickers: &[wa::StickerMetadata]) -> rusqlite::Result<()> {
    for recent in stickers {
        let Some(hash) = recent
            .file_sha256
            .as_deref()
            .filter(|hash| !hash.is_empty())
        else {
            continue;
        };
        if recent.is_lottie == Some(true) {
            continue;
        }
        let mut sticker = wa::message::StickerMessage::default();
        sticker.url = recent.url.clone();
        sticker.direct_path = recent.direct_path.clone();
        sticker.media_key = recent.media_key.clone();
        sticker.file_enc_sha256 = recent.file_enc_sha256.clone();
        sticker.file_length = recent.file_length;
        sticker.mimetype = recent.mimetype.clone();
        sticker.width = recent.width;
        sticker.height = recent.height;
        sticker.file_sha256 = Some(hash.to_vec());
        // In milliseconds here, in seconds elsewhere.
        let at = recent.last_sticker_sent_ts.unwrap_or(0);
        let at = if at > 100_000_000_000 { at / 1000 } else { at };
        db.put_sticker(
            &hex(hash),
            at,
            None,
            true,
            &codec::message_to_vec(&message_with(sticker)),
        )?;
    }
    Ok(())
}

/// Finds the stickers and the packs in the messages stored since the last
/// time.
pub(crate) fn gather(db: &Db<'_>) -> rusqlite::Result<()> {
    let mut seen: i64 = db
        .meta(SEEN)?
        .and_then(|seen| seen.parse().ok())
        .unwrap_or(0);
    loop {
        let bodies = db.bodies_after(seen, BATCH)?;
        let Some((last, _, _)) = bodies.last() else {
            return Ok(());
        };
        seen = *last;
        for (_, at, body) in &bodies {
            if let Some((hash, sticker)) = sticker_in(body) {
                db.put_sticker(&hash, *at, None, true, &sticker)?;
            } else if let Ok(message) = codec::message_decode(body) {
                crate::packs::keep_sent(db, &message, *at)?;
            }
        }
        db.set_meta(SEEN, &seen.to_string())?;
    }
}

/// Whether a WebP file moves: the animation flag of its `VP8X` chunk.
fn moves(webp: &[u8]) -> bool {
    webp.get(12..16) == Some(b"VP8X") && webp.get(20).is_some_and(|flags| flags & 0x02 != 0)
}

/// One sticker of a list or a pack.
#[derive(Debug, Clone)]
pub(crate) struct Listed {
    pub file_id: i64,
    /// What it stands for, where its pack says.
    pub emoji: String,
    pub mime: String,
    pub width: u32,
    pub height: u32,
}

/// The sticker kept by this hash as a list shows it.
pub(crate) fn listed(db: &Db<'_>, hash: &str, body: &[u8]) -> rusqlite::Result<Option<Listed>> {
    let Ok(message) = codec::message_decode(body) else {
        return Ok(None);
    };
    let Some(sticker) = message.sticker_message.as_option() else {
        return Ok(None);
    };
    Ok(Some(Listed {
        file_id: db.file_id(CHAT, hash)?,
        emoji: String::new(),
        mime: sticker
            .mimetype
            .clone()
            .unwrap_or_else(|| "image/webp".into()),
        width: sticker.width.unwrap_or(512),
        height: sticker.height.unwrap_or(512),
    }))
}

impl WhatsApp {
    /// One of the lists, the newest first.
    pub(crate) fn sticker_list(&self, favorite: bool) -> Result<Vec<Listed>, Error> {
        self.inner
            .store
            .write(|db| {
                gather(db)?;
                let mut found = Vec::new();
                for (hash, body) in db.stickers(favorite, SHOWN)? {
                    found.extend(listed(db, &hash, &body)?);
                }
                Ok(found)
            })
            .map_err(store_error)
    }

    /// Sends a WebP file of 512×512 as a sticker.
    pub async fn send_sticker(
        &self,
        chat_id: &str,
        path: &std::path::Path,
        reply_to: Option<&str>,
    ) -> Result<Message, Error> {
        let data = tokio::fs::read(path)
            .await
            .map_err(|error| crate::io_error(path, error))?;
        let size = match (imagesize::image_type(&data), imagesize::blob_size(&data)) {
            (Ok(imagesize::ImageType::Webp), Ok(size)) => size,
            _ => return Err(Error::Unsupported("a sticker must be WebP".into())),
        };
        let animated = moves(&data);
        let context = self.quote(chat_id, reply_to)?;
        let (id, upload) = self.upload(chat_id, data, MediaType::Sticker).await?;
        let mut sticker = wa::message::StickerMessage::default();
        sticker.url = Some(upload.url);
        sticker.direct_path = Some(upload.direct_path);
        sticker.media_key = Some(upload.media_key.to_vec());
        sticker.file_sha256 = Some(upload.file_sha256.to_vec());
        sticker.file_enc_sha256 = Some(upload.file_enc_sha256.to_vec());
        sticker.file_length = Some(upload.file_length);
        sticker.media_key_timestamp = Some(upload.media_key_timestamp);
        sticker.mimetype = Some("image/webp".into());
        sticker.width = u32::try_from(size.width).ok();
        sticker.height = u32::try_from(size.height).ok();
        sticker.is_animated = Some(animated);
        if let Some(context) = context {
            sticker.context_info = MessageField::some(context);
        }
        self.send_as(chat_id, message_with(sticker), Some(id)).await
    }

    /// Whether WhatsApp itself forwards a message: not what is seen once.
    pub(crate) fn forwardable(&self, chat_id: &str, message_id: &str) -> Result<bool, Error> {
        let row = self.message_row(chat_id, message_id)?;
        let message = codec::message_decode(&row.body).map_err(wa_error)?;
        Ok(!row.deleted && !message.is_view_once())
    }

    /// Forwards a message to another chat as WhatsApp does: marked as
    /// forwarded, its media not uploaded again.
    pub async fn forward(&self, from: &str, message_id: &str, to: &str) -> Result<Message, Error> {
        if !self.forwardable(from, message_id)? {
            return Err(Error::Unsupported(
                "this message cannot be forwarded".into(),
            ));
        }
        let row = self.message_row(from, message_id)?;
        let mut message = codec::message_decode(&row.body).map_err(wa_error)?;
        // The text as it is now, when it was edited after it was stored.
        if let Some(text) = row.edited_text.as_deref() {
            if crate::content::media_of(&message).is_none() {
                message = wa::Message::text(text);
            } else if let Some(captioned) = message.media_with_caption(text) {
                message = captioned;
            }
        }
        let forwarded = message.get_base_message().prepare_for_forward();
        self.send_as(to, forwarded, None).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ChatKind, Receipt};
    use crate::store::{MessageRow, Store};
    use base64::Engine;

    const CHAT_ID: &str = "15552223333@s.whatsapp.net";

    fn row(id: &str, ts: i64, message: &wa::Message) -> MessageRow {
        MessageRow {
            chat: CHAT_ID.into(),
            id: id.into(),
            sender: String::new(),
            from_me: false,
            ts,
            receipt: Receipt::Sent,
            edited_text: None,
            deleted: false,
            server_id: None,
            body: codec::message_to_vec(message),
        }
    }

    fn sticker(hash: u8) -> wa::Message {
        let mut sticker = wa::message::StickerMessage::default();
        sticker.file_sha256 = Some(vec![hash; 32]);
        sticker.mimetype = Some("image/webp".into());
        message_with(sticker)
    }

    #[test]
    fn stickers_in_messages_are_listed_once_the_newest_first() {
        let store = Store::memory();
        let hashes = |db: &Db<'_>, favorite| -> rusqlite::Result<Vec<String>> {
            Ok(db
                .stickers(favorite, 9)?
                .into_iter()
                .map(|(hash, _)| hash[..2].to_owned())
                .collect())
        };
        store
            .write(|db| {
                db.ensure_chat(CHAT_ID, ChatKind::Dialog)?;
                db.insert_message(&row("A", 1, &sticker(1)))?;
                db.insert_message(&row("B", 2, &wa::Message::text("hi")))?;
                db.insert_message(&row("C", 3, &sticker(2)))?;
                gather(db)?;
                assert_eq!(hashes(db, false)?, ["02", "01"]);
                // Sent again: first in the list, and still one.
                db.insert_message(&row("D", 4, &sticker(1)))?;
                gather(db)?;
                assert_eq!(hashes(db, false)?, ["01", "02"]);
                assert!(hashes(db, true)?.is_empty());

                let mut action = wa::sync_action_value::StickerAction::default();
                action.is_favorite = Some(true);
                action.direct_path = Some("/v/x".into());
                let hash = base64::engine::general_purpose::STANDARD.encode([2u8; 32]);
                favorite(db, &hash, 9, &action)?;
                assert_eq!(hashes(db, true)?, ["02"]);
                action.is_favorite = Some(false);
                favorite(db, &hash, 10, &action)?;
                assert!(hashes(db, true)?.is_empty());
                assert_eq!(hashes(db, false)?.len(), 2);
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn an_animated_webp_is_told_from_a_still_one() {
        let mut file = b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0".to_vec();
        file.push(0x12);
        assert!(moves(&file));
        file[20] = 0x10;
        assert!(!moves(&file));
        assert!(!moves(b"RIFF"));
    }
}
