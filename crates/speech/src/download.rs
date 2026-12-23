//! Fetching a model: one address, one checksum, and on disk under its own
//! name only when it is whole.

use std::future::Future;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crm_chat_chrome_net::wreq;
use futures_util::StreamExt;
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;

use crate::catalog::ModelFile;

/// No more than this between two pieces of a file.
const SILENCE: Duration = Duration::from_secs(30);

/// How often a wait looks whether it is still wanted.
const LOOK: Duration = Duration::from_millis(200);

/// The unpacked file is at most this many times the packed one: a guard
/// against one that would fill the disk.
const MOST_UNPACKED: u64 = 20;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Stopped {
    Cancelled,
    Failed(String),
}

fn disk(_: std::io::Error) -> Stopped {
    Stopped::Failed("The model could not be saved: is there room on this device?".into())
}

fn network<E>(_: E) -> Stopped {
    Stopped::Failed("The model could not be downloaded. Check the connection and try again.".into())
}

fn client() -> Result<wreq::Client, Stopped> {
    crm_chat_chrome_net::current_client_builder()
        // The files are served from the site's own storage.
        .redirect(wreq::redirect::Policy::limited(5))
        .connect_timeout(SILENCE)
        .build()
        .map_err(network)
}

/// Waits for `work` unless it is cancelled or nothing comes for too long.
async fn wanted<T>(work: impl Future<Output = T>, cancelled: &AtomicBool) -> Result<T, Stopped> {
    let mut work = std::pin::pin!(work);
    let mut waited = Duration::ZERO;
    loop {
        if cancelled.load(Ordering::Relaxed) {
            return Err(Stopped::Cancelled);
        }
        if let Ok(done) = tokio::time::timeout(LOOK, &mut work).await {
            return Ok(done);
        }
        waited += LOOK;
        if waited > SILENCE {
            return Err(network(()));
        }
    }
}

/// Puts `file` from `url` into `folder` as [`ModelFile::stored`]. `more` is
/// told of every piece's size.
pub(crate) async fn fetch(
    url: &str,
    file: &ModelFile,
    folder: &Path,
    cancelled: &AtomicBool,
    more: &(dyn Fn(u64) + Sync),
) -> Result<(), Stopped> {
    tokio::fs::create_dir_all(folder).await.map_err(disk)?;
    let packed = folder.join(format!("{}.part", file.stored()));
    let result = async {
        receive(url, file, &packed, cancelled, more).await?;
        let (from, to) = (packed.clone(), folder.join(file.stored()));
        let most = file.bytes * MOST_UNPACKED;
        tokio::task::spawn_blocking(move || unpack(&from, &to, most))
            .await
            .map_err(network)?
    }
    .await;
    let _ = tokio::fs::remove_file(&packed).await;
    result
}

async fn receive(
    url: &str,
    file: &ModelFile,
    to: &Path,
    cancelled: &AtomicBool,
    more: &(dyn Fn(u64) + Sync),
) -> Result<(), Stopped> {
    let request = client()?.get(url).send();
    let response = wanted(request, cancelled)
        .await?
        .and_then(wreq::Response::error_for_status)
        .map_err(network)?;
    let mut body = std::pin::pin!(response.bytes_stream());
    let mut out = tokio::fs::File::create(to).await.map_err(disk)?;
    let mut sum = Sha256::new();
    let mut size = 0u64;
    while let Some(piece) = wanted(body.next(), cancelled).await? {
        let piece = piece.map_err(network)?;
        size += piece.len() as u64;
        if size > file.bytes {
            return Err(other_file());
        }
        sum.update(&piece);
        out.write_all(&piece).await.map_err(disk)?;
        more(piece.len() as u64);
    }
    out.flush().await.map_err(disk)?;
    let sum: String = sum.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if size != file.bytes || sum != file.sha256 {
        return Err(other_file());
    }
    Ok(())
}

fn other_file() -> Stopped {
    Stopped::Failed("What was downloaded is not the model it should be, so it was deleted.".into())
}

fn unpack(from: &Path, to: &Path, most: u64) -> Result<(), Stopped> {
    let new: PathBuf = to.with_extension("new");
    let result = (|| {
        let packed = std::fs::File::open(from).map_err(disk)?;
        let mut out = std::fs::File::create(&new).map_err(disk)?;
        let mut unpacked = flate2::read::MultiGzDecoder::new(packed).take(most + 1);
        let size = std::io::copy(&mut unpacked, &mut out).map_err(disk)?;
        if size > most {
            return Err(other_file());
        }
        out.sync_all().map_err(disk)?;
        std::fs::rename(&new, to).map_err(disk)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    result
}
