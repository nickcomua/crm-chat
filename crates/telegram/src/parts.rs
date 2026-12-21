//! Files the page streams to the client in pieces before it sends them.
//!
//! A picked file reaches the client one piece at a time
//! (`telegram_upload_part`, 2 MiB of base64 each from the page), so neither
//! the page nor any one command holds the whole file: in the Android app a
//! 96 MB file sent in one command killed the WebView's renderer, and the app
//! with it. The pieces are written in order to a part file in the account's
//! `crm-chat-parts`. Sending moves the part into the upload's own directory
//! (`media::stage`), which the outbox removes once Telegram has the file. A
//! part is removed when the page gives it up (`telegram_upload_abort`), when
//! a send that names it fails, and, for parts a closed or reloaded page left
//! half written, when the client restores its accounts at start.

use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::media::{base64_decode, MAX_UPLOAD_BYTES};
use crate::rt::blocking;
use crate::{valid_account_id, Client};

/// The directory, inside an account's, where parts are written.
pub const PARTS: &str = "crm-chat-parts";

/// The most one piece may carry, decoded. The page sends 2 MiB.
pub const MAX_PIECE_BYTES: usize = 8 * 1024 * 1024;

// A part the page cannot use: unknown, out of order, or not a part's name.
const INVALID: &str = "FILE_INVALID";

fn directory(account: &Path) -> PathBuf {
    account.join(PARTS)
}

/// A new part's name: the time and a counter, unique for this client.
fn fresh_name() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    format!("{nanos}-{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

/// Part `name` of an account, if `name` is one `fresh_name` could make:
/// digits and dashes, so the page cannot name any other file.
pub fn path(account: &Path, name: &str) -> Option<PathBuf> {
    let valid = !name.is_empty()
        && name.len() <= 48
        && name
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b'-');
    valid.then(|| directory(account).join(name))
}

/// Writes one piece at `offset` of part `name`, or starts a new part when
/// `name` is None (at offset 0). Pieces come in order: a piece at any other
/// offset than the part's length fails, and the part is removed. Returns the
/// part's name.
pub async fn append(
    account: &Path,
    name: Option<&str>,
    offset: u64,
    bytes: Vec<u8>,
) -> Result<String, String> {
    let (name, fresh) = match name {
        Some(name) => (name.to_owned(), false),
        None if offset == 0 => (fresh_name(), true),
        None => return Err(INVALID.into()),
    };
    let file = path(account, &name).ok_or(INVALID)?;
    let end = u64::try_from(bytes.len())
        .ok()
        .and_then(|length| offset.checked_add(length));
    if bytes.len() > MAX_PIECE_BYTES || end.is_none_or(|end| end > MAX_UPLOAD_BYTES) {
        remove(account, &name).await;
        return Err("FILE_TOO_LARGE".into());
    }
    let written = blocking(move || -> std::io::Result<bool> {
        let mut part = if fresh {
            if let Some(parent) = file.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&file)?
        } else {
            std::fs::OpenOptions::new().write(true).open(&file)?
        };
        if part.metadata()?.len() != offset {
            return Ok(false);
        }
        part.seek(SeekFrom::Start(offset))?;
        part.write_all(&bytes)?;
        Ok(true)
    })
    .await;
    if matches!(written, Ok(true)) {
        Ok(name)
    } else {
        remove(account, &name).await;
        Err(INVALID.into())
    }
}

/// A copy of a file on this device as a new part: what is sent again from
/// another chat (crates/share).
pub async fn copy(account: &Path, from: PathBuf) -> Result<String, String> {
    let name = fresh_name();
    let file = path(account, &name).ok_or(INVALID)?;
    let copied = blocking(move || -> std::io::Result<bool> {
        if std::fs::metadata(&from)?.len() > MAX_UPLOAD_BYTES {
            return Ok(false);
        }
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(&from, &file)?;
        Ok(true)
    })
    .await;
    match copied {
        Ok(true) => Ok(name),
        Ok(false) => Err("FILE_TOO_LARGE".into()),
        Err(_) => {
            remove(account, &name).await;
            Err(INVALID.into())
        }
    }
}

/// Moves a part to `to`, the upload's own file, and returns its size. An
/// empty part is not moved: there is nothing to send. Runs inside a
/// [`blocking`] task (see `media::stage`).
pub fn move_to(part: &Path, to: &Path) -> std::io::Result<u64> {
    let size = std::fs::metadata(part)?.len();
    if size == 0 {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    std::fs::rename(part, to)?;
    Ok(size)
}

/// Removes part `name`, if there is one.
pub async fn remove(account: &Path, name: &str) {
    if let Some(file) = path(account, name) {
        let _ = blocking(move || std::fs::remove_file(file)).await;
    }
}

/// Removes every part of an account. At start no page is writing one, so
/// any part there was left half written.
pub async fn clear(account: &Path) {
    let parts = directory(account);
    let _ = blocking(move || std::fs::remove_dir_all(parts)).await;
}

impl Client {
    /// Writes one piece of a file the page streams before sending it:
    /// `data` is base64, at `offset` of part `part`, or the first piece of a
    /// new part when `part` is None. Returns the part's name, which the
    /// page then names in its `Upload`.
    pub async fn upload_part(
        &self,
        id: &str,
        part: Option<&str>,
        offset: u64,
        data: &str,
    ) -> Result<String, String> {
        self.ready_client(id)?;
        let bytes = base64_decode(data).ok_or(INVALID)?;
        append(&self.root.join(id), part, offset, bytes).await
    }

    /// A file on this device as a part.
    pub async fn upload_copy(&self, id: &str, path: &Path) -> Result<String, String> {
        self.ready_client(id)?;
        copy(&self.root.join(id), path.to_owned()).await
    }

    /// Removes a part the page gave up on (it could not read the file, or
    /// a piece failed).
    pub async fn upload_abort(&self, id: &str, part: &str) -> Result<(), String> {
        valid_account_id(id)?;
        remove(&self.root.join(id), part).await;
        Ok(())
    }

    /// Removes the parts a failed send named. Staging moves a part, so
    /// only those it had not reached are still there.
    pub(crate) async fn drop_parts(&self, id: &str, parts: &[String]) {
        if valid_account_id(id).is_err() {
            return;
        }
        for part in parts {
            remove(&self.root.join(id), part).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh account directory under the system's temporary one.
    fn account(test: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "crm-chat-parts-{test}-{}-{}",
            std::process::id(),
            fresh_name()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[tokio::test]
    async fn pieces_are_written_in_order() {
        let account = account("order");
        let name = append(&account, None, 0, b"hello ".to_vec())
            .await
            .expect("first piece");
        assert_eq!(
            append(&account, Some(&name), 6, b"world".to_vec()).await,
            Ok(name.clone())
        );
        let file = path(&account, &name).expect("part path");
        assert_eq!(std::fs::read(&file).expect("part"), b"hello world");

        // A piece at the wrong offset (a gap, or one sent twice) fails, and
        // the part is gone: the page starts over rather than sending a
        // file with a hole in it.
        assert_eq!(
            append(&account, Some(&name), 3, b"again".to_vec()).await,
            Err(INVALID.to_owned())
        );
        assert!(!file.exists());
        assert!(append(&account, Some(&name), 11, b"!".to_vec())
            .await
            .is_err());
        // The first piece starts a part; a later one needs its name.
        assert!(append(&account, None, 4, b"late".to_vec()).await.is_err());
        let _ = std::fs::remove_dir_all(&account);
    }

    #[tokio::test]
    async fn every_part_has_its_own_name() {
        let account = account("unique");
        let mut names = std::collections::HashSet::new();
        for _ in 0..50 {
            let name = append(&account, None, 0, b"x".to_vec())
                .await
                .expect("part");
            assert!(path(&account, &name).is_some());
            assert!(names.insert(name), "a part name came twice");
        }
        let _ = std::fs::remove_dir_all(&account);
    }

    #[test]
    fn the_page_cannot_name_another_file() {
        let account = Path::new("/accounts/a");
        assert_eq!(
            path(account, "123-4"),
            Some(PathBuf::from("/accounts/a/crm-chat-parts/123-4"))
        );
        for name in ["", "../outbox.json", "1/2", "..", "a1", &"1".repeat(49)] {
            assert_eq!(path(account, name), None, "{name:?}");
        }
    }

    #[tokio::test]
    async fn parts_are_removed_when_given_up_moved_when_sent_and_cleared_at_start() {
        let account = account("cleanup");
        // Given up: removed.
        let dropped = append(&account, None, 0, b"abc".to_vec())
            .await
            .expect("part");
        remove(&account, &dropped).await;
        assert!(!path(&account, &dropped).expect("path").exists());

        // Sent: moved to the upload's file, whole; an empty part is not.
        let sent = append(&account, None, 0, b"abc".to_vec())
            .await
            .expect("part");
        append(&account, Some(&sent), 3, b"def".to_vec())
            .await
            .expect("piece");
        let to = account.join("upload.bin");
        let from = path(&account, &sent).expect("path");
        assert_eq!(move_to(&from, &to).expect("moved"), 6);
        assert!(!from.exists());
        assert_eq!(std::fs::read(&to).expect("upload"), b"abcdef");
        let empty = append(&account, None, 0, Vec::new()).await.expect("part");
        assert!(move_to(&path(&account, &empty).expect("path"), &to).is_err());

        // Left half written by a page that went away: cleared at start.
        let left = append(&account, None, 0, b"half".to_vec())
            .await
            .expect("part");
        clear(&account).await;
        assert!(!path(&account, &left).expect("path").exists());
        assert!(!account.join(PARTS).exists());
        // The upload itself is not a part and stays.
        assert!(to.exists());
        let _ = std::fs::remove_dir_all(&account);
    }

    #[tokio::test]
    async fn sending_moves_the_part_into_the_upload() {
        let account = account("stage");
        let name = append(&account, None, 0, b"%PDF-1.7".to_vec())
            .await
            .expect("part");
        let upload = |part: &str| -> crate::Upload {
            serde_json::from_value(serde_json::json!({
                "kind": "document",
                "name": "report.pdf",
                "part": part,
            }))
            .expect("upload")
        };
        let staged = crate::media::stage(upload(&name), &account)
            .await
            .expect("staged");
        assert_eq!(staged.file, "report.pdf");
        assert_eq!(
            std::fs::read(staged.dir.join(&staged.file)).expect("file"),
            b"%PDF-1.7"
        );
        assert!(!path(&account, &name).expect("path").exists());

        // A part that is not there stages nothing and leaves no directory.
        assert_eq!(
            crate::media::stage(upload("1-1"), &account).await.err(),
            Some("FILE_INVALID".to_owned())
        );
        assert_eq!(
            crate::media::stage(upload("../outbox.json"), &account)
                .await
                .err(),
            Some("FILE_INVALID".to_owned())
        );
        let uploads = std::fs::read_dir(account.join(crate::media::UPLOADS)).expect("uploads");
        assert_eq!(uploads.count(), 1);
        let _ = std::fs::remove_dir_all(&account);
    }

    #[tokio::test]
    async fn a_part_stops_at_the_upload_limit() {
        let account = account("limit");
        let name = append(&account, None, 0, b"a".to_vec())
            .await
            .expect("part");
        assert_eq!(
            append(&account, Some(&name), MAX_UPLOAD_BYTES, b"b".to_vec()).await,
            Err("FILE_TOO_LARGE".to_owned())
        );
        assert!(!path(&account, &name).expect("path").exists());
        assert!(append(&account, None, 0, vec![0; MAX_PIECE_BYTES + 1])
            .await
            .is_err());
        let _ = std::fs::remove_dir_all(&account);
    }
}
