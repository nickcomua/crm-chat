//! The app's own stickers: saved from any network, sent on any.

use std::sync::{Mutex, PoisonError};

use crm_chat_core::{Message, SendOptions, StickerItem};
use crm_chat_network::{Error, Result};
use crm_chat_stickers::{Kept, Shelf, Sticker};
use serde::{Deserialize, Serialize};

use crate::{aside, carry, files, At, Hub};

/// The saved stickers and the ones sent lately.
#[derive(Debug, Serialize)]
pub struct Shelves {
    pub saved: Vec<Kept>,
    pub recent: Vec<Kept>,
}

/// A sticker of a network: a message's, or one of its packs'.
#[derive(Debug, Deserialize)]
pub struct Save {
    pub from: At,
    pub sticker: StickerItem,
}

/// A sticker to send: a kept one (`key`), or a network's.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Send {
    pub to: At,
    #[serde(default)]
    pub reply_to: Option<String>,
    /// How it goes, as any other message's (`SendOptions`).
    #[serde(default)]
    pub options: SendOptions,
    #[serde(default)]
    pub key: Option<String>,
    #[serde(default)]
    pub from: Option<At>,
    #[serde(default)]
    pub sticker: Option<StickerItem>,
}

/// One change at a time: each reads the index and writes it anew.
static CHANGES: Mutex<()> = Mutex::new(());

#[cfg(not(target_os = "emscripten"))]
trait Work<T>:
    FnOnce(&Shelf) -> Result<T, crm_chat_stickers::Error> + std::marker::Send + 'static
{
}
#[cfg(not(target_os = "emscripten"))]
impl<T, F> Work<T> for F where
    F: FnOnce(&Shelf) -> Result<T, crm_chat_stickers::Error> + std::marker::Send + 'static
{
}
#[cfg(target_os = "emscripten")]
trait Work<T>: FnOnce(&Shelf) -> Result<T, crm_chat_stickers::Error> + 'static {}
#[cfg(target_os = "emscripten")]
impl<T, F> Work<T> for F where F: FnOnce(&Shelf) -> Result<T, crm_chat_stickers::Error> + 'static {}

async fn on_shelf<T: std::marker::Send + 'static>(hub: &dyn Hub, work: impl Work<T>) -> Result<T> {
    let folder = hub.stickers()?;
    aside(move || {
        let _one = CHANGES.lock().unwrap_or_else(PoisonError::into_inner);
        work(&Shelf::new(folder)).map_err(|error| Error::new(error.to_string()))
    })
    .await
}

pub async fn shelf(hub: &dyn Hub) -> Result<Shelves> {
    on_shelf(hub, |shelf| {
        Ok(Shelves {
            saved: shelf.saved()?,
            recent: shelf.recent()?,
        })
    })
    .await
}

pub async fn save(hub: &dyn Hub, request: Save, now: i64) -> Result<Kept> {
    let sticker = fetched(hub, &request.from, &request.sticker).await?;
    on_shelf(hub, move |shelf| shelf.save(&sticker, now)).await
}

pub async fn remove(hub: &dyn Hub, key: String) -> Result<()> {
    on_shelf(hub, move |shelf| shelf.remove(&key)).await
}

/// A kept sticker's bytes, base64.
pub async fn file(hub: &dyn Hub, key: String) -> Result<String> {
    let sticker = on_shelf(hub, move |shelf| shelf.open(&key)).await?;
    Ok(files::encode(&sticker.bytes))
}

pub async fn send(hub: &dyn Hub, request: Send, now: i64) -> Result<Message> {
    let target = hub.network(&request.to.network)?;
    let to = &request.to;
    let reply = request.reply_to;
    let options = request.options;
    let (sticker, sent) = match (request.key, request.from, request.sticker) {
        (Some(key), _, _) => (on_shelf(hub, move |shelf| shelf.open(&key)).await?, None),
        (None, Some(from), Some(item)) => {
            // One of the account's own goes by its network's own way.
            let own = from.network == to.network && from.account == to.account;
            let sent = match target.stickers().filter(|_| own && !item.set_id.is_empty()) {
                Some(stickers) => {
                    let sent = stickers
                        .send_sticker_as(
                            &to.account,
                            &to.chat,
                            item.clone(),
                            reply.as_deref(),
                            &options,
                        )
                        .await;
                    match sent {
                        Ok(sent) => Some(sent),
                        // Discord keeps its stickers to their server
                        // without Nitro: as a picture it still goes.
                        Err(_) if target.sticker_spec().is_none() => None,
                        Err(error) => return Err(error),
                    }
                }
                None => None,
            };
            match fetched(hub, &from, &item).await {
                Ok(sticker) => (sticker, sent),
                // It went; only its place among the recent ones is lost.
                Err(error) => return sent.ok_or(error),
            }
        }
        _ => return Err(Error::new("no sticker to send")),
    };
    let sent = match sent {
        Some(sent) => sent,
        None => {
            let mut upload =
                carry::sticker(&*target, sticker.bytes.clone(), &sticker.emoji).await?;
            upload.reply_to = reply;
            upload.options = options;
            target.send_media(&to.account, &to.chat, upload).await?
        }
    };
    let _ = on_shelf(hub, move |shelf| shelf.used(&sticker, now)).await;
    Ok(sent)
}

/// A network's sticker with its bytes.
async fn fetched(hub: &dyn Hub, from: &At, item: &StickerItem) -> Result<Sticker> {
    let network = hub.network(&from.network)?;
    let path = network.file_path(&from.account, item.file_id).await?;
    let bytes =
        aside(move || std::fs::read(path).map_err(|_| Error::new("The file could not be read.")))
            .await?;
    Ok(Sticker {
        bytes,
        emoji: item.emoji.clone(),
        name: item.name.clone(),
        width: item.width,
        height: item.height,
        network: from.network.clone(),
    })
}
