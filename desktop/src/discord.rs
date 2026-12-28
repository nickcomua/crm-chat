//! Discord in the desktop and Android shells. Discord is on the network
//! contract (`crm_chat_discord::page::Accounts` behind
//! `crm_chat_network::Network`, `crates/discord/src/network.rs`), so the
//! dispatcher (`dispatch.rs`) answers every `discord_<command>` of the
//! page, `discord_save_file` included. What stays here is what the shell
//! does besides: the one instance the dispatcher and the shell share, its
//! closing as the app ends, and serving its files for `tdfile:` (`lib.rs`).
//! Each account lives in `<app data>/discord/<account id>/`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use crm_chat_discord::page::Accounts;

static ACCOUNTS: OnceLock<Arc<Accounts>> = OnceLock::new();

/// The accounts under `root` (the app data directory's `discord`), made if
/// they are not yet. The dispatcher's registration makes them
/// (`dispatch.rs`).
pub(crate) fn accounts_at(root: std::path::PathBuf) -> Arc<Accounts> {
    Arc::clone(ACCOUNTS.get_or_init(|| {
        let accounts = Accounts::new(root);
        accounts.set_hidden(HIDDEN.load(Ordering::SeqCst));
        Arc::new(accounts)
    }))
}

/// The app is out of sight, for accounts not made yet.
static HIDDEN: AtomicBool = AtomicBool::new(false);

/// The app left the screen or came back (Android's `push.rs`, the desktop's
/// `background.rs`): nothing is asked for its rows meanwhile.
pub(crate) fn set_hidden(hidden: bool) {
    HIDDEN.store(hidden, Ordering::SeqCst);
    if let Some(accounts) = ACCOUNTS.get() {
        accounts.set_hidden(hidden);
    }
}

/// Disconnects the open accounts as the app ends (see `run` in `lib.rs`).
pub(crate) async fn close() {
    if let Some(accounts) = ACCOUNTS.get() {
        accounts.close().await;
    }
}

/// Where a Discord account's file is, downloading it first, when `account`
/// is an open Discord account: `tdfile:` in `lib.rs` serves files past the
/// page's base64 limit from there. `None` for any other account.
pub(crate) async fn file_path_if_owned(
    account: &str,
    file_id: i32,
) -> Option<Result<String, String>> {
    ACCOUNTS.get()?.file_path_if_open(account, file_id).await
}
