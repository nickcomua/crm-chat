//! Files of an account on this device (its login, drafts, lists): written
//! whole or not at all, by one writer at a time, and the newest state wins.
//!
//! Two sides of a client often save one file at once: an answer changes the
//! cookies while the connection renews the token. With one temporary name
//! between them the second rename fails; with a snapshot taken before the
//! turn, an older login can take the place of a renewed one.

use std::collections::HashMap;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

/// The turn of a file's writers in this process.
fn turn(path: &Path) -> Arc<Mutex<()>> {
    static TURNS: OnceLock<Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>> = OnceLock::new();
    let mut turns = TURNS
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    Arc::clone(turns.entry(path.to_owned()).or_default())
}

/// Writes what `newest` gives to `path`, readable by this user only; nothing
/// when it gives `None`. `newest` is asked once the writers before are done:
/// read the state there, not before the call. It may lock that state, so do
/// not hold the state's lock while calling this. The folder must be there.
pub fn write_newest(path: &Path, newest: impl FnOnce() -> Option<Vec<u8>>) -> io::Result<()> {
    let turn = turn(path);
    let _turn = turn.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(bytes) = newest() else {
        return Ok(());
    };
    // Another process's writer has a name of its own.
    let mut beside = path.as_os_str().to_owned();
    beside.push(format!(".{}.tmp", std::process::id()));
    let beside = PathBuf::from(beside);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let written = (|| {
        let mut file = options.open(&beside)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        std::fs::rename(&beside, path)
    })();
    if written.is_err() {
        // It may hold a login.
        let _ = std::fs::remove_file(&beside);
    }
    written
}

/// [`write_newest`] of bytes that are the newest already.
pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    write_newest(path, || Some(bytes.to_vec()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("crm-chat-whole-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn names(dir: &Path) -> Vec<String> {
        let entries = std::fs::read_dir(dir).unwrap();
        let names = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap());
        names.collect()
    }

    #[test]
    fn many_writers_of_one_file_end_with_the_newest_state() {
        let dir = folder("many");
        let path = dir.join("session.json");
        let state = Mutex::new(0);
        std::thread::scope(|scope| {
            for _ in 0..16 {
                scope.spawn(|| {
                    for _ in 0..10 {
                        *state.lock().unwrap() += 1;
                        let newest = || Some(state.lock().unwrap().to_string().into_bytes());
                        write_newest(&path, newest).expect("written");
                    }
                });
            }
        });
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "160");
        assert_eq!(names(&dir), ["session.json"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nothing_to_write_or_a_failure_leaves_the_file_and_nothing_beside_it() {
        let dir = folder("left");
        let path = dir.join("session.json");
        write(&path, b"old").unwrap();
        write_newest(&path, || None).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"old");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        // A folder in the file's place: the rename fails.
        let taken = dir.join("taken");
        std::fs::create_dir_all(taken.join("inside")).unwrap();
        assert!(write(&taken, b"new").is_err());
        let mut left = names(&dir);
        left.sort();
        assert_eq!(left, ["session.json", "taken"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
