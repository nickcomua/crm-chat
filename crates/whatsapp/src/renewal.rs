//! Linking a phone whose WhatsApp account is already here renews that
//! account (`crm_chat_network::renewal`): the new linked device takes the
//! place of the old in the account's folder, beside the chats it keeps.
//!
//! The new device is swapped in only once WhatsApp has let it in, and until
//! it runs from the account's folder the old device's session waits beside
//! it ([`REPLACED`]). What the phone sends of the history before the swap
//! went to the login's own folder and goes with it; the account has its
//! chats already, and most of the history comes after.
//!
//! The old device is then unlinked at WhatsApp. It is a linked device of
//! its own, so that ends nothing but itself; left alone it would stay in
//! the phone's list of linked devices, one of the four there can be.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use crm_chat_core as core;
use crm_chat_network::renewal;

use crate::page::{Accounts, Live};
use crate::session::{self, SESSION_DB};
use crate::{Error, Options, WhatsApp};

/// In an account's folder: the session of the device a renewal replaced,
/// until that device is unlinked.
const REPLACED: &str = "replaced-device";
/// How long the replaced device may take to connect, to be unlinked.
const UNLINK_WAIT: Duration = Duration::from_secs(30);

fn io(error: std::io::Error) -> String {
    format!("the new login could not be kept: {error}")
}

/// Moves the session database in `from` to `to`, whole.
fn move_session(from: &Path, to: &Path) -> std::io::Result<()> {
    for suffix in session::DB_SUFFIXES {
        let name = format!("{SESSION_DB}{suffix}");
        match std::fs::rename(from.join(&name), to.join(&name)) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            moved => moved?,
        }
    }
    Ok(())
}

/// Puts the session of `login` in the place of `account`'s, which waits in
/// [`REPLACED`]. Both must be stopped. On an error `account` has its own
/// session again.
fn swap(account: &Path, login: &Path) -> std::io::Result<()> {
    let replaced = account.join(REPLACED);
    let _ = std::fs::remove_dir_all(&replaced);
    std::fs::create_dir_all(&replaced)?;
    let swapped = move_session(account, &replaced).and_then(|()| move_session(login, account));
    if swapped.is_err() {
        swap_back(account, login)?;
    }
    swapped
}

/// Undoes [`swap`].
fn swap_back(account: &Path, login: &Path) -> std::io::Result<()> {
    move_session(account, login)?;
    put_back(account)
}

/// Gives an account its replaced session back, when it has no other: the
/// app ended in the middle of a [`swap`].
pub(crate) fn put_back(account: &Path) -> std::io::Result<()> {
    let replaced = account.join(REPLACED);
    if account.join(SESSION_DB).is_file() || !replaced.join(SESSION_DB).is_file() {
        return Ok(());
    }
    move_session(&replaced, account)?;
    std::fs::remove_dir_all(replaced)
}

/// Unlinks the device a renewal replaced in `account`, if one waits for it,
/// behind everything else. Out of reach, it is tried at the next start.
pub(crate) fn unlink_replaced(account: &Path) {
    let replaced = account.join(REPLACED);
    if !replaced.join(SESSION_DB).is_file() {
        return;
    }
    tokio::spawn(async move {
        match unlink(&replaced).await {
            Ok(()) => {
                let _ = tokio::fs::remove_dir_all(&replaced).await;
            }
            Err(error) => log::warn!("whatsapp: unlinking the replaced device: {error}"),
        }
    });
}

async fn unlink(replaced: &Path) -> Result<(), Error> {
    let (device, _updates) = WhatsApp::open(replaced, Options::default()).await?;
    let client = device.inner.client()?;
    let _ = client.wait_for_session_ready(UNLINK_WAIT).await;
    let done = if client.is_logged_in() {
        device.logout().await
    } else if device.logged_out() {
        Ok(())
    } else {
        Err(Error::NotLoggedIn)
    };
    device.close().await;
    done
}

impl Accounts {
    /// The account that `live`, a login the phone has just linked, renews;
    /// `None` when its WhatsApp account is not here yet.
    pub(crate) async fn renews(&self, live: &Live) -> Option<String> {
        let user = live.whatsapp.account()?.id;
        let open = self.open.lock().await;
        let kept = open.values().filter_map(|other| {
            Some(renewal::Kept {
                id: other.id.clone(),
                user: other.whatsapp.account()?.id,
                works: !other.whatsapp.logged_out(),
                added: renewal::added(&other.whatsapp.inner.dir),
            })
        });
        renewal::renews(kept, &live.id, &user)
    }

    /// Puts the device linked as `login` in the place of account `id`'s.
    /// When that fails the account goes on with the device it had, and the
    /// new one is unlinked.
    pub(crate) async fn renew(&self, login: &str, id: &str) -> Result<Arc<Live>, String> {
        let (account_dir, login_dir) = (self.dir(id), self.dir(login));
        let was_logged_out = match self.stopped(id).await {
            Some(old) => old.whatsapp.logged_out(),
            None => false,
        };
        self.stopped(login).await;
        let taken = async {
            swap(&account_dir, &login_dir).map_err(io)?;
            let started = async {
                session::keep_logged_out(&account_dir, false).map_err(|error| error.to_string())?;
                crate::push::forget_registration(&account_dir);
                self.start(id).await
            }
            .await;
            if started.is_err() {
                self.stopped(id).await;
                swap_back(&account_dir, &login_dir).map_err(io)?;
                session::keep_logged_out(&account_dir, was_logged_out)
                    .map_err(|error| error.to_string())?;
            }
            started
        }
        .await;
        match taken {
            Ok(live) => {
                let _ = tokio::fs::remove_dir_all(&login_dir).await;
                if was_logged_out {
                    // WhatsApp has unlinked that device itself.
                    let _ = tokio::fs::remove_dir_all(account_dir.join(REPLACED)).await;
                } else {
                    unlink_replaced(&account_dir);
                }
                Ok(live)
            }
            Err(error) => {
                self.start(id).await?;
                if self.start(login).await.is_ok() {
                    let _ = self.logout(login).await;
                }
                Err(error)
            }
        }
    }

    /// Closes account `id` and waits until nothing of it is written.
    async fn stopped(&self, id: &str) -> Option<Arc<Live>> {
        let live = self.open.lock().await.remove(id)?;
        live.end().await;
        Some(live)
    }
}

/// An account a login turned out to be of: its step, for the page.
pub(crate) fn authorized(live: &Live) -> Result<core::AuthStep, String> {
    crate::page::account_of(&live.id, &live.whatsapp)
        .map(|account| core::AuthStep::Authorized { account })
        .ok_or_else(|| "WhatsApp account is not linked".to_owned())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn folders(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!(
            "crm-chat-whatsapp-renewal-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let (account, login) = (root.join("a"), root.join("b"));
        for (dir, session) in [(&account, "old"), (&login, "new")] {
            std::fs::create_dir_all(dir).expect("a directory");
            std::fs::write(dir.join(SESSION_DB), session).expect("a session");
        }
        std::fs::write(account.join(format!("{SESSION_DB}-wal")), "old").expect("a log");
        (root, account, login)
    }

    fn session(dir: &Path) -> Option<String> {
        std::fs::read_to_string(dir.join(SESSION_DB)).ok()
    }

    #[test]
    fn the_new_session_takes_the_place_of_the_old_which_waits() {
        let (root, account, login) = folders("swap");
        swap(&account, &login).expect("swaps");
        assert_eq!(session(&account).as_deref(), Some("new"));
        // No journal of the old session is left to be read into the new.
        assert!(!account.join(format!("{SESSION_DB}-wal")).exists());
        assert_eq!(session(&account.join(REPLACED)).as_deref(), Some("old"));
        assert_eq!(session(&login), None);

        // Undone, each has its own again.
        swap_back(&account, &login).expect("undoes it");
        assert_eq!(session(&account).as_deref(), Some("old"));
        assert!(account.join(format!("{SESSION_DB}-wal")).exists());
        assert_eq!(session(&login).as_deref(), Some("new"));
        assert!(!account.join(REPLACED).exists());
        std::fs::remove_dir_all(root).expect("cleans up");
    }

    #[test]
    fn a_swap_cut_short_gives_the_account_its_session_back() {
        let (root, account, _login) = folders("cut");
        let replaced = account.join(REPLACED);
        std::fs::create_dir_all(&replaced).expect("a directory");
        move_session(&account, &replaced).expect("moves");
        put_back(&account).expect("puts back");
        assert_eq!(session(&account).as_deref(), Some("old"));
        assert!(!replaced.exists());
        // One that has a session keeps it.
        put_back(&account).expect("nothing to do");
        assert_eq!(session(&account).as_deref(), Some("old"));
        std::fs::remove_dir_all(root).expect("cleans up");
    }
}
