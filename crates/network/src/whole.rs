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
    // Another process's writer has a name of its own; what a killed one
    // leaves goes with `clear_leftovers`.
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

/// The file that `name` was to become, when it is one of the names
/// [`write_newest`] gives its temporary files.
fn meant_for(name: &str) -> Option<&str> {
    let (file, process) = name.strip_suffix(".tmp")?.rsplit_once('.')?;
    let ours = !file.is_empty()
        && !process.is_empty()
        && process.bytes().all(|byte| byte.is_ascii_digit());
    ours.then_some(file)
}

/// Removes what writers that were killed left in `folder`: each may hold a
/// login, and no later one writes over it. Call it when the folder is
/// opened, before the first save. A write going on in this process is waited
/// for and keeps its file.
pub fn clear_leftovers(folder: &Path) -> io::Result<()> {
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name();
        let Some(file) = name.to_str().and_then(meant_for) else {
            continue;
        };
        if !entry.file_type().is_ok_and(|kind| kind.is_file()) {
            continue;
        }
        let turn = turn(&folder.join(file));
        let _turn = turn.lock().unwrap_or_else(PoisonError::into_inner);
        match std::fs::remove_file(entry.path()) {
            // Renamed by the write that was waited for.
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }
    Ok(())
}

/// Makes `folder` inside `account`, an account's folder that must be there:
/// a download that ends after the account was removed does not bring the
/// folder back.
pub fn make_inside(account: &Path, folder: &Path) -> io::Result<()> {
    let below = folder
        .strip_prefix(account)
        .map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt as _;
        builder.mode(0o700);
    }
    let mut made = account.to_owned();
    for name in below {
        made.push(name);
        match builder.create(&made) {
            Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(error),
            _ => {}
        }
    }
    Ok(())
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
    fn folders_are_made_only_inside_an_account_that_is_there() {
        let account = folder("inside");
        let deep = account.join("history").join("files");
        make_inside(&account, &deep).unwrap();
        make_inside(&account, &deep).unwrap();
        assert!(deep.is_dir());
        assert!(make_inside(&deep, &account).is_err());
        std::fs::remove_dir_all(&account).unwrap();
        assert!(make_inside(&account, &deep).is_err());
        assert!(!account.exists());
    }

    #[test]
    fn what_killed_writers_left_is_cleared_and_nothing_else() {
        let dir = folder("cleared");
        write(&dir.join("session.json"), b"login").unwrap();
        for left in ["session.json.12.tmp", "drafts.json.4711.tmp"] {
            std::fs::write(dir.join(left), b"old login").unwrap();
        }
        let others = [
            ".12.tmp",
            "notes.tmp",
            "session.json.12",
            "session.json.tmp",
            "session.json.x1.tmp",
        ];
        for other in others {
            std::fs::write(dir.join(other), b"not ours").unwrap();
        }
        std::fs::create_dir(dir.join("inside.12.tmp")).unwrap();
        std::fs::write(dir.join("inside.12.tmp/a.json.12.tmp"), b"deeper").unwrap();

        clear_leftovers(&dir).unwrap();
        let mut left = names(&dir);
        left.sort();
        let mut kept: Vec<&str> = others.to_vec();
        kept.extend(["inside.12.tmp", "session.json"]);
        kept.sort_unstable();
        assert_eq!(left, kept);
        assert_eq!(std::fs::read(dir.join("session.json")).unwrap(), b"login");
        assert!(dir.join("inside.12.tmp/a.json.12.tmp").exists());

        let _ = std::fs::remove_dir_all(&dir);
        clear_leftovers(&dir).expect("no folder, nothing to clear");
    }

    #[test]
    fn a_write_going_on_keeps_its_file() {
        let dir = folder("going-on");
        let path = dir.join("session.json");
        std::thread::scope(|scope| {
            scope.spawn(|| {
                for round in 0..200 {
                    write(&path, round.to_string().as_bytes()).expect("written");
                }
            });
            for _ in 0..50 {
                clear_leftovers(&dir).expect("cleared");
            }
        });
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "199");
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
