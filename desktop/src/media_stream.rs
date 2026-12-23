//! Playing a video while it downloads, on the Linux desktop: the app's own
//! server (media_server.rs) answers a player with pieces of the file as the
//! network brings them (`crm_chat_network::Streaming`), from where the
//! player asks on.
//!
//! A player that seeks closes its connection and opens another. The network
//! fetches a file at one place at a time, so a connection that is gone must
//! ask for nothing more: while a piece is waited for, the connection is
//! watched too.

use std::future::Future;
use std::io;

use crm_chat_network::FilePiece;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::files;

/// The bytes asked for at once: few enough that a slow network brings the
/// first ones soon.
const PIECE: u64 = 128 * 1024;

/// No file has a byte here: asked for it, the network only tells the size.
const PAST_THE_END: u64 = i64::MAX as u64;

/// Sends a file, or the range of it asked for, as its pieces come.
pub(crate) async fn send<S, F, P>(
    stream: &mut S,
    range: Option<&str>,
    mime: &str,
    body: bool,
    piece: F,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
    F: Fn(u64, u64) -> P,
    P: Future<Output = Option<FilePiece>>,
{
    let (mut from_player, mut to_player) = tokio::io::split(stream);
    let gone = async {
        let mut rest = [0; 256];
        // What else it says does not matter, only that it is still there.
        while matches!(from_player.read(&mut rest).await, Ok(read) if read > 0) {}
    };
    let sending = async {
        let Some(total) = piece(PAST_THE_END, 1).await.map(|piece| piece.total) else {
            return refuse(&mut to_player, "404 Not Found", "").await;
        };
        let (status, first, last, content_range) = match files::asked_range(range, total) {
            Err(()) => {
                let headers = format!("Content-Range: bytes */{total}\r\n");
                return refuse(&mut to_player, "416 Range Not Satisfiable", &headers).await;
            }
            Ok(None) => ("200 OK", 0, total.saturating_sub(1), String::new()),
            Ok(Some((first, last))) => (
                "206 Partial Content",
                first,
                last,
                format!("Content-Range: bytes {first}-{last}/{total}\r\n"),
            ),
        };
        let count = if total == 0 { 0 } else { last - first + 1 };
        let head = super::media_server::head(status, mime, count, &content_range);
        to_player.write_all(head.as_bytes()).await?;
        let (mut at, end) = (first, first + count);
        while body && at < end {
            // One that does not come ends the answer short: the player asks
            // again from there, or says that it failed.
            let Some(next) = piece(at, PIECE.min(end - at)).await else {
                break;
            };
            if next.bytes.is_empty() {
                break;
            }
            to_player.write_all(&next.bytes).await?;
            at += next.bytes.len() as u64;
        }
        to_player.shutdown().await
    };
    let (sending, gone) = (std::pin::pin!(sending), std::pin::pin!(gone));
    match futures_util::future::select(sending, gone).await {
        futures_util::future::Either::Left((sent, _)) => sent,
        futures_util::future::Either::Right(_) => Ok(()),
    }
}

async fn refuse(
    stream: &mut (impl AsyncWrite + Unpin),
    status: &str,
    headers: &str,
) -> io::Result<()> {
    super::media_server::refuse(stream, status, headers).await
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    const FILE: &[u8] = b"0123456789";

    fn answered(range: Option<&str>, body: bool) -> (String, Vec<(u64, u64)>) {
        let asked = Mutex::new(Vec::new());
        let all = tauri::async_runtime::block_on(async {
            let (mut page, mut app) = tokio::io::duplex(64 * 1024);
            send(&mut app, range, "video/mp4", body, |offset, length| {
                asked.lock().expect("asked").push((offset, length));
                async move {
                    let from = usize::try_from(offset)
                        .unwrap_or(FILE.len())
                        .min(FILE.len());
                    // Fewer than asked for, as a slow network brings them.
                    let until = (from + 4).min(FILE.len());
                    Some(FilePiece {
                        bytes: FILE[from..until].to_vec(),
                        total: FILE.len() as u64,
                    })
                }
            })
            .await
            .expect("answer");
            drop(app);
            let mut all = String::new();
            page.read_to_string(&mut all).await.expect("response");
            all
        });
        (all, asked.into_inner().expect("asked"))
    }

    #[test]
    fn a_player_gets_the_pieces_as_they_come() {
        let (whole, asked) = answered(None, true);
        assert!(whole.starts_with("HTTP/1.1 200 OK\r\n"), "{whole}");
        assert!(whole.contains("\r\nContent-Length: 10\r\n"));
        assert!(whole.ends_with("\r\n\r\n0123456789"));
        assert_eq!(asked[1..], [(0, 10), (4, 6), (8, 2)]);
        // From the middle on, nothing before it is asked for.
        let (rest, asked) = answered(Some("bytes=6-"), true);
        assert!(
            rest.contains("\r\nContent-Range: bytes 6-9/10\r\n"),
            "{rest}"
        );
        assert!(rest.ends_with("\r\n\r\n6789"));
        assert_eq!(asked[1..], [(6, 4)]);
        let (past, asked) = answered(Some("bytes=20-"), true);
        assert!(past.starts_with("HTTP/1.1 416 "), "{past}");
        assert_eq!(asked.len(), 1);
        let (head, asked) = answered(None, false);
        assert!(head.ends_with("\r\n\r\n"), "{head}");
        assert_eq!(asked.len(), 1);
    }

    #[test]
    fn a_player_that_is_gone_ends_the_wait() {
        tauri::async_runtime::block_on(async {
            let (page, mut app) = tokio::io::duplex(1024);
            let sent = send(&mut app, None, "video/mp4", true, |offset, _| async move {
                if offset < PAST_THE_END {
                    std::future::pending::<()>().await;
                }
                Some(FilePiece {
                    bytes: Vec::new(),
                    total: 10,
                })
            });
            drop(page);
            let ended = tokio::time::timeout(std::time::Duration::from_secs(5), sent).await;
            assert!(ended.is_ok(), "it still waits");
        });
    }
}
