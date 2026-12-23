//! Stickers. A pack is an id and the key that opens it; whoever has both
//! can read it. Signal's links hold them (`signal.art/addstickers/#…`), and
//! that part of the link is a pack's id and name here.

use crm_chat_account_kit::Hub;
use crm_chat_core::{StickerItem, StickerPack};
use crm_chat_network::{Error, Result};
use presage::libsignal_service::proto::{data_message, AttachmentPointer};
use presage::store::{ContentsStore, StickerPackManifest};
use serde_json::{json, Value};

use crate::client::{say, Worker};
use crate::convert::hex;

/// The side Signal's stickers are made with.
const SIDE: i32 = 512;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pack {
    pub id: Vec<u8>,
    pub key: Vec<u8>,
}

fn unhex(text: &str, length: usize) -> Option<Vec<u8>> {
    if text.len() != length * 2 || !text.is_ascii() {
        return None;
    }
    let byte = |at: usize| u8::from_str_radix(text.get(at..at + 2)?, 16).ok();
    (0..text.len()).step_by(2).map(byte).collect()
}

impl Pack {
    /// From a link to a pack, or its part after the `#`.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let linked = text.starts_with("https://signal.art/") || text.starts_with("sgnl://");
        let part = match text.split_once(['#', '?']) {
            Some((_, part)) if linked => part,
            _ => text,
        };
        let value = |name: &str| {
            let mut fields = part.split('&').filter_map(|field| field.split_once('='));
            fields.find(|(field, _)| *field == name).map(|(_, v)| v)
        };
        Some(Self {
            id: unhex(value("pack_id")?, 16)?,
            key: unhex(value("pack_key")?, 32)?,
        })
    }

    pub fn set(&self) -> String {
        format!("pack_id={}&pack_key={}", hex(&self.id), hex(&self.key))
    }
}

/// Which sticker a message's file is, for the file's source.
pub fn source(sticker: &data_message::Sticker) -> Option<Value> {
    let (id, key) = (sticker.pack_id.clone()?, sticker.pack_key.clone()?);
    let pack = (id.len() == 16 && key.len() == 32).then_some(Pack { id, key })?;
    Some(json!({
        "set": pack.set(),
        "sticker": sticker.sticker_id?,
        "emoji": sticker.emoji(),
    }))
}

/// The sticker a file is, by its source.
fn told(source: &Value) -> Option<(Pack, u32, &str)> {
    let pack = Pack::parse(source.get("set")?.as_str()?)?;
    let sticker = u32::try_from(source.get("sticker")?.as_u64()?).ok()?;
    let emoji = source.get("emoji").and_then(Value::as_str);
    Some((pack, sticker, emoji.unwrap_or_default()))
}

/// A sticker's part of a message, its file sent up as `data`; `None` when
/// the file is of no pack.
pub fn made(source: &Value, data: &AttachmentPointer) -> Option<data_message::Sticker> {
    let (pack, sticker, emoji) = told(source)?;
    Some(data_message::Sticker {
        pack_id: Some(pack.id),
        pack_key: Some(pack.key),
        sticker_id: Some(sticker),
        data: Some(data.clone()),
        emoji: (!emoji.is_empty()).then(|| emoji.to_owned()),
    })
}

/// A pack as the page shows it, its stickers' files named.
fn shown(
    hub: &Hub,
    pack: &Pack,
    manifest: &StickerPackManifest,
    installed: bool,
) -> Result<StickerPack> {
    let set = pack.set();
    let mut stickers = Vec::with_capacity(manifest.stickers.len());
    for sticker in &manifest.stickers {
        let emoji = sticker.emoji.clone().unwrap_or_default();
        let mime = sticker.content_type.clone().filter(|mime| !mime.is_empty());
        let mime = mime.unwrap_or_else(|| "image/webp".to_owned());
        let key = format!("sticker/{}/{}", hex(&pack.id), sticker.id);
        let source = json!({ "set": set, "sticker": sticker.id, "emoji": emoji });
        stickers.push((
            sticker.id,
            StickerItem {
                file_id: hub.file(&key, "sticker", &source)?,
                thumb_file_id: None,
                emoji,
                name: String::new(),
                mime,
                width: SIDE,
                height: SIDE,
                set_id: set.clone(),
            },
        ));
    }
    let cover = manifest.cover.as_ref().map(|cover| cover.id);
    let cover = stickers.iter().find(|(id, _)| Some(*id) == cover);
    let cover = cover.or(stickers.first()).map(|(_, item)| item.clone());
    Ok(StickerPack {
        id: set.clone(),
        title: manifest.title.clone(),
        name: set,
        installed,
        archived: false,
        official: false,
        count: i32::try_from(stickers.len()).unwrap_or(i32::MAX),
        cover,
        stickers: stickers.into_iter().map(|(_, item)| item).collect(),
    })
}

fn unknown() -> Error {
    Error::new("That is no Signal sticker pack: use its signal.art link")
}

impl Worker {
    /// The packs added here or on the phone.
    pub(crate) async fn sticker_packs(&self) -> Result<Vec<StickerPack>> {
        let kept = self.store.sticker_packs().await;
        let kept = kept.map_err(|error| Error::new(error.to_string()))?;
        let mut packs = Vec::new();
        for pack in kept {
            let pack = pack.map_err(|error| Error::new(error.to_string()))?;
            let (id, key) = (pack.id, pack.key);
            let pack = shown(&self.hub, &Pack { id, key }, &pack.manifest, true)?;
            packs.push(StickerPack {
                stickers: Vec::new(),
                ..pack
            });
        }
        packs.sort_by_key(|pack| pack.title.to_lowercase());
        Ok(packs)
    }

    /// A pack by its id here or a link to it, added or not.
    pub(crate) async fn sticker_pack(&self, set: &str) -> Result<StickerPack> {
        let pack = Pack::parse(set).ok_or_else(unknown)?;
        let kept = self.store.sticker_pack(&pack.id).await;
        if let Some(kept) = kept.map_err(|error| Error::new(error.to_string()))? {
            return shown(&self.hub, &pack, &kept.manifest, true);
        }
        let manager = self.manager().await.map_err(|error| say(&error))?;
        let manifest = Box::pin(manager.sticker_pack_manifest(&pack.id, &pack.key)).await;
        shown(&self.hub, &pack, &manifest.map_err(|e| say(&e))?, false)
    }

    /// Adds a pack, or takes it out, on all of the account's devices.
    pub(crate) async fn keep_pack(&self, set: &str, installed: bool) -> Result<()> {
        let pack = Pack::parse(set).ok_or_else(unknown)?;
        let mut manager = self.manager().await.map_err(|error| say(&error))?;
        let done = if installed {
            Box::pin(manager.install_sticker_pack(&pack.id, &pack.key)).await
        } else {
            Box::pin(manager.remove_sticker_pack(&pack.id, &pack.key)).await
        };
        done.map_err(|error| say(&error))
    }

    /// The bytes of a pack's sticker; `None` when `source` is none.
    pub(crate) async fn sticker(&self, source: &Value) -> Result<Option<Vec<u8>>> {
        let Some((pack, sticker, _)) = told(source) else {
            return Ok(None);
        };
        let manager = self.manager().await.map_err(|error| say(&error))?;
        let bytes = Box::pin(manager.download_sticker(&pack.id, &pack.key, sticker)).await;
        bytes.map(Some).map_err(|error| say(&error))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pack_is_read_from_its_link_and_told_again() {
        let set = format!("pack_id={}&pack_key={}", "0f".repeat(16), "a1".repeat(32));
        let link = format!("https://signal.art/addstickers/#{set}");
        let pack = Pack::parse(&link).expect("a link");
        assert_eq!(pack, Pack::parse(&set).expect("its id"));
        assert_eq!(
            Pack::parse(&format!("sgnl://addstickers/?{set}")),
            Some(pack.clone())
        );
        assert_eq!(pack.set(), set);
        for wrong in ["", "Test pack", "pack_id=0f&pack_key=a1", &set[..60]] {
            assert_eq!(Pack::parse(wrong), None, "{wrong}");
        }
        let other = format!("https://elsewhere.example/#{set}");
        assert_eq!(Pack::parse(&other), None);
    }

    #[test]
    fn a_sticker_that_came_goes_on_as_the_same_one() {
        let data = AttachmentPointer::default();
        let came = data_message::Sticker {
            pack_id: Some(vec![1; 16]),
            pack_key: Some(vec![2; 32]),
            sticker_id: Some(7),
            data: Some(data.clone()),
            emoji: Some("🐧".into()),
        };
        let source = source(&came).expect("of a pack");
        assert_eq!(made(&source, &data), Some(came));
        assert_eq!(made(&Value::Null, &data), None);
    }
}
