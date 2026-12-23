//! Instagram's stickers behind the network contract.

use crm_chat_core::{Message, StickerItem, StickerPack};
use crm_chat_network::{Error, Result, Stickers};

use crate::page::Accounts;

/// The headings of the web client's sticker panel, the same for everybody:
/// none is added or removed.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Stickers for Accounts {
    async fn sticker_packs(&self, id: &str) -> Result<Vec<StickerPack>> {
        let mut packs = Accounts::sticker_packs(self, id).await?;
        for pack in &mut packs {
            pack.stickers.clear();
        }
        Ok(packs)
    }

    async fn sticker_pack(&self, id: &str, set: &str) -> Result<StickerPack> {
        let packs = Accounts::sticker_packs(self, id).await?;
        let pack = packs.into_iter().find(|pack| pack.id == set);
        pack.ok_or_else(|| Error::new("Instagram's panel has these stickers no more"))
    }

    async fn sticker_pack_named(&self, _: &str, _: &str) -> Result<StickerPack> {
        Err(Error::unsupported("sticker packs by name"))
    }

    fn public_packs(&self) -> bool {
        false
    }

    /// Instagram keeps them on the phone; the app's own take their place.
    async fn recent_stickers(&self, _: &str) -> Result<Vec<StickerItem>> {
        Ok(Vec::new())
    }

    async fn set_sticker_pack_installed(&self, _: &str, _: &str, _: bool) -> Result<()> {
        Err(Error::new(
            "Instagram's stickers are the same for everybody",
        ))
    }

    async fn send_sticker(
        &self,
        id: &str,
        chat_id: &str,
        sticker: StickerItem,
        reply_to: Option<&str>,
    ) -> Result<Message> {
        Ok(Accounts::send_sticker(self, id, chat_id, sticker, reply_to).await?)
    }
}
