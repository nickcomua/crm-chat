//! The mock network, for the UI half of the scenarios (decision 7 of
//! `docs/plans/network-contract.md`): built only with the `mock-network`
//! feature, so a release build never has it.
//!
//! It registers the mock with the dispatcher (`dispatch.rs`), which answers
//! its `mock_<command>`s, and adds the test-only commands, allowed at start
//! by `dispatch::allow` (`build.rs` puts them in the app manifest under the
//! same feature).

use crate::dispatch::Make;

/// The test-only commands this module adds.
pub(crate) const TEST_COMMANDS: &[&str] = &["test_shown_notices"];

/// The mock's registration: its accounts in `<app data>/mock/`.
pub(crate) fn registration() -> Option<Make> {
    // TODO(crm-chat-mock-network): once crates/mock-network is in the
    // workspace, uncomment its dependency in desktop/Cargo.toml and this line:
    // return Some(|data| {
    //     std::sync::Arc::new(crm_chat_mock_network::MockNetwork::new(data.join("mock")))
    // });
    None
}

/// What notifications are up (`notifier.rs`), for a test to check without
/// the operating system's.
#[tauri::command]
pub(crate) async fn test_shown_notices() -> crm_chat_network::notices::Shown {
    crate::notifier::shown()
}

/// The test-only commands' handler.
pub(crate) fn commands() -> crate::networks::Handler {
    Box::new(tauri::generate_handler![test_shown_notices])
}
