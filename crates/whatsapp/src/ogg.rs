//! Just enough of Ogg to send a voice message: whether a file is Opus in
//! Ogg, and how long it plays. WhatsApp voice messages are Opus in Ogg, and
//! the message carries the length in seconds.

/// The length of an Ogg Opus file in whole seconds (at least 1), or `None`
/// when the bytes are not Ogg Opus.
pub fn opus_seconds(bytes: &[u8]) -> Option<u32> {
    let mut offset = 0;
    let mut pre_skip: Option<u64> = None;
    let mut last_granule: Option<u64> = None;
    while offset + 27 <= bytes.len() {
        if &bytes[offset..offset + 4] != b"OggS" {
            return None;
        }
        let granule = u64::from_le_bytes(bytes[offset + 6..offset + 14].try_into().ok()?);
        let segments = usize::from(bytes[offset + 26]);
        let table_end = offset + 27 + segments;
        let table = bytes.get(offset + 27..table_end)?;
        let body_len: usize = table.iter().map(|&lacing| usize::from(lacing)).sum();
        let body = bytes.get(table_end..table_end + body_len)?;
        if pre_skip.is_none() {
            // The first page holds the OpusHead packet: magic, version,
            // channels, then the pre-skip in samples at 48 kHz.
            if body.len() < 19 || &body[..8] != b"OpusHead" {
                return None;
            }
            pre_skip = Some(u64::from(u16::from_le_bytes([body[10], body[11]])));
        }
        // A granule of all ones means no packet ends on this page.
        if granule != u64::MAX {
            last_granule = Some(granule);
        }
        offset = table_end + body_len;
    }
    let samples = last_granule?.saturating_sub(pre_skip?);
    u32::try_from(((samples + 24_000) / 48_000).max(1)).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(granule: u64, body: &[u8]) -> Vec<u8> {
        let mut page = b"OggS".to_vec();
        page.push(0); // version
        page.push(0); // header type
        page.extend_from_slice(&granule.to_le_bytes());
        page.extend_from_slice(&[0; 4]); // serial
        page.extend_from_slice(&[0; 4]); // sequence
        page.extend_from_slice(&[0; 4]); // checksum (not checked)
        let mut lacing = Vec::new();
        let mut left = body.len();
        while left >= 255 {
            lacing.push(255);
            left -= 255;
        }
        lacing.push(u8::try_from(left).unwrap());
        page.push(u8::try_from(lacing.len()).unwrap());
        page.extend_from_slice(&lacing);
        page.extend_from_slice(body);
        page
    }

    #[test]
    fn reads_the_length() {
        let mut head = b"OpusHead".to_vec();
        head.extend_from_slice(&[1, 1]); // version, channels
        head.extend_from_slice(&312u16.to_le_bytes()); // pre-skip
        head.extend_from_slice(&48_000u32.to_le_bytes());
        head.extend_from_slice(&[0, 0, 0]);
        let mut file = page(0, &head);
        file.extend(page(0, b"OpusTags........"));
        file.extend(page(48_000 * 3 + 312, &[7; 300]));
        file.extend(page(48_000 * 7 + 312 + 10, &[7; 40]));
        assert_eq!(opus_seconds(&file), Some(7));
        assert_eq!(opus_seconds(b"not ogg at all, just text"), None);
        let mut vorbis = page(0, b"\x01vorbis.................");
        vorbis.extend(page(1000, &[1; 10]));
        assert_eq!(opus_seconds(&vorbis), None);
    }
}
