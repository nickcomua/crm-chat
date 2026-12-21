//! The mock network, for the UI half of the scenarios (decision 7 of
//! `docs/plans/network-contract.md`): built only with the `mock-network`
//! feature, so a release build never has it.
//!
//! It registers the mock with the dispatcher (`dispatch.rs`), which answers
//! its commands, starts the mock's control port (`CRM_CHAT_MOCK_PORT`, for
//! the UI half's runner, `integration/ui/`), and adds the test-only
//! commands, allowed at start by `dispatch::allow` (`build.rs` puts them in
//! the app manifest under the same feature).
//!
//! **Its identity.** The page has no "mock" network, so the mock poses as a
//! real one: `CRM_CHAT_MOCK_AS` (a network's lowercase name), Telegram by
//! default, whose page has every feature. It is registered after every real
//! network, and the dispatcher keeps one network per name, the later
//! (`Registry::new`): the mock stands in for the network it poses as, whose
//! contract commands all reach the mock. "The UI half" in
//! `docs/plans/network-contract.md` has the reasons.

use crate::dispatch::Make;

/// The test-only commands this module adds.
pub(crate) const TEST_COMMANDS: &[&str] = &[
    "test_shown_notices",
    "test_shown_reminders",
    "test_advance_clock",
];

/// The network the mock poses as: `CRM_CHAT_MOCK_AS`, else Telegram.
fn pose() -> crm_chat_core::Network {
    let wanted = std::env::var("CRM_CHAT_MOCK_AS").unwrap_or_default();
    crm_chat_core::Network::ALL
        .into_iter()
        .find(|network| network.as_str() == wanted)
        .unwrap_or_else(|| {
            if !wanted.is_empty() {
                eprintln!(
                    "mock-network: CRM_CHAT_MOCK_AS={wanted} is no network; posing as telegram"
                );
            }
            crm_chat_core::Network::Telegram
        })
}

/// The mock's registration: its world in `CRM_CHAT_MOCK_ROOT`, else
/// `<app data>/mock/`. Its control port starts with it.
pub(crate) fn registration() -> Option<Make> {
    Some(|data| {
        let root = std::env::var_os("CRM_CHAT_MOCK_ROOT")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| data.join("mock"));
        let mock = crm_chat_mock_network::MockNetwork::posing_as(root, pose());
        let control = mock.clone();
        tauri::async_runtime::spawn(async move {
            if let Err(error) = control.start_control().await {
                eprintln!("mock-network: no control port: {error}");
            }
        });
        std::sync::Arc::new(mock)
    })
}

/// Shows `CRM_CHAT_MOCK_PAGE` (a file of the page's) in place of the page,
/// when set: the UI half's browser shells run the page in the browser, with
/// this app behind it (`integration/ui/bridge.mjs`), so it must not run here
/// too.
pub(crate) fn choose_page(context: &mut tauri::Context) {
    let Some(page) = std::env::var_os("CRM_CHAT_MOCK_PAGE") else {
        return;
    };
    for window in &mut context.config_mut().app.windows {
        window.url = tauri::WebviewUrl::App(page.clone().into());
    }
}

/// What notifications are up (`notifier.rs`), for a test to check without
/// the operating system's.
#[tauri::command]
pub(crate) async fn test_shown_notices() -> crm_chat_network::notices::Shown {
    crate::notifier::shown()
}

/// The reminders notified of in this run (`later.rs`).
static REMINDED: std::sync::Mutex<Vec<crm_chat_core::Reminder>> = std::sync::Mutex::new(Vec::new());

pub(crate) fn reminded(reminder: &crm_chat_core::Reminder) {
    REMINDED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .push(reminder.clone());
}

#[tauri::command]
pub(crate) async fn test_shown_reminders() -> Vec<crm_chat_core::Reminder> {
    REMINDED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
}

/// How far `later.rs`'s clock is ahead of the real one, in seconds.
pub(crate) static CLOCK_AHEAD: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

/// Moves the reminders' clock on, for a test that cannot wait an hour.
#[tauri::command]
pub(crate) async fn test_advance_clock(seconds: i64) {
    CLOCK_AHEAD.fetch_add(seconds, std::sync::atomic::Ordering::SeqCst);
    crate::later::CHANGED.notify_one();
}

/// The test-only commands' handler.
pub(crate) fn commands() -> crate::networks::Handler {
    Box::new(tauri::generate_handler![
        test_shown_notices,
        test_shown_reminders,
        test_advance_clock
    ])
}
