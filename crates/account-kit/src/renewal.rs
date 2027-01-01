//! A login of somebody already here takes that account's place
//! (`crm_chat_network::renewal`): the protocol's session files change over,
//! and what this crate keeps of the account (its chats, messages, drafts and
//! files) stays.

use std::path::{Path, PathBuf};

/// The replaced session, whole, once the new one has its place.
pub(crate) const REPLACED: &str = "replaced";
/// The same while it is moved out of the account's folder.
const LEAVING: &str = "replaced.leaving";
/// The same once it is out, while the new one moves in.
const OUT: &str = "replaced.out";

/// The files that are the account's rather than its session's.
fn stays(name: &str) -> bool {
    name.starts_with("chats.db") || name == "files" || name == "parts" || name.starts_with(REPLACED)
}

/// Moves every file of the session in `from` to `to`.
fn move_session(from: &Path, to: &Path) -> std::io::Result<()> {
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        if !entry.file_name().to_str().is_some_and(stays) {
            std::fs::rename(entry.path(), to.join(entry.file_name()))?;
        }
    }
    Ok(())
}

/// Puts the session in `login` in the place of `account`'s. Each step can be
/// taken back by [`swap_back`], also after the app ended in the middle.
pub(crate) fn swap(account: &Path, login: &Path) -> std::io::Result<()> {
    match std::fs::remove_dir_all(account.join(REPLACED)) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let leaving = account.join(LEAVING);
    std::fs::create_dir_all(&leaving)?;
    move_session(account, &leaving)?;
    std::fs::rename(&leaving, account.join(OUT))?;
    move_session(login, account)
}

/// The new session works: the old one only waits to be ended.
pub(crate) fn settle(account: &Path) -> std::io::Result<PathBuf> {
    let replaced = account.join(REPLACED);
    std::fs::rename(account.join(OUT), &replaced)?;
    Ok(replaced)
}

/// Gives `account` the session back a swap took that was not settled.
pub(crate) fn swap_back(account: &Path) -> std::io::Result<()> {
    let (leaving, out) = (account.join(LEAVING), account.join(OUT));
    if out.is_dir() {
        // The old session is whole in there: what is here is the new one's.
        for entry in std::fs::read_dir(account)? {
            let entry = entry?;
            if !entry.file_name().to_str().is_some_and(stays) {
                remove(&entry.path())?;
            }
        }
        std::fs::rename(&out, &leaving)?;
    }
    if leaving.is_dir() {
        // What is here is the old session's too.
        move_session(&leaving, account)?;
        std::fs::remove_dir_all(&leaving)?;
    }
    Ok(())
}

fn remove(path: &Path) -> std::io::Result<()> {
    if path.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folders() -> (PathBuf, PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!(
            "crm-chat-kit-renewal-{}",
            crate::files::random_hex(8)
        ));
        let (account, login) = (root.join("a"), root.join("b"));
        for (dir, name) in [(&account, "old"), (&login, "new")] {
            std::fs::create_dir_all(dir.join("files")).unwrap();
            std::fs::write(dir.join("session.json"), name).unwrap();
            std::fs::write(dir.join("chats.db"), name).unwrap();
        }
        std::fs::write(account.join("pace.json"), "old").unwrap();
        (root, account, login)
    }

    fn read(dir: &Path, name: &str) -> Option<String> {
        std::fs::read_to_string(dir.join(name)).ok()
    }

    #[test]
    fn the_session_changes_and_the_chats_stay() {
        let (root, account, login) = folders();
        swap(&account, &login).unwrap();
        let replaced = settle(&account).unwrap();
        assert_eq!(read(&account, "session.json").unwrap(), "new");
        assert_eq!(read(&account, "chats.db").unwrap(), "old");
        // What was asked of the old login is not the new one's.
        assert_eq!(read(&account, "pace.json"), None);
        assert_eq!(read(&replaced, "session.json").unwrap(), "old");
        swap_back(&account).unwrap();
        assert_eq!(read(&account, "session.json").unwrap(), "new");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_swap_not_settled_gives_the_old_session_back() {
        let (root, account, login) = folders();
        std::fs::write(login.join("extra.json"), "new").unwrap();
        swap(&account, &login).unwrap();
        swap_back(&account).unwrap();
        assert_eq!(read(&account, "extra.json"), None);
        for name in ["session.json", "chats.db", "pace.json"] {
            assert_eq!(read(&account, name).unwrap(), "old");
        }
        assert!(!account.join(OUT).exists());
        // Ended while the old session was moving out: half here, half there.
        std::fs::create_dir(account.join(LEAVING)).unwrap();
        std::fs::rename(
            account.join("session.json"),
            account.join(LEAVING).join("session.json"),
        )
        .unwrap();
        swap_back(&account).unwrap();
        for name in ["session.json", "pace.json"] {
            assert_eq!(read(&account, name).unwrap(), "old");
        }
        std::fs::remove_dir_all(root).unwrap();
    }
}
