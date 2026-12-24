//! The account's files on this device, written as every network writes them
//! ([`crm_chat_network::whole`]), with content that has to be waited for.

use std::collections::HashMap;
use std::future::Future;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use crm_chat_network::whole;

type Turn = Arc<tokio::sync::Mutex<()>>;

fn turn(path: &Path) -> Turn {
    static TURNS: OnceLock<Mutex<HashMap<PathBuf, Turn>>> = OnceLock::new();
    let mut turns = TURNS
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    Arc::clone(turns.entry(path.to_owned()).or_default())
}

/// Writes what `content` gives to `path`; nothing when it gives `None`. It is
/// asked once the writers before are done, so content that reads the present
/// state then is never older than what it replaces.
pub(crate) async fn write_whole(
    path: &Path,
    content: impl Future<Output = Option<Vec<u8>>>,
) -> io::Result<()> {
    let turn = turn(path);
    let turn = turn.lock_owned().await;
    let Some(content) = content.await else {
        return Ok(());
    };
    let path = path.to_owned();
    tokio::task::spawn_blocking(move || {
        // Kept until it is written, also when nobody waits for it any more.
        let _turn = turn;
        whole::write(&path, &content)
    })
    .await
    .map_err(io::Error::other)?
}
