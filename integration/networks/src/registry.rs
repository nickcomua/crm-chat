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
        Entry {
            name: "whatsapp",
            open: |dir| Box::pin(async move { whatsapp(dir) }),
            self_test: false,
        },
    ]
}

/// WhatsApp's accounts on `dir`. A test account's directory is one linked
/// device (`session.db` in it, as `crates/whatsapp/examples/cli.rs` links
/// them), while `page::Accounts` keeps each account in a directory of its
/// root: such a directory is reached through a link in a root of its own
/// (under the system's temporary directory), the account id being the
/// directory's name (`a`, `b`). Any other directory (the login
/// scenarios' fresh one) is the root itself.
fn whatsapp(dir: PathBuf) -> Result<Arc<dyn Network>> {
    use crm_chat_whatsapp::page::Accounts;
    if !dir.join("session.db").is_file() {
        return Ok(Arc::new(Accounts::new(dir)));
    }
    let dir = dir.canonicalize()?;
    let name = dir
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| anyhow::anyhow!("{} has no name", dir.display()))?
        .to_owned();
    let root = std::env::temp_dir()
        .join("crm-chat-network-half")
        .join(format!("whatsapp-{:016x}", fnv(&dir.to_string_lossy())));
    std::fs::create_dir_all(&root)?;
    let link = root.join(&name);
    if std::fs::read_link(&link).ok().as_deref() != Some(dir.as_path()) {
        let _ = std::fs::remove_file(&link);
        std::os::unix::fs::symlink(&dir, &link)?;
    }
    Ok(Arc::new(Accounts::new(root)))
}

/// A stable name for a path (FNV-1a).
fn fnv(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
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
    }
}
