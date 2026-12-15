//! Downloading an item into a directory: one HTTPS file (in byte ranges
//! when the source asks for it), or a video and an audio stream joined into
//! one MP4.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::error::{Error, Result};
use crate::http::Http;
use crate::model::{extension, HttpSource, Item, ItemKind, Source};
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
    let mut name = path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    name.push(suffix);
    path.with_file_name(name)
}

/// Writes one response body to `file`, counting bytes.
async fn copy_body(response: reqwest::Response, file: &mut tokio::fs::File, counter: &mut Counter<'_>) -> Result<u64> {
    let mut response = response;
    let mut written = 0u64;
    while let Some(chunk) = response.chunk().await? {
        file.write_all(&chunk).await?;
        written += chunk.len() as u64;
        counter.add(chunk.len() as u64);
    }
    Ok(written)
}

/// The total length from a `Content-Range: bytes a-b/total` header.
fn range_total(response: &reqwest::Response) -> Option<u64> {
    let value = response.headers().get(reqwest::header::CONTENT_RANGE)?.to_str().ok()?;
    value.rsplit('/').next()?.parse().ok()
}

async fn fetch(http: &Http, source: &HttpSource, path: &Path, counter: &mut Counter<'_>) -> Result<u64> {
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
                let response = http.get_media(&source.url, &source.headers, Some((position, end))).await?;
                if total.is_none() {
                    total = range_total(&response);
                }
                let mut body = Vec::new();
                let mut response = response;
                while let Some(bytes) = response.chunk().await? {
                    counter.add(bytes.len() as u64);
                    body.extend_from_slice(&bytes);
                }
                Ok::<_, Error>(body)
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
        return Err(Error::Request(format!("unsafe file name {:?}", item.file_name)));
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
            let mut counter = Counter { done: 0, total, report };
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
    let mime = sniff(item.kind, &head[..read]).unwrap_or(item.mime.as_str()).to_owned();
    let path = if mime == item.mime {
        path
    } else {
        path.with_extension(extension(&mime))
    };
    tokio::fs::rename(&part, &path).await?;
    let size = tokio::fs::metadata(&path).await?.len();
    Ok(Downloaded { path, size, mime })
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
        return Some(if kind == ItemKind::Audio { "audio/webm" } else { "video/webm" });
    }
    if head.starts_with(b"ID3") || (head.len() > 1 && head[0] == 0xff && head[1] & 0xe0 == 0xe0 && kind == ItemKind::Audio) {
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

    #[test]
    fn sniffs_the_sites_formats() {
        assert_eq!(sniff(ItemKind::Audio, b"\0\0\0\x1cftypM4A \0\0\0\0"), Some("audio/mp4"));
        assert_eq!(sniff(ItemKind::Audio, b"\0\0\0\x18ftypdash\0\0\0\0"), Some("audio/mp4"));
        assert_eq!(sniff(ItemKind::Video, b"\0\0\0\x1cftypisom\0\0\x02\0"), Some("video/mp4"));
        assert_eq!(sniff(ItemKind::Photo, b"\0\0\0\x18ftypheic\0\0\0\0"), Some("image/heic"));
        assert_eq!(sniff(ItemKind::Audio, b"ID3\x04\0\0\0\0"), Some("audio/mpeg"));
        assert_eq!(sniff(ItemKind::Audio, &[0xff, 0xfb, 0x90, 0x64]), Some("audio/mpeg"));
        assert_eq!(sniff(ItemKind::Photo, &[0xff, 0xd8, 0xff, 0xe0]), Some("image/jpeg"));
        assert_eq!(sniff(ItemKind::Photo, b"RIFF\0\0\0\0WEBPVP8 "), Some("image/webp"));
        assert_eq!(sniff(ItemKind::Audio, &[0x1a, 0x45, 0xdf, 0xa3]), Some("audio/webm"));
        assert_eq!(sniff(ItemKind::Photo, b"<html>"), None);
    }
}
