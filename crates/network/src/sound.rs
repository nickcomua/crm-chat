//! How long a voice message is, read from its file: where the network does
//! not say. The kinds phones and browsers record: Ogg with Opus, M4A, and
//! bare AAC (ADTS).

/// The length in whole seconds, at least one.
pub fn seconds(bytes: &[u8]) -> Option<i32> {
    let length = if bytes.starts_with(b"OggS") {
        ogg_opus_duration_secs(bytes)
    } else if bytes.get(4..8) == Some(b"ftyp") {
        mp4(bytes)
    } else {
        adts(bytes)
    }?;
    // A header may claim anything; a day is more than anyone records.
    (length.is_finite() && length <= 86_400.0).then(|| (length.round() as i32).max(1))
}

/// Extracts duration in seconds from an OGG/Opus bitstream (RFC 7845) without C codec deps.
///
/// Opus always uses a 48 kHz granule clock in OGG containers. The duration is
/// `(last_granule_position - pre_skip) / 48_000.0`.
pub fn ogg_opus_duration_secs(bytes: &[u8]) -> Option<f64> {
    let mut offset = 0usize;
    let mut pre_skip: u64 = 0;
    let mut last_granule: Option<u64> = None;

    while offset + 27 <= bytes.len() {
        if &bytes[offset..offset + 4] != b"OggS" {
            // Advance to next capture pattern if resyncing.
            offset += 1;
            continue;
        }
        let granule = u64::from_le_bytes(bytes[offset + 6..offset + 14].try_into().ok()?);
        let segment_count = usize::from(bytes[offset + 26]);
        let seg_table_end = offset + 27 + segment_count;
        if seg_table_end > bytes.len() {
            break;
        }
        let body_len: usize = bytes[offset + 27..seg_table_end]
            .iter()
            .map(|&b| usize::from(b))
            .sum();
        let body_start = seg_table_end;
        let body_end = body_start + body_len;
        if body_end > bytes.len() {
            break;
        }

        let body = &bytes[body_start..body_end];
        // Parse RFC 7845 OpusHead identification header (magic "OpusHead", pre-skip at offset 10..12).
        if body.len() >= 12 && &body[0..8] == b"OpusHead" {
            pre_skip = u64::from(u16::from_le_bytes([body[10], body[11]]));
        }

        if granule > 0 && granule != u64::MAX {
            last_granule = Some(granule);
        }

        offset = body_end;
    }

    let total_samples = last_granule?.saturating_sub(pre_skip);
    Some((total_samples as f64 / 48_000.0).max(0.01))
}

fn number(bytes: &[u8], at: usize, size: usize) -> Option<u64> {
    let bytes = bytes.get(at..at.checked_add(size)?)?;
    Some(
        bytes
            .iter()
            .fold(0, |sum, byte| sum << 8 | u64::from(*byte)),
    )
}

/// The inside of the first box of this name.
fn inside<'a>(mut bytes: &'a [u8], name: &[u8; 4]) -> Option<&'a [u8]> {
    loop {
        let (head, size) = match number(bytes, 0, 4)? {
            0 => (8, bytes.len()),
            1 => (16, usize::try_from(number(bytes, 8, 8)?).ok()?),
            size => (8, usize::try_from(size).ok()?),
        };
        // A box is never smaller than its head: this always goes on.
        let body = bytes.get(head..size)?;
        if bytes.get(4..8)? == name {
            return Some(body);
        }
        bytes = &bytes[size..];
    }
}

/// From the film header, which has the time's scale and the length in it.
fn mp4(bytes: &[u8]) -> Option<f64> {
    let head = inside(inside(bytes, b"moov")?, b"mvhd")?;
    let (scale, length) = if *head.first()? == 1 {
        (number(head, 20, 4)?, number(head, 24, 8)?)
    } else {
        (number(head, 12, 4)?, number(head, 16, 4)?)
    };
    (scale > 0 && length > 0).then(|| length as f64 / scale as f64)
}

/// Bare AAC says its length nowhere: its frames are counted.
fn adts(bytes: &[u8]) -> Option<f64> {
    const RATES: [u32; 13] = [
        96_000, 88_200, 64_000, 48_000, 44_100, 32_000, 24_000, 22_050, 16_000, 12_000, 11_025,
        8_000, 7_350,
    ];
    let (mut at, mut length) = (0, 0.0);
    while let Some(head) = bytes.get(at..at + 7) {
        if head[0] != 0xff || head[1] & 0xf6 != 0xf0 {
            break;
        }
        let rate = RATES.get(usize::from(head[2] >> 2 & 0x0f))?;
        let size =
            usize::from(head[3] & 3) << 11 | usize::from(head[4]) << 3 | usize::from(head[5] >> 5);
        if size < 7 {
            return None;
        }
        length += f64::from(u32::from(head[6] & 3) + 1) * 1024.0 / f64::from(*rate);
        at += size;
    }
    (length > 0.0).then_some(length)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boxed(name: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let size = u32::try_from(body.len() + 8).unwrap().to_be_bytes();
        [&size[..], name, body].concat()
    }

    #[test]
    fn an_m4a_says_its_length_in_its_head() {
        let mut head = vec![0; 12];
        head.extend(1000u32.to_be_bytes());
        head.extend(9_800u32.to_be_bytes());
        let mut long = vec![1];
        long.resize(20, 0);
        long.extend(48_000u32.to_be_bytes());
        long.extend((48_000u64 * 61).to_be_bytes());
        for (head, wanted) in [(head, 10), (long, 61)] {
            let film = boxed(
                b"moov",
                &[boxed(b"free", &[0; 5]), boxed(b"mvhd", &head)].concat(),
            );
            // The sound may come before the head or after it.
            let parts = [boxed(b"ftyp", b"M4A "), boxed(b"mdat", &[7; 40]), film];
            let file = parts.concat();
            assert_eq!(seconds(&file), Some(wanted));
            assert_eq!(seconds(&file[..file.len() - 4]), None, "cut off");
        }
    }

    #[test]
    fn bare_aac_is_counted() {
        // 44.1 kHz, frames of 20 bytes: 10 seconds are 431 of them.
        let mut frame = vec![0xff, 0xf1, 4 << 2, 0, 20 >> 3, (20 & 7) << 5, 0];
        frame.resize(20, 0);
        assert_eq!(seconds(&frame.repeat(431)), Some(10));
        assert_eq!(seconds(&frame), Some(1));
        assert_eq!(seconds(&[0xff, 0xf1, 4 << 2, 0, 0, 0, 0]), None);
    }

    #[test]
    fn what_is_no_sound_has_no_length() {
        for bytes in [
            &b""[..],
            b"OggS",
            b"\xff\xd8\xff\xe0 a picture",
            b"\0\0\0\x08ftyp",
        ] {
            assert_eq!(seconds(bytes), None);
        }
    }
}
