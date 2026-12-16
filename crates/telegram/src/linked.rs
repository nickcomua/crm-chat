//! Media this client downloaded from a link in a message (a TikTok,
//! Instagram or YouTube link's play or download button; the downloader is
//! `crates/linkmedia`, in the desktop and Android shells).
//!
//! Kept with the message: a record `linked/{chat}_{message}.json` in the
//! account's directory (the `LinkMedia`), and its files beside kept
//! secret media (`kept.rs`) under negative file ids, so `file` and
//! `file_path` serve them like any message's file. History pages carry
//! the record as `Message::link_media`.

use std::path::{Path, PathBuf};

use crate::kept::kept_path;
use crate::rt::blocking;
use crm_chat_core::{LinkMedia, Message};

/// A message whose link media the shell downloads (`Client::link_target`).
#[derive(Debug, Clone)]
pub struct Target {
    pub account_dir: PathBuf,
    pub chat: i64,
    pub message: i64,
}

impl Target {
    /// The `index`th file's negative id and where it goes.
    pub fn file(&self, index: usize) -> (i32, PathBuf) {
        (
            file_id(self.chat, self.message, index),
            file_path(&self.account_dir, self.chat, self.message, index),
        )
    }

    /// A scratch directory for the downloads in progress.
    pub fn staging(&self) -> PathBuf {
        directory(&self.account_dir).join(format!("{}_{}.part", self.chat, self.message))
    }

    /// Downloaded media already kept for this message.
    pub async fn kept(&self) -> Option<LinkMedia> {
        read(&self.account_dir, self.chat, self.message).await
    }
}

fn directory(account_dir: &Path) -> PathBuf {
    account_dir.join("linked")
}

fn record_path(account_dir: &Path, chat_id: i64, message_id: i64) -> PathBuf {
    directory(account_dir).join(format!("{chat_id}_{message_id}.json"))
}

/// A stable negative id for a link's `index`th file (FNV-1a over chat,
/// message and index, apart from `kept_file_id`'s by a leading tag).
pub fn file_id(chat_id: i64, message_id: i64, index: usize) -> i32 {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in b"link"
        .iter()
        .copied()
        .chain(chat_id.to_le_bytes())
        .chain(message_id.to_le_bytes())
        .chain((index as u64).to_le_bytes())
    {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    -i32::try_from(hash % 0x7fff_ffff).unwrap_or(0) - 1
}

/// Where a link's `index`th file goes: with the kept files.
pub fn file_path(account_dir: &Path, chat_id: i64, message_id: i64, index: usize) -> PathBuf {
    kept_path(account_dir, file_id(chat_id, message_id, index))
}

/// Saves a message's downloaded link media, once its files are in place.
pub async fn save(
    account_dir: &Path,
    chat_id: i64,
    message_id: i64,
    media: &LinkMedia,
) -> Result<(), String> {
    let json = serde_json::to_string(media).map_err(|_| "could not save the media".to_owned())?;
    let (dir, record) = (
        directory(account_dir),
        record_path(account_dir, chat_id, message_id),
    );
    blocking(move || -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        std::fs::write(record, json)
    })
    .await
    .map_err(|_| "could not save the media".to_owned())
}

/// A message's downloaded link media, if there is any.
pub async fn read(account_dir: &Path, chat_id: i64, message_id: i64) -> Option<LinkMedia> {
    let path = record_path(account_dir, chat_id, message_id);
    let text = blocking(move || std::fs::read_to_string(path).ok()).await?;
    serde_json::from_str(&text).ok()
}

/// Every downloaded link media of a chat, by message id.
pub async fn all(account_dir: &Path, chat_id: i64) -> Vec<(i64, LinkMedia)> {
    let prefix = format!("{chat_id}_");
    let dir = directory(account_dir);
    let found = blocking(move || {
        std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter_map(|name| {
                let id = name.strip_prefix(&prefix)?.strip_suffix(".json")?;
                let id = id.parse::<i64>().ok()?;
                Some((id, std::fs::read_to_string(dir.join(&name)).ok()?))
            })
            .collect::<Vec<_>>()
    })
    .await;
    found
        .into_iter()
        .filter_map(|(id, text)| Some((id, serde_json::from_str(&text).ok()?)))
        .collect()
}

/// Puts a chat's downloaded link media on its messages in a page.
pub fn attach(page: &mut [Message], saved: &[(i64, LinkMedia)]) {
    if saved.is_empty() {
        return;
    }
    for message in page {
        let Ok(id) = message.id.parse::<i64>() else {
            continue;
        };
        if let Some((_, media)) = saved.iter().find(|(saved, _)| *saved == id) {
            message.link_media = Some(media.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_ids_are_negative_distinct_and_apart_from_kept_ones() {
        let ids: Vec<i32> = (0..8).map(|index| file_id(-100, 1 << 20, index)).collect();
        assert!(ids.iter().all(|id| *id < 0));
        let mut unique = ids.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), ids.len());
        assert_ne!(
            file_id(-100, 1 << 20, 0),
            crate::kept::kept_file_id(-100, 1 << 20)
        );
        assert_eq!(file_id(-100, 1 << 20, 3), ids[3]);
    }

    #[test]
    fn saved_media_goes_on_its_message() {
        let mut page = vec![
            Message {
                id: "1048576".into(),
                ..Message::default()
            },
            Message {
                id: "2097152".into(),
                ..Message::default()
            },
        ];
        let media = LinkMedia {
            url: "https://www.tiktok.com/@a/video/1".into(),
            site: "tiktok".into(),
            ..LinkMedia::default()
        };
        attach(&mut page, &[(2_097_152, media.clone())]);
        assert_eq!(page[0].link_media, None);
        assert_eq!(page[1].link_media, Some(media));
    }
}
