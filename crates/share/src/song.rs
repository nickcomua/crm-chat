//! A song's title and artist for the network it goes to: from its file's
//! ID3 tags, or else from the name it came with ("Artist – Title"). The page
//! reads the same, and more formats, from files the person picks
//! (web/src/songTags.ts).

use std::io::Read;
use std::path::Path;

/// More tags than this are pictures, which come after the texts.
const MOST: u64 = 256 * 1024;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Song {
    pub title: String,
    pub artist: String,
}

pub fn of(path: &Path, name: &str) -> Song {
    let mut start = Vec::new();
    // A file that cannot be read has its name only.
    let _ = std::fs::File::open(path).and_then(|file| file.take(MOST).read_to_end(&mut start));
    match tags(&start) {
        Some(song) if !song.title.is_empty() => song,
        _ => named(name),
    }
}

/// "Artist – Title" (or with a hyphen), with or without a file's extension.
fn named(name: &str) -> Song {
    let plain = match name.rsplit_once('.') {
        Some((stem, end))
            if !stem.is_empty()
                && (2..=4).contains(&end.len())
                && end.chars().all(|char| char.is_ascii_alphanumeric()) =>
        {
            stem
        }
        _ => name,
    };
    let (artist, title) = plain
        .split_once(" – ")
        .or_else(|| plain.split_once(" - "))
        .unwrap_or(("", plain));
    Song {
        title: title.trim().to_owned(),
        artist: artist.trim().to_owned(),
    }
}

/// The title and artist of an ID3v2.3 or 2.4 tag at the start of `file`
/// (<https://id3.org/id3v2.3.0>).
fn tags(file: &[u8]) -> Option<Song> {
    let header = file.get(..10)?;
    let version = header[3];
    // Unsynchronised tags are rare, and read wrong without undoing it.
    if !header.starts_with(b"ID3") || !(3..=4).contains(&version) || header[5] & 0x80 != 0 {
        return None;
    }
    let end = (10 + number(&header[6..10], 7)).min(file.len());
    let mut at = 10;
    if header[5] & 0x40 != 0 {
        let size = file.get(10..14)?;
        // 2.4 counts the size field itself, 2.3 does not.
        at += if version == 4 {
            number(size, 7)
        } else {
            4 + number(size, 8)
        };
    }
    let mut song = Song::default();
    while let Some(frame) = file[..end].get(at..at.checked_add(10)?) {
        if frame[0] == 0 {
            break;
        }
        let size = number(&frame[4..8], if version == 4 { 7 } else { 8 });
        let from = at + 10;
        let Some(body) = file[..end].get(from..from.checked_add(size)?) else {
            break;
        };
        match &frame[..4] {
            b"TIT2" => song.title = text(body),
            b"TPE1" => song.artist = text(body),
            _ => {}
        }
        at = from + size;
    }
    Some(song)
}

/// A big-endian number of `bits` bits a byte.
fn number(bytes: &[u8], bits: u32) -> usize {
    bytes
        .iter()
        .fold(0, |sum, byte| (sum << bits) | usize::from(*byte))
}

/// A text frame: its encoding, then the text; several values by NUL, of
/// which the first is taken.
fn text(body: &[u8]) -> String {
    let Some((encoding, rest)) = body.split_first() else {
        return String::new();
    };
    let wide = |big: bool, bytes: &[u8]| {
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| {
                if big {
                    u16::from_be_bytes(*pair)
                } else {
                    u16::from_le_bytes(*pair)
                }
            })
            .collect();
        String::from_utf16_lossy(&units)
    };
    let all = match encoding {
        0 => rest.iter().map(|byte| char::from(*byte)).collect(),
        1 => match rest {
            [0xfe, 0xff, rest @ ..] => wide(true, rest),
            [0xff, 0xfe, rest @ ..] => wide(false, rest),
            _ => wide(false, rest),
        },
        2 => wide(true, rest),
        _ => String::from_utf8_lossy(rest).into_owned(),
    };
    all.split('\0').next().unwrap_or("").trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(title: &str, artist: &str) -> Song {
        Song {
            title: title.into(),
            artist: artist.into(),
        }
    }

    fn tagged(version: u8, frames: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
        let mut body = Vec::new();
        for (id, text) in frames {
            body.extend_from_slice(*id);
            body.extend_from_slice(&[0, 0, 0, text.len() as u8, 0, 0]);
            body.extend_from_slice(text);
        }
        let mut file = vec![b'I', b'D', b'3', version, 0, 0, 0, 0, 0, body.len() as u8];
        file.extend(body);
        file.extend(b"\xff\xfbmusic");
        file
    }

    #[test]
    fn a_name_is_an_artist_and_a_title() {
        assert_eq!(named("Singer – Song"), song("Song", "Singer"));
        assert_eq!(named("Singer - Song.mp3"), song("Song", "Singer"));
        assert_eq!(named("tune.mp3"), song("tune", ""));
        assert_eq!(named(""), song("", ""));
    }

    #[test]
    fn tags_are_read_in_their_encodings() {
        let file = tagged(
            3,
            &[(b"TPE1", b"\0Bj\xf6rk"), (b"TIT2", b"\x01\xff\xfeH\0i\0")],
        );
        assert_eq!(tags(&file), Some(song("Hi", "Björk")));
        let file = tagged(4, &[(b"TIT2", "\x03Où\0more".as_bytes())]);
        assert_eq!(tags(&file), Some(song("Où", "")));
    }

    #[test]
    fn broken_tags_do_no_harm() {
        let file = tagged(3, &[(b"TIT2", b"\0Song")]);
        for end in 0..file.len() {
            let _ = tags(&file[..end]);
        }
        assert_eq!(tags(b"no tags in here"), None);
        assert_eq!(of(Path::new("/nowhere"), "A - B"), song("B", "A"));
    }
}
