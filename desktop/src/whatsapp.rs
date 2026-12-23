//! WhatsApp in the shell: its accounts, and what Android tells them. The
//! commands (`whatsapp_<command>`) are the contract's, answered through
//! `crm_chat_network::Network` by the dispatcher (`dispatch.rs`); each account
//! lives in `<app data>/whatsapp/<account id>/`.

use std::sync::{Arc, OnceLock};

use crm_chat_whatsapp::page::Accounts;

static ACCOUNTS: OnceLock<Arc<Accounts>> = OnceLock::new();

/// Disconnects the open accounts as the app ends (see `run` in `lib.rs`).
pub(crate) async fn close() {
    if let Some(accounts) = ACCOUNTS.get() {
        accounts.close().await;
    }
}

/// The accounts under `root` (the app data directory's `whatsapp`), made if
/// they are not yet: Android's push handling opens them without a window
/// (`push.rs`).
pub(crate) fn accounts_at(root: std::path::PathBuf) -> Arc<Accounts> {
    Arc::clone(ACCOUNTS.get_or_init(|| {
        let accounts = Accounts::new(root);
        #[cfg(target_os = "android")]
        accounts.set_hidden(HIDDEN.load(std::sync::atomic::Ordering::SeqCst));
        Arc::new(accounts)
    }))
}

/// Android's app is in the background, for accounts not made yet.
#[cfg(target_os = "android")]
static HIDDEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Android's app went to the background or came back (`push.rs`): no account
/// shows online there. Answers at once; WhatsApp is told behind it.
#[cfg(target_os = "android")]
pub(crate) fn set_hidden(hidden: bool) {
    HIDDEN.store(hidden, std::sync::atomic::Ordering::SeqCst);
    let Some(accounts) = ACCOUNTS.get() else {
        return;
    };
    accounts.set_hidden(hidden);
    let accounts = Arc::clone(accounts);
    tauri::async_runtime::spawn(async move { accounts.tell_hidden().await });
}
