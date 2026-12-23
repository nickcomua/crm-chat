//! Stickers: the account's packs, which the client reads from its network,
//! and sending one of them.
//!
//! A sticker's file has in its source ([`Hub::file`](crate::Hub::file)),
//! next to what the client needs to fetch it, the id of its pack as `set`:
//! a message with it leads to the pack, and one sent again is still that
//! sticker.

use crm_chat_core::{MediaKind, Message, StickerItem, StickerPack};
use crm_chat_network::{async_trait, Error, Result, Stickers};
use serde_json::Value;

use crate::accounts::{first, local, Accounts, Draft};
use crate::protocol::{OutFile, Protocol};

/// Where the stickers sent lately are kept, and how many.
const RECENT: &str = "stickers/recent";
const RECENT_MOST: usize = 30;

/// The pack a sticker's file came from.
pub(crate) fn set_of(source: &Value) -> Option<String> {
    source.get("set")?.as_str().map(str::to_owned)
}

/// `sticker` before the others sent lately.
fn remembered(mut recent: Vec<StickerItem>, sticker: StickerItem) -> Vec<StickerItem> {
    recent.retain(|known| known.file_id != sticker.file_id);
    recent.insert(0, sticker);
    recent.truncate(RECENT_MOST);
    recent
}

#[async_trait]
impl<P: Protocol> Stickers for Accounts<P> {
    async fn sticker_packs(&self, id: &str) -> Result<Vec<StickerPack>> {
        self.live(id)?.client.sticker_packs().await
    }

    async fn sticker_pack(&self, id: &str, set: &str) -> Result<StickerPack> {
        self.live(id)?.client.sticker_pack(set).await
    }

    async fn sticker_pack_named(&self, id: &str, name: &str) -> Result<StickerPack> {
        self.live(id)?.client.sticker_pack_named(name).await
    }

    async fn recent_stickers(&self, id: &str) -> Result<Vec<StickerItem>> {
        let kept = self.live(id)?.hub.kept(RECENT);
        Ok(kept
            .and_then(|kept| serde_json::from_str(&kept).ok())
            .unwrap_or_default())
    }

    async fn set_sticker_pack_installed(&self, id: &str, set: &str, installed: bool) -> Result<()> {
        let live = self.live(id)?;
        live.client.set_sticker_pack_installed(set, installed).await
    }

    async fn send_sticker(
        &self,
        id: &str,
        chat_id: &str,
        sticker: StickerItem,
        reply_to: Option<&str>,
    ) -> Result<Message> {
        let live = self.live(id)?;
        let chat = local(id, chat_id)?;
        let source = live.hub.file_source(sticker.file_id)?;
        let source = source.filter(|source| set_of(source).is_some());
        let source = source.ok_or_else(|| Error::new("That sticker is not there any more"))?;
        let path = self.path_of(&live, sticker.file_id).await?;
        let extension = crate::files::extension_of(&sticker.mime);
        let file = OutFile {
            kind: MediaKind::Sticker,
            name: format!("sticker.{extension}"),
            mime: sticker.mime.clone(),
            bytes: std::fs::read(path)
                .map_err(|error| crate::files::failed("The sticker could not be read", error))?,
            width: sticker.width,
            height: sticker.height,
            duration: 0,
            waveform: Vec::new(),
            thumb: None,
            source,
        };
        let draft = Draft {
            reply_to: reply_to.map(str::to_owned),
            files: vec![file],
            ..Draft::default()
        };
        let sent = first(self.send(&live, chat, draft).await?)?;
        let recent = remembered(self.recent_stickers(id).await?, sticker);
        let recent = serde_json::to_string(&recent).map_err(|e| Error::new(e.to_string()))?;
        live.hub.keep(RECENT, &recent)?;
        Ok(sent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_sent_last_comes_first_and_once() {
        let sticker = |file_id| StickerItem {
            file_id,
            thumb_file_id: None,
            emoji: String::new(),
            name: String::new(),
            mime: "image/webp".into(),
            width: 512,
            height: 512,
            set_id: "s".into(),
        };
        let mut recent = Vec::new();
        for file in (0..40).chain([20]) {
            recent = remembered(recent, sticker(file));
        }
        let files: Vec<i32> = recent.iter().map(|sticker| sticker.file_id).collect();
        assert_eq!((files.len(), &files[..3]), (RECENT_MOST, &[20, 39, 38][..]));
        assert_eq!(files.iter().filter(|file| **file == 20).count(), 1);
    }
}
