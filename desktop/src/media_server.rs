//! Videos and audio on the Linux desktop. WebKitGTK's player (GStreamer)
//! plays no media from an app's own protocol: a `tdfile:` address (files.rs)
//! fails there as a format error whatever the file. And it does not play the
//! page's own bytes (a `blob:` address) reliably past 2 MiB ([`serves`]).
//! Over HTTP it plays, so the app serves the same files on this computer's
//! loopback address, to its own page only: the address holds a random secret
//! made at each start.

use std::io::{self, SeekFrom};
use std::net::{Ipv4Addr, SocketAddr};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use tauri::Manager;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncSeekExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpListener;

use crate::files;

/// The longest request head read, in bytes: an address and a few headers.
const MAX_HEAD: usize = 16 * 1024;

/// How long a connection may take to say what it wants.
const HEAD_WAIT: Duration = Duration::from_secs(10);

/// How long the listener rests after it could not take a connection.
const ACCEPT_REST: Duration = Duration::from_millis(200);

/// The biggest file the page may play from its own bytes. WebKitGTK reads a
/// `blob:` through a ring of 2 MiB (`MediaPlayerPrivateGStreamer.cpp`,
/// `ring-buffer-max-size`). Once a longer file goes round it, GStreamer's
/// `queue2` (1.28.7) still counts the overwritten start as there: the player
/// that jumps back for the index or the sound reads garbage, and the video
/// fails, or never starts. Half the ring, to stay well clear of its end.
const PLAYS_FROM_PAGE: u64 = 1024 * 1024;

/// Whether a file of `size` bytes is to be played from here.
pub(crate) fn serves(size: u64) -> bool {
    size > PLAYS_FROM_PAGE
}

/// Where the app's page finds its media: `http://127.0.0.1:<port>/<secret>`.
pub(crate) struct Address(pub(crate) String);

/// Starts serving. Without a free port or a source of secrets the app runs
/// on, and videos past [`PLAYS_FROM_PAGE`] may not play.
pub(crate) fn start(app: &tauri::AppHandle) {
    if let Err(error) = begin(app) {
        eprintln!("crm-chat: videos may not play: {error}");
    }
}

fn begin(app: &tauri::AppHandle) -> io::Result<()> {
    let mut random = [0_u8; 16];
    getrandom::fill(&mut random).map_err(io::Error::other)?;
    let secret: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
    let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    listener.set_nonblocking(true)?;
    let door = Arc::new(Door {
        address: listener.local_addr()?,
        secret,
    });
    app.manage(Address(format!("http://{}/{}", door.address, door.secret)));
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let listener = match TcpListener::from_std(listener) {
            Ok(listener) => listener,
            Err(error) => {
                eprintln!("crm-chat: videos may not play: {error}");
                return;
            }
        };
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                tokio::time::sleep(ACCEPT_REST).await;
                continue;
            };
            let app = app.clone();
            let door = door.clone();
            tauri::async_runtime::spawn(async move {
                // A player that goes away mid-file ends its connection.
                let _ = answer(stream, &door, |asked| async move {
                    if asked.streamed {
                        let network = crate::streaming_network(&app, &asked.wanted.account).await;
                        network.map(|network| Found::Coming(network, asked.wanted))
                    } else {
                        let path = crate::file_on_disk(&app, &asked.wanted).await.ok();
                        path.map(Found::Here)
                    }
                })
                .await;
            });
        }
    });
    Ok(())
}

/// What a request must name to be answered.
struct Door {
    address: SocketAddr,
    secret: String,
}

/// Where the page plays a file from that is still to download: the address
/// of any other, with this before the file's name.
pub(crate) const STREAMED: &str = "play";

/// Where the bytes of a file are.
enum Found {
    /// In this file.
    Here(String),
    /// With this network, which brings them as they are played.
    Coming(Arc<dyn crm_chat_network::Network>, files::Wanted),
}

/// A request for a file.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Asked {
    /// It plays while it downloads (media_stream.rs).
    streamed: bool,
    wanted: files::Wanted,
    range: Option<String>,
    /// GET, not HEAD.
    body: bool,
}

impl Door {
    /// Reads a request's head; the status to refuse it with when it is not
    /// one for a file here. The host is checked too, so no site can reach
    /// this under a name of its own.
    fn asked(&self, head: &str) -> Result<Asked, &'static str> {
        const BAD: &str = "400 Bad Request";
        let mut lines = head.split("\r\n");
        let mut first = lines.next().unwrap_or_default().split(' ');
        let (Some(method), Some(path), Some(_)) = (first.next(), first.next(), first.next()) else {
            return Err(BAD);
        };
        let headers = || {
            lines
                .clone()
                .filter_map(|line| line.split_once(':'))
                .map(|(name, value)| (name.trim(), value.trim()))
        };
        let header = |wanted: &str| {
            headers()
                .find(|(name, _)| name.eq_ignore_ascii_case(wanted))
                .map(|(_, value)| value)
        };
        if header("host") != Some(self.address.to_string().as_str()) {
            return Err("403 Forbidden");
        }
        let file = path
            .strip_prefix('/')
            .and_then(|path| path.split_once('/'))
            .filter(|(secret, _)| same(secret, &self.secret))
            .map(|(_, file)| file)
            .ok_or("403 Forbidden")?;
        let body = match method {
            "GET" => true,
            "HEAD" => false,
            _ => return Err("405 Method Not Allowed"),
        };
        let streamed = file
            .strip_prefix(STREAMED)
            .and_then(|file| file.strip_prefix('/'));
        Ok(Asked {
            streamed: streamed.is_some(),
            wanted: files::wanted(streamed.unwrap_or(file)).ok_or(BAD)?,
            range: header("range").map(str::to_owned),
            body,
        })
    }
}

/// Whether two secrets are the same, in a time that does not tell how much
/// of one was right.
fn same(one: &str, other: &str) -> bool {
    one.len() == other.len()
        && one
            .bytes()
            .zip(other.bytes())
            .fold(0, |differs, (one, other)| differs | (one ^ other))
            == 0
}

/// Answers the one request of a connection; `find` says where its file is.
async fn answer<S, F, P>(mut stream: S, door: &Door, find: F) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
    F: FnOnce(Asked) -> P,
    P: std::future::Future<Output = Option<Found>>,
{
    let Ok(head) = tokio::time::timeout(HEAD_WAIT, read_head(&mut stream)).await else {
        return Ok(());
    };
    let asked = match door.asked(&head?) {
        Ok(asked) => asked,
        Err(status) => return refuse(&mut stream, status, "").await,
    };
    let mime = asked.wanted.mime.clone();
    match find(asked.clone()).await {
        Some(Found::Coming(network, wanted)) => {
            let piece = |offset, length| {
                let (network, wanted) = (Arc::clone(&network), &wanted);
                async move {
                    let pieces = network.streaming()?;
                    pieces
                        .file_piece(&wanted.account, wanted.file_id, offset, length)
                        .await
                        .ok()
                }
            };
            let range = asked.range.as_deref();
            crate::media_stream::send(&mut stream, range, &mime, asked.body, piece).await
        }
        Some(Found::Here(path)) => {
            send(
                &mut stream,
                Path::new(&path),
                asked.range.as_deref(),
                &mime,
                asked.body,
            )
            .await
        }
        None => refuse(&mut stream, "404 Not Found", "").await,
    }
}

/// The request up to the empty line after its headers.
async fn read_head(stream: &mut (impl AsyncRead + Unpin)) -> io::Result<String> {
    let mut head = Vec::new();
    let mut piece = [0; 1024];
    loop {
        let read = stream.read(&mut piece).await?;
        if read == 0 || head.len() + read > MAX_HEAD {
            return Err(io::ErrorKind::InvalidData.into());
        }
        head.extend_from_slice(&piece[..read]);
        if let Some(end) = head.windows(4).position(|four| four == b"\r\n\r\n") {
            head.truncate(end);
            return String::from_utf8(head).map_err(|_| io::ErrorKind::InvalidData.into());
        }
    }
}

pub(crate) async fn refuse(
    stream: &mut (impl AsyncWrite + Unpin),
    status: &str,
    headers: &str,
) -> io::Result<()> {
    let head =
        format!("HTTP/1.1 {status}\r\n{headers}Content-Length: 0\r\nConnection: close\r\n\r\n");
    stream.write_all(head.as_bytes()).await?;
    stream.shutdown().await
}

/// The head of an answer with `count` bytes to play, never a page, as
/// files.rs has it.
pub(crate) fn head(status: &str, mime: &str, count: u64, content_range: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: {mime}\r\nContent-Length: {count}\r\n{content_range}\
         Accept-Ranges: bytes\r\nX-Content-Type-Options: nosniff\r\n\
         Content-Security-Policy: sandbox\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n"
    )
}

/// Sends the file, or the range of it asked for, as it is read from disk.
async fn send(
    stream: &mut (impl AsyncWrite + Unpin),
    path: &Path,
    range: Option<&str>,
    mime: &str,
    body: bool,
) -> io::Result<()> {
    let opened = async {
        let file = tokio::fs::File::open(path).await?;
        let len = file.metadata().await?.len();
        io::Result::Ok((file, len))
    };
    let Ok((mut file, len)) = opened.await else {
        return refuse(stream, "404 Not Found", "").await;
    };
    let (status, first, count, content_range) = match files::asked_range(range, len) {
        Err(()) => {
            let headers = format!("Content-Range: bytes */{len}\r\n");
            return refuse(stream, "416 Range Not Satisfiable", &headers).await;
        }
        Ok(None) => ("200 OK", 0, len, String::new()),
        Ok(Some((first, last))) => (
            "206 Partial Content",
            first,
            last - first + 1,
            format!("Content-Range: bytes {first}-{last}/{len}\r\n"),
        ),
    };
    let head = head(status, mime, count, &content_range);
    stream.write_all(head.as_bytes()).await?;
    if body {
        file.seek(SeekFrom::Start(first)).await?;
        tokio::io::copy(&mut file.take(count), stream).await?;
    }
    stream.shutdown().await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn door() -> Door {
        Door {
            address: SocketAddr::from((Ipv4Addr::LOCALHOST, 4000)),
            secret: "5ec7e7".into(),
        }
    }

    /// The whole answer to `request`, the file asked for being `path`.
    fn answered(request: &str, path: &Path) -> String {
        let path = path.display().to_string();
        tauri::async_runtime::block_on(async {
            let (mut page, app) = tokio::io::duplex(64 * 1024);
            page.write_all(request.as_bytes()).await.expect("request");
            answer(app, &door(), |asked| async move {
                (asked.wanted.file_id == 7).then_some(Found::Here(path))
            })
            .await
            .expect("answer");
            let mut all = String::new();
            page.read_to_string(&mut all).await.expect("response");
            all
        })
    }

    fn get(path: &str, headers: &str) -> String {
        format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:4000\r\n{headers}\r\n")
    }

    #[test]
    fn a_video_past_what_the_page_can_play_is_served() {
        // As small as a round video message: the page's own bytes.
        assert!(!serves(300 * 1024));
        // The smallest that failed was 2.2 MB: past the ring of 2 MiB.
        assert!(serves(2 * 1024 * 1024));
        assert!(serves(3 * 1024 * 1024 * 1024));
    }

    #[test]
    fn a_player_gets_the_file_and_its_ranges() {
        let path =
            std::env::temp_dir().join(format!("crm-chat-media-server-{}", std::process::id()));
        std::fs::write(&path, b"0123456789").expect("file");
        let file = "/5ec7e7/acct%2F7%2Fvideo%2Fmp4";
        let whole = answered(&get(file, ""), &path);
        assert!(whole.starts_with("HTTP/1.1 200 OK\r\n"), "{whole}");
        assert!(whole.contains("\r\nContent-Type: video/mp4\r\n"));
        assert!(whole.contains("\r\nContent-Length: 10\r\n"));
        assert!(whole.ends_with("\r\n\r\n0123456789"));
        let part = answered(&get(file, "Range: bytes=2-5\r\n"), &path);
        assert!(part.starts_with("HTTP/1.1 206 "), "{part}");
        assert!(part.contains("\r\nContent-Range: bytes 2-5/10\r\n"));
        assert!(part.ends_with("\r\n\r\n2345"));
        // To the end: all of it, as a player that never asks again needs.
        let rest = answered(&get(file, "range: bytes=6-\r\n"), &path);
        assert!(rest.ends_with("\r\n\r\n6789"), "{rest}");
        let past = answered(&get(file, "Range: bytes=20-\r\n"), &path);
        assert!(past.starts_with("HTTP/1.1 416 "), "{past}");
        assert!(past.contains("\r\nContent-Range: bytes */10\r\n"));
        let head = answered(&get(file, "").replace("GET", "HEAD"), &path);
        assert!(head.contains("\r\nContent-Length: 10\r\n"));
        assert!(head.ends_with("\r\n\r\n"), "{head}");
        let other = answered(&get("/5ec7e7/acct%2F8%2Fvideo%2Fmp4", ""), &path);
        assert!(other.starts_with("HTTP/1.1 404 "), "{other}");
        std::fs::remove_file(&path).expect("cleanup");
    }

    #[test]
    fn nobody_else_gets_a_file() {
        let refused = |request: &str| door().asked(request).expect_err("refused");
        let file = "acct%2F7%2Fvideo%2Fmp4";
        // Without the secret, or with a wrong one.
        assert_eq!(refused(&get(&format!("/{file}"), "")), "403 Forbidden");
        assert_eq!(
            refused(&get(&format!("/5ec7e8/{file}"), "")),
            "403 Forbidden"
        );
        // A site whose own name leads to this computer.
        let request = get(&format!("/5ec7e7/{file}"), "");
        assert!(door().asked(&request).is_ok());
        assert_eq!(
            refused(&request.replace("127.0.0.1:4000", "site.example:4000")),
            "403 Forbidden"
        );
        assert_eq!(
            refused(&request.replace("GET", "POST")),
            "405 Method Not Allowed"
        );
        assert_eq!(refused(&get("/5ec7e7/what", "")), "400 Bad Request");
        assert_eq!(refused("nonsense"), "400 Bad Request");
    }
}
