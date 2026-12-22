//! Whether a file that arrived is the one sent, on networks that make their
//! own of some kinds (`Network::keeps_bytes`): what must stay the same is
//! then what is in the file, not its bytes.

use anyhow::{bail, ensure, Result};
use crm_chat_core::MediaKind;
use crm_chat_network::Network;
use sha2::{Digest, Sha256};

/// How much longer or shorter a re-encoded video may be, in seconds.
const SLACK: f64 = 0.25;

/// The same bytes; or, for a kind the network re-encodes, the same picture
/// (its size), the same video (its size and length) or the same sound (an
/// Ogg voice message's packets, whatever pages they are packed in).
pub(crate) fn same_file(
    network: &dyn Network,
    kind: MediaKind,
    got: &[u8],
    sent: &[u8],
) -> Result<()> {
    if Sha256::digest(got) == Sha256::digest(sent) {
        return Ok(());
    }
    let sizes = format!("{} bytes, {} were sent", got.len(), sent.len());
    if network.keeps_bytes(kind) {
        bail!("the file is not what was sent ({sizes})");
    }
    match kind {
        MediaKind::Photo => {
            let (got, sent) = (picture_size(got), picture_size(sent));
            ensure!(
                got.is_some() && got == sent,
                "the photo is not the picture sent ({sizes}): {got:?}, not {sent:?}"
            );
        }
        MediaKind::Video | MediaKind::Animation => {
            let (Some(got), Some(sent)) = (video(got), video(sent)) else {
                bail!("the video is no MP4 ({sizes})");
            };
            ensure!(
                got.size == sent.size && (got.seconds - sent.seconds).abs() <= SLACK,
                "the video is not the one sent ({sizes}): {got:?}, not {sent:?}"
            );
        }
        MediaKind::Voice => {
            let (got, sent) = (ogg_sound(got), ogg_sound(sent));
            ensure!(
                got.is_some() && got == sent,
                "the voice message's sound is not what was sent ({sizes})"
            );
        }
        _ => bail!("the {kind:?} is not what was sent ({sizes})"),
    }
    Ok(())
}

/// A big-endian number of up to eight bytes.
fn number(bytes: &[u8], at: usize, length: usize) -> Option<u64> {
    let bytes = bytes.get(at..at.checked_add(length)?)?;
    Some(
        bytes
            .iter()
            .fold(0, |sum, byte| (sum << 8) | u64::from(*byte)),
    )
}

/// A PNG's or a JPEG's width and height, from its header.
pub(crate) fn picture_size(bytes: &[u8]) -> Option<(u64, u64)> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some((number(bytes, 16, 4)?, number(bytes, 20, 4)?));
    }
    if !bytes.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let mut at = 2;
    while at + 4 <= bytes.len() {
        if bytes[at] != 0xFF {
            at += 1;
            continue;
        }
        let marker = bytes[at + 1];
        // A start of frame (not DHT, JPG or DAC, which share the range).
        if (0xC0..=0xCF).contains(&marker) && !matches!(marker, 0xC4 | 0xC8 | 0xCC) {
            return Some((number(bytes, at + 7, 2)?, number(bytes, at + 5, 2)?));
        }
        if marker == 0xFF || marker == 0x01 || (0xD0..=0xD9).contains(&marker) {
            at += if marker == 0xFF { 1 } else { 2 };
            continue;
        }
        at += 2 + number(bytes, at + 2, 2)? as usize;
    }
    None
}

/// What stays of a video when it is encoded anew.
#[derive(Debug, PartialEq)]
struct Video {
    size: (u64, u64),
    seconds: f64,
}

/// The boxes in a stretch of an MP4: each one's type and contents.
fn boxes(mut bytes: &[u8]) -> Vec<(&[u8], &[u8])> {
    let mut found = Vec::new();
    while let (Some(short), Some(kind)) = (number(bytes, 0, 4), bytes.get(4..8)) {
        let (header, size) = match short {
            0 => (8, bytes.len()),
            1 => (16, number(bytes, 8, 8).unwrap_or(0) as usize),
            size => (8, size as usize),
        };
        let Some(contents) = bytes.get(header..size) else {
            break;
        };
        found.push((kind, contents));
        bytes = &bytes[size..];
    }
    found
}

fn video(bytes: &[u8]) -> Option<Video> {
    let of = |within: &'_ [u8], kind: &[u8]| -> Vec<Vec<u8>> {
        boxes(within)
            .into_iter()
            .filter(|(found, _)| *found == kind)
            .map(|(_, contents)| contents.to_vec())
            .collect()
    };
    let moov = of(bytes, b"moov").pop()?;
    let head = of(&moov, b"mvhd").pop()?;
    // Version 1 has eight-byte times.
    let (scale, length) = if head.first() == Some(&1) {
        (number(&head, 20, 4)?, number(&head, 24, 8)?)
    } else {
        (number(&head, 12, 4)?, number(&head, 16, 4)?)
    };
    // A track's size is the last eight bytes of its header, in 16.16; a
    // sound track's is 0×0.
    let size = of(&moov, b"trak").iter().find_map(|track| {
        let head = of(track, b"tkhd").pop()?;
        let at = head.len().checked_sub(8)?;
        let size = (number(&head, at, 4)? >> 16, number(&head, at + 4, 4)? >> 16);
        (size != (0, 0)).then_some(size)
    })?;
    Some(Video {
        size,
        seconds: length as f64 / scale.max(1) as f64,
    })
}

/// The sound in an Ogg file: what its pages hold after the two header
/// packets, without the pages' own numbers and checksums.
fn ogg_sound(mut bytes: &[u8]) -> Option<Vec<u8>> {
    let mut sound = Vec::new();
    while !bytes.is_empty() {
        if !bytes.starts_with(b"OggS") {
            return None;
        }
        let segments = *bytes.get(26)? as usize;
        let lengths = bytes.get(27..27 + segments)?;
        let start = 27 + segments;
        let end = start + lengths.iter().map(|length| *length as usize).sum::<usize>();
        let page = bytes.get(start..end)?;
        if !page.starts_with(b"OpusHead") && !page.starts_with(b"OpusTags") {
            sound.extend_from_slice(page);
        }
        bytes = &bytes[end..];
    }
    (!sound.is_empty()).then_some(sound)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boxed(kind: &[u8], contents: &[u8]) -> Vec<u8> {
        let size = (contents.len() + 8) as u32;
        [&size.to_be_bytes(), kind, contents].concat()
    }

    fn mp4(width: u32, height: u32, milliseconds: u32) -> Vec<u8> {
        let times = [0, 0, 0, 1000, milliseconds].map(u32::to_be_bytes).concat();
        let track = |width: u32, height: u32| {
            let sizes = [width << 16, height << 16].map(u32::to_be_bytes).concat();
            boxed(b"trak", &boxed(b"tkhd", &[vec![0; 76], sizes].concat()))
        };
        let moov = [boxed(b"mvhd", &times), track(0, 0), track(width, height)].concat();
        [boxed(b"ftyp", b"isom"), boxed(b"moov", &moov)].concat()
    }

    #[test]
    fn a_png_and_a_jpeg_say_their_size() {
        assert_eq!(picture_size(crate::world::TINY_PNG), Some((1, 1)));
        // SOI, an APP0 of 2 bytes, SOF0: 8 bits, 3 high, 5 wide.
        let jpeg = [
            0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x02, 0xFF, 0xC0, 0x00, 0x11, 0x08, 0x00, 0x03, 0x00,
            0x05,
        ];
        assert_eq!(picture_size(&jpeg), Some((5, 3)));
        assert_eq!(picture_size(b"GIF89a"), None);
    }

    #[test]
    fn a_video_is_its_size_and_length() {
        let found = video(&mp4(96, 64, 2020)).unwrap();
        assert_eq!(found.size, (96, 64));
        assert_eq!(found.seconds, 2.02);
        assert_eq!(video(b"not a video at all"), None);
    }

    /// An Ogg page with one packet, the serial number and checksum filled
    /// with `mark`.
    fn page(mark: u8, packet: &[u8]) -> Vec<u8> {
        let mut page = b"OggS".to_vec();
        page.resize(26, mark);
        page.extend([1, packet.len() as u8]);
        page.extend(packet);
        page
    }

    #[test]
    fn a_sound_is_the_same_in_other_pages() {
        let file = |mark: u8, tags: &[u8], sound: &[u8]| {
            [page(mark, b"OpusHead"), page(mark, tags), page(mark, sound)].concat()
        };
        let sent = ogg_sound(&file(1, b"OpusTagsffmpeg", b"la la"));
        assert_eq!(sent.as_deref(), Some(&b"la la"[..]));
        assert_eq!(ogg_sound(&file(2, b"OpusTagsMeta", b"la la")), sent);
        assert_ne!(ogg_sound(&file(1, b"OpusTagsffmpeg", b"la lo")), sent);
        assert_eq!(ogg_sound(b"ID3 not Ogg"), None);
    }
}
