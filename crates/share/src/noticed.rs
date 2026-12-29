//! Chats read from their notification in ghost mode, on a network that would
//! tell the sender: they are read on this device only, and what was read here
//! the page keeps (`web/src/readHere.ts`). It may not run then, so until it
//! asks (`read_here`) the chats wait in a file.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use crm_chat_network::{Error, Result};
use serde::Deserialize;

use crate::{aside, Hub};

/// The file's name, in the app's data folder.
pub const FILE: &str = ".read-here.json";

/// Chats by id, each read up to a time (Unix seconds).
pub type Reads = BTreeMap<String, i64>;

/// `read_here`: what the page has of an earlier answer, and keeps itself now.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Taken {
    #[serde(default)]
    pub taken: Reads,
}

/// One change at a time: each reads the file and writes it whole.
fn turn() -> MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    TURN.lock().unwrap_or_else(PoisonError::into_inner)
}

fn failed(error: std::io::Error) -> Error {
    Error::new(format!("what was read here was not kept: {error}"))
}

/// What waits; nothing in a file that cannot be read as ours.
fn waiting(path: &Path) -> Result<Reads> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes).unwrap_or_default()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Reads::new()),
        Err(error) => Err(failed(error)),
    }
}

fn keep(path: &Path, reads: &Reads) -> Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(failed)?;
    }
    crm_chat_network::whole::write_newest(path, || serde_json::to_vec(reads).ok()).map_err(failed)
}

/// A chat was read here, up to `at`.
pub fn add(path: &Path, chat_id: &str, at: i64) -> Result<()> {
    let _turn = turn();
    let mut reads = waiting(path)?;
    let upto = reads.entry(chat_id.to_owned()).or_insert(at);
    *upto = at.max(*upto);
    keep(path, &reads)
}

/// Forgets what the page took, and answers what waits still.
pub fn take(path: &Path, taken: &Reads) -> Result<Reads> {
    let _turn = turn();
    let mut reads = waiting(path)?;
    let before = reads.len();
    // One read further since is news to the page.
    reads.retain(|chat, at| taken.get(chat).is_none_or(|taken| *at > *taken));
    if reads.len() != before {
        keep(path, &reads)?;
    }
    Ok(reads)
}

pub(crate) async fn run(hub: &dyn Hub, asked: Taken) -> Result<Reads> {
    let path: PathBuf = hub.read_here()?;
    aside(move || take(&path, &asked.taken)).await
}

#[cfg(test)]
mod tests {
    use super::{add, take, Reads, FILE};

    #[test]
    fn a_chat_waits_until_the_page_took_it() {
        let folder = std::env::temp_dir().join(format!("crm-chat-noticed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let path = folder.join(FILE);
        let none = Reads::new();
        assert_eq!(take(&path, &none).expect("no file"), none);
        add(&path, "a:1", 10).expect("kept");
        add(&path, "a:2", 20).expect("kept");
        // An older notification takes nothing back.
        add(&path, "a:1", 5).expect("kept");
        let first = take(&path, &none).expect("waiting");
        assert_eq!(first, Reads::from([("a:1".into(), 10), ("a:2".into(), 20)]));
        // Asked again before the page had it: still there.
        assert_eq!(take(&path, &none).expect("waiting"), first);
        add(&path, "a:2", 30).expect("kept");
        let since = Reads::from([("a:2".into(), 30)]);
        assert_eq!(take(&path, &first).expect("waiting"), since);
        assert_eq!(take(&path, &since).expect("waiting"), none);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
