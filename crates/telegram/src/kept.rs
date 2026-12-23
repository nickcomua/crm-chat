//! Our own copy of self-destructing ("secret") media.
//!
//! Telegram destroys a secret photo or video once its timer runs out. This
//! client keeps it: the first time it sees secret media it downloads the file
//! and saves it, with the message, under the account's `kept/` directory
//! (on disk for the desktop shell, in the Origin Private File System for the
//! browser). History
//! then shows the saved copy, marked `destroyed` once Telegram has removed
//! it. Kept files are addressed by a negative file id, which never collides
//! with TDLib's positive ones.

use std::path::{Path, PathBuf};

use tdlib_rs::{enums, functions};

use super::{message_from_td, public_error, Message};
use crate::media;
use crate::rt::blocking;

fn directory(root: &Path, account: &str) -> PathBuf {
    root.join(account).join("kept")
}

fn record_path(root: &Path, account: &str, chat_id: i64, message_id: i64) -> PathBuf {
    directory(root, account).join(format!("{chat_id}_{message_id}.json"))
}

pub(crate) fn file_path(root: &Path, account: &str, file_id: i32) -> PathBuf {
    directory(root, account).join(format!("file_{}.bin", file_id.unsigned_abs()))
}

/// A kept file's path in an account's own directory. Deleted messages'
/// files are kept here too (`history.rs`), under their own negative ids.
pub(crate) fn kept_path(account_dir: &Path, file_id: i32) -> PathBuf {
    account_dir
        .join("kept")
        .join(format!("file_{}.bin", file_id.unsigned_abs()))
}

/// A stable negative id for a kept file (FNV-1a of chat and message id).
pub fn kept_file_id(chat_id: i64, message_id: i64) -> i32 {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in chat_id
        .to_le_bytes()
        .into_iter()
        .chain(message_id.to_le_bytes())
    {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    // 1..=i32::MAX, negated.
    -i32::try_from(hash % 0x7fff_ffff).unwrap_or(0) - 1
}

// File access goes through `blocking`: in the browser the account directory
// is the Origin Private File System, which may only be touched on a stack
// that can suspend.

/// A saved message, if this client kept one.
pub async fn read(root: &Path, account: &str, chat_id: i64, message_id: i64) -> Option<Message> {
    let path = record_path(root, account, chat_id, message_id);
    let text = blocking(move || std::fs::read_to_string(path).ok()).await?;
    serde_json::from_str(&text).ok()
}

/// Every message kept for a chat, oldest first.
pub async fn all(root: &Path, account: &str, chat_id: i64) -> Vec<Message> {
    let prefix = format!("{chat_id}_");
    let dir = directory(root, account);
    let texts = blocking(move || {
        std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| name.starts_with(&prefix) && name.ends_with(".json"))
            .filter_map(|name| std::fs::read_to_string(dir.join(name)).ok())
            .collect::<Vec<_>>()
    })
    .await;
    let mut kept = texts
        .iter()
        .filter_map(|text| serde_json::from_str::<Message>(text).ok())
        .collect::<Vec<_>>();
    kept.sort_by_key(|message| message.id.parse::<i64>().unwrap_or(0));
    kept
}

/// A kept file's bytes, up to the page's limit (`media::MAX_FILE_BYTES`;
/// a bigger one, such as a downloaded link's video, plays from its path).
pub async fn bytes(root: &Path, account: &str, file_id: i32) -> Result<Vec<u8>, String> {
    let path = file_path(root, account, file_id);
    blocking(move || {
        let size = std::fs::metadata(&path)
            .map_err(|_| "FILE_NOT_DOWNLOADED")?
            .len();
        if size > media::MAX_FILE_BYTES as u64 {
            return Err("FILE_TOO_LARGE");
        }
        std::fs::read(path).map_err(|_| "FILE_NOT_DOWNLOADED")
    })
    .await
    .map_err(str::to_owned)
}

/// Saves a secret message and its file, once. Returns the kept message, or
/// None when the message has no secret media to keep.
pub async fn keep(
    root: &Path,
    account: &str,
    chat_id: i64,
    message_id: i64,
    client_id: i32,
) -> Result<Option<Message>, String> {
    if let Some(kept) = read(root, account, chat_id, message_id).await {
        return Ok(Some(kept));
    }
    let enums::Message::Message(message) = functions::get_message(chat_id, message_id, client_id)
        .await
        .map_err(public_error)?;
    let mut message = message_from_td(message);
    let Some(media) = message.media.as_mut().filter(|media| media.secret) else {
        return Ok(None);
    };
    let bytes = media::download(media.file_id, client_id).await?;
    let kept_id = kept_file_id(chat_id, message_id);
    media.file_id = kept_id;
    media.thumb_file_id = None;
    media.kept = true;
    let json =
        serde_json::to_string(&message).map_err(|_| "could not save the media".to_owned())?;
    let (dir, file, record) = (
        directory(root, account),
        file_path(root, account, kept_id),
        record_path(root, account, chat_id, message_id),
    );
    let account = root.join(account);
    // The file first, then the record that points at it.
    blocking(move || -> std::io::Result<()> {
        crm_chat_network::whole::make_inside(&account, &dir)?;
        std::fs::write(file, bytes)?;
        std::fs::write(record, json)
    })
    .await
    .map_err(|_| "could not save the media".to_owned())?;
    Ok(Some(message))
}

/// Puts kept copies into a page of history (oldest first): a message whose
/// secret media is still in Telegram shows the kept file with Telegram's
/// timer; one Telegram destroyed (expired, or deleted) shows the kept copy
/// marked destroyed. `newest` says the page is the chat's newest, so kept
/// messages after its last one belong to it too.
pub fn merge(page: Vec<Message>, kept: Vec<Message>, newest: bool) -> Vec<Message> {
    if kept.is_empty() {
        return page;
    }
    let id = |message: &Message| message.id.parse::<i64>().unwrap_or(0);
    let low = page.first().map(id);
    let high = page.last().map(id);
    let in_page = |message_id: i64| match (low, high) {
        (Some(low), Some(high)) => message_id >= low && (newest || message_id <= high),
        // An empty page is the chat's start (or an empty chat).
        _ => newest,
    };
    let mut merged = Vec::with_capacity(page.len());
    for message in page {
        match kept.iter().find(|saved| saved.id == message.id) {
            Some(saved) => {
                let mut saved = saved.clone();
                let live = message.media.as_ref().filter(|media| media.secret);
                if let Some(media) = saved.media.as_mut() {
                    match live {
                        // Still in Telegram: keep its timer.
                        Some(live) => media.destruct = live.destruct.clone(),
                        // Telegram replaced it with "Photo has expired".
                        None => media.destroyed = true,
                    }
                }
                merged.push(saved);
            }
            None => merged.push(message),
        }
    }
    for saved in kept {
        if in_page(id(&saved)) && !merged.iter().any(|message| message.id == saved.id) {
            let mut saved = saved;
            if let Some(media) = saved.media.as_mut() {
                media.destroyed = true;
            }
            merged.push(saved);
        }
    }
    merged.sort_by_key(id);
    merged
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::{Media, MediaKind};

    fn message(id: i64, secret: bool) -> Message {
        Message {
            id: id.to_string(),
            text: String::new(),
            outgoing: false,
            date: 0,
            sending: None,
            media: secret.then(|| Media {
                kind: MediaKind::Photo,
                file_id: 1,
                thumb_file_id: None,
                mini: None,
                width: 0,
                height: 0,
                duration: 0,
                name: String::new(),
                mime: "image/jpeg".into(),
                size: 0,
                caption: String::new(),
                secret: true,
                spoiler: false,
                destruct: None,
                kept: false,
                destroyed: false,
                waveform: Vec::new(),
                set_id: None,
                listened: false,
            }),
            ..Message::default()
        }
    }

    fn kept(id: i64) -> Message {
        let mut saved = message(id, true);
        if let Some(media) = saved.media.as_mut() {
            media.kept = true;
            media.file_id = kept_file_id(7, id);
        }
        saved
    }

    #[test]
    fn kept_file_ids_are_negative_and_stable() {
        let id = kept_file_id(7, 42);
        assert!(id < 0);
        assert_eq!(id, kept_file_id(7, 42));
        assert_ne!(id, kept_file_id(7, 43));
    }

    #[test]
    fn a_destroyed_secret_photo_stays_in_history() {
        // Message 2 expired in Telegram (no media now); 3 was deleted.
        let page = vec![message(1, false), message(2, false), message(4, false)];
        let merged = merge(page, vec![kept(2), kept(3)], true);
        let ids: Vec<_> = merged.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["1", "2", "3", "4"]);
        for kept in &merged[1..3] {
            let media = kept.media.as_ref().expect("kept media");
            assert!(media.kept && media.destroyed);
        }
    }

    #[test]
    fn a_live_secret_photo_shows_the_kept_file_and_is_not_destroyed() {
        let merged = merge(vec![message(5, true)], vec![kept(5)], true);
        let media = merged[0].media.as_ref().expect("media");
        assert!(media.kept && !media.destroyed);
        assert_eq!(media.file_id, kept_file_id(7, 5));
    }

    #[test]
    fn kept_messages_outside_an_older_page_wait_for_their_own_page() {
        let merged = merge(
            vec![message(10, false), message(20, false)],
            vec![kept(30)],
            false,
        );
        assert_eq!(merged.len(), 2);
    }

    #[test]
    fn kept_records_round_trip_through_json() {
        let saved = kept(9);
        let json = serde_json::to_string(&saved).expect("json");
        assert_eq!(
            serde_json::from_str::<Message>(&json).expect("message"),
            saved
        );
    }
}
