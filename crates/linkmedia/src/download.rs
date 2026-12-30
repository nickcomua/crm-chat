//! Downloading an item into a directory: one HTTPS file (in byte ranges
//! when the source asks for it), or a video and an audio stream joined into
//! one MP4.

use std::path::{Path, PathBuf};
use std::time::Duration;

use crm_chat_chrome_net::wreq;
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::error::{Error, Result};
use crate::http::Http;
use crate::model::{extension, HttpSource, Item, ItemKind, LinkMedia, Source};
use crate::mp4mux;

/// How far a download is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    /// Bytes received so far (of every stream of the item).
    pub done: u64,
    /// Bytes expected, when known.
    pub total: Option<u64>,
}

/// A downloaded item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Downloaded {
    pub path: PathBuf,
    pub size: u64,
    pub mime: String,
}

const ATTEMPTS: u32 = 3;

struct Counter<'a> {
    done: u64,
    total: Option<u64>,
    report: &'a mut (dyn FnMut(Progress) + Send),
}

impl Counter<'_> {
    fn add(&mut self, bytes: u64) {
        self.done += bytes;
        (self.report)(Progress {
            done: self.done,
            total: self.total,
        });
    }
}

fn part_path(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_default();
    name.push(suffix);
    path.with_file_name(name)
}

/// Writes one response body to `file`, counting bytes.
async fn copy_body(
    response: wreq::Response,
    file: &mut tokio::fs::File,
    counter: &mut Counter<'_>,
) -> Result<u64> {
    let mut stream = std::pin::pin!(response.bytes_stream());
    let mut written = 0u64;
    while let Some(chunk) = stream.next().await.transpose()? {
        file.write_all(&chunk).await?;
        written += chunk.len() as u64;
        counter.add(chunk.len() as u64);
    }
    Ok(written)
}

/// The total length from a `Content-Range: bytes a-b/total` header.
fn range_total(response: &wreq::Response) -> Option<u64> {
    let value = response
        .headers()
        .get(wreq::header::CONTENT_RANGE)?
        .to_str()
        .ok()?;
    value.rsplit('/').next()?.parse().ok()
}

async fn fetch(
    http: &Http,
    source: &HttpSource,
    path: &Path,
    counter: &mut Counter<'_>,
) -> Result<u64> {
    let mut file = tokio::fs::File::create(path).await?;
    let Some(chunk) = source.chunk_size.filter(|c| *c > 0) else {
        // One request; retried from scratch on a dropped connection.
        let mut attempt = 0;
        loop {
            attempt += 1;
            let before = counter.done;
            let result = async {
                let response = http.get_media(&source.url, &source.headers, None).await?;
                copy_body(response, &mut file, counter).await
            }
            .await;
            match result {
                Ok(size) => {
                    file.flush().await?;
                    return Ok(size);
                }
                Err(error) if attempt < ATTEMPTS && retryable(&error) => {
                    counter.done = before;
                    file = tokio::fs::File::create(path).await?;
                    tokio::time::sleep(Duration::from_millis(500 * u64::from(attempt))).await;
                }
                Err(error) => return Err(error),
            }
        }
    };
    // Byte ranges of `chunk` bytes until the end.
    let mut position = 0u64;
    let mut total = source.size;
    loop {
        if let Some(total) = total {
            if position >= total {
                break;
            }
        }
        let end = match total {
            Some(total) => (position + chunk).min(total) - 1,
            None => position + chunk - 1,
        };
        let mut attempt = 0;
        let received = loop {
            attempt += 1;
            let before = counter.done;
            let result = async {
                let response = http
                    .get_media(&source.url, &source.headers, Some((position, end)))
                    .await?;
                // 200 instead of 206: the server ignored the range and sends
                // the whole file.
                let whole = response.status() == wreq::StatusCode::OK;
                if total.is_none() {
                    total = range_total(&response);
                }
                let mut body = Vec::new();
                let mut stream = std::pin::pin!(response.bytes_stream());
                while let Some(bytes) = stream.next().await.transpose()? {
                    counter.add(bytes.len() as u64);
                    body.extend_from_slice(&bytes);
                }
                Ok::<_, Error>((body, whole))
            }
            .await;
            match result {
                Ok(body) => break body,
                Err(error) if attempt < ATTEMPTS && retryable(&error) => {
                    counter.done = before;
                    tokio::time::sleep(Duration::from_millis(500 * u64::from(attempt))).await;
                }
                Err(error) => return Err(error),
            }
        };
        let (received, whole) = received;
        if whole {
            if position > 0 {
                return Err(Error::Status {
                    url: source.url.clone(),
                    status: 200,
                });
            }
            file.write_all(&received).await?;
            position = received.len() as u64;
            break;
        }
        if received.is_empty() {
            break;
        }
        file.write_all(&received).await?;
        position += received.len() as u64;
        if total.is_none() && (received.len() as u64) < chunk {
            break;
        }
    }
    file.flush().await?;
    Ok(position)
}

fn retryable(error: &Error) -> bool {
    match error {
        Error::Http(_) => true,
        Error::Status { status, .. } => *status >= 500 || *status == 429,
        _ => false,
    }
}

/// Downloads `item` into `dir` (created if missing) as `item.file_name`,
/// reporting progress as bytes arrive. A partial file is left as
/// `<name>.part` on failure and replaced on the next try.
pub(crate) async fn download(
    http: &Http,
    item: &Item,
    dir: &Path,
    report: &mut (dyn FnMut(Progress) + Send),
) -> Result<Downloaded> {
    if item.file_name.contains(['/', '\\']) || item.file_name.starts_with('.') {
        return Err(Error::Request(format!(
            "unsafe file name {:?}",
            item.file_name
        )));
    }
    tokio::fs::create_dir_all(dir).await?;
    let path = dir.join(&item.file_name);
    let part = part_path(&path, ".part");
    match &item.source {
        Source::Http(source) => {
            let mut counter = Counter {
                done: 0,
                total: source.size.or(item.size),
                report,
            };
            fetch(http, source, &part, &mut counter).await?;
        }
        Source::Muxed { video, audio } => {
            let total = match (video.size, audio.size) {
                (Some(v), Some(a)) => Some(v + a),
                _ => None,
            };
            let mut counter = Counter {
                done: 0,
                total,
                report,
            };
            let video_part = part_path(&path, ".video.part");
            let audio_part = part_path(&path, ".audio.part");
            fetch(http, video, &video_part, &mut counter).await?;
            fetch(http, audio, &audio_part, &mut counter).await?;
            let (v, a, out) = (video_part.clone(), audio_part.clone(), part.clone());
            tokio::task::spawn_blocking(move || mp4mux::merge(&[&v, &a], &out))
                .await
                .map_err(|e| Error::Mux(format!("muxer task failed: {e}")))??;
            tokio::fs::remove_file(&video_part).await?;
            tokio::fs::remove_file(&audio_part).await?;
        }
    }
    // The sites do not always say the format before the download (TikTok
    // music is MP3 or M4A behind the same kind of URL): trust the bytes.
    let mut head = [0u8; 16];
    let read = tokio::fs::File::open(&part).await?.read(&mut head).await?;
    let mime = sniff(item.kind, &head[..read])
        .unwrap_or(item.mime.as_str())
        .to_owned();
    let path = if mime == item.mime {
        path
    } else {
        path.with_extension(extension(&mime))
    };
    tokio::fs::rename(&part, &path).await?;
    let size = tokio::fs::metadata(&path).await?.len();
    Ok(Downloaded { path, size, mime })
}

/// Where a link's media is asked for anew.
pub(crate) trait Fresh: Sync {
    fn fresh(&self) -> impl std::future::Future<Output = Result<LinkMedia>> + Send;
}

/// How often a link is asked for a new address. Of YouTube's new visitors
/// about one in three was refused (2026-12-22), each apart from the last.
const FRESH: u32 = 5;

/// Downloads `media`'s item `index` as [`download`] does. An address the
/// site refuses is replaced by a new one from the link: YouTube gives some
/// visitors addresses of which it serves the first megabyte only, and answers
/// 403 for the rest (`youtube`). `media` is then the new answer.
pub(crate) async fn download_from(
    http: &Http,
    link: &impl Fresh,
    media: &mut LinkMedia,
    index: usize,
    dir: &Path,
    report: &mut (dyn FnMut(Progress) + Send),
) -> Result<Downloaded> {
    let mut asked = 0;
    loop {
        let Some(item) = media.items.get(index) else {
            return Err(Error::Request(format!("the link has no file {index}")));
        };
        match download(http, item, dir, report).await {
            Err(error) if error.address_refused() && asked < FRESH => {
                asked += 1;
                tokio::time::sleep(Duration::from_millis(500 * u64::from(asked))).await;
                match link.fresh().await {
                    // The same files, at other addresses.
                    Ok(new) if new.items.len() == media.items.len() => *media = new,
                    _ => return Err(error),
                }
            }
            done => return done,
        }
    }
}

/// The MIME type of a file from its first bytes, for the formats the sites
/// serve.
pub(crate) fn sniff(kind: ItemKind, head: &[u8]) -> Option<&'static str> {
    let at = |range: std::ops::Range<usize>| head.get(range).unwrap_or_default();
    if at(4..8) == b"ftyp" {
        let brand = at(8..12);
        return Some(match (brand, kind) {
            (b"heic" | b"heix" | b"mif1", _) => "image/heic",
            (b"avif", _) => "image/avif",
            (_, ItemKind::Audio) => "audio/mp4",
            _ => "video/mp4",
        });
    }
    if head.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) {
        return Some(if kind == ItemKind::Audio {
            "audio/webm"
        } else {
            "video/webm"
        });
    }
    if head.starts_with(b"ID3")
        || (head.len() > 1 && head[0] == 0xff && head[1] & 0xe0 == 0xe0 && kind == ItemKind::Audio)
    {
        return Some("audio/mpeg");
    }
    if head.starts_with(&[0xff, 0xd8, 0xff]) {
        return Some("image/jpeg");
    }
    if head.starts_with(b"\x89PNG") {
        return Some("image/png");
    }
    if at(0..4) == b"RIFF" && at(8..12) == b"WEBP" {
        return Some("image/webp");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::Arc;
    use tokio::io::{AsyncBufReadExt, BufReader};

    /// A tiny HTTP/1.1 server for `files`, honouring `Range` unless the
    /// path is listed in `ignore_range`. Returns its base URL.
    async fn serve(
        files: HashMap<&'static str, Vec<u8>>,
        ignore_range: &'static [&'static str],
    ) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let files = Arc::new(files);
        tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    return;
                };
                let files = files.clone();
                tokio::spawn(async move {
                    let (read, mut write) = stream.into_split();
                    let mut lines = BufReader::new(read).lines();
                    let request = lines.next_line().await.unwrap().unwrap_or_default();
                    let path = request.split(' ').nth(1).unwrap_or("/").to_owned();
                    let mut range = None;
                    while let Some(line) = lines.next_line().await.unwrap() {
                        if line.is_empty() {
                            break;
                        }
                        let lower = line.to_ascii_lowercase();
                        if let Some(value) = lower.strip_prefix("range: bytes=") {
                            let (a, b) = value.split_once('-').unwrap();
                            range =
                                Some((a.parse::<usize>().unwrap(), b.parse::<usize>().unwrap()));
                        }
                    }
                    if path == "/refused" {
                        let refusal = b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                        write.write_all(refusal).await.unwrap();
                        return;
                    }
                    let body = &files[path.as_str()];
                    let (status, part, extra) =
                        match range.filter(|_| !ignore_range.contains(&path.as_str())) {
                            Some((a, b)) => {
                                let b = b.min(body.len() - 1);
                                (
                                    "206 Partial Content",
                                    &body[a..=b],
                                    format!("Content-Range: bytes {a}-{b}/{}\r\n", body.len()),
                                )
                            }
                            None => ("200 OK", &body[..], String::new()),
                        };
                    let head = format!(
                        "HTTP/1.1 {status}\r\nContent-Length: {}\r\n{extra}Connection: close\r\n\r\n",
                        part.len()
                    );
                    write.write_all(head.as_bytes()).await.unwrap();
                    write.write_all(part).await.unwrap();
                    write.shutdown().await.unwrap();
                });
            }
        });
        base
    }

    /// A link whose next answer has the files at `path`.
    struct Link {
        base: String,
        path: &'static str,
        asked: std::sync::atomic::AtomicU32,
    }

    fn song(url: String) -> LinkMedia {
        LinkMedia {
            site: crate::Site::YouTube,
            id: "x".into(),
            url: "https://youtu.be/x".into(),
            kind: crate::Kind::Audio,
            title: None,
            author: None,
            duration: None,
            items: vec![Item {
                kind: ItemKind::Audio,
                file_name: "song.m4a".into(),
                mime: "audio/mp4".into(),
                source: source(url, None, Some(4)).into(),
                size: None,
                width: None,
                height: None,
                duration: None,
            }],
            thumbnail: None,
            expires_at: None,
        }
    }

    impl Fresh for Link {
        async fn fresh(&self) -> Result<LinkMedia> {
            self.asked
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            Ok(song(format!("{}{}", self.base, self.path)))
        }
    }

    #[tokio::test]
    async fn an_address_the_site_refuses_is_asked_for_anew() {
        let base = serve(
            HashMap::from([("/song", b"0123456789".to_vec()), ("/refused", vec![])]),
            &[],
        )
        .await;
        let dir = std::env::temp_dir().join(format!("linkmedia-fresh-{}", std::process::id()));
        let http = Http::new().unwrap();
        for (path, works, asks) in [("/song", true, 1), ("/refused", false, FRESH)] {
            let link = Link {
                base: base.clone(),
                path,
                asked: 0.into(),
            };
            let mut media = song(format!("{base}/refused"));
            let done = download_from(&http, &link, &mut media, 0, &dir, &mut |_| {}).await;
            assert_eq!(link.asked.load(std::sync::atomic::Ordering::Relaxed), asks);
            match done {
                Ok(done) => assert_eq!(
                    (works, std::fs::read(done.path).unwrap()),
                    (true, b"0123456789".to_vec())
                ),
                Err(error) => assert!(!works && error.address_refused(), "{error}"),
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn source(url: String, size: Option<u64>, chunk: Option<u64>) -> HttpSource {
        let mut source = HttpSource::new(url);
        source.size = size;
        source.chunk_size = chunk;
        source
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("linkmedia-dl-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[tokio::test]
    async fn downloads_ranges_and_joins_streams() {
        let video = mp4mux::tests::fmp4(1, 15360, b"vide", 3, 40, 384, 10);
        let audio = mp4mux::tests::fmp4(1, 44100, b"soun", 2, 30, 1024, 100);
        let base = serve(
            HashMap::from([("/v", video.clone()), ("/a", audio.clone())]),
            &[],
        )
        .await;
        let item = Item {
            kind: ItemKind::Video,
            file_name: "joined.mp4".into(),
            mime: "video/mp4".into(),
            // Odd chunk sizes so ranges end mid-box; the audio size is
            // unknown and comes from Content-Range.
            source: Source::Muxed {
                video: source(format!("{base}/v"), Some(video.len() as u64), Some(97)),
                audio: source(format!("{base}/a"), None, Some(64)),
            },
            size: None,
            width: None,
            height: None,
            duration: None,
        };
        let dir = temp_dir("mux");
        let mut last = None;
        let done = download(&Http::new().unwrap(), &item, &dir, &mut |p: Progress| {
            last = Some(p)
        })
        .await
        .unwrap();
        assert_eq!(done.mime, "video/mp4");
        assert_eq!(
            last.map(|p| p.done),
            Some((video.len() + audio.len()) as u64)
        );
        let joined = std::fs::read(&done.path).unwrap();
        assert_eq!(&joined[4..8], b"ftyp");
        // Every fragment's samples are in the output.
        for (fill, samples) in [(10u8, 40), (11, 40), (12, 40), (100, 30), (101, 30)] {
            let payload = vec![fill; 3 * samples];
            assert!(
                joined.windows(payload.len()).any(|w| w == payload),
                "fill {fill}"
            );
        }
        assert!(!dir.join("joined.mp4.video.part").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn takes_a_whole_file_when_the_server_ignores_ranges() {
        let data: Vec<u8> = (0..1000u32).map(|i| (i % 251) as u8).collect();
        let base = serve(HashMap::from([("/f", data.clone())]), &["/f"]).await;
        let item = Item {
            kind: ItemKind::Audio,
            file_name: "song.mp3".into(),
            mime: "audio/mpeg".into(),
            source: Source::Http(source(format!("{base}/f"), None, Some(100))),
            size: None,
            width: None,
            height: None,
            duration: None,
        };
        let dir = temp_dir("whole");
        let done = download(&Http::new().unwrap(), &item, &dir, &mut |_| {})
            .await
            .unwrap();
        assert_eq!(std::fs::read(&done.path).unwrap(), data);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn renames_by_the_bytes() {
        let mut m4a = b"\0\0\0\x1cftypM4A \0\0\0\0".to_vec();
        m4a.resize(500, 7);
        let base = serve(HashMap::from([("/m", m4a.clone())]), &[]).await;
        let item = Item {
            kind: ItemKind::Audio,
            file_name: "music.mp3".into(),
            mime: "audio/mpeg".into(),
            source: Source::Http(source(format!("{base}/m"), None, None)),
            size: None,
            width: None,
            height: None,
            duration: None,
        };
        let dir = temp_dir("sniff");
        let done = download(&Http::new().unwrap(), &item, &dir, &mut |_| {})
            .await
            .unwrap();
        assert_eq!(done.mime, "audio/mp4");
        assert_eq!(done.path.file_name().unwrap(), "music.m4a");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn refuses_unsafe_file_names() {
        let item = Item {
            kind: ItemKind::Photo,
            file_name: "../escape.jpg".into(),
            mime: "image/jpeg".into(),
            source: Source::Http(source("http://127.0.0.1:9/x".into(), None, None)),
            size: None,
            width: None,
            height: None,
            duration: None,
        };
        let error = download(
            &Http::new().unwrap(),
            &item,
            &temp_dir("unsafe"),
            &mut |_| {},
        )
        .await
        .unwrap_err();
        assert!(matches!(error, Error::Request(_)), "{error}");
    }

    #[test]
    fn sniffs_the_sites_formats() {
        assert_eq!(
            sniff(ItemKind::Audio, b"\0\0\0\x1cftypM4A \0\0\0\0"),
            Some("audio/mp4")
        );
        assert_eq!(
            sniff(ItemKind::Audio, b"\0\0\0\x18ftypdash\0\0\0\0"),
            Some("audio/mp4")
        );
        assert_eq!(
            sniff(ItemKind::Video, b"\0\0\0\x1cftypisom\0\0\x02\0"),
            Some("video/mp4")
        );
        assert_eq!(
            sniff(ItemKind::Photo, b"\0\0\0\x18ftypheic\0\0\0\0"),
            Some("image/heic")
        );
        assert_eq!(
            sniff(ItemKind::Audio, b"ID3\x04\0\0\0\0"),
            Some("audio/mpeg")
        );
        assert_eq!(
            sniff(ItemKind::Audio, &[0xff, 0xfb, 0x90, 0x64]),
            Some("audio/mpeg")
        );
        assert_eq!(
            sniff(ItemKind::Photo, &[0xff, 0xd8, 0xff, 0xe0]),
            Some("image/jpeg")
        );
        assert_eq!(
            sniff(ItemKind::Photo, b"RIFF\0\0\0\0WEBPVP8 "),
            Some("image/webp")
        );
        assert_eq!(
            sniff(ItemKind::Audio, &[0x1a, 0x45, 0xdf, 0xa3]),
            Some("audio/webm")
        );
        assert_eq!(sniff(ItemKind::Photo, b"<html>"), None);
    }
}
