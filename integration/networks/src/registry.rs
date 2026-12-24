//! The networks the runner knows: how each is built on a saved account's
//! data directory. A network crate joins once it implements
//! `crm_chat_network::Network` (decision 11): add an [`Entry`] whose `open`
//! builds it on the directory (Telegram also needs its API id and hash, from
//! the environment).
//!
//! `self-test` is not a network: it is `crm_chat_network::testing::Everything`
//! (every capability, its capability methods failing, A and B not linked),
//! so the runner itself can be run and its reports read before any network
//! is on the trait. Its results say nothing about a network.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Result;
use crm_chat_network::vocabulary::{
    ALBUM_MESSAGES, CHAT_TIMER, DELETE_FOR_BOTH, MEDIA_CAPTIONS, MIXED_FILES,
};
use crm_chat_network::Network;
use futures::future::BoxFuture;

use crate::hands::OpenHands;

/// Builds a network on an account's data directory.
pub type Open = fn(PathBuf) -> BoxFuture<'static, Result<Arc<dyn Network>>>;

pub struct Entry {
    /// The name `CRM_CHAT_NETWORKS` uses.
    pub name: &'static str,
    pub open: Open,
    /// Runs without test accounts or configuration (the self-test).
    pub self_test: bool,
    /// B going offline takes all of B offline (`peerOffline`). Not on
    /// WhatsApp: B is a linked device, and the account's phone stays online
    /// and receives (and marks delivered) for it.
    pub peer_offline: bool,
    /// What the network's scenarios may need that no capability tells
    /// (`vocabulary::TEST_ONLY`): `deleteForBoth`, `mediaCaptions`,
    /// `chatTimer`, `albumMessages`, `mixedFiles`.
    pub also: &'static [&'static str],
    /// B's account with what the trait has no call for ([`crate::hands`]).
    pub hands: Option<OpenHands>,
}

/// Every network the runner can run.
pub fn registry() -> Vec<Entry> {
    vec![
        Entry {
            name: "self-test",
            open: |_| {
                Box::pin(async {
                    Ok(Arc::new(crm_chat_network::testing::Everything::default())
                        as Arc<dyn Network>)
                })
            },
            self_test: true,
            peer_offline: true,
            also: &[DELETE_FOR_BOTH, MEDIA_CAPTIONS],
            hands: None,
        },
        Entry {
            name: "instagram",
            open: |dir| {
                Box::pin(async move {
                    let root = accounts_root("instagram", &dir, "session.json")?;
                    Ok(Arc::new(crm_chat_instagram::page::Accounts::new(root)) as Arc<dyn Network>)
                })
            },
            self_test: false,
            peer_offline: true,
            // Its captions go as messages of their own.
            also: &[],
            hands: None,
        },
        Entry {
            // `a/`, `b/`: one account each, as `crates/messenger/examples/cli.rs`
            // saves them (`session.json` in the directory).
            name: "messenger",
            open: |dir| {
                Box::pin(async move {
                    let root = accounts_root("messenger", &dir, "session.json")?;
                    Ok(Arc::new(crm_chat_messenger::page::Accounts::new(
                        root,
                        crm_chat_messenger::ReceiptPolicy::All,
                    )) as Arc<dyn Network>)
                })
            },
            self_test: false,
            peer_offline: true,
            also: &[MEDIA_CAPTIONS],
            hands: None,
        },
        Entry {
            // A test account's directory is one linked device (`session.db`
            // in it, as `crates/whatsapp/examples/cli.rs` links them).
            name: "whatsapp",
            open: |dir| {
                Box::pin(async move {
                    let root = accounts_root("whatsapp", &dir, "session.db")?;
                    Ok(Arc::new(crm_chat_whatsapp::page::Accounts::new(root)) as Arc<dyn Network>)
                })
            },
            self_test: false,
            peer_offline: false,
            also: &[MEDIA_CAPTIONS, CHAT_TIMER, ALBUM_MESSAGES],
            hands: Some(crate::hands::whatsapp),
        },
        // `tiktok/test-a`, `tiktok/test-b`: single accounts as the crate's
        // CLI saves them (`session.json` in the directory).
        Entry {
            name: "tiktok",
            open: |dir| {
                Box::pin(async move {
                    let root = accounts_root("tiktok", &dir, crm_chat_tiktok::session::FILE)?;
                    Ok(Arc::new(crm_chat_tiktok::page::Accounts::new(root)) as Arc<dyn Network>)
                })
            },
            self_test: false,
            peer_offline: true,
            also: &[MEDIA_CAPTIONS],
            hands: None,
        },
        Entry {
            name: "discord",
            open: |dir| Box::pin(async move { Ok(discord(&dir)) }),
            self_test: false,
            peer_offline: true,
            also: &[MEDIA_CAPTIONS, MIXED_FILES],
            hands: None,
        },
        Entry {
            // `a/`, `b/`, …: one TDLib database each (`td.binlog` in it).
            // Needs TG_ID and TG_HASH.
            name: "telegram",
            open: |dir| Box::pin(async move { telegram(&dir) }),
            self_test: false,
            peer_offline: true,
            also: &[DELETE_FOR_BOTH, MEDIA_CAPTIONS, ALBUM_MESSAGES],
            hands: Some(crate::hands::telegram),
        },
        #[cfg(feature = "agpl-signal")]
        Entry {
            // `a/`, `b/`: one linked device each (`account.json` in it, as
            // the app links them). A login may run in one place at a time.
            name: "signal",
            open: |dir| Box::pin(async move { Ok(signal_network(&dir)? as Arc<dyn Network>) }),
            self_test: false,
            // B's phone stays online and receives for it.
            peer_offline: false,
            // Several files are one message, of any kinds.
            also: &[MEDIA_CAPTIONS, CHAT_TIMER, MIXED_FILES],
            hands: Some(crate::hands::signal),
        },
    ]
}

#[cfg(feature = "agpl-signal")]
pub fn signal_network(
    dir: &Path,
) -> Result<Arc<crm_chat_signal::Accounts<crm_chat_signal::Signal>>> {
    let root = accounts_root("signal", dir, "account.json")?;
    Ok(Arc::new(crm_chat_signal::accounts(root)))
}

/// The one TDLib client of the process (TDLib's receiver is one per
/// process), on a private temporary root, with the application's
/// credentials from `TG_ID` and `TG_HASH`. It keeps notifications, for the
/// push scenarios.
fn telegram_client() -> Result<(Arc<crm_chat_telegram::Client>, i32, String)> {
    static CLIENT: std::sync::OnceLock<Arc<crm_chat_telegram::Client>> = std::sync::OnceLock::new();
    let api_id = std::env::var("TG_ID")
        .map_err(|_| anyhow::anyhow!("TG_ID is unset (run under secretspec)"))?
        .trim()
        .parse::<i32>()
        .map_err(|_| anyhow::anyhow!("TG_ID is not a Telegram application id"))?;
    let api_hash = std::env::var("TG_HASH")
        .map_err(|_| anyhow::anyhow!("TG_HASH is unset (run under secretspec)"))?
        .trim()
        .to_owned();
    if let Some(client) = CLIENT.get() {
        return Ok((client.clone(), api_id, api_hash));
    }
    let root = std::env::temp_dir().join(format!(
        "crm-chat-network-half-telegram-{}",
        std::process::id()
    ));
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(&root)?;
    let client = Arc::new(crm_chat_telegram::Client::open(root).map_err(anyhow::Error::msg)?);
    client.enable_push();
    Ok((CLIENT.get_or_init(|| client).clone(), api_id, api_hash))
}

/// Telegram on a test account's directory: the account (its TDLib database
/// linked into the client's root under the directory's name, which is the
/// account id), or, for any other directory (`login/`), the accounts it
/// logs in, made in the client's root. Each is a network of its own on the
/// one client, so closing one leaves the others open.
fn telegram(dir: &Path) -> Result<Arc<dyn Network>> {
    Ok(telegram_network(dir)?)
}

/// [`telegram`], as itself: for checks that need its test hooks.
pub fn telegram_network(dir: &Path) -> Result<Arc<crm_chat_telegram::Telegram>> {
    use crm_chat_telegram::Telegram;
    let (client, api_id, api_hash) = telegram_client()?;
    if !dir.join("td.binlog").is_file() {
        return Ok(Arc::new(Telegram::accounts(client, api_id, api_hash, [])));
    }
    let dir = dir.canonicalize()?;
    let name = dir
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| anyhow::anyhow!("{} names no account", dir.display()))?
        .to_owned();
    let link = client.root().join(&name);
    if !link.exists() {
        #[cfg(unix)]
        std::os::unix::fs::symlink(&dir, &link)?;
        #[cfg(not(unix))]
        anyhow::bail!("linking an account directory needs a Unix system");
    }
    Ok(Arc::new(Telegram::accounts(
        client,
        api_id,
        api_hash,
        [name],
    )))
}

/// The directory a network's `Accounts` is built on for `dir`. A saved
/// account's directory (`a/`, `b/`, holding `marker`, its session) is one
/// account, while the crate keeps one account per subdirectory of its
/// root: so the root is a fresh private directory holding only a link to
/// it, named as the directory (the account id is `a`, `b`, …), and
/// `restore` opens that account alone. Any other directory (`login/`, made
/// empty by the login scenarios) is the root itself.
pub fn accounts_root(network: &str, dir: &Path, marker: &str) -> Result<PathBuf> {
    if !dir.join(marker).is_file() {
        return Ok(dir.to_owned());
    }
    // The link must not depend on the working directory.
    let dir = dir.canonicalize()?;
    let name = dir
        .file_name()
        .ok_or_else(|| anyhow::anyhow!("{} names no account", dir.display()))?;
    let root = std::env::temp_dir().join(format!(
        "crm-chat-network-half-{network}-{}-{}",
        std::process::id(),
        name.to_string_lossy()
    ));
    let link = root.join(name);
    if !link.exists() {
        let mut builder = std::fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&root)?;
        #[cfg(unix)]
        std::os::unix::fs::symlink(&dir, &link)?;
        #[cfg(not(unix))]
        anyhow::bail!("linking an account directory needs a Unix system");
    }
    Ok(root)
}

/// Discord on a test account's directory: the account's own directory (its
/// `session.json` in it, the account id its name), or a directory of
/// accounts (`login/`).
fn discord(dir: &Path) -> Arc<dyn Network> {
    use crm_chat_discord::page::Accounts;
    if dir.join("session.json").exists() {
        Arc::new(Accounts::single(dir))
    } else {
        Arc::new(Accounts::new(dir))
    }
}

/// The entries `CRM_CHAT_NETWORKS` (comma-separated) picks; every one
/// with test accounts under `root` when it is empty.
pub fn pick(wanted: &str, root: &Path) -> Result<Vec<Entry>> {
    let all = registry();
    let names: Vec<&str> = wanted
        .split(',')
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .collect();
    if names.is_empty() {
        let found: Vec<Entry> = all
            .into_iter()
            .filter(|entry| {
                !entry.self_test && root.join(entry.name).join(crate::config::FILE).exists()
            })
            .collect();
        anyhow::ensure!(
            !found.is_empty(),
            "no network has test accounts under {} (set CRM_CHAT_NETWORKS, e.g. self-test)",
            root.display()
        );
        return Ok(found);
    }
    let known: Vec<&str> = all.iter().map(|e| e.name).collect();
    for name in &names {
        anyhow::ensure!(
            known.contains(name),
            "no network {name:?} in the runner (it knows {})",
            known.join(", ")
        );
    }
    Ok(all
        .into_iter()
        .filter(|e| names.contains(&e.name))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::pick;

    #[test]
    fn an_account_directory_gets_a_root_of_its_own() {
        let dir = std::env::temp_dir().join(format!(
            "crm-chat-network-half-registry-test-{}",
            std::process::id()
        ));
        let account = dir.join("a");
        std::fs::create_dir_all(&account).expect("made");
        // No session: the directory is a root (a login's).
        assert_eq!(
            super::accounts_root("test", &account, "session.json").expect("root"),
            account
        );
        std::fs::write(account.join("session.json"), "{}").expect("written");
        let root = super::accounts_root("test", &account, "session.json").expect("root");
        assert_ne!(root, account);
        assert!(root.join("a").join("session.json").is_file());
        assert_eq!(
            super::accounts_root("test", &account, "session.json").expect("again"),
            root
        );
        std::fs::remove_dir_all(&root).expect("removed");
        std::fs::remove_dir_all(&dir).expect("removed");
    }

    #[test]
    fn networks_are_picked_by_name() {
        let root = std::path::Path::new("/nonexistent");
        let picked = pick("self-test", root).expect("picks");
        assert_eq!(picked.len(), 1);
        assert!(picked[0].self_test);
        assert!(pick("self-test, carrier-pigeon", root).is_err());
        assert!(pick("", root).is_err(), "nothing configured there");
        assert!(pick("tiktok", root).is_ok());
    }
}
