//! One user, one account: logging in again as somebody already here renews
//! that account rather than adding a second one.
//!
//! Every network names its user by an id that stays (`core::Account::user`).
//! When a login ends, the network looks for an account it keeps of the same
//! user ([`renews`]). There is one: the new session takes its place under
//! the account id it has, so its chats, drafts, settings, notifications and
//! place in the lists stay. The page sees an account it already has, and
//! says the login was renewed.
//!
//! Accounts doubled before this existed stay until the person removes one
//! ([`extras`]): nothing is logged out by itself.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crm_chat_core::Account;

/// An account a network keeps, as [`renews`] weighs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    pub id: String,
    /// The network's id of its user, "" when unknown.
    pub user: String,
    /// The network has not ended its login.
    pub works: bool,
    /// When it was added ([`added`]).
    pub added: i64,
}

/// The account a login of `user` under the new id `login` renews: of
/// several, the one the page shows ([`extras`] has the rule).
pub fn renews(kept: impl IntoIterator<Item = Kept>, login: &str, user: &str) -> Option<String> {
    kept.into_iter()
        .filter(|account| !user.is_empty() && account.user == user && account.id != login)
        .max_by(|a, b| (a.works, a.added, &a.id).cmp(&(b.works, b.added, &b.id)))
        .map(|account| account.id)
}

/// The accounts that are there twice: of each user on each network all but
/// one, which is an account that works, and of those the one added last.
/// The page has the same rule (`web/src/duplicates.ts`).
pub fn extras(accounts: &[Account], works: impl Fn(&Account) -> bool) -> HashSet<String> {
    let rank = |account: &Account| (works(account), account.added, account.id.clone());
    accounts
        .iter()
        .filter(|account| {
            !account.user.is_empty()
                && accounts.iter().any(|other| {
                    other.network == account.network
                        && other.user == account.user
                        && rank(other) > rank(account)
                })
        })
        .map(|account| account.id.clone())
        .collect()
}

/// When the account in `dir` was added here: unix seconds, 0 where the file
/// system does not say.
pub fn added(dir: &Path) -> i64 {
    std::fs::metadata(dir)
        .and_then(|folder| folder.created().or_else(|_| folder.modified()))
        .ok()
        .and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok())
        .and_then(|since| i64::try_from(since.as_secs()).ok())
        .unwrap_or(0)
}

/// Files of an account's folder as they were before a login replaced them:
/// a login that then fails puts them back, and the account goes on with the
/// session it had.
pub struct Before {
    files: Vec<(PathBuf, Option<Vec<u8>>)>,
}

impl Before {
    /// Reads `names` in `dir`. A file that is there and cannot be read is an
    /// error: it could not be put back.
    pub fn read(dir: &Path, names: &[&str]) -> std::io::Result<Self> {
        let files = names
            .iter()
            .map(|name| {
                let path = dir.join(name);
                match std::fs::read(&path) {
                    Ok(bytes) => Ok((path, Some(bytes))),
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok((path, None)),
                    Err(error) => Err(error),
                }
            })
            .collect::<std::io::Result<_>>()?;
        Ok(Self { files })
    }

    /// Puts them back, each whole (written aside, then renamed) and
    /// readable by this user only; a file that was not there goes.
    pub fn put_back(self) -> std::io::Result<()> {
        for (path, bytes) in self.files {
            match bytes {
                Some(bytes) => write_private(&path, &bytes)?,
                None => match std::fs::remove_file(&path) {
                    Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                        return Err(error)
                    }
                    _ => {}
                },
            }
        }
        Ok(())
    }
}

fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write as _;
    let aside = path.with_extension("back");
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut file = options.open(&aside)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    std::fs::rename(aside, path)
}

#[cfg(test)]
mod tests {
    use crm_chat_core::Network;

    use super::*;

    fn kept(id: &str, user: &str, works: bool, added: i64) -> Kept {
        Kept {
            id: id.into(),
            user: user.into(),
            works,
            added,
        }
    }

    #[test]
    fn a_login_renews_the_account_of_its_user_and_no_other() {
        let all = [kept("a", "1", true, 5), kept("b", "2", true, 6)];
        assert_eq!(renews(all.clone(), "new", "1"), Some("a".into()));
        assert_eq!(renews(all.clone(), "new", "3"), None);
        // The login's own folder is no account to renew.
        assert_eq!(renews(all, "a", "1"), None);
        // A user nobody knows is no match for another.
        assert_eq!(renews([kept("a", "", true, 5)], "new", ""), None);
    }

    #[test]
    fn of_two_it_renews_the_one_shown() {
        let all = [kept("a", "1", true, 5), kept("b", "1", false, 9)];
        assert_eq!(renews(all, "new", "1"), Some("a".into()));
        let all = [kept("a", "1", true, 5), kept("b", "1", true, 9)];
        assert_eq!(renews(all, "new", "1"), Some("b".into()));
    }

    fn account(id: &str, network: Network, user: &str, added: i64) -> Account {
        Account {
            id: id.into(),
            title: "A".into(),
            network,
            chats: Vec::new(),
            user: user.into(),
            handle: String::new(),
            added,
        }
    }

    #[test]
    fn extras_are_all_but_one_of_a_user_on_a_network() {
        let accounts = [
            account("a", Network::Instagram, "1", 5),
            account("b", Network::Instagram, "1", 9),
            account("c", Network::Instagram, "2", 1),
            // The same number on another network is somebody else.
            account("d", Network::Messenger, "1", 1),
            account("e", Network::Messenger, "", 1),
            account("f", Network::Messenger, "", 2),
        ];
        assert_eq!(extras(&accounts, |_| true), HashSet::from(["a".into()]));
        // The newer one is logged out: the older one is shown.
        assert_eq!(
            extras(&accounts, |account| account.id != "b"),
            HashSet::from(["b".into()])
        );
    }

    #[test]
    fn a_login_that_fails_leaves_the_files_as_they_were() {
        let dir = std::env::temp_dir().join(format!("crm-chat-before-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("session.json"), "old").unwrap();
        let before = Before::read(&dir, &["session.json", "logged-out"]).unwrap();
        std::fs::write(dir.join("session.json"), "new").unwrap();
        std::fs::write(dir.join("logged-out"), "").unwrap();
        before.put_back().unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join("session.json")).unwrap(),
            "old"
        );
        assert!(!dir.join("logged-out").exists());
        assert!(added(&dir) > 0);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
