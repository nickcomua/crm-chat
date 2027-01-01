//! Telegram files outside the page, from TDLib's own copy on disk: a copy
//! saved to the Downloads folder, as Telegram Desktop saves one, and the
//! `tdfile:` protocol that plays a file too big for the page's byte limit a
//! range at a time. Neither reads a whole big file into memory.

use std::fs;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use tauri::http::header::{
    ACCEPT_RANGES, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_SECURITY_POLICY, CONTENT_TYPE,
    X_CONTENT_TYPE_OPTIONS,
};
use tauri::http::{Response, StatusCode};

/// The longest name a saved file keeps, in bytes: a folder allows 255, and
/// " (n)" and the temporary name's marks need the rest.
const MAX_NAME_BYTES: usize = 200;

/// How many numbered names are tried before saving gives up.
const NAME_TRIES: u32 = 10_000;

/// A name from a message made safe as one file in one folder: no folder
/// separators, control characters or characters Windows refuses, no
/// trailing dots or spaces, and not too long. "file" when nothing is left.
pub fn safe_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|character| match character {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            character if character.is_control() => '_',
            character => character,
        })
        .collect();
    // Also turns "." and ".." into nothing.
    let trimmed = cleaned.trim().trim_end_matches(['.', ' ']);
    if trimmed.is_empty() {
        return "file".to_owned();
    }
    if trimmed.len() <= MAX_NAME_BYTES {
        return trimmed.to_owned();
    }
    // Too long: the stem is cut, the extension kept.
    let (stem, extension) = match split_extension(trimmed) {
        (stem, extension) if extension.len() <= 16 => (stem, extension),
        _ => (trimmed, ""),
    };
    let mut end = MAX_NAME_BYTES - extension.len();
    while !stem.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{extension}", stem[..end].trim_end())
}

/// A name's stem and extension ("archive", ".bin"). A leading dot is not
/// an extension: ".profile" is all stem.
fn split_extension(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(dot) if dot > 0 => name.split_at(dot),
        _ => (name, ""),
    }
}

/// The `n`th name tried for a file: "notes.pdf", then "notes (1).pdf",
/// "notes (2).pdf", as Telegram Desktop and browsers number them.
fn numbered(name: &str, n: u32) -> String {
    if n == 0 {
        return name.to_owned();
    }
    let (stem, extension) = split_extension(name);
    format!("{stem} ({n}){extension}")
}

/// How many of a file's first bytes tell what it is.
const HEAD_BYTES: u64 = 4096;

/// A file's first bytes, base64.
pub fn head(path: &Path) -> io::Result<String> {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(HEAD_BYTES)
        .read_to_end(&mut bytes)?;
    Ok(STANDARD.encode(bytes))
}

/// The endings of sound and video files, which another app may open.
#[cfg_attr(any(target_os = "android", target_os = "ios"), allow(dead_code))]
const MEDIA_ENDINGS: [&str; 36] = [
    "3g2", "3gp", "aac", "ac3", "aif", "aiff", "amr", "ape", "avi", "flac", "flv", "gif", "m2ts",
    "m4a", "m4b", "m4v", "mka", "mkv", "mov", "mp3", "mp4", "mpeg", "mpg", "mts", "oga", "ogg",
    "ogv", "opus", "ts", "wav", "weba", "webm", "wma", "wmv", "webp", "mp2",
];

/// Whether `path` is a sound or video by its ending. Only those are handed to
/// another app: a `.desktop` file or a script would run.
#[cfg_attr(any(target_os = "android", target_os = "ios"), allow(dead_code))]
pub fn is_media(path: &Path) -> bool {
    path.extension()
        .and_then(|ending| ending.to_str())
        .is_some_and(|ending| MEDIA_ENDINGS.contains(&ending.to_ascii_lowercase().as_str()))
}

/// The folder of the app's cache where the Android app keeps what it made of
/// files its web view has no player for (MediaConvert.kt).
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub const MADE_FOLDER: &str = "playable";

/// The name of such a file in `/made/<name>`: 64 hex digits and ".mp4",
/// so nothing else can be asked for.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn made(path: &str) -> Option<&str> {
    let name = path.strip_prefix("/made/")?;
    let digits = name.strip_suffix(".mp4")?;
    (digits.len() == 64 && digits.bytes().all(|byte| byte.is_ascii_hexdigit())).then_some(name)
}

fn no_free_name() -> io::Error {
    io::Error::new(io::ErrorKind::AlreadyExists, "no free file name")
}

/// Copies `source` into `folder` as `name`, or as "name (1)", "name (2)"
/// when that is taken, and returns where it went. A file already there is
/// never replaced. The copy is written under a hidden temporary name first,
/// so the saved file appears whole.
pub fn save_copy(source: &Path, folder: &Path, name: &str) -> io::Result<PathBuf> {
    fs::create_dir_all(folder)?;
    let name = safe_name(name);
    let (temporary, mut file) = create_new(folder, &format!(".{name}.part"))?;
    let copied = fs::File::open(source).and_then(|mut from| io::copy(&mut from, &mut file));
    drop(file);
    let placed = copied.and_then(|_| place(&temporary, folder, &name));
    if placed.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    placed
}

/// A new file under the first free numbered `name` in `folder`.
fn create_new(folder: &Path, name: &str) -> io::Result<(PathBuf, fs::File)> {
    for n in 0..NAME_TRIES {
        let path = folder.join(numbered(name, n));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(file) => return Ok((path, file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(no_free_name())
}

/// Gives the finished temporary file the first free numbered `name`. A
/// hard link fails when the name is taken, so nothing is replaced even if
/// another file appears meanwhile.
fn place(temporary: &Path, folder: &Path, name: &str) -> io::Result<PathBuf> {
    for n in 0..NAME_TRIES {
        let target = folder.join(numbered(name, n));
        match fs::hard_link(temporary, &target) {
            Ok(()) => {
                let _ = fs::remove_file(temporary);
                return Ok(target);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            // A folder without hard links (FAT, some network drives):
            // renamed while the name is still free.
            Err(_) if fs::symlink_metadata(&target).is_ok() => {}
            Err(_) => {
                fs::rename(temporary, &target)?;
                return Ok(target);
            }
        }
    }
    Err(no_free_name())
}

/// Where a saved file went, as the page tells the person: its folder's name
/// and its own, "Downloads/notes.pdf".
pub fn shown(path: &Path) -> String {
    let name = |path: Option<&Path>| {
        path.and_then(Path::file_name)
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    format!("{}/{}", name(path.parent()), name(Some(path)))
}

/// The page plays a big file at `tdfile://localhost/<encoded path>` (on
/// Android `http://tdfile.localhost/…`), the path being
/// "<account>/<file id>/<media type>" as Tauri's `convertFileSrc` encodes it.
pub const SCHEME: &str = "tdfile";

/// The most bytes one response carries; the player asks for the rest.
const MAX_CHUNK: u64 = 1024 * 1024;

/// Before a file's name in its address: it plays while it downloads.
pub const STREAMED: &str = "play";

/// No file has a byte here: asked for it, the network only tells the size.
pub const PAST_THE_END: u64 = i64::MAX as u64;

/// The most bytes one answer has of a file that is still to come: the
/// player shows nothing before the answer is whole.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
const COMING_CHUNK: u64 = 512 * 1024;

/// What a `tdfile:` URL asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wanted {
    pub account: String,
    pub file_id: i32,
    /// An image, video or audio type; anything else is served as bytes.
    pub mime: String,
}

/// Reads a `tdfile:` URL's path. None when it is not one.
pub fn wanted(path: &str) -> Option<Wanted> {
    let decoded = percent_decode(path.trim_start_matches('/'))?;
    let mut parts = decoded.splitn(3, '/');
    let account = parts.next().filter(|account| !account.is_empty())?;
    let file_id = parts.next()?.parse().ok()?;
    let mime = parts.next().unwrap_or_default();
    // Not SVG: an image that can carry script.
    let playable = ["image/", "video/", "audio/"]
        .iter()
        .any(|kind| mime.starts_with(kind))
        && !mime.starts_with("image/svg")
        && mime
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "/-+.".contains(character));
    Some(Wanted {
        account: account.to_owned(),
        file_id,
        mime: if playable {
            mime.to_owned()
        } else {
            "application/octet-stream".to_owned()
        },
    })
}

fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let hex = text.get(index + 1..index + 3)?;
            decoded.push(u8::from_str_radix(hex, 16).ok()?);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).ok()
}

/// The bytes `asked_range` finds, at most `MAX_CHUNK` of them.
pub fn byte_range(header: Option<&str>, len: u64) -> Result<Option<(u64, u64)>, ()> {
    Ok(asked_range(header, len)?
        .map(|(first, last)| (first, last.min(first.saturating_add(MAX_CHUNK - 1)))))
}

/// The bytes, first to last, that a `Range` header asks for of a file of
/// `len` bytes. `Ok(None)`: the whole file (no header, or not in bytes).
/// `Err`: a range the file cannot satisfy. Of several ranges only the first
/// is served.
pub fn asked_range(header: Option<&str>, len: u64) -> Result<Option<(u64, u64)>, ()> {
    let Some(ranges) = header.and_then(|header| header.trim().strip_prefix("bytes=")) else {
        return Ok(None);
    };
    let range = ranges.split(',').next().unwrap_or_default();
    let (start, end) = range.split_once('-').ok_or(())?;
    let number = |text: &str| text.trim().parse::<u64>().map_err(|_| ());
    let last = len.checked_sub(1).ok_or(())?;
    let (first, wanted_last) = match (start.trim(), end.trim()) {
        ("", suffix) => {
            let suffix = number(suffix)?;
            if suffix == 0 {
                return Err(());
            }
            (len.saturating_sub(suffix), last)
        }
        (start, "") => (number(start)?, last),
        (start, end) => (number(start)?, number(end)?.min(last)),
    };
    if first > last || wanted_last < first {
        return Err(());
    }
    Ok(Some((first, wanted_last)))
}

/// The file of an address that is to play while it downloads.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn streamed(path: &str) -> Option<Wanted> {
    let file = path.trim_start_matches('/').strip_prefix(STREAMED)?;
    wanted(file.strip_prefix('/')?)
}

/// The answer to a player's request for a part of a file that is still to
/// come: the start of that part, as soon as `piece` brings it (its offset
/// and length to the bytes and the file's size). The player asks on from
/// there.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub async fn coming<F, P>(range: &str, mime: &str, piece: F) -> Response<Vec<u8>>
where
    F: Fn(u64, u64) -> P,
    P: std::future::Future<Output = Option<(Vec<u8>, u64)>>,
{
    let Some((_, total)) = piece(PAST_THE_END, 1).await else {
        return status(StatusCode::NOT_FOUND);
    };
    let Ok(Some((first, last))) = asked_range(Some(range), total) else {
        let mut refused = status(StatusCode::RANGE_NOT_SATISFIABLE);
        if let Ok(size) = format!("bytes */{total}").parse() {
            refused.headers_mut().insert(CONTENT_RANGE, size);
        }
        return refused;
    };
    let length = COMING_CHUNK.min(last - first + 1);
    let Some((bytes, _)) = piece(first, length).await.filter(|(b, _)| !b.is_empty()) else {
        return status(StatusCode::NOT_FOUND);
    };
    let last = first + bytes.len() as u64 - 1;
    player_bytes(mime)
        .status(StatusCode::PARTIAL_CONTENT)
        .header(CONTENT_RANGE, format!("bytes {first}-{last}/{total}"))
        .header(CONTENT_LENGTH, bytes.len())
        .body(bytes)
        .unwrap_or_else(|_| status(StatusCode::INTERNAL_SERVER_ERROR))
}

/// Bytes to show or play, never a page: no type guessing, and nothing in
/// one may run script.
fn player_bytes(mime: &str) -> tauri::http::response::Builder {
    Response::builder()
        .header(CONTENT_TYPE, mime)
        .header(ACCEPT_RANGES, "bytes")
        .header(X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(CONTENT_SECURITY_POLICY, "sandbox")
}

/// A response with no body.
pub fn status(code: StatusCode) -> Response<Vec<u8>> {
    let mut response = Response::new(Vec::new());
    *response.status_mut() = code;
    response
}

/// The response to a `tdfile:` request for the file at `path`: the range
/// asked for, or the whole file when none is.
pub fn response(path: &Path, range: Option<&str>, mime: &str) -> Response<Vec<u8>> {
    read(path, range, mime).unwrap_or_else(|_| status(StatusCode::NOT_FOUND))
}

fn read(path: &Path, range: Option<&str>, mime: &str) -> io::Result<Response<Vec<u8>>> {
    let mut file = fs::File::open(path)?;
    let len = file.metadata()?.len();
    let builder = player_bytes(mime);
    let mut body = Vec::new();
    let built = match byte_range(range, len) {
        Err(()) => builder
            .status(StatusCode::RANGE_NOT_SATISFIABLE)
            .header(CONTENT_RANGE, format!("bytes */{len}"))
            .body(body),
        Ok(None) => {
            file.read_to_end(&mut body)?;
            builder
                .status(StatusCode::OK)
                .header(CONTENT_LENGTH, body.len())
                .body(body)
        }
        Ok(Some((first, last))) => {
            file.seek(SeekFrom::Start(first))?;
            file.take(last - first + 1).read_to_end(&mut body)?;
            let Some(read_last) = (body.len() as u64).checked_sub(1).map(|n| first + n) else {
                return Ok(status(StatusCode::RANGE_NOT_SATISFIABLE));
            };
            builder
                .status(StatusCode::PARTIAL_CONTENT)
                .header(CONTENT_RANGE, format!("bytes {first}-{read_last}/{len}"))
                .header(CONTENT_LENGTH, body.len())
                .body(body)
        }
    };
    built.map_err(io::Error::other)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh empty folder for one test.
    fn folder(test: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "crm-chat-desktop-files-{}-{test}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("test folder");
        path
    }

    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(folder)
            .expect("folder")
            .map(|entry| {
                entry
                    .expect("entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_part_still_to_come_starts_the_answer() {
        const FILE: &[u8] = b"0123456789";
        let ask = |range: &'static str| {
            tauri::async_runtime::block_on(coming(
                range,
                "video/mp4",
                |offset, length| async move {
                    let from = usize::try_from(offset)
                        .unwrap_or(FILE.len())
                        .min(FILE.len());
                    // Fewer than asked for, as a slow network brings them.
                    let count = usize::try_from(length.min(4)).expect("length");
                    let until = (from + count).min(FILE.len());
                    Some((FILE[from..until].to_vec(), FILE.len() as u64))
                },
            ))
        };
        let first = ask("bytes=0-");
        assert_eq!(first.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(first.headers()[CONTENT_RANGE], "bytes 0-3/10");
        assert_eq!(first.body(), b"0123");
        let end = ask("bytes=8-");
        assert_eq!(end.headers()[CONTENT_RANGE], "bytes 8-9/10");
        let past = ask("bytes=20-");
        assert_eq!(past.status(), StatusCode::RANGE_NOT_SATISFIABLE);
        assert_eq!(past.headers()[CONTENT_RANGE], "bytes */10");
        let none =
            tauri::async_runtime::block_on(coming("bytes=0-", "video/mp4", |_, _| async { None }));
        assert_eq!(none.status(), StatusCode::NOT_FOUND);
    }

    #[test]
    fn a_streamed_address_is_told_from_the_others() {
        let file = streamed("/play/acct%2F7%2Fvideo%2Fmp4").expect("streamed");
        assert_eq!((file.account.as_str(), file.file_id), ("acct", 7));
        assert_eq!(streamed("/acct%2F7%2Fvideo%2Fmp4"), None);
        // An account of that name is no such address.
        assert_eq!(streamed("/play%2F7%2Fvideo%2Fmp4"), None);
    }

    #[test]
    fn only_a_made_file_is_served_by_name() {
        let name = format!("{}.mp4", "0a".repeat(32));
        assert_eq!(made(&format!("/made/{name}")), Some(name.as_str()));
        assert_eq!(made(&format!("/made/../{name}")), None);
        assert_eq!(made("/made/notes.mp4"), None);
        assert_eq!(made(&format!("/{name}")), None);
    }

    #[test]
    fn another_app_gets_only_sounds_and_videos() {
        assert!(is_media(Path::new("/a/clip.AVI")));
        assert!(!is_media(Path::new("/a/clip.avi.desktop")));
        assert!(!is_media(Path::new("/a/clip")));
    }

    #[test]
    fn names_cannot_leave_the_folder() {
        assert_eq!(safe_name("notes.pdf"), "notes.pdf");
        assert_eq!(safe_name("../../.bashrc"), ".._.._.bashrc");
        assert_eq!(safe_name("a/b\\c:d"), "a_b_c_d");
        assert_eq!(safe_name(".."), "file");
        assert_eq!(safe_name("  "), "file");
        assert_eq!(safe_name("report.pdf. "), "report.pdf");
        assert_eq!(safe_name("line\nbreak.txt"), "line_break.txt");
        assert_eq!(safe_name("Звіт.pdf"), "Звіт.pdf");
    }

    #[test]
    fn a_long_name_keeps_its_extension() {
        let long = format!("{}.mp4", "я".repeat(300));
        let safe = safe_name(&long);
        assert!(safe.len() <= MAX_NAME_BYTES, "{} bytes", safe.len());
        assert!(safe.ends_with("я.mp4"), "{safe}");
    }

    #[test]
    fn taken_names_are_numbered_before_the_extension() {
        assert_eq!(numbered("archive.bin", 0), "archive.bin");
        assert_eq!(numbered("archive.bin", 1), "archive (1).bin");
        assert_eq!(numbered("archive.tar.gz", 2), "archive.tar (2).gz");
        assert_eq!(numbered("README", 1), "README (1)");
        assert_eq!(numbered(".profile", 1), ".profile (1)");
    }

    #[test]
    fn a_saved_copy_never_replaces_a_file() {
        let root = folder("copies");
        let source = root.join("tdlib-file");
        fs::write(&source, b"telegram bytes").expect("source");
        let downloads = root.join("Downloads");
        let first = save_copy(&source, &downloads, "notes.pdf").expect("first save");
        let second = save_copy(&source, &downloads, "notes.pdf").expect("second save");
        let third = save_copy(&source, &downloads, "notes.pdf").expect("third save");
        assert_eq!(first, downloads.join("notes.pdf"));
        assert_eq!(second, downloads.join("notes (1).pdf"));
        assert_eq!(third, downloads.join("notes (2).pdf"));
        for saved in [&first, &second, &third] {
            assert_eq!(fs::read(saved).expect("saved"), b"telegram bytes");
        }
        // No temporary file is left behind, and TDLib keeps its own copy.
        assert_eq!(
            names(&downloads),
            ["notes (1).pdf", "notes (2).pdf", "notes.pdf"]
        );
        assert!(source.exists());
        assert_eq!(shown(&second), "Downloads/notes (1).pdf");
        fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn a_failed_copy_leaves_nothing() {
        let root = folder("failed");
        let downloads = root.join("Downloads");
        assert!(save_copy(&root.join("missing"), &downloads, "x.bin").is_err());
        assert!(names(&downloads).is_empty());
        fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn urls_name_an_account_file_and_type() {
        assert_eq!(
            wanted("/acct-1%2F42%2Fvideo%2Fmp4"),
            Some(Wanted {
                account: "acct-1".into(),
                file_id: 42,
                mime: "video/mp4".into()
            })
        );
        // A kept copy's negative id; a type the page could run is bytes.
        assert_eq!(
            wanted("/a%2F-7%2Ftext%2Fhtml").map(|wanted| (wanted.file_id, wanted.mime)),
            Some((-7, "application/octet-stream".into()))
        );
        // SVG can carry script: bytes too.
        assert_eq!(
            wanted("/a%2F3%2Fimage%2Fsvg%2Bxml").map(|wanted| wanted.mime),
            Some("application/octet-stream".into())
        );
        assert_eq!(wanted("/a%2Fnot-a-number%2Fvideo%2Fmp4"), None);
        assert_eq!(wanted("/%2F1%2Fvideo%2Fmp4"), None);
        assert_eq!(wanted("/a%2F1%zz"), None);
    }

    #[test]
    fn ranges_are_served_a_chunk_at_a_time() {
        let len = 10 * MAX_CHUNK;
        assert_eq!(byte_range(None, len), Ok(None));
        assert_eq!(byte_range(Some("bytes=0-99"), len), Ok(Some((0, 99))));
        assert_eq!(
            byte_range(Some("bytes=0-"), len),
            Ok(Some((0, MAX_CHUNK - 1)))
        );
        assert_eq!(
            byte_range(Some("bytes=-100"), len),
            Ok(Some((len - 100, len - 1)))
        );
        assert_eq!(byte_range(Some("bytes=5-1"), len), Err(()));
        assert_eq!(byte_range(Some(&format!("bytes={len}-")), len), Err(()));
        assert_eq!(byte_range(Some("bytes=0-"), 0), Err(()));
        assert_eq!(
            byte_range(Some("bytes=10-20, 30-40"), len),
            Ok(Some((10, 20)))
        );
        assert_eq!(byte_range(Some("bytes=8-"), 10), Ok(Some((8, 9))));
    }

    #[test]
    fn a_range_response_carries_those_bytes() {
        let root = folder("ranges");
        let path = root.join("video");
        fs::write(&path, b"0123456789").expect("file");
        let partial = response(&path, Some("bytes=2-5"), "video/mp4");
        assert_eq!(partial.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(partial.body(), b"2345");
        assert_eq!(partial.headers()[CONTENT_RANGE], "bytes 2-5/10");
        assert_eq!(partial.headers()[CONTENT_TYPE], "video/mp4");
        assert_eq!(partial.headers()[X_CONTENT_TYPE_OPTIONS], "nosniff");
        assert_eq!(partial.headers()[CONTENT_SECURITY_POLICY], "sandbox");
        let whole = response(&path, None, "video/mp4");
        assert_eq!(whole.status(), StatusCode::OK);
        assert_eq!(whole.body(), b"0123456789");
        let past = response(&path, Some("bytes=20-"), "video/mp4");
        assert_eq!(past.status(), StatusCode::RANGE_NOT_SATISFIABLE);
        assert_eq!(past.headers()[CONTENT_RANGE], "bytes */10");
        let missing = response(&root.join("missing"), None, "video/mp4");
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);
        fs::remove_dir_all(root).expect("cleanup");
    }
}
