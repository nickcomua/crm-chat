//! Media in messages: what a message carries (kind, file ids, size, inline
//! preview), downloading a file's bytes, and sending a file the page chose.
//!
//! Files cross to the page as base64. Both shells reach TDLib through the
//! same commands, and the browser's TDLib keeps its files in Emscripten's
//! in-memory filesystem, so bytes (not paths) are what the page can use.

use serde::{Deserialize, Serialize};
use tdlib_rs::enums::{self, MessageContent};
use tdlib_rs::{functions, types};

pub use crm_chat_core::{Destruct, Media, MediaKind, Upload, UploadThumbnail};

/// Files larger than this are not sent to the page in one piece.
pub const MAX_FILE_BYTES: i64 = 64 * 1024 * 1024;

/// The largest file the page may send: 2 GiB, Telegram's limit.
pub const MAX_UPLOAD_BYTES: u64 = 2 * 1024 * 1024 * 1024;

fn file_size(file: &types::File) -> i64 {
    if file.size > 0 {
        file.size
    } else {
        file.expected_size
    }
}

fn mini(minithumbnail: Option<&types::Minithumbnail>) -> Option<String> {
    minithumbnail.map(|thumb| thumb.data.clone())
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn media(
    kind: MediaKind,
    file: &types::File,
    thumb: Option<&types::Thumbnail>,
    minithumbnail: Option<&types::Minithumbnail>,
    (width, height, duration): (i32, i32, i32),
    name: String,
    mime: String,
    caption: &types::FormattedText,
) -> Media {
    Media {
        kind,
        file_id: file.id,
        thumb_file_id: thumb.map(|thumb| thumb.file.id),
        mini: mini(minithumbnail),
        width,
        height,
        duration,
        name,
        mime,
        size: file_size(file),
        caption: caption.text.clone(),
        secret: false,
        spoiler: false,
        destruct: None,
        kept: false,
        destroyed: false,
        waveform: Vec::new(),
        set_id: None,
        listened: false,
    }
}

/// Telegram's voice waveform: 5-bit samples packed least significant bit
/// first, sent as base64.
pub fn decode_waveform(data: &str) -> Vec<u8> {
    let Some(bytes) = base64_decode(data) else {
        return Vec::new();
    };
    let count = bytes.len() * 8 / 5;
    (0..count)
        .map(|index| {
            let bit = index * 5;
            let low = u16::from(bytes[bit / 8]);
            let high = u16::from(bytes.get(bit / 8 + 1).copied().unwrap_or(0));
            (((low | (high << 8)) >> (bit % 8)) & 31) as u8
        })
        .collect()
}

/// Packs 0–31 samples the way `decode_waveform` reads them.
pub fn encode_waveform(samples: &[u8]) -> String {
    let mut bytes = vec![0u8; (samples.len() * 5).div_ceil(8)];
    for (index, sample) in samples.iter().enumerate() {
        let bit = index * 5;
        let value = u16::from(*sample & 31) << (bit % 8);
        bytes[bit / 8] |= value as u8;
        if let Some(next) = bytes.get_mut(bit / 8 + 1) {
            *next |= (value >> 8) as u8;
        }
    }
    base64_encode(&bytes)
}

pub(crate) fn no_caption() -> types::FormattedText {
    types::FormattedText {
        text: String::new(),
        entities: Vec::new(),
    }
}

/// The media a message carries, if it is one of the eight kinds.
pub fn media_from_content(content: &MessageContent) -> Option<Media> {
    Some(match content {
        MessageContent::MessagePhoto(message) => Media {
            secret: message.is_secret,
            spoiler: message.has_spoiler,
            ..photo(&message.photo, &message.caption)?
        },
        MessageContent::MessageVideo(message) => Media {
            secret: message.is_secret,
            spoiler: message.has_spoiler,
            ..video(&message.video, &message.caption)
        },
        MessageContent::MessageAnimation(message) => Media {
            secret: message.is_secret,
            spoiler: message.has_spoiler,
            ..animation(&message.animation, &message.caption)
        },
        MessageContent::MessageSticker(message) => sticker(&message.sticker),
        MessageContent::MessageVoiceNote(message) => Media {
            listened: message.is_listened,
            ..voice(&message.voice_note, &message.caption)
        },
        MessageContent::MessageVideoNote(message) => Media {
            secret: message.is_secret,
            listened: message.is_viewed,
            ..video_note(&message.video_note)
        },
        MessageContent::MessageAudio(message) => audio(&message.audio, &message.caption),
        MessageContent::MessageDocument(message) => document(&message.document, &message.caption),
        _ => return None,
    })
}

/// A photo: sizes go from small to large; show the largest, preview the
/// smallest.
pub(crate) fn photo(photo: &types::Photo, caption: &types::FormattedText) -> Option<Media> {
    let largest = photo.sizes.last()?;
    let smallest = photo.sizes.first();
    Some(Media {
        thumb_file_id: smallest
            .filter(|size| size.photo.id != largest.photo.id)
            .map(|size| size.photo.id),
        ..media(
            MediaKind::Photo,
            &largest.photo,
            None,
            photo.minithumbnail.as_ref(),
            (largest.width, largest.height, 0),
            String::new(),
            "image/jpeg".into(),
            caption,
        )
    })
}

pub(crate) fn video(video: &types::Video, caption: &types::FormattedText) -> Media {
    media(
        MediaKind::Video,
        &video.video,
        video.thumbnail.as_ref(),
        video.minithumbnail.as_ref(),
        (video.width, video.height, video.duration),
        video.file_name.clone(),
        video.mime_type.clone(),
        caption,
    )
}

pub(crate) fn animation(animation: &types::Animation, caption: &types::FormattedText) -> Media {
    media(
        MediaKind::Animation,
        &animation.animation,
        animation.thumbnail.as_ref(),
        animation.minithumbnail.as_ref(),
        (animation.width, animation.height, animation.duration),
        animation.file_name.clone(),
        animation.mime_type.clone(),
        caption,
    )
}

pub(crate) fn sticker(sticker: &types::Sticker) -> Media {
    let mime = match sticker.format {
        enums::StickerFormat::Webp => "image/webp",
        enums::StickerFormat::Webm => "video/webm",
        // Animated (Lottie) stickers: the page shows the thumbnail.
        enums::StickerFormat::Tgs => "application/x-tgsticker",
    };
    Media {
        set_id: (sticker.set_id != 0).then(|| sticker.set_id.to_string()),
        thumb_file_id: crate::stickers::still(sticker.thumbnail.as_ref()),
        ..media(
            MediaKind::Sticker,
            &sticker.sticker,
            sticker.thumbnail.as_ref(),
            None,
            (sticker.width, sticker.height, 0),
            sticker.emoji.clone(),
            mime.into(),
            &no_caption(),
        )
    }
}

pub(crate) fn voice(voice: &types::VoiceNote, caption: &types::FormattedText) -> Media {
    Media {
        waveform: decode_waveform(&voice.waveform),
        ..media(
            MediaKind::Voice,
            &voice.voice,
            None,
            None,
            (0, 0, voice.duration),
            String::new(),
            if voice.mime_type.is_empty() {
                "audio/ogg".into()
            } else {
                voice.mime_type.clone()
            },
            caption,
        )
    }
}

pub(crate) fn video_note(note: &types::VideoNote) -> Media {
    media(
        MediaKind::VideoNote,
        &note.video,
        note.thumbnail.as_ref(),
        note.minithumbnail.as_ref(),
        (note.length, note.length, note.duration),
        String::new(),
        "video/mp4".into(),
        &no_caption(),
    )
}

pub(crate) fn audio(audio: &types::Audio, caption: &types::FormattedText) -> Media {
    let name = match (audio.performer.trim(), audio.title.trim()) {
        ("", "") => audio.file_name.clone(),
        ("", title) => title.to_owned(),
        (performer, "") => performer.to_owned(),
        (performer, title) => format!("{performer} – {title}"),
    };
    media(
        MediaKind::Audio,
        &audio.audio,
        audio.album_cover_thumbnail.as_ref(),
        audio.album_cover_minithumbnail.as_ref(),
        (0, 0, audio.duration),
        name,
        audio.mime_type.clone(),
        caption,
    )
}

pub(crate) fn document(document: &types::Document, caption: &types::FormattedText) -> Media {
    media(
        MediaKind::Document,
        &document.document,
        document.thumbnail.as_ref(),
        document.minithumbnail.as_ref(),
        (0, 0, 0),
        document.file_name.clone(),
        document.mime_type.clone(),
        caption,
    )
}

/// A file as TDLib has it, downloaded. TDLib goes on naming its own copy when
/// something else took it from the disk (the system freeing space): it is
/// told to forget that one, and downloads the file anew.
async fn whole(file_id: i32, client_id: i32) -> Result<types::File, String> {
    let download = async || {
        let answer = functions::download_file(file_id, 16, 0, 0, true, client_id).await;
        let enums::File::File(file) = answer.map_err(super::public_error)?;
        Ok::<_, String>(file)
    };
    let file = download().await?;
    let local = &file.local;
    if !local.is_downloading_completed || local.path.is_empty() {
        return Ok(file);
    }
    let path = local.path.clone();
    if !crate::rt::blocking(move || taken(&path)).await {
        return Ok(file);
    }
    functions::delete_file(file_id, client_id)
        .await
        .map_err(super::public_error)?;
    download().await
}

/// Whether nothing is at `path` any more; not that it cannot be looked at.
fn taken(path: &str) -> bool {
    let found = std::fs::metadata(path);
    found.is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound)
}

/// Downloads a file (if TDLib does not have it yet) and returns its bytes.
pub async fn download(file_id: i32, client_id: i32) -> Result<Vec<u8>, String> {
    let file = whole(file_id, client_id).await?;
    if file_size(&file) > MAX_FILE_BYTES {
        return Err("FILE_TOO_LARGE".into());
    }
    if !file.local.is_downloading_completed || file.local.path.is_empty() {
        return Err("FILE_NOT_DOWNLOADED".into());
    }
    let path = file.local.path;
    crate::rt::blocking(move || std::fs::read(path))
        .await
        .map_err(|_| "FILE_NOT_DOWNLOADED".to_owned())
}

/// Downloads a file of any size (if TDLib does not have it yet) and returns
/// where TDLib keeps it. The browser page reads a big file from there itself
/// (it is in the Origin Private File System), not through `download`.
pub async fn local_path(file_id: i32, client_id: i32) -> Result<String, String> {
    let file = whole(file_id, client_id).await?;
    if !file.local.is_downloading_completed || file.local.path.is_empty() {
        return Err("FILE_NOT_DOWNLOADED".into());
    }
    Ok(file.local.path)
}

/// Keeps a name's letters, digits, dots, dashes and underscores, so a page
/// cannot pick a path.
pub(crate) fn safe_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .collect();
    let cleaned = cleaned.trim_start_matches('.');
    if cleaned.is_empty() {
        "file".into()
    } else {
        cleaned.chars().take(80).collect()
    }
}

/// The directory, inside an account's, where uploads wait for TDLib. Each
/// file is removed once Telegram has it (see `live.rs`).
pub const UPLOADS: &str = "crm-chat-uploads";

/// An upload staged in the account's directory, as `outbox.json` records it:
/// everything needed to send it again from its files after a reload.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Staged {
    pub kind: MediaKind,
    /// The file's name in `dir`.
    pub file: String,
    pub caption: String,
    pub width: i32,
    pub height: i32,
    pub duration: i32,
    pub self_destruct: Option<i32>,
    /// Covered until it is tapped.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub spoiler: bool,
    pub waveform: String,
    /// `thumbnail.jpg` in `dir`, and its size, if the page made one.
    pub thumbnail: Option<(i32, i32)>,
    /// The upload's own directory, under the account's `UPLOADS`.
    pub dir: std::path::PathBuf,
    /// A track's title and performer, when known (a sent file's tags, or
    /// downloaded link music, `linked.rs`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub performer: String,
}

/// Where a staged file's bytes come from.
enum Source {
    /// Sent in the `Upload` itself.
    Inline(Vec<u8>),
    /// Streamed to this part beforehand.
    Part(std::path::PathBuf),
}

/// The size of a staged upload's file, for the timing log.
pub async fn staged_bytes(staged: &Staged) -> u64 {
    let file = staged.dir.join(&staged.file);
    crate::rt::blocking(move || std::fs::metadata(file).map(|meta| meta.len()))
        .await
        .unwrap_or_default()
}

/// Writes a staged upload's file, and its thumbnail if it has one.
fn write_staged(
    source: Source,
    file: &std::path::Path,
    thumbnail: Option<Vec<u8>>,
    thumbnail_path: &std::path::Path,
) -> std::io::Result<()> {
    match source {
        Source::Inline(bytes) => std::fs::write(file, bytes)?,
        Source::Part(part) => {
            crate::parts::move_to(&part, file)?;
        }
    }
    if let Some(bytes) = thumbnail {
        std::fs::write(thumbnail_path, bytes)?;
    }
    Ok(())
}

/// Writes the upload where TDLib can read it: its own directory under the
/// account's (OPFS in the browser), so it survives a page reload.
pub async fn stage(upload: Upload, account: &std::path::Path) -> Result<Staged, String> {
    // A big file was streamed to a part beforehand (`parts.rs`), which is
    // moved here; a small one may come inline.
    let source = match upload.part.as_deref() {
        Some(part) => Source::Part(crate::parts::path(account, part).ok_or("FILE_INVALID")?),
        None => {
            let bytes = base64_decode(&upload.data).ok_or("FILE_INVALID")?;
            if bytes.is_empty() {
                return Err("FILE_INVALID".into());
            }
            if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_UPLOAD_BYTES {
                return Err("FILE_TOO_LARGE".into());
            }
            Source::Inline(bytes)
        }
    };
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    // Each upload gets its own directory so the file keeps its name, which
    // TDLib sends as the document's file name.
    let dir = account.join(UPLOADS).join(unique.to_string());
    let file = safe_name(&upload.name);
    let thumb = upload.thumbnail.as_ref().and_then(|thumb| {
        let bytes = base64_decode(&thumb.data).filter(|bytes| !bytes.is_empty())?;
        Some((bytes, thumb.width, thumb.height))
    });
    let (written, thumb_path) = (dir.join(&file), dir.join("thumbnail.jpg"));
    let thumb_bytes = thumb.as_ref().map(|(bytes, ..)| bytes.clone());
    let made = dir.clone();
    crate::rt::blocking(move || -> std::io::Result<()> {
        std::fs::create_dir_all(&made)?;
        let wrote = write_staged(source, &written, thumb_bytes, &thumb_path);
        // Nothing is left behind for a file that could not be staged.
        if wrote.is_err() {
            let _ = std::fs::remove_dir_all(&made);
        }
        wrote
    })
    .await
    .map_err(|_| "FILE_INVALID".to_owned())?;
    Ok(Staged {
        kind: upload.kind,
        file,
        caption: upload.caption,
        width: upload.width,
        height: upload.height,
        duration: upload.duration,
        self_destruct: upload.self_destruct,
        spoiler: upload.spoiler,
        waveform: upload.waveform,
        thumbnail: thumb.map(|(_, width, height)| (width, height)),
        dir,
        title: upload.title,
        performer: upload.performer,
    })
}

/// The message content for a staged upload, its caption formatted as a typed
/// message is.
pub async fn content(staged: &Staged, client_id: i32) -> enums::InputMessageContent {
    let caption = staged.caption.trim();
    let caption = if caption.is_empty() || staged.kind == MediaKind::Sticker {
        None
    } else {
        Some(crate::rich::typed(caption, client_id).await)
    };
    content_with(staged, caption)
}

fn content_with(
    staged: &Staged,
    caption: Option<types::FormattedText>,
) -> enums::InputMessageContent {
    let local = |path: std::path::PathBuf| {
        enums::InputFile::Local(types::InputFileLocal {
            path: path.to_string_lossy().into_owned(),
        })
    };
    let thumbnail = staged
        .thumbnail
        .map(|(width, height)| types::InputThumbnail {
            thumbnail: local(staged.dir.join("thumbnail.jpg")),
            width,
            height,
        });
    let file = local(staged.dir.join(&staged.file));
    let (width, height, duration) = (staged.width, staged.height, staged.duration);
    let self_destruct = staged.self_destruct.map(|seconds| {
        if seconds <= 0 {
            enums::MessageSelfDestructType::Immediately
        } else {
            enums::MessageSelfDestructType::Timer(types::MessageSelfDestructTypeTimer {
                self_destruct_time: seconds,
            })
        }
    });
    match staged.kind {
        MediaKind::Photo => {
            enums::InputMessageContent::InputMessagePhoto(types::InputMessagePhoto {
                photo: types::InputPhoto {
                    photo: file,
                    thumbnail: None,
                    video: None,
                    added_sticker_file_ids: Vec::new(),
                    width,
                    height,
                },
                caption,
                show_caption_above_media: false,
                self_destruct_type: self_destruct.clone(),
                has_spoiler: staged.spoiler,
            })
        }
        MediaKind::Video => {
            enums::InputMessageContent::InputMessageVideo(types::InputMessageVideo {
                video: types::InputVideo {
                    video: file,
                    thumbnail: thumbnail.clone(),
                    cover: None,
                    start_timestamp: 0,
                    added_sticker_file_ids: Vec::new(),
                    duration,
                    width,
                    height,
                    supports_streaming: true,
                },
                caption,
                show_caption_above_media: false,
                self_destruct_type: self_destruct.clone(),
                has_spoiler: staged.spoiler,
            })
        }
        MediaKind::Animation => {
            enums::InputMessageContent::InputMessageAnimation(types::InputMessageAnimation {
                animation: types::InputAnimation {
                    animation: file,
                    thumbnail: thumbnail.clone(),
                    added_sticker_file_ids: Vec::new(),
                    duration,
                    width,
                    height,
                },
                caption,
                show_caption_above_media: false,
                has_spoiler: staged.spoiler,
            })
        }
        MediaKind::Sticker => {
            enums::InputMessageContent::InputMessageSticker(types::InputMessageSticker {
                sticker: types::InputSticker {
                    sticker: file,
                    thumbnail: None,
                    width,
                    height,
                },
                emoji: staged.caption.trim().to_owned(),
            })
        }
        MediaKind::Voice => {
            enums::InputMessageContent::InputMessageVoiceNote(types::InputMessageVoiceNote {
                voice_note: types::InputVoiceNote {
                    voice_note: file,
                    duration,
                    waveform: staged.waveform.clone(),
                },
                caption,
                self_destruct_type: self_destruct.clone(),
            })
        }
        MediaKind::VideoNote => {
            enums::InputMessageContent::InputMessageVideoNote(types::InputMessageVideoNote {
                video_note: types::InputVideoNote {
                    video_note: file,
                    thumbnail: thumbnail.clone(),
                    duration,
                    // A video note is square; Telegram caps the side at 640.
                    length: width.max(height).clamp(1, 640),
                },
                self_destruct_type: self_destruct.clone(),
            })
        }
        MediaKind::Audio => {
            enums::InputMessageContent::InputMessageAudio(types::InputMessageAudio {
                audio: types::InputAudio {
                    audio: file,
                    album_cover_thumbnail: thumbnail,
                    duration,
                    title: staged.title.clone(),
                    performer: staged.performer.clone(),
                },
                caption,
            })
        }
        MediaKind::Document => {
            enums::InputMessageContent::InputMessageDocument(types::InputMessageDocument {
                document: types::InputDocument {
                    document: file,
                    thumbnail: None,
                    // A photo or video sent as a file stays one.
                    disable_content_type_detection: true,
                },
                caption,
            })
        }
    }
}

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Standard base64 with padding.
pub fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for (index, shift) in [18u32, 12, 6, 0].into_iter().enumerate() {
            if index <= chunk.len() {
                out.push(char::from(ALPHABET[((n >> shift) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Standard base64, padding optional. None on any other character.
pub fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let value = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let trimmed = text.trim_end_matches('=').as_bytes();
    let mut out = Vec::with_capacity(trimmed.len() * 3 / 4);
    for chunk in trimmed.chunks(4) {
        if chunk.len() == 1 {
            return None;
        }
        let mut n = 0u32;
        for (index, &c) in chunk.iter().enumerate() {
            n |= value(c)? << (18 - 6 * index);
        }
        out.push((n >> 16) as u8);
        if chunk.len() > 2 {
            out.push((n >> 8) as u8);
        }
        if chunk.len() > 3 {
            out.push(n as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_round_trips() {
        for sample in [&b""[..], b"f", b"fo", b"foo", b"foob", b"fooba", b"foobar"] {
            let encoded = base64_encode(sample);
            assert_eq!(base64_decode(&encoded).as_deref(), Some(sample));
        }
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_decode("Zm8"), Some(b"fo".to_vec()));
        assert_eq!(base64_decode("Z!=="), None);
    }

    #[test]
    fn a_copy_is_taken_only_when_nothing_is_there() {
        let name = format!("crm-chat-taken-{}", std::process::id());
        let path = std::env::temp_dir().join(name);
        let named = path.to_string_lossy().into_owned();
        assert!(taken(&named));
        std::fs::write(&path, b"photo").expect("written");
        assert!(!taken(&named));
        std::fs::remove_file(&path).expect("removed");
    }

    #[tokio::test]
    async fn a_picture_goes_covered_timed_or_as_a_file() {
        let staged = |kind| Staged {
            kind,
            file: "photo.jpg".into(),
            caption: String::new(),
            width: 4,
            height: 3,
            duration: 0,
            self_destruct: Some(0),
            spoiler: true,
            waveform: String::new(),
            thumbnail: None,
            dir: "/uploads/1".into(),
            title: String::new(),
            performer: String::new(),
        };
        let enums::InputMessageContent::InputMessagePhoto(photo) =
            content(&staged(MediaKind::Photo), 0).await
        else {
            panic!("not a photo");
        };
        assert!(photo.has_spoiler);
        assert_eq!(
            photo.self_destruct_type,
            Some(enums::MessageSelfDestructType::Immediately)
        );
        let enums::InputMessageContent::InputMessageDocument(file) =
            content(&staged(MediaKind::Document), 0).await
        else {
            panic!("not a file");
        };
        assert!(file.document.disable_content_type_detection);
    }

    #[tokio::test]
    async fn music_goes_with_its_title_artist_length_and_cover() {
        let staged = Staged {
            kind: MediaKind::Audio,
            file: "song.mp3".into(),
            caption: String::new(),
            width: 0,
            height: 0,
            duration: 184,
            self_destruct: None,
            spoiler: false,
            waveform: String::new(),
            thumbnail: Some((320, 320)),
            dir: "/uploads/1".into(),
            title: "Song".into(),
            performer: "Singer".into(),
        };
        let enums::InputMessageContent::InputMessageAudio(message) = content(&staged, 0).await
        else {
            panic!("not a music message");
        };
        let audio = message.audio;
        assert_eq!(
            (
                audio.title.as_str(),
                audio.performer.as_str(),
                audio.duration
            ),
            ("Song", "Singer", 184)
        );
        let cover = audio.album_cover_thumbnail.expect("the cover");
        assert_eq!((cover.width, cover.height), (320, 320));
    }

    #[test]
    fn waveforms_unpack_five_bit_samples() {
        let samples: Vec<u8> = (0..40).map(|i| (i * 7 % 32) as u8).collect();
        let packed = encode_waveform(&samples);
        assert_eq!(decode_waveform(&packed), samples);
        assert!(decode_waveform("").is_empty());
        assert!(decode_waveform("!!").is_empty());
    }

    #[test]
    fn upload_names_cannot_leave_the_upload_directory() {
        assert_eq!(safe_name("../../etc/passwd"), "etcpasswd");
        assert_eq!(safe_name("photo 1.jpg"), "photo1.jpg");
        assert_eq!(safe_name("..."), "file");
    }

    #[test]
    fn photos_show_the_largest_size_and_keep_secret_and_spoiler_flags() {
        let content: MessageContent = serde_json::from_str(
            r#"{"@type":"messagePhoto","photo":{"@type":"photo","has_stickers":false,
            "minithumbnail":{"@type":"minithumbnail","width":40,"height":30,"data":"AAAA"},
            "sizes":[
              {"@type":"photoSize","type":"s","photo":{"@type":"file","id":1,"size":10,"expected_size":10,
                "local":{"@type":"localFile","path":"","can_be_downloaded":true,"can_be_deleted":false,"is_downloading_active":false,"is_downloading_completed":false,"download_offset":0,"downloaded_prefix_size":0,"downloaded_size":0},
                "remote":{"@type":"remoteFile","id":"","unique_id":"","is_uploading_active":false,"is_uploading_completed":true,"uploaded_size":0}},
               "width":90,"height":60,"progressive_sizes":[]},
              {"@type":"photoSize","type":"y","photo":{"@type":"file","id":2,"size":900,"expected_size":900,
                "local":{"@type":"localFile","path":"","can_be_downloaded":true,"can_be_deleted":false,"is_downloading_active":false,"is_downloading_completed":false,"download_offset":0,"downloaded_prefix_size":0,"downloaded_size":0},
                "remote":{"@type":"remoteFile","id":"","unique_id":"","is_uploading_active":false,"is_uploading_completed":true,"uploaded_size":0}},
               "width":1280,"height":853,"progressive_sizes":[]}]},
            "caption":{"@type":"formattedText","text":"sunset","entities":[]},
            "show_caption_above_media":false,"has_spoiler":true,"is_secret":true}"#,
        )
        .expect("TDLib photo");
        let media = media_from_content(&content).expect("photo media");
        assert_eq!(media.kind, MediaKind::Photo);
        assert_eq!((media.file_id, media.thumb_file_id), (2, Some(1)));
        assert_eq!((media.width, media.height, media.size), (1280, 853, 900));
        assert_eq!(media.mini.as_deref(), Some("AAAA"));
        assert_eq!(media.caption, "sunset");
        assert!(media.secret && media.spoiler);
    }
}
