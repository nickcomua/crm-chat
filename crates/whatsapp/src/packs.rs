//! Sticker packs: WhatsApp's own, found by their id on its server, and those
//! someone sends as a message, which bring their files in one zip.
//!
//! WhatsApp keeps the added packs on each device by itself, so the packs
//! added here are this device's alone (the `sticker_pack` table). A pack's
//! stickers are kept as the messages they would be sent in, as those of the
//! lists are (`stickers.rs`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use base64::Engine;
use serde::Deserialize;
use whatsapp_rust::download::DownloadLimits;
use whatsapp_rust::proto_helpers::MessageExt;
use whatsapp_rust::wacore::download::{Downloadable, MediaType};
use whatsapp_rust::wacore::sticker_pack::StickerPack as Fetched;
use whatsapp_rust::waproto::whatsapp as wa;

use crate::model::Update;
use crate::session::store_error;
use crate::stickers::{self, hex, message_with, Listed};
use crate::store::{Db, PackRow};
use crate::{codec, view, wa_error, Error, WhatsApp};

type PackMessage = wa::message::StickerPackMessage;

/// Before the id of a pack that came as a message: its zip's hash follows,
/// so that nobody's pack takes the place of WhatsApp's or of another's.
const SENT: &str = "sent-";

/// How long a pack of WhatsApp's own is used without asking for it again.
const FRESH: i64 = 24 * 60 * 60;

/// The most a sent pack's zip, and one sticker in it, may hold.
const MAX_ZIP: u64 = 64 << 20;
const MAX_FILE: u64 = 4 << 20;

/// The most stickers one pack is shown with.
const MAX_STICKERS: usize = 120;

/// Whether WhatsApp's server can be asked for it: the id becomes part of an
/// address.
fn is_public(id: &str) -> bool {
    (1..=128).contains(&id.len())
        && !id.starts_with(SENT)
        && id != stickers::FAVORITES.0
        && id != stickers::RECEIVED.0
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

fn sent(message: &wa::Message) -> Option<&PackMessage> {
    message.get_base_message().sticker_pack_message.as_option()
}

/// The id the page opens a sent pack by.
fn id_of(pack: &PackMessage) -> Option<String> {
    use wa::message::sticker_pack_message::StickerPackOrigin;
    let own = pack.sticker_pack_origin == Some(StickerPackOrigin::FIRST_PARTY);
    match pack.sticker_pack_id.as_deref() {
        Some(id) if own && is_public(id) => Some(id.to_owned()),
        _ => pack
            .file_sha256
            .as_deref()
            .filter(|hash| !hash.is_empty())
            .map(|hash| format!("{SENT}{}", hex(hash))),
    }
}

/// The pack a message's sticker is from, or the pack it is, if known.
pub(crate) fn set_of(db: &Db<'_>, message: &wa::Message) -> rusqlite::Result<Option<String>> {
    if let Some(pack) = sent(message) {
        return Ok(id_of(pack));
    }
    let base = message.get_base_message();
    let hash = base
        .sticker_message
        .as_option()
        .and_then(|sticker| sticker.file_sha256.as_deref());
    match hash {
        Some(hash) => Ok(db.pack_of(&hex(hash))?.filter(|pack| !pack.is_empty())),
        None => Ok(None),
    }
}

/// A sent pack in words: its name, who made it, and what was written with it.
pub(crate) fn words(message: &wa::Message) -> Option<String> {
    let pack = message.sticker_pack_message.as_option()?;
    let filled = |text: &Option<String>| {
        text.as_deref()
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
    };
    let mut words = match filled(&pack.name) {
        Some(name) => format!("Sticker pack “{name}”"),
        None => "Sticker pack".to_owned(),
    };
    if let Some(publisher) = filled(&pack.publisher) {
        words.push_str(&format!(" by {publisher}"));
    }
    if let Some(caption) = filled(&pack.caption) {
        words.push('\n');
        words.push_str(&caption);
    }
    Some(words)
}

/// The small picture of a sent pack.
pub(crate) struct Cover<'a>(pub &'a PackMessage);

impl Downloadable for Cover<'_> {
    fn direct_path(&self) -> Option<&str> {
        self.0.thumbnail_direct_path.as_deref()
    }
    fn media_key(&self) -> Option<&[u8]> {
        self.0.media_key.as_deref()
    }
    fn file_enc_sha256(&self) -> Option<&[u8]> {
        self.0.thumbnail_enc_sha256.as_deref()
    }
    fn file_sha256(&self) -> Option<&[u8]> {
        self.0.thumbnail_sha256.as_deref()
    }
    fn file_length(&self) -> Option<u64> {
        None
    }
    fn app_info(&self) -> MediaType {
        MediaType::StickerPackThumbnail
    }
}

/// What a sticker of a sent pack is kept by: the hash in its file's name,
/// or that name where it has none.
fn key_of(file_name: &str) -> Option<String> {
    if file_name.is_empty() || file_name.len() > 100 {
        return None;
    }
    let stem = file_name.split('.').next().unwrap_or_default();
    match base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(stem) {
        Ok(hash) if hash.len() == 32 => Some(hex(&hash)),
        _ => Some(hex(file_name.as_bytes())),
    }
}

fn is_drawn(mime: Option<&str>, lottie: bool) -> bool {
    !lottie && mime.is_none_or(|mime| mime.starts_with("image/"))
}

/// Keeps a pack someone sent, found among the messages (`stickers::gather`).
/// Nothing for one of WhatsApp's own, which its server gives.
pub(crate) fn keep_sent(db: &Db<'_>, message: &wa::Message, at: i64) -> rusqlite::Result<()> {
    let Some(pack) = sent(message) else {
        return Ok(());
    };
    let Some(id) = id_of(pack).filter(|id| id.starts_with(SENT)) else {
        return Ok(());
    };
    let mut held = Vec::new();
    for sticker in pack.stickers.iter().take(MAX_STICKERS) {
        if !is_drawn(sticker.mimetype.as_deref(), sticker.is_lottie == Some(true)) {
            continue;
        }
        let Some(key) = sticker.file_name.as_deref().and_then(key_of) else {
            continue;
        };
        // Without a place of its own on the server: `unpack` writes it.
        let mut alone = wa::message::StickerMessage::default();
        alone.mimetype = Some(mime_of(sticker));
        alone.is_animated = sticker.is_animated;
        db.put_sticker(
            &key,
            0,
            None,
            false,
            &codec::message_to_vec(&message_with(alone)),
        )?;
        held.push((key, sticker.emojis.concat()));
    }
    let mut kept = wa::Message::default();
    let mut pack = pack.clone();
    pack.context_info = Default::default();
    let title = pack.name.clone().unwrap_or_default();
    kept.sticker_pack_message = whatsapp_rust::waproto::protobuf::MessageField::some(pack);
    db.put_pack(
        &id,
        &title,
        at,
        Some(codec::message_to_vec(&kept).as_slice()),
        &held,
    )
}

fn mime_of(sticker: &wa::message::sticker_pack_message::Sticker) -> String {
    sticker
        .mimetype
        .clone()
        .unwrap_or_else(|| "image/webp".to_owned())
}

/// Keeps a pack as WhatsApp's server describes it. Those that move in
/// WhatsApp's own Lottie format are left out: nothing here draws them.
fn keep_fetched(db: &Db<'_>, id: &str, pack: &Fetched, at: i64) -> rusqlite::Result<usize> {
    let mut held = Vec::new();
    for item in pack.stickers.iter().take(MAX_STICKERS) {
        let Some(hash) = item.file_hash.as_deref().filter(|hash| !hash.is_empty()) else {
            continue;
        };
        if !is_drawn(item.mimetype.as_deref(), false) {
            continue;
        }
        let mut sticker = wa::message::StickerMessage::default();
        sticker.url = item.url.clone();
        sticker.direct_path = item.direct_path.clone();
        sticker.media_key = item.media_key.clone();
        sticker.file_sha256 = Some(hash.to_vec());
        sticker.file_enc_sha256 = item.enc_file_hash.clone();
        sticker.file_length = item.file_size;
        sticker.mimetype = item.mimetype.clone().or(Some("image/webp".into()));
        sticker.width = item.width;
        sticker.height = item.height;
        sticker.is_animated = Some(pack.animated != 0);
        let hash = hex(hash);
        db.put_sticker(
            &hash,
            0,
            None,
            false,
            &codec::message_to_vec(&message_with(sticker)),
        )?;
        held.push((hash, item.emojis.concat()));
    }
    let title = pack.name.as_deref().filter(|name| !name.is_empty());
    if !held.is_empty() {
        db.put_pack(id, title.unwrap_or(id), at, None, &held)?;
    }
    Ok(held.len())
}

/// What WhatsApp writes into a sticker's file.
#[derive(Deserialize)]
struct Written {
    #[serde(default, rename = "sticker-pack-id")]
    pack: String,
    #[serde(default, rename = "is-first-party-sticker")]
    own: serde_json::Value,
}

/// The pack of WhatsApp's own a WebP file says it is from: other makers'
/// packs have ids too, which lead nowhere.
fn written_in(webp: &[u8]) -> Option<String> {
    let mut rest = webp.get(12..).filter(|_| webp.starts_with(b"RIFF"))?;
    while let (Some(kind), Some(size)) = (rest.get(..4), rest.get(4..8)) {
        let size = u32::from_le_bytes(size.try_into().ok()?) as usize;
        let end = size.checked_add(8)?;
        if kind == b"EXIF" {
            let data = rest.get(8..end)?;
            let start = data.iter().position(|&byte| byte == b'{')?;
            // Padding may follow the JSON.
            let written: Written = serde_json::Deserializer::from_slice(&data[start..])
                .into_iter()
                .next()?
                .ok()?;
            let own = written.own.as_i64() == Some(1) || written.own.as_bool() == Some(true);
            return Some(written.pack).filter(|id| own && is_public(id));
        }
        // Each part starts at an even place.
        rest = rest.get(end.checked_add(size % 2)?..)?;
    }
    None
}

/// Writes the files of `wanted` (their names in the zip) where they belong.
fn unpack(zip: &[u8], wanted: &HashMap<String, PathBuf>) -> Result<(), String> {
    use std::io::Read;
    let mut archive =
        zip::ZipArchive::new(std::io::Cursor::new(zip)).map_err(|error| error.to_string())?;
    for (name, path) in wanted {
        let Ok(file) = archive.by_name(name) else {
            continue;
        };
        let mut data = Vec::new();
        file.take(MAX_FILE + 1)
            .read_to_end(&mut data)
            .map_err(|error| error.to_string())?;
        if data.len() as u64 > MAX_FILE {
            continue;
        }
        let partial = path.with_extension("part");
        std::fs::write(&partial, &data)
            .and_then(|()| std::fs::rename(&partial, path))
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// A pack, its stickers in its order (none in the list of packs).
pub(crate) struct Pack {
    pub id: String,
    pub title: String,
    /// What it is found by; "" for one only its message leads to.
    pub name: String,
    pub added: bool,
    pub count: usize,
    pub cover: Option<Listed>,
    pub stickers: Vec<Listed>,
}

fn read_pack(db: &Db<'_>, row: PackRow, full: bool) -> rusqlite::Result<Pack> {
    let held = db.pack_stickers(&row.id)?;
    let mut listed = Vec::new();
    for (hash, emoji) in held.iter().take(if full { usize::MAX } else { 1 }) {
        if let Some(body) = db.sticker(hash)? {
            if let Some(mut sticker) = stickers::listed(db, hash, &body)? {
                sticker.emoji.clone_from(emoji);
                listed.push(sticker);
            }
        }
    }
    let public = row.body.is_none();
    Ok(Pack {
        name: if public {
            row.id.clone()
        } else {
            String::new()
        },
        id: row.id,
        title: row.title,
        added: row.added,
        count: held.len(),
        cover: listed.first().cloned(),
        stickers: if full { listed } else { Vec::new() },
    })
}

impl WhatsApp {
    /// The packs added on this device, the newest first.
    pub(crate) fn added_packs(&self) -> Result<Vec<Pack>, Error> {
        self.inner
            .store
            .write(|db| {
                db.added_packs()?
                    .into_iter()
                    .map(|row| read_pack(db, row, false))
                    .collect()
            })
            .map_err(store_error)
    }

    fn stored_pack(&self, id: &str) -> Result<Option<PackRow>, Error> {
        self.inner
            .store
            .write(|db| {
                stickers::gather(db)?;
                db.pack(id)
            })
            .map_err(store_error)
    }

    /// A pack with its stickers, from here or from WhatsApp's server.
    pub(crate) async fn pack(&self, id: &str) -> Result<Pack, Error> {
        let stored = self.stored_pack(id)?;
        let fresh = stored
            .as_ref()
            .is_some_and(|row| row.body.is_some() || row.at > view::now() - FRESH);
        if !fresh {
            match self.fetch_pack(id).await {
                Err(error) if stored.is_none() => return Err(error),
                Err(error) => log::info!("whatsapp: a sticker pack was not renewed: {error}"),
                Ok(()) => {}
            }
        }
        self.inner
            .store
            .write(|db| match db.pack(id)? {
                Some(row) => read_pack(db, row, true).map(Some),
                None => Ok(None),
            })
            .map_err(store_error)?
            .ok_or_else(no_pack)
    }

    /// A pack by its name or its title here, or by its id at WhatsApp's.
    pub(crate) async fn pack_named(&self, name: &str) -> Result<Pack, Error> {
        let known = self
            .inner
            .store
            .write(|db| {
                stickers::gather(db)?;
                db.pack_titled(name)
            })
            .map_err(store_error)?;
        self.pack(known.as_deref().unwrap_or(name)).await
    }

    async fn fetch_pack(&self, id: &str) -> Result<(), Error> {
        if !is_public(id) {
            return Err(no_pack());
        }
        let client = self.ready_client().await?;
        let pack = client
            .fetch_sticker_pack(id, "en")
            .await
            .map_err(wa_error)?;
        let kept = self
            .inner
            .store
            .write(|db| keep_fetched(db, id, &pack, view::now()))
            .map_err(store_error)?;
        if kept == 0 {
            return Err(Error::Unsupported(
                "This pack's stickers are in a format only WhatsApp's own apps can show".into(),
            ));
        }
        Ok(())
    }

    /// Adds a pack to this device's, or takes it off them. A sent one is
    /// fetched at once: its files do not stay on the server.
    pub(crate) async fn set_pack_added(
        &self,
        id: &str,
        added: bool,
        dir: &Path,
    ) -> Result<(), Error> {
        if added {
            let pack = self.pack(id).await?;
            if pack.name.is_empty() {
                self.unpack_sent(id, dir).await?;
            }
        }
        self.inner
            .store
            .write(|db| db.set_pack_added(id, added.then(view::now)))
            .map_err(store_error)
    }

    /// Writes the files of the sent pack `id` that are not here.
    async fn unpack_sent(&self, id: &str, dir: &Path) -> Result<(), Error> {
        // One at a time: the page asks for all its stickers at once.
        let lock = self.inner.download_lock(&dir.join(id));
        let _unpacking = lock.lock().await;
        let body = self
            .inner
            .store
            .read(|db| db.pack(id))
            .map_err(store_error)?
            .and_then(|row| row.body)
            .ok_or_else(no_pack)?;
        let message = codec::message_decode(&body).map_err(wa_error)?;
        let pack = sent(&message).ok_or_else(no_pack)?;
        let mut wanted = HashMap::new();
        for sticker in &pack.stickers {
            let Some(name) = sticker.file_name.clone() else {
                continue;
            };
            let Some(key) = key_of(&name) else {
                continue;
            };
            let path = dir.join(crate::named(&key, &mime_of(sticker)));
            if !path.exists() {
                wanted.insert(name, path);
            }
        }
        if wanted.is_empty() {
            return Ok(());
        }
        if pack.file_length.unwrap_or(0) > MAX_ZIP {
            return Err(Error::Unsupported("This sticker pack is too large".into()));
        }
        let client = self.ready_client().await?;
        let downloading: std::pin::Pin<Box<dyn std::future::Future<Output = _> + Send + '_>> =
            Box::pin(client.download(pack, DownloadLimits::default()));
        let zip = downloading.await.map_err(wa_error)?;
        std::fs::create_dir_all(dir).map_err(|error| crate::io_error(dir, error))?;
        tokio::task::spawn_blocking(move || unpack(&zip, &wanted))
            .await
            .map_err(|error| Error::Io(error.to_string()))?
            .map_err(|error| Error::Io(format!("sticker pack: {error}")))
    }

    /// Writes the file of a sticker that only came in a sent pack to `path`.
    pub(crate) async fn unpack_sticker(
        &self,
        hash: &str,
        dir: &Path,
        path: &Path,
    ) -> Result<(), Error> {
        let id = self
            .inner
            .store
            .read(|db| db.sent_pack_with(hash))
            .map_err(store_error)?
            .ok_or(Error::NoMedia)?;
        self.unpack_sent(&id, dir).await?;
        if path.exists() {
            Ok(())
        } else {
            Err(Error::NoMedia)
        }
    }

    /// Reads a sticker's file once for the pack it is from, and tells the
    /// page, which then opens it from the sticker.
    pub(crate) async fn learn_pack(
        &self,
        chat_id: &str,
        message_id: &str,
        hash: &[u8],
        path: &Path,
    ) {
        let hash = hex(hash);
        let known = self.inner.store.read(|db| db.pack_of(&hash));
        if !matches!(known, Ok(None)) {
            return;
        }
        let Ok(file) = tokio::fs::read(path).await else {
            return;
        };
        let pack = written_in(&file);
        let learnt = self.inner.store.write(|db| {
            db.set_pack_of(&hash, pack.as_deref().unwrap_or(""))?;
            if pack.is_none() || chat_id == stickers::CHAT {
                return Ok(None);
            }
            let (Some(chat), Some(row)) = (db.chat(chat_id)?, db.message(chat_id, message_id)?)
            else {
                return Ok(None);
            };
            view::message(db, &row, chat.kind).map(Some)
        });
        match learnt {
            Ok(Some(message)) => self.inner.emit(Update::Media {
                message: Box::new(message),
            }),
            Ok(None) => {}
            Err(error) => log::warn!("whatsapp: a sticker's pack was not kept: {error}"),
        }
    }
}

fn no_pack() -> Error {
    Error::Unsupported("There is no such sticker pack".into())
}

/// The media of a sent pack: its small picture, drawn as a sticker is.
pub(crate) fn media(message: &wa::Message) -> Option<crate::model::Media> {
    let pack = message.sticker_pack_message.as_option()?;
    pack.thumbnail_direct_path.as_ref()?;
    Some(crate::model::Media {
        kind: crate::model::MediaKind::Sticker,
        mime: "image/jpeg".into(),
        size: 0,
        width: pack.thumbnail_width.unwrap_or(252),
        height: pack.thumbnail_height.unwrap_or(252),
        duration: 0,
        name: String::new(),
        thumbnail: None,
        waveform: Vec::new(),
        view_once: false,
        set: id_of(pack),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{content, store::Store};
    use whatsapp_rust::wacore::sticker_pack::{
        create_sticker_pack_zip, parse_sticker_pack_response, StickerInput,
    };
    use whatsapp_rust::waproto::protobuf::MessageField;

    /// A WebP file whose EXIF part says this.
    fn webp(exif: &str) -> Vec<u8> {
        let mut data = b"II*\0\x01\0\0\0".to_vec();
        data.extend_from_slice(exif.as_bytes());
        let mut file = b"RIFF\0\0\0\0WEBPVP8 \x03\0\0\0abc\0EXIF".to_vec();
        file.extend_from_slice(&u32::try_from(data.len()).unwrap().to_le_bytes());
        file.extend_from_slice(&data);
        file
    }

    #[test]
    fn a_stickers_file_says_which_of_whatsapps_packs_it_is_from() {
        let own = r#"{"sticker-pack-id":"Cats_1","is-first-party-sticker":1,"emojis":["😺"]}"#;
        assert_eq!(written_in(&webp(own)).as_deref(), Some("Cats_1"));
        for other in [
            r#"{"sticker-pack-id":"Cats_1"}"#,
            r#"{"sticker-pack-id":"a/../b","is-first-party-sticker":1}"#,
            r#"{"sticker-pack-id":"received","is-first-party-sticker":1}"#,
            "no JSON",
        ] {
            assert_eq!(written_in(&webp(other)), None, "{other}");
        }
        assert_eq!(written_in(b"RIFF"), None);
        let mut cut = webp(own);
        cut.truncate(60);
        assert_eq!(written_in(&cut), None);
    }

    #[test]
    fn a_sent_pack_is_kept_and_its_files_unpacked() {
        let (first, second) = (webp("one"), webp("two"));
        let made = create_sticker_pack_zip(
            "cats",
            &[
                StickerInput::new(&first).with_emojis(vec!["😺".into()]),
                StickerInput::new(&second),
            ],
            &first,
        )
        .unwrap();
        let mut pack = PackMessage::default();
        pack.sticker_pack_id = Some("favorites".into());
        pack.name = Some("Cats".into());
        pack.publisher = Some("Sam".into());
        pack.file_sha256 = Some(vec![7; 32]);
        pack.stickers = made.stickers.clone();
        // One nothing here draws.
        let mut lottie = made.stickers[0].clone();
        lottie.is_lottie = Some(true);
        pack.stickers.push(lottie);
        let mut message = wa::Message::default();
        message.sticker_pack_message = MessageField::some(pack);
        assert_eq!(content::text_of(&message), "Sticker pack “Cats” by Sam");

        let store = Store::memory();
        let id = format!("{SENT}{}", "07".repeat(32));
        let held = store
            .write(|db| {
                keep_sent(db, &message, 5)?;
                assert_eq!(set_of(db, &message)?, Some(id.clone()));
                assert_eq!(db.pack_titled("Cats")?, Some(id.clone()));
                assert!(db.added_packs()?.is_empty());
                let read = read_pack(db, db.pack(&id)?.unwrap(), true)?;
                assert_eq!((read.count, read.stickers.len()), (2, 2));
                assert_eq!(read.stickers[0].emoji, "😺");
                assert!(read.name.is_empty() && !read.added);
                // Among the packs once it is added, and still so when it is
                // sent again.
                db.set_pack_added(&id, Some(9))?;
                keep_sent(db, &message, 6)?;
                assert_eq!(db.added_packs()?.len(), 1);
                db.set_pack_added(&id, None)?;
                assert!(db.added_packs()?.is_empty());
                db.pack_stickers(&id)
            })
            .unwrap();
        // They are of no list of the account's own.
        store
            .read(|db| {
                assert!(db.stickers(false, 9)?.is_empty());
                assert_eq!(db.sent_pack_with(&held[0].0)?, Some(id.clone()));
                Ok(())
            })
            .unwrap();

        let dir = std::env::temp_dir().join(format!("whatsapp-pack-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let wanted = made
            .stickers
            .iter()
            .zip(&held)
            .map(|(sticker, (hash, _))| {
                (
                    sticker.file_name.clone().unwrap(),
                    dir.join(crate::named(hash, "image/webp")),
                )
            })
            .collect();
        unpack(&made.zip_bytes, &wanted).unwrap();
        let file = std::fs::read(dir.join(format!("{}.webp", held[1].0))).unwrap();
        assert_eq!(file, second);
        assert!(unpack(b"not a zip", &wanted).is_err());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_pack_of_whatsapps_own_is_known_by_its_stickers() {
        let hash = base64::engine::general_purpose::STANDARD.encode([3u8; 32]);
        let pack = parse_sticker_pack_response(
            format!(
                r#"[{{"sticker-pack-id":"Cats_1","name":"Cats","stickers":[
                    {{"file-hash":"{hash}","direct-path":"/a","mimetype":"image/webp","emojis":["😺"]}},
                    {{"file-hash":"{hash}","mimetype":"application/was"}}]}}]"#
            )
            .as_bytes(),
        )
        .unwrap();
        Store::memory()
            .write(|db| {
                assert_eq!(keep_fetched(db, "Cats_1", &pack, 5)?, 1);
                let row = db.pack("Cats_1")?.unwrap();
                assert_eq!((row.title.as_str(), row.added), ("Cats", false));
                assert_eq!(db.sent_pack_with(&"03".repeat(32))?, None);
                let mut sticker = wa::message::StickerMessage::default();
                sticker.file_sha256 = Some(vec![3; 32]);
                assert_eq!(
                    set_of(db, &message_with(sticker.clone()))?.as_deref(),
                    Some("Cats_1")
                );
                sticker.file_sha256 = Some(vec![4; 32]);
                assert_eq!(set_of(db, &message_with(sticker))?, None);
                Ok(())
            })
            .unwrap();
    }
}
