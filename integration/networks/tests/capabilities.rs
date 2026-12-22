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
