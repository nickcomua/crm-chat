//! Files on disk: private writes, safe names, types from names.

use std::path::Path;

use base64::Engine;
use crm_chat_core::MediaKind;
use crm_chat_network::{Error, Result};

pub(crate) const BASE64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;

pub(crate) fn failed(what: &str, error: impl std::fmt::Display) -> Error {
    Error::new(format!("{what}: {error}"))
}

pub(crate) fn decode(data: &str) -> Result<Vec<u8>> {
    BASE64
        .decode(data)
        .map_err(|error| failed("The file did not arrive whole", error))
}

/// A directory only this user can open.
pub fn private_dir(dir: &Path) -> Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder
        .create(dir)
        .map_err(|error| failed("Could not make the account's directory", error))
}

/// Writes `name` in `dir` whole or not at all, readable only by this user:
/// sessions are logins. A state that changes meanwhile is written with
/// `crm_chat_network::whole::write_newest`.
pub fn write_private(dir: &Path, name: &str, bytes: &[u8]) -> Result<()> {
    private_dir(dir)?;
    crm_chat_network::whole::write(&dir.join(name), bytes)
        .map_err(|error| failed("Could not save the account", error))
}

/// Removes what a save that was cut short left in an account's folder: it may
/// hold a login. The fixed names are those of earlier versions.
pub(crate) fn clear_leftovers(dir: &Path) {
    for name in ["session.json.tmp", "account.json.tmp", "push.json.tmp"] {
        let _ = std::fs::remove_file(dir.join(name));
    }
    if let Err(error) = crm_chat_network::whole::clear_leftovers(dir) {
        tracing::warn!("what a save left could not be removed: {error}");
    }
}

/// Reads a JSON file [`write_private`] wrote; `None` when there is none.
pub fn read_json<T: serde::de::DeserializeOwned>(dir: &Path, name: &str) -> Result<Option<T>> {
    match std::fs::read(dir.join(name)) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|error| failed("The saved account cannot be read", error)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(failed("The saved account cannot be read", error)),
    }
}

/// [`write_private`] of a value as JSON.
pub fn write_json<T: serde::Serialize>(dir: &Path, name: &str, value: &T) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(value)
        .map_err(|error| failed("Could not save the account", error))?;
    write_private(dir, name, &bytes)
}

/// `len` random lowercase hex digits.
pub fn random_hex(len: usize) -> String {
    let mut bytes = vec![0u8; len.div_ceil(2)];
    getrandom::fill(&mut bytes).expect("the system's random numbers");
    let mut text: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    text.truncate(len);
    text
}

/// A file name that stays in its directory on any system.
pub fn safe_name(name: &str) -> String {
    let kept: String = name
        .chars()
        .map(|c| {
            if c.is_control() || "/\\:*?\"<>|".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let kept = kept.trim_matches(['.', ' ']);
    // Kept short in bytes, on a character's edge.
    let mut end = kept.len().min(120);
    while !kept.is_char_boundary(end) {
        end -= 1;
    }
    let (kept, cut) = kept.split_at(end);
    match cut.rsplit_once('.') {
        _ if kept.is_empty() => "file".to_owned(),
        Some((_, extension)) if extension.len() <= 8 => format!("{kept}.{extension}"),
        _ => kept.to_owned(),
    }
}

/// A file's type from its name, else what its kind usually is.
pub fn mime_of(name: &str, kind: MediaKind) -> &'static str {
    let extension = Path::new(name)
        .extension()
        .map(|extension| extension.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "heic" => "image/heic",
        "mp4" => "video/mp4",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        "3gp" => "video/3gpp",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "aac" => "audio/aac",
        "amr" => "audio/amr",
        "wav" => "audio/wav",
        "pdf" => "application/pdf",
        "txt" => "text/plain",
        "vcf" => "text/vcard",
        "zip" => "application/zip",
        _ => match kind {
            MediaKind::Photo => "image/jpeg",
            MediaKind::Video | MediaKind::VideoNote | MediaKind::Animation => "video/mp4",
            MediaKind::Voice => "audio/ogg",
            MediaKind::Audio => "audio/mpeg",
            MediaKind::Sticker => "image/webp",
            MediaKind::Document => "application/octet-stream",
        },
    }
}

/// How the page shows a received file of this type.
pub fn kind_of(mime: &str) -> MediaKind {
    match mime.split('/').next().unwrap_or_default() {
        _ if mime == "image/gif" => MediaKind::Animation,
        "image" => MediaKind::Photo,
        "video" => MediaKind::Video,
        "audio" => MediaKind::Audio,
        _ => MediaKind::Document,
    }
}

/// A usual file extension for a type, for files that come without a name.
pub fn extension_of(mime: &str) -> &'static str {
    match mime.split(';').next().unwrap_or_default().trim() {
        "image/jpeg" | "image/jpg" => "jpg",
        "image/png" => "png",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/heic" => "heic",
        "video/mp4" => "mp4",
        "video/3gpp" => "3gp",
        "video/webm" => "webm",
        "video/quicktime" => "mov",
        "audio/ogg" => "ogg",
        "audio/mpeg" => "mp3",
        "audio/mp4" => "m4a",
        "audio/aac" => "aac",
        "audio/amr" => "amr",
        "application/pdf" => "pdf",
        "text/plain" => "txt",
        "text/vcard" | "text/x-vcard" => "vcf",
        _ => "bin",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_stay_in_their_directory() {
        assert_eq!(safe_name("../../etc/passwd"), "_.._etc_passwd");
        assert_eq!(safe_name(""), "file");
        assert_eq!(safe_name(".."), "file");
        assert_eq!(safe_name("photo.jpg"), "photo.jpg");
        let long = format!("{}.pdf", "é".repeat(200));
        let short = safe_name(&long);
        assert!(short.len() <= 130 && short.ends_with(".pdf"), "{short}");
    }

    #[test]
    fn types_follow_names_then_kinds() {
        assert_eq!(mime_of("a.PNG", MediaKind::Photo), "image/png");
        assert_eq!(mime_of("clip", MediaKind::Video), "video/mp4");
        assert_eq!(kind_of("image/gif"), MediaKind::Animation);
        assert_eq!(kind_of("application/pdf"), MediaKind::Document);
    }

    #[test]
    fn random_hex_has_the_length_asked() {
        assert_eq!(random_hex(7).len(), 7);
        assert_ne!(random_hex(16), random_hex(16));
    }

    #[test]
    fn a_file_that_comes_late_does_not_bring_a_removed_account_back() {
        let dir = std::env::temp_dir().join(format!("crm-chat-kit-late-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        write_private(&dir, "session.json", b"login").unwrap();
        for left in ["session.json.tmp", "session.json.1.tmp"] {
            std::fs::write(dir.join(left), b"old login").unwrap();
        }
        clear_leftovers(&dir);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        let photo = dir.join("files").join("1.jpg");
        crate::accounts::write_file(&dir, &photo, b"photo").unwrap();
        assert!(photo.is_file());
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(crate::accounts::write_file(&dir, &photo, b"photo").is_err());
        assert!(!dir.exists());
    }

    #[test]
    fn writes_side_by_side_work_and_a_failed_one_leaves_the_old_file() {
        let dir = std::env::temp_dir().join(format!("crm-chat-kit-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::thread::scope(|scope| {
            for thread in 0..8 {
                let dir = &dir;
                scope.spawn(move || {
                    for turn in 0..10 {
                        write_json(dir, "a.json", &(thread, turn)).unwrap();
                    }
                });
            }
        });
        let kept: (i32, i32) = read_json(&dir, "a.json").unwrap().unwrap();
        assert_eq!(kept.1, 9);
        std::fs::create_dir(dir.join(format!("a.json.{}.tmp", std::process::id()))).unwrap();
        assert!(write_json(&dir, "a.json", &(0, 0)).is_err());
        assert_eq!(read_json(&dir, "a.json").unwrap(), Some(kept));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
