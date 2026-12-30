//! The browser profiles of Google logins: the cookies and storage of the
//! window a person logged in to Google in, kept on this device as that
//! browser itself writes them, so that Google's check (`check`) runs in the
//! very browser that is logged in, and the next login needs no password.
//!
//! They are in `.web/<name>/` beside the accounts, in directories only this
//! user can open, as all sessions here are. A profile belongs to the account
//! that was paired from it, which names it in its own [`CLAIM`], and goes
//! with it. One whose login Google accepted but whose pairing did not go
//! through waits for the person's next try, for [`KEPT_FOR`], with its
//! cookies beside it as an account has them (`session::COOKIES`).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use crm_chat_account_kit::files::{private_dir, random_hex, read_json, write_json, write_private};
use crm_chat_account_kit::ACCOUNT_FILE;
use crm_chat_network::{Error, Result};
use serde::{Deserialize, Serialize};

use crate::session::COOKIES;

/// No account's directory: ids have no dots.
const PROFILES: &str = ".web";
/// In an account's directory: which profile is its own.
const CLAIM: &str = "web.json";
/// In a profile: it was an account's. Without that account it is of no use.
const CLAIMED: &str = "claimed";
/// How long a login without an account waits for the next try.
const KEPT_FOR: Duration = Duration::from_secs(7 * 24 * 60 * 60);

#[derive(Serialize, Deserialize)]
struct Claim {
    profile: String,
}

/// The profiles of the logins under way, by the directory each login gets.
static UNDER_WAY: Mutex<Option<HashMap<PathBuf, PathBuf>>> = Mutex::new(None);

fn under_way<T>(of: impl FnOnce(&mut HashMap<PathBuf, PathBuf>) -> T) -> T {
    let mut all = UNDER_WAY.lock().unwrap_or_else(PoisonError::into_inner);
    of(all.get_or_insert_default())
}

fn plain(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 100
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn directories(of: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(of)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect()
}

/// Whether the profile waits for the next try, and since when.
fn waiting(profile: &Path) -> Option<std::time::SystemTime> {
    if profile.join(CLAIMED).exists() {
        return None;
    }
    let since = std::fs::metadata(profile.join(COOKIES))
        .and_then(|file| file.modified())
        .ok()?;
    // A clock set back does not end a login.
    let age = since.elapsed().unwrap_or_default();
    (age < KEPT_FOR).then_some(since)
}

/// The profile for the login window of `id`, among the accounts in `root`:
/// that of the account `again` when its person logs in again, that of a login
/// that came to nothing not long ago, or a new one.
pub fn login_profile(root: &Path, id: &str, again: Option<&str>) -> Result<PathBuf> {
    if !plain(id) || !again.is_none_or(plain) {
        return Err(Error::new("Not an account"));
    }
    let profiles = root.join(PROFILES);
    let profile = again
        .and_then(|again| of_account(&root.join(again)))
        .or_else(|| {
            directories(&profiles)
                .into_iter()
                .filter_map(|profile| Some((waiting(&profile)?, profile)))
                .max()
                .map(|(_, profile)| profile)
        })
        .unwrap_or_else(|| profiles.join(random_hex(24)));
    private_dir(&profile)?;
    under_way(|all| all.insert(root.join(id), profile.clone()));
    Ok(profile)
}

/// The profile the login into `account` was made in, if the shell keeps any.
pub(crate) fn of_login(account: &Path) -> Option<PathBuf> {
    under_way(|all| all.remove(account))
}

/// The profile of the account in the directory `account`.
pub(crate) fn of_account(account: &Path) -> Option<PathBuf> {
    let claim: Claim = read_json(account, CLAIM).ok()??;
    let root = account.parent()?;
    let profile = root.join(PROFILES).join(&claim.profile);
    (plain(&claim.profile) && profile.is_dir()).then_some(profile)
}

/// Gives the profile to the account in the directory `account`, which has the
/// cookies from now on.
pub(crate) fn claim(profile: &Path, account: &Path) -> Result<()> {
    let name = profile
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    write_json(account, CLAIM, &Claim { profile: name })?;
    write_private(profile, CLAIMED, b"")?;
    let _ = std::fs::remove_file(profile.join(COOKIES));
    Ok(())
}

/// The login just made in a profile is of no use. The profile of an account
/// stays with it: its person may try again.
pub(crate) fn no_good(profile: &Path) {
    if profile.join(CLAIMED).exists() {
        let _ = std::fs::remove_file(profile.join(COOKIES));
    } else {
        discard(profile);
    }
}

/// Forgets a profile: nobody logs in with it again.
pub(crate) fn discard(profile: &Path) {
    if let Err(error) = std::fs::remove_dir_all(profile) {
        if error.kind() != std::io::ErrorKind::NotFound {
            tracing::warn!("a browser profile was not removed: {error}");
        }
    }
}

/// Forgets the profiles that are nobody's: of accounts that are gone, and of
/// logins that waited too long. Only as the app starts, with no window open.
pub(crate) fn sweep(root: &Path) {
    let kept: HashSet<PathBuf> = directories(root)
        .into_iter()
        .flat_map(|account| {
            // A login on its way to being replaced is in there
            // (the kit's `renewal`).
            let mut places: Vec<PathBuf> = directories(&account)
                .into_iter()
                .filter(|dir| {
                    dir.file_name()
                        .is_some_and(|name| name.to_string_lossy().starts_with("replaced"))
                })
                .collect();
            if account.join(ACCOUNT_FILE).exists() || !places.is_empty() {
                places.push(account.clone());
            }
            places
                .into_iter()
                .filter_map(|place| read_json::<Claim>(&place, CLAIM).ok().flatten())
                .map(|claim| root.join(PROFILES).join(claim.profile))
                .collect::<Vec<_>>()
        })
        .collect();
    for profile in directories(&root.join(PROFILES)) {
        if !kept.contains(&profile) && waiting(&profile).is_none() {
            discard(&profile);
        }
    }
}

/// The logins kept in `root`, for the self-test: each profile with the
/// directory its cookies are in. Those that wait for a try come first, the
/// newest before the others.
pub(crate) fn all(root: &Path) -> Vec<(PathBuf, PathBuf)> {
    let mut waits: Vec<_> = directories(&root.join(PROFILES))
        .into_iter()
        .filter_map(|profile| Some((waiting(&profile)?, profile)))
        .collect();
    waits.sort();
    let accounts = directories(root)
        .into_iter()
        .filter(|account| account.join(ACCOUNT_FILE).exists())
        .filter_map(|account| Some((of_account(&account)?, account)));
    waits
        .into_iter()
        .rev()
        .map(|(_, profile)| (profile.clone(), profile))
        .chain(accounts)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Root(PathBuf);

    impl Root {
        fn new() -> Self {
            Self(std::env::temp_dir().join(format!("gmessages-profiles-{}", random_hex(8))))
        }

        fn account(&self, id: &str) -> PathBuf {
            let dir = self.0.join(id);
            write_private(&dir, ACCOUNT_FILE, b"{}").unwrap();
            dir
        }
    }

    impl Drop for Root {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_login_that_came_to_nothing_is_gone_on_with() {
        let root = Root::new();
        let first = login_profile(&root.0, "a", None).unwrap();
        assert_eq!(of_login(&root.0.join("a")), Some(first.clone()));
        assert_eq!(of_login(&root.0.join("a")), None);
        // Nobody logged in there.
        assert_ne!(login_profile(&root.0, "b", None).unwrap(), first);
        write_private(&first, COOKIES, b"{}").unwrap();
        assert_eq!(login_profile(&root.0, "c", None).unwrap(), first);
        sweep(&root.0);
        assert_eq!(all(&root.0), [(first.clone(), first.clone())]);
        // Not for good.
        let file = std::fs::File::options()
            .write(true)
            .open(first.join(COOKIES))
            .unwrap();
        file.set_modified(std::time::SystemTime::now() - KEPT_FOR)
            .unwrap();
        assert_ne!(login_profile(&root.0, "d", None).unwrap(), first);
        sweep(&root.0);
        assert!(!first.exists());
    }

    #[test]
    fn a_profile_is_its_accounts_and_goes_with_it() {
        let root = Root::new();
        let profile = login_profile(&root.0, "a", None).unwrap();
        write_private(&profile, COOKIES, b"{}").unwrap();
        let account = root.account("a");
        claim(&profile, &account).unwrap();
        assert!(!profile.join(COOKIES).exists(), "the account has them");
        assert_eq!(of_account(&account), Some(profile.clone()));
        assert_eq!(all(&root.0), [(profile.clone(), account.clone())]);
        // Another account logs in in a clean browser, this one in its own.
        assert_ne!(login_profile(&root.0, "b", None).unwrap(), profile);
        assert_eq!(login_profile(&root.0, "c", Some("a")).unwrap(), profile);
        sweep(&root.0);
        assert!(profile.exists());
        // A login that is being replaced has it, too.
        let out = account.join("replaced.out");
        std::fs::create_dir(&out).unwrap();
        std::fs::rename(account.join(CLAIM), out.join(CLAIM)).unwrap();
        sweep(&root.0);
        assert!(profile.exists());
        std::fs::remove_dir_all(&account).unwrap();
        sweep(&root.0);
        assert!(!profile.exists());
    }

    #[test]
    fn names_stay_in_their_directory() {
        let root = Root::new();
        for (id, again) in [("../a", None), ("a", Some("../b")), ("", None)] {
            assert!(login_profile(&root.0, id, again).is_err());
        }
        let account = root.account("a");
        write_private(&account, CLAIM, br#"{"profile":"../a"}"#).unwrap();
        assert_eq!(of_account(&account), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_profile_is_for_this_user_only() {
        use std::os::unix::fs::PermissionsExt;
        let root = Root::new();
        let profile = login_profile(&root.0, "a", None).unwrap();
        let mode = std::fs::metadata(&profile).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
        let above = std::fs::metadata(root.0.join(PROFILES)).unwrap();
        assert_eq!(above.permissions().mode() & 0o777, 0o700);
    }
}
