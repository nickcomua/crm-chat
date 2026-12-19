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
use crm_chat_network::Network;
use futures::future::BoxFuture;

/// Builds a network on an account's data directory.
pub type Open = fn(PathBuf) -> BoxFuture<'static, Result<Arc<dyn Network>>>;

pub struct Entry {
    /// The name `CRM_CHAT_NETWORKS` uses.
    pub name: &'static str,
    pub open: Open,
    /// Runs without test accounts or configuration (the self-test).
    pub self_test: bool,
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
        },
        // `tiktok/test-a`, `tiktok/test-b`: single accounts as the crate's
        // CLI saves them (`session.json` in the directory), so each is built
        // on a root of its own (`account_root`) and its account id is the
        // directory's name.
        Entry {
            name: "tiktok",
            open: |dir| {
                Box::pin(async move {
                    let root = account_root(&dir, crm_chat_tiktok::session::FILE)?;
                    Ok(Arc::new(crm_chat_tiktok::page::Accounts::new(root)) as Arc<dyn Network>)
                })
            },
            self_test: false,
        },
    ]
}

/// The root to build a network on for the test account directory `dir`.
///
/// A network crate keeps its accounts as `<root>/<account id>/`. A test
/// account's directory is either that root, or one account's own directory
/// (holding `marker`, its session file, as the crates' CLI examples save
/// them). For the latter the network gets a root of its own holding only
/// that account: `<dir's parent>/roots/<name>/<name>`, a link to `dir`. The
/// account id is then `<name>`, and nothing else is opened beside it.
pub fn account_root(dir: &Path, marker: &str) -> Result<PathBuf> {
    if !dir.join(marker).is_file() {
        return Ok(dir.to_path_buf());
    }
    let (Some(parent), Some(name)) = (dir.parent(), dir.file_name()) else {
        anyhow::bail!("{} has no parent directory", dir.display());
    };
    let root = parent.join("roots").join(name);
    let link = root.join(name);
    if std::fs::symlink_metadata(&link).is_err() {
        std::fs::create_dir_all(&root)?;
        let target = dir.canonicalize()?;
        #[cfg(unix)]
        std::os::unix::fs::symlink(&target, &link)?;
        #[cfg(not(unix))]
        anyhow::bail!("single-account directories need symbolic links");
    }
    Ok(root)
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
    fn networks_are_picked_by_name() {
        let root = std::path::Path::new("/nonexistent");
        let picked = pick("self-test", root).expect("picks");
        assert_eq!(picked.len(), 1);
        assert!(picked[0].self_test);
        assert!(pick("self-test, carrier-pigeon", root).is_err());
        assert!(pick("", root).is_err(), "nothing configured there");
        assert!(pick("tiktok", root).is_ok());
    }

    #[test]
    fn a_single_account_directory_gets_a_root_of_its_own() {
        let base = std::env::temp_dir().join(format!(
            "crm-chat-network-half-roots-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let single = base.join("test-a");
        let whole = base.join("a");
        std::fs::create_dir_all(&single).expect("made");
        std::fs::create_dir_all(&whole).expect("made");
        std::fs::write(single.join("session.json"), "{}").expect("written");
        assert_eq!(
            super::account_root(&whole, "session.json").expect("root"),
            whole
        );
        let root = super::account_root(&single, "session.json").expect("root");
        assert_eq!(root, base.join("roots").join("test-a"));
        assert!(root.join("test-a").join("session.json").is_file());
        // Again: the link is there already.
        assert_eq!(
            super::account_root(&single, "session.json").expect("root"),
            root
        );
        std::fs::remove_dir_all(&base).expect("removed");
    }
}
