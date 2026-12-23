//! What the registered networks say they can do, opened on an empty
//! directory: no account, no login, nothing asked of a network. A word that
//! a network wrongly lacks makes the runner skip its scenarios in silence.

use crm_chat_integration_networks::registry::registry;
use crm_chat_network::vocabulary::{Capabilities, DELETE, DELETE_FOR_ALL};

#[tokio::test(flavor = "multi_thread")]
async fn every_network_but_tiktok_deletes_for_everyone() {
    // Telegram's opens only with an application id; without an account
    // nobody is told it.
    std::env::set_var("TG_ID", "1");
    std::env::set_var("TG_HASH", "none");
    let root = std::env::temp_dir().join(format!("crm-chat-capabilities-{}", std::process::id()));
    let mut only_here = Vec::new();
    for entry in registry() {
        let network = (entry.open)(root.join(entry.name)).await.expect(entry.name);
        let capabilities = Capabilities::of(network.as_ref());
        assert!(capabilities.has(DELETE), "{} deletes nothing", entry.name);
        if !capabilities.has(DELETE_FOR_ALL) {
            only_here.push(entry.name);
        }
    }
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(only_here, ["tiktok"]);
}

/// Signal is only in a runner built with `agpl-signal`. What its account kit
/// does not do is skipped, not failed.
#[cfg(feature = "agpl-signal")]
#[tokio::test]
async fn signal_opens_without_an_account_and_says_what_it_has() {
    use crm_chat_network::vocabulary::{EDIT, MUTE, SCHEDULED, TYPING};
    let entry = registry()
        .into_iter()
        .find(|entry| entry.name == "signal")
        .expect("registered");
    assert!(!entry.peer_offline);
    let root = std::env::temp_dir().join(format!("crm-chat-no-signal-{}", std::process::id()));
    let network = (entry.open)(root.clone()).await.expect("opens");
    assert_eq!(network.restore().await.expect("no account"), []);
    let capabilities = Capabilities::of(network.as_ref());
    assert!([EDIT, TYPING, DELETE_FOR_ALL].map(|word| capabilities.has(word)) == [true; 3]);
    assert!([MUTE, SCHEDULED].map(|word| capabilities.has(word)) == [false; 2]);
    let _ = std::fs::remove_dir_all(root);
}
