//! Ghost mode where no page runs: which chats the person reads, plays and
//! types in without telling the other side. The page decides
//! (`web/src/ghost.ts`: the chat's own switch, then the person's, then
//! Settings) and tells the shell the outcome with `ghost_rules`. It is kept
//! in a file on this device, so that a reply or a "mark read" from a
//! notification holds to it with the app closed.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crm_chat_network::{Error, GhostRules, Result};
use serde::{Deserialize, Serialize};

use crate::{aside, At, Hub};

/// The file's name, in the app's data folder.
pub const FILE: &str = ".ghost.json";

/// Between a chat's id and its topic's or post's (`crates/telegram/src/threads.rs`).
const THREAD: char = '~';

/// Where ghost mode is on.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Rules {
    /// Everywhere but in `off`.
    pub everywhere: bool,
    /// Chats it is on in, whatever the rest says.
    pub on: Vec<String>,
    /// Private chats with people it is never on with.
    pub off: Vec<String>,
}

impl Rules {
    /// The kept rules; ghost mode off when none were kept. A file that
    /// cannot be read keeps everything to itself: a read mark once sent
    /// cannot be taken back.
    pub fn read(path: &Path) -> Self {
        match std::fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|_| Self::hidden()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(_) => Self::hidden(),
        }
    }

    fn hidden() -> Self {
        Self {
            everywhere: true,
            ..Self::default()
        }
    }

    /// As the networks go by them.
    pub fn shared(self) -> GhostRules {
        Arc::new(move |chat| self.hold(chat))
    }

    /// Whether ghost mode is on in a chat, or in the chat of a thread.
    pub fn hold(&self, chat_id: &str) -> bool {
        let chat = chat_id.split(THREAD).next().unwrap_or(chat_id);
        let names = |list: &[String]| list.iter().any(|id| id == chat_id || id == chat);
        names(&self.on) || (self.everywhere && !names(&self.off))
    }
}

/// `ghost_rules`: the rules, and the accounts that are here.
#[derive(Debug, Clone, Deserialize)]
pub struct Told {
    #[serde(flatten)]
    pub rules: Rules,
    #[serde(default)]
    pub accounts: Vec<At>,
}

/// The last rules asked for, by the file they are kept in.
fn newest() -> MutexGuard<'static, BTreeMap<PathBuf, Rules>> {
    static NEWEST: Mutex<BTreeMap<PathBuf, Rules>> = Mutex::new(BTreeMap::new());
    NEWEST.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Tells every account of the rules (a read mark may still wait there to be
/// sent), keeps them, and has it stay hidden, or show again, as the general
/// switch says: what a client says by itself (that the account
/// is online or active) is said to everybody at once.
pub async fn set(hub: &dyn Hub, told: Told) -> Result<()> {
    let path = hub.ghost();
    let file = path.as_ref().ok().cloned();
    // Before they are kept: a slow disk would let a read mark out meanwhile,
    // and the switch is on in the page, kept or not.
    {
        // In the order they were asked for: what is kept, and what the
        // accounts go by, is the last one.
        let mut newest = newest();
        if let Some(file) = &file {
            newest.insert(file.clone(), told.rules.clone());
        }
        let rules = told.rules.clone().shared();
        // One that is not open now is told when the page starts with it.
        for At {
            network, account, ..
        } in &told.accounts
        {
            if let Ok(network) = hub.network(network) {
                network.ghost_rules(account, Arc::clone(&rules));
            }
        }
    }
    let given = told.rules;
    // A change made meanwhile goes before this one.
    let now = move || {
        let newer = file.as_ref().and_then(|file| newest().get(file).cloned());
        newer.unwrap_or_else(|| given.clone())
    };
    let kept = match path {
        Ok(path) => {
            let now = now.clone();
            aside(move || keep(&path, now)).await
        }
        Err(error) => Err(error),
    };
    for At {
        network, account, ..
    } in &told.accounts
    {
        if let Ok(network) = hub.network(network) {
            let _ = network.stay_hidden(account, now().everywhere).await;
        }
    }
    kept
}

/// Written whole or not at all: a half-written file would hide everything.
/// `rules` is asked once the writers before are done.
fn keep(path: &Path, rules: impl FnOnce() -> Rules) -> Result<()> {
    let failed = |error: std::io::Error| Error::new(format!("ghost mode was not kept: {error}"));
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(failed)?;
    }
    let mut written = Ok(());
    crm_chat_network::whole::write_newest(path, || {
        serde_json::to_vec(&rules())
            .map_err(|error| written = Err(Error::new(error.to_string())))
            .ok()
    })
    .map_err(failed)?;
    written
}

#[cfg(test)]
mod tests {
    use super::Rules;

    fn rules(everywhere: bool, on: &[&str], off: &[&str]) -> Rules {
        let list = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect();
        Rules {
            everywhere,
            on: list(on),
            off: list(off),
        }
    }

    #[test]
    fn a_chat_goes_before_a_person_and_a_person_before_settings() {
        assert!(!Rules::default().hold("a:1"));
        let everywhere = rules(true, &["a:2"], &["a:1", "a:2"]);
        assert!(everywhere.hold("a:3"));
        assert!(!everywhere.hold("a:1"));
        assert!(everywhere.hold("a:2"));
        let one = rules(false, &["a:1"], &[]);
        assert!(one.hold("a:1") && !one.hold("a:11"));
    }

    #[test]
    fn a_thread_is_as_its_chat() {
        let one = rules(false, &["a:-100", "a:-200~7"], &[]);
        assert!(one.hold("a:-100~5"));
        assert!(one.hold("a:-200~7") && !one.hold("a:-200~8") && !one.hold("a:-200"));
    }

    #[test]
    fn a_file_that_cannot_be_read_tells_nobody_anything() {
        let path = std::env::temp_dir().join(format!("crm-ghost-{}.json", std::process::id()));
        assert_eq!(Rules::read(&path), Rules::default());
        std::fs::write(&path, b"{").expect("written");
        assert!(Rules::read(&path).hold("a:1"));
        let kept = rules(true, &[], &["a:1"]);
        super::keep(&path, || kept.clone()).expect("kept");
        assert_eq!(Rules::read(&path), kept);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn rules_that_cannot_be_kept_leave_the_ones_before() {
        let name = format!("crm-chat-ghost-fails-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&folder);
        let path = folder.join("ghost.json");
        let all = rules(true, &[], &[]);
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| super::keep(&path, || all.clone()).expect("kept"));
            }
        });
        let before = std::fs::read(&path).unwrap();
        std::fs::create_dir(folder.join(format!("ghost.json.{}.tmp", std::process::id()))).unwrap();
        assert!(super::keep(&path, || rules(false, &[], &[])).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
