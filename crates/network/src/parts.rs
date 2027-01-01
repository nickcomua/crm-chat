//! A file on this device as an upload's part, for what the shell sends by
//! itself: the piece-by-piece upload the page makes, without the page.

use std::io::Read;
use std::path::Path;

use base64::{engine::general_purpose::STANDARD, Engine};

use crate::{Error, Network, Result};

/// As much as the page sends at once (web/src/upload.ts).
const PIECE: u64 = 2 * 1024 * 1024;

pub(crate) async fn from_file<N: Network + ?Sized>(
    network: &N,
    id: &str,
    path: &Path,
) -> Result<String> {
    let unreadable = |_| Error::new("The file could not be read.");
    let mut file = std::fs::File::open(path).map_err(unreadable)?;
    let mut part: Option<String> = None;
    let mut offset = 0;
    loop {
        let mut piece = Vec::new();
        let read = match (&mut file).take(PIECE).read_to_end(&mut piece) {
            Ok(read) => read as u64,
            Err(error) => {
                forget(network, id, part.as_deref()).await;
                return Err(unreadable(error));
            }
        };
        // An empty file is a part of one empty piece.
        if read == 0 {
            if let Some(part) = part {
                return Ok(part);
            }
        }
        let sent = network
            .upload_part(id, part.as_deref(), offset, &STANDARD.encode(&piece))
            .await;
        match sent {
            Ok(name) => part = Some(name),
            Err(error) => {
                forget(network, id, part.as_deref()).await;
                return Err(error);
            }
        }
        offset += read;
        if read < PIECE {
            return part.ok_or_else(|| Error::new("The file could not be read."));
        }
    }
}

async fn forget<N: Network + ?Sized>(network: &N, id: &str, part: Option<&str>) {
    if let Some(part) = part {
        let _ = network.upload_abort(id, part).await;
    }
}
