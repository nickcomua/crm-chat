//! Files in an account's directory.

use std::path::Path;

use crate::Error;

/// Writes `bytes` to `path` whole or not at all, for this user only
/// (`crm_chat_network::whole`). The folder must be there: an account that
/// was removed does not come back with a late write.
pub(crate) fn write_private(path: &Path, bytes: &[u8]) -> Result<(), Error> {
    write_newest(path, || Some(bytes.to_vec()))
}

/// [`write_private`] of what `newest` gives once the writers before are
/// done; nothing when it gives `None`. It may lock the state it reads, so the
/// caller must not hold that lock.
pub(crate) fn write_newest(
    path: &Path,
    newest: impl FnOnce() -> Option<Vec<u8>>,
) -> Result<(), Error> {
    crm_chat_network::whole::write_newest(path, newest)
        .map_err(|e| Error::Io(format!("{}: {e}", path.display())))
}

/// Reads a JSON file of the account's directory; `None` when it is absent.
pub(crate) fn read_json<T: for<'de> serde::Deserialize<'de>>(
    path: &Path,
) -> Result<Option<T>, Error> {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|e| Error::Session(format!("{}: {e}", path.display()))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Error::Io(format!("{}: {e}", path.display()))),
    }
}

/// Removes what a save that was cut short left in the account's folder: each
/// may hold a login or keys. The fixed names are those of earlier versions.
pub(crate) fn clear_leftovers(dir: &Path) {
    for name in ["session.tmp", "session.back", "page.tmp", "push.tmp"] {
        let _ = std::fs::remove_file(dir.join(name));
    }
    if let Err(error) = crm_chat_network::whole::clear_leftovers(dir) {
        tracing::warn!("what a save left could not be removed: {error}");
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    fn folder(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("crm-chat-ig-store-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn saves_side_by_side_all_work_and_the_newest_stays() {
        let dir = folder("many");
        let path = dir.join("state.json");
        let state = Mutex::new(0);
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    for _ in 0..10 {
                        *state.lock().unwrap() += 1;
                        write_newest(&path, || {
                            Some(state.lock().unwrap().to_string().into_bytes())
                        })
                        .unwrap();
                    }
                });
            }
        });
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "80");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_save_that_fails_leaves_the_old_file_and_a_removed_account_stays_away() {
        let dir = folder("fails");
        let path = dir.join("state.json");
        write_private(&path, b"old").unwrap();
        // The disk does not take the new file.
        let taken = dir.join(format!("state.json.{}.tmp", std::process::id()));
        std::fs::create_dir(&taken).unwrap();
        assert!(write_private(&path, b"new").is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"old");
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(write_private(&path, b"new").is_err());
        assert!(!dir.exists());
    }

    #[test]
    fn what_cut_short_saves_left_is_removed() {
        let dir = folder("left");
        write_private(&dir.join("session.json"), b"login").unwrap();
        for left in ["session.tmp", "session.json.1.tmp"] {
            std::fs::write(dir.join(left), b"old login").unwrap();
        }
        clear_leftovers(&dir);
        let left: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name())
            .collect();
        assert_eq!(left, ["session.json"]);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
