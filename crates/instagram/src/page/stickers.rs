//! The sticker panel: Instagram's own stickers, by the headings of its web
//! client's panel, its GIF search, and sending one of either.

use std::time::Duration;

use crm_chat_core as core;

use super::{base_id, local, lock, shown, Accounts, File, Live};
use crate::api::stickers::{Section, Sticker, Webp, OWN_STICKERS};

/// How long the tray is good for: it is asked for once, not at every look.
pub(super) const TRAY_GOOD_FOR: Duration = Duration::from_secs(60 * 60);

const MIME: &str = "image/webp";
const GIF_MIME: &str = "video/mp4";

/// A sticker's place in the files, by Instagram's id for it.
fn file_key(sticker: &str) -> String {
    format!("sticker:{sticker}")
}

/// A side in whole pixels; 0 when Instagram gave none.
fn side(length: Option<f64>) -> i32 {
    length.unwrap_or_default() as i32
}

/// Its moving picture; `None` for one that cannot be shown.
fn picture(sticker: &Sticker) -> Option<&Webp> {
    let webp = sticker.animated_info.as_ref()?.webp.as_ref()?;
    (!sticker.id.is_empty() && !webp.url.is_empty()).then_some(webp)
}

impl Live {
    async fn tray(&self) -> Result<Vec<Section>, String> {
        if let Some(tray) = self.trays.get("") {
            return Ok(tray);
        }
        let mut tray = self.client()?.sticker_tray().await.map_err(shown)?;
        tray.retain(|section| {
            section.kind.as_deref() == Some(OWN_STICKERS) && !section.id.is_empty()
        });
        self.trays.keep("", tray.clone());
        Ok(tray)
    }

    fn sticker_pack(&self, section: Section) -> Result<core::StickerPack, String> {
        let mut stickers = Vec::new();
        let edges = section.stickers.map(|stickers| stickers.edges);
        for sticker in edges.into_iter().flatten().filter_map(|edge| edge.node) {
            let Some(webp) = picture(&sticker) else {
                continue;
            };
            stickers.push(core::StickerItem {
                file_id: lock(&self.files).id(File {
                    key: file_key(&sticker.id),
                    url: webp.url.clone(),
                    from: None,
                })?,
                thumb_file_id: None,
                emoji: String::new(),
                name: sticker.alt_text.clone().unwrap_or_default(),
                mime: MIME.to_owned(),
                width: side(webp.width),
                height: side(webp.height),
                set_id: section.id.clone(),
            });
        }
        Ok(core::StickerPack {
            title: section
                .title
                .filter(|title| !title.is_empty())
                .unwrap_or_else(|| "Instagram".to_owned()),
            id: section.id,
            name: String::new(),
            installed: true,
            archived: false,
            official: true,
            count: i32::try_from(stickers.len()).unwrap_or(i32::MAX),
            cover: stickers.first().cloned(),
            stickers,
        })
    }
}

impl Accounts {
    /// The panel's headings with their stickers.
    pub async fn sticker_packs(&self, id: &str) -> Result<Vec<core::StickerPack>, String> {
        let live = self.live(id).await?;
        let mut packs = Vec::new();
        for section in live.tray().await? {
            let pack = live.sticker_pack(section)?;
            if !pack.stickers.is_empty() {
                packs.push(pack);
            }
        }
        Ok(packs)
    }

    /// Sends a sticker of the panel.
    pub async fn send_sticker(
        &self,
        id: &str,
        chat_id: &str,
        sticker: core::StickerItem,
        reply_to: Option<&str>,
    ) -> Result<core::Message, String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        // The page's item may be from before a restart: it is looked for in
        // the panel by its file.
        let packs = self.sticker_packs(id).await?;
        let mut known = packs.into_iter().flat_map(|pack| pack.stickers);
        let sticker = known
            .find(|known| known.file_id == sticker.file_id)
            .ok_or("Instagram has this sticker in its panel no more")?;
        let file = lock(&live.files).get(sticker.file_id);
        let file = file.ok_or("FILE_NOT_FOUND")?;
        let name = file.key.strip_prefix(&file_key("")).unwrap_or_default();
        let sent = live
            .client()?
            .send_sticker(chat, name, reply_to.map(base_id))
            .await
            .map_err(shown)?;
        Ok(core::Message {
            media: Some(core::Media {
                name: sticker.name,
                ..moving(
                    core::MediaKind::Sticker,
                    sticker.file_id,
                    (sticker.width, sticker.height),
                    sticker.mime,
                )
            }),
            ..live.sent(&sent, "", reply_to)
        })
    }

    /// GIFs for these words, or those in fashion for none: one page.
    pub async fn search_gifs(&self, id: &str, words: &str) -> Result<core::GifPage, String> {
        let live = self.live(id).await?;
        let found = live.client()?.find_gifs(words.trim()).await;
        let mut gifs = Vec::new();
        for gif in found.map_err(shown)? {
            let mp4 = gif.animated_info.and_then(|moving| moving.mp4);
            let Some(mp4) = mp4.filter(|mp4| !gif.id.is_empty() && !mp4.url.trim().is_empty())
            else {
                continue;
            };
            gifs.push(core::GifItem {
                file_id: lock(&live.files).id(File {
                    key: format!("gif:{}", gif.id),
                    url: mp4.url,
                    from: None,
                })?,
                id: gif.id,
                thumb_file_id: None,
                mini: None,
                mime: GIF_MIME.to_owned(),
                width: side(mp4.width),
                height: side(mp4.height),
                duration: 0,
                size: 0,
            });
        }
        Ok(core::GifPage { gifs, next: None })
    }

    /// Sends one of them.
    pub async fn send_gif(
        &self,
        id: &str,
        chat_id: &str,
        gif: &core::GifItem,
        reply_to: Option<&str>,
    ) -> Result<core::Message, String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        let client = live.client()?;
        let sent = client.send_gif(chat, &gif.id, reply_to.map(base_id)).await;
        Ok(core::Message {
            media: Some(moving(
                core::MediaKind::Animation,
                gif.file_id,
                (gif.width, gif.height),
                gif.mime.clone(),
            )),
            ..live.sent(&sent.map_err(shown)?, "", reply_to)
        })
    }
}

/// The media of a message sent from the panel.
fn moving(
    kind: core::MediaKind,
    file_id: i32,
    (width, height): (i32, i32),
    mime: String,
) -> core::Media {
    core::Media {
        kind,
        file_id,
        thumb_file_id: None,
        mini: None,
        width,
        height,
        duration: 0,
        name: String::new(),
        mime,
        size: 0,
        caption: String::new(),
        secret: false,
        spoiler: false,
        destruct: None,
        kept: false,
        waveform: Vec::new(),
        destroyed: false,
        set_id: None,
        listened: false,
    }
}
