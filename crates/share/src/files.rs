//! Names, sizes and small encodings of what is sent again.

use base64::{engine::general_purpose::STANDARD, Engine};
use crm_chat_core::{Media, MediaKind};

pub fn encode(bytes: &[u8]) -> String {
    STANDARD.encode(bytes)
}

/// A name for a media's file: its own, with an extension that tells its type
/// (networks go by it), and nothing of a path.
pub fn name(media: &Media) -> String {
    let own: String = media
        .name
        .chars()
        .map(|char| match char {
            '/' | '\\' | ':' | '\0'..='\x1f' => '_',
            other => other,
        })
        .collect();
    let own = own.trim().trim_start_matches('.');
    let has_extension = own.rsplit_once('.').is_some_and(|(stem, end)| {
        !stem.is_empty()
            && (1..=5).contains(&end.len())
            && end.chars().all(|char| char.is_ascii_alphanumeric())
    });
    if has_extension {
        return own.to_owned();
    }
    let stem = if own.is_empty() {
        match media.kind {
            MediaKind::Photo => "photo",
            MediaKind::Video | MediaKind::VideoNote => "video",
            MediaKind::Animation => "animation",
            MediaKind::Sticker => "sticker",
            MediaKind::Voice => "voice",
            MediaKind::Audio => "audio",
            MediaKind::Document => "file",
        }
    } else {
        own
    };
    match extension(&media.mime, media.kind) {
        "" => stem.to_owned(),
        end => format!("{stem}.{end}"),
    }
}

fn extension(mime: &str, kind: MediaKind) -> &'static str {
    let mime = mime.split(';').next().unwrap_or("").trim();
    match mime {
        "image/jpeg" | "image/jpg" => "jpg",
        "image/png" => "png",
        "image/webp" => "webp",
        "image/gif" => "gif",
        "image/heic" => "heic",
        "video/mp4" => "mp4",
        "video/quicktime" => "mov",
        "video/webm" => "webm",
        "video/3gpp" => "3gp",
        "audio/ogg" | "audio/opus" => "ogg",
        "audio/mpeg" | "audio/mp3" => "mp3",
        "audio/mp4" | "audio/m4a" | "audio/x-m4a" => "m4a",
        "audio/aac" => "aac",
        "audio/flac" | "audio/x-flac" => "flac",
        "audio/wav" | "audio/x-wav" => "wav",
        "application/pdf" => "pdf",
        "application/zip" => "zip",
        "text/plain" => "txt",
        _ => match kind {
            MediaKind::Photo => "jpg",
            MediaKind::Video | MediaKind::VideoNote | MediaKind::Animation => "mp4",
            MediaKind::Voice => "ogg",
            MediaKind::Audio => "mp3",
            MediaKind::Sticker => "webp",
            MediaKind::Document => "",
        },
    }
}

/// A size in words.
pub fn size(bytes: u64) -> String {
    let megabytes = bytes as f64 / (1024.0 * 1024.0);
    if megabytes >= 1000.0 {
        format!("{:.1} GB", megabytes / 1024.0)
    } else {
        format!("{} MB", megabytes.ceil().max(1.0))
    }
}

/// A voice message's loudness as uploads carry it: 5-bit samples, the least
/// significant bit first, in base64 (`Upload::waveform`).
pub fn waveform(samples: &[u8]) -> String {
    let mut bytes = vec![0u8; (samples.len() * 5).div_ceil(8)];
    for (index, sample) in samples.iter().enumerate() {
        let bit = index * 5;
        let [low, high] = (u16::from(*sample & 31) << (bit % 8)).to_le_bytes();
        bytes[bit / 8] |= low;
        if let Some(next) = bytes.get_mut(bit / 8 + 1) {
            *next |= high;
        }
    }
    encode(&bytes)
}

/// `text` in pieces of at most `most` characters (UTF-16 units, as networks
/// count), broken at a line's or word's end where there is one.
pub fn pieces(text: &str, most: usize) -> Vec<String> {
    let mut pieces = Vec::new();
    let mut rest = text.trim_end();
    while !rest.is_empty() {
        let mut units = 0;
        let end = rest
            .char_indices()
            .find(|(_, char)| {
                units += char.len_utf16();
                units > most
            })
            .map_or(rest.len(), |(at, _)| at);
        let end = if end == rest.len() {
            end
        } else {
            let head = &rest[..end];
            head.rfind('\n')
                .or_else(|| head.rfind(' '))
                .filter(|at| *at > end / 2)
                .unwrap_or(end)
        };
        // One character longer than `most` still goes.
        let end = if end == 0 {
            rest.chars().next().map_or(0, char::len_utf8)
        } else {
            end
        };
        pieces.push(rest[..end].trim_end().to_owned());
        rest = rest[end..].trim_start_matches(['\n', ' ']);
    }
    pieces.retain(|piece| !piece.is_empty());
    pieces
}

#[cfg(test)]
mod tests {
    use super::{name, pieces, size, waveform};
    use crm_chat_core::{Media, MediaKind};

    fn media(kind: MediaKind, name: &str, mime: &str) -> Media {
        serde_json::from_value(serde_json::json!({
            "kind": kind, "fileId": 1, "width": 0, "height": 0, "duration": 0,
            "name": name, "mime": mime, "size": 0, "caption": "",
            "secret": false, "spoiler": false,
        }))
        .unwrap()
    }

    #[test]
    fn files_have_names_their_type_can_be_told_from() {
        for (kind, own, mime, named) in [
            (MediaKind::Photo, "", "", "photo.jpg"),
            (
                MediaKind::Document,
                "report.pdf",
                "application/pdf",
                "report.pdf",
            ),
            (
                MediaKind::Document,
                "../../.ssh/id",
                "text/plain",
                "_.._.ssh_id.txt",
            ),
            (
                MediaKind::Audio,
                "Band – Song no. 5",
                "audio/mpeg",
                "Band – Song no. 5.mp3",
            ),
            (MediaKind::Voice, "", "audio/ogg; codecs=opus", "voice.ogg"),
            (MediaKind::Document, "Makefile", "", "Makefile"),
        ] {
            assert_eq!(name(&media(kind, own, mime)), named);
        }
    }

    #[test]
    fn long_texts_break_between_words() {
        assert_eq!(pieces("one two three", 8), ["one two", "three"]);
        assert_eq!(pieces("one\ntwo three", 100), ["one\ntwo three"]);
        assert_eq!(pieces("abcdef", 4), ["abcd", "ef"]);
        assert_eq!(pieces("😀😀", 1), ["😀", "😀"]);
        assert!(pieces(" \n", 4).is_empty());
    }

    #[test]
    fn sizes_and_waveforms() {
        assert_eq!(size(100 * 1024 * 1024), "100 MB");
        assert_eq!(size(2200 * 1024 * 1024), "2.1 GB");
        // As TDLib packs them: 1, 2, 3 in 15 bits.
        assert_eq!(waveform(&[1, 2, 3]), super::encode(&[0x41, 0x0C]));
        assert_eq!(waveform(&[]), "");
    }
}
