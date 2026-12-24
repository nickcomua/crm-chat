//! Ghost mode's rules, from the shells' command to a read mark that still
//! waits for a connection.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use crm_chat_account_kit::fake::Server;
use crm_chat_core::Connection;
use crm_chat_network::peer::{AccountPeer, Conversation, Peer};
use crm_chat_network::{Network, Result};
use crm_chat_share::ghost::Rules;
use crm_chat_share::{run, Hub};
use serde_json::json;

struct One {
    network: Arc<dyn Network>,
    folder: PathBuf,
}

impl Hub for One {
    fn network(&self, _: &str) -> Result<Arc<dyn Network>> {
        Ok(self.network.clone())
    }

    fn stickers(&self) -> Result<PathBuf> {
        Ok(self.folder.join("stickers"))
    }
}

async fn until(network: &dyn Network, id: &str, wanted: Connection) {
    for _ in 0..1000 {
        if network.connection(id).await.expect("open") == wanted {
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("{id} is not {wanted:?}");
}

/// How many read marks went out after ghost mode was set so while one waited.
async fn told(test: &str, everywhere: bool, on: &[&str], off: &[&str]) -> usize {
    let name = format!("crm-chat-ghost-{test}-{}", std::process::id());
    let folder = std::env::temp_dir().join(name);
    let _ = std::fs::remove_dir_all(&folder);
    let server = Server::default();
    Server::save(&folder.join("one"), "a");
    Server::save(&folder.join("two"), "b");
    let network: Arc<dyn Network> = Arc::new(server.accounts(&folder.join("one")));
    let theirs: Arc<dyn Network> = Arc::new(server.accounts(&folder.join("two")));
    for (network, id) in [(&network, "a"), (&theirs, "b")] {
        network.restore().await.expect("restored");
        until(network.as_ref(), id, Connection::Ready).await;
    }
    let b = AccountPeer::new("B", theirs, "b").with_direct("b:a");
    let sent = b.send(&Conversation::Direct, "read me").await;
    sent.expect("sent");
    let mut ids = Vec::new();
    while ids.is_empty() {
        tokio::time::sleep(Duration::from_millis(5)).await;
        let all = network.messages("a", "a:b", None).await.expect("history");
        ids = all.into_iter().map(|message| message.id).collect();
    }
    network.lose_network("a", true).await.expect("lost");
    until(network.as_ref(), "a", Connection::WaitingForNetwork).await;
    network.mark_read("a", "a:b", &ids).await.expect("read");
    let hub = One { network, folder };
    let name = hub.network.network().as_str();
    let rules = |everywhere: bool| {
        json!({
            "everywhere": everywhere,
            "on": on,
            "off": off,
            "accounts": [{ "network": name, "account": "a" }],
        })
    };
    if test == "unkept" {
        // Nothing can be written where a folder is.
        let file = hub.ghost().expect("a place");
        std::fs::create_dir_all(file.join("in the way")).expect("made");
    }
    // Another writer has the file until `release` goes, as a slow disk would.
    let (release, held) = std::sync::mpsc::channel::<()>();
    if test == "slow" {
        let file = hub.ghost().expect("a place");
        let (has, holds) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            crm_chat_network::whole::write_newest(&file, || {
                let _ = has.send(());
                let _ = held.recv();
                None
            })
        });
        holds.recv().expect("held");
    }
    let mut before = std::pin::pin!(run(&hub, "ghost_rules", rules(!everywhere), 0));
    let mut set = std::pin::pin!(run(&hub, "ghost_rules", rules(everywhere), 0));
    if test == "slow" {
        // Nor does a change wait for the one before it to be kept.
        for change in [&mut before, &mut set] {
            let waits = tokio::time::timeout(Duration::from_millis(200), change).await;
            assert!(waits.is_err(), "it was kept without the file");
        }
    } else {
        let set = set.as_mut().await;
        assert_eq!(set.is_err(), test == "unkept", "{set:?}");
    }
    hub.network.lose_network("a", false).await.expect("back");
    until(hub.network.as_ref(), "a", Connection::Ready).await;
    for _ in 0..60 {
        if server.read_marks() > 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let told = server.read_marks();
    if test == "slow" {
        release.send(()).expect("held");
        let (before, set) = tokio::join!(before, set);
        before.and(set).expect("kept");
        let kept = Rules::read(&hub.ghost().expect("a place"));
        assert_eq!(kept.everywhere, everywhere, "the last change is kept");
    }
    hub.network.close().await;
    let _ = std::fs::remove_dir_all(&hub.folder);
    told
}

#[tokio::test]
async fn a_read_mark_that_waits_goes_by_ghost_mode_as_it_is_then() {
    assert_eq!(told("off", false, &[], &[]).await, 1);
    assert_eq!(told("other", false, &["a:c"], &[]).await, 1);
    assert_eq!(told("person", false, &["a:b"], &[]).await, 0);
    assert_eq!(told("everywhere", true, &[], &[]).await, 0);
    assert_eq!(told("never", true, &[], &["a:b"]).await, 1);
}

#[tokio::test]
async fn ghost_mode_that_cannot_be_kept_still_holds_while_the_app_runs() {
    assert_eq!(told("unkept", true, &[], &[]).await, 0);
}

#[tokio::test]
async fn ghost_mode_holds_before_a_slow_disk_has_kept_it() {
    assert_eq!(told("slow", true, &[], &[]).await, 0);
}
