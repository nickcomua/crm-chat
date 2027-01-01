//! Uploads this client has handed to TDLib and not yet seen sent.
//!
//! Each staged upload's directory holds an `outbox.json` naming the message
//! TDLib sends it in. TDLib keeps a pending message across a restart (a page
//! reload) and resumes its upload. Should TDLib fail it instead, the staged
//! file is still here: the client sends it again in a new message and deletes
//! the failed one, so the upload is not lost. Once Telegram has the message,
//! its directory is removed (at once from a live update, or on the next
//! start).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tdlib_rs::{enums, functions};

use crate::media::{self, Staged, UPLOADS};
use crate::rt::blocking;

const RECORD: &str = "outbox.json";
// Sending one upload again more often than this means it will not work.
const MAX_RETRIES: u32 = 3;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub chat_id: i64,
    pub message_id: i64,
    pub staged: Staged,
    #[serde(default)]
    pub retries: u32,
    /// Messages this upload went out in before: TDLib may still fail one of
    /// them (under a new id), which then is not news for the page.
    #[serde(default)]
    pub replaced: Vec<i64>,
}

/// Notes the message a staged upload went out in.
pub async fn record(entry: Entry) {
    let path = entry.staged.dir.join(RECORD);
    if let Ok(json) = serde_json::to_string(&entry) {
        let _ = blocking(move || std::fs::write(path, json)).await;
    }
}

/// A staged picture that is only a part of its message (a poll's): TDLib
/// uploads it, and nothing sends it again by itself.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Picture {
    chat_id: i64,
    message_id: i64,
}

const PICTURE: &str = "picture.json";

/// Notes the message these staged pictures went out in.
pub async fn record_pictures(chat_id: i64, message_id: i64, dirs: Vec<PathBuf>) {
    let Ok(json) = serde_json::to_string(&Picture {
        chat_id,
        message_id,
    }) else {
        return;
    };
    let _ = blocking(move || {
        for dir in dirs {
            let _ = std::fs::write(dir.join(PICTURE), &json);
        }
    })
    .await;
}

async fn pictures(account: &Path) -> Vec<(PathBuf, Picture)> {
    let uploads = account.join(UPLOADS);
    blocking(move || {
        std::fs::read_dir(&uploads)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let text = std::fs::read_to_string(entry.path().join(PICTURE)).ok()?;
                Some((entry.path(), serde_json::from_str(&text).ok()?))
            })
            .collect()
    })
    .await
}

/// Removes the staged pictures of a message Telegram has.
pub async fn forget_pictures(account: &Path, message_id: i64) {
    for (dir, picture) in pictures(account).await {
        if picture.message_id == message_id {
            forget(dir).await;
        }
    }
}

/// The outbox entry for a message, if this client staged its upload.
pub async fn find(account: &Path, message_id: i64) -> Option<Entry> {
    all(account)
        .await
        .into_iter()
        .find(|entry| entry.message_id == message_id)
}

/// Removes a staged upload Telegram has.
pub async fn forget(dir: PathBuf) {
    // Only ever a directory under an account's uploads.
    if dir.parent().and_then(Path::file_name) == Some(std::ffi::OsStr::new(UPLOADS)) {
        let _ = blocking(move || std::fs::remove_dir_all(dir)).await;
    }
}

/// Sends a failed upload again from its staged file, in a new message, and
/// deletes the failed one. The new message, or None when it cannot be sent
/// again (the file is gone, or it failed too often).
pub async fn retry(entry: Entry, failed_id: i64, client_id: i32) -> Option<crate::Message> {
    if entry.retries >= MAX_RETRIES {
        return None;
    }
    crate::diag!(
        "send {} failed; sending its file again (try {})",
        entry.message_id,
        entry.retries + 2
    );
    // The file at a new path: TDLib knows files by path, and at the old
    // one it still holds the half-finished upload it gave up on, which it
    // would try to continue (and stall) instead of starting over.
    let old_dir = entry.staged.dir.clone();
    let new_dir = old_dir.with_file_name(format!(
        "{}-{}",
        old_dir.file_name()?.to_string_lossy(),
        entry.retries + 1
    ));
    let names = [entry.staged.file.clone(), "thumbnail.jpg".to_owned()];
    let (from, to) = (old_dir.clone(), new_dir.clone());
    // Moved, not copied: the file keeps its bytes as written, and the old
    // directory is left with only its record.
    let copied = blocking(move || -> std::io::Result<()> {
        // Beside the old one, which must be there.
        std::fs::create_dir(&to)?;
        std::fs::rename(from.join(&names[0]), to.join(&names[0]))?;
        if from.join(&names[1]).is_file() {
            std::fs::rename(from.join(&names[1]), to.join(&names[1]))?;
        }
        Ok(())
    })
    .await;
    if copied.is_err() {
        return None;
    }
    let staged = Staged {
        dir: new_dir,
        ..entry.staged
    };
    let enums::Message::Message(sent) = functions::send_message(
        entry.chat_id,
        None,
        None,
        None,
        media::content(&staged, client_id).await,
        client_id,
    )
    .await
    .ok()?;
    let _ = functions::delete_messages(entry.chat_id, vec![failed_id], true, client_id).await;
    let mut replaced = entry.replaced;
    replaced.push(entry.message_id);
    replaced.push(failed_id);
    record(Entry {
        chat_id: entry.chat_id,
        message_id: sent.id,
        staged,
        retries: entry.retries + 1,
        replaced,
    })
    .await;
    forget(old_dir).await;
    Some(crate::message_from_td(sent))
}

/// Every outbox entry of an account.
async fn all(account: &Path) -> Vec<Entry> {
    let uploads = account.join(UPLOADS);
    let texts = blocking(move || {
        std::fs::read_dir(&uploads)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .filter_map(|entry| std::fs::read_to_string(entry.path().join(RECORD)).ok())
            .collect::<Vec<_>>()
    })
    .await;
    texts
        .iter()
        .filter_map(|text| serde_json::from_str::<Entry>(text).ok())
        .collect()
}

/// After a restart: sends again every staged upload whose message Telegram
/// does not have, and removes the ones it has.
pub async fn recover(account: &Path, client_id: i32) {
    for (dir, picture) in pictures(account).await {
        // Sent under a new id, or given up: only a message still on its way
        // needs its pictures.
        let waits = matches!(
            functions::get_message(picture.chat_id, picture.message_id, client_id).await,
            Ok(enums::Message::Message(message)) if message.sending_state.is_some()
        );
        if !waits {
            forget(dir).await;
        }
    }
    for entry in all(account).await {
        match functions::get_message(entry.chat_id, entry.message_id, client_id).await {
            Ok(enums::Message::Message(message)) => match message.sending_state {
                None => forget(entry.staged.dir).await,
                // TDLib resumes the upload where it stopped; a failure
                // later comes as a live update and is handled there.
                Some(enums::MessageSendingState::Pending(_)) => {}
                Some(enums::MessageSendingState::Failed(_)) => {
                    let failed = entry.message_id;
                    let _ = retry(entry, failed, client_id).await;
                }
            },
            // Not found under this id. Either TDLib failed it while starting,
            // under a new id and before the account took live updates (that
            // failure is never seen), or TDLib has not loaded the pending
            // message yet and will resume it. Only a failed copy, found by
            // its file at the staged path, says which: without one the file
            // stays where TDLib expects it.
            Err(_) => {
                let copies = failed_copies(&entry, client_id).await;
                if copies.is_empty() {
                    continue;
                }
                let (chat_id, failed) = (entry.chat_id, entry.message_id);
                if retry(entry, failed, client_id).await.is_some() {
                    let _ = functions::delete_messages(chat_id, copies, true, client_id).await;
                }
            }
        }
    }
}

/// Failed messages in the entry's chat that carry its staged file.
async fn failed_copies(entry: &Entry, client_id: i32) -> Vec<i64> {
    let Some(dir) = entry.staged.dir.file_name() else {
        return Vec::new();
    };
    let tail = format!("{}/{}", dir.to_string_lossy(), entry.staged.file);
    let Ok(enums::Messages::Messages(page)) =
        functions::get_chat_history(entry.chat_id, 0, 0, 50, true, client_id).await
    else {
        return Vec::new();
    };
    let mut copies = Vec::new();
    for message in page.messages.into_iter().flatten() {
        if !matches!(
            message.sending_state,
            Some(enums::MessageSendingState::Failed(_))
        ) {
            continue;
        }
        let Some(media) = media::media_from_content(&message.content) else {
            continue;
        };
        if let Ok(enums::File::File(file)) = functions::get_file(media.file_id, client_id).await {
            if file.local.path.ends_with(&tail) {
                copies.push(message.id);
            }
        }
    }
    copies
}

/// The entry that already replaced message `message_id`, if any.
pub async fn replacing(account: &Path, message_id: i64) -> Option<Entry> {
    all(account)
        .await
        .into_iter()
        .find(|entry| entry.replaced.contains(&message_id))
}

/// Deletes a message quietly (a failed copy of an upload already resent).
pub async fn drop_message(chat_id: i64, message_id: i64, client_id: i32) {
    let _ = functions::delete_messages(chat_id, vec![message_id], true, client_id).await;
}
