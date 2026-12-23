//! Voice message helpers for Discord (`IS_VOICE_MESSAGE`, OGG Opus duration and waveform).

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;

/// Discord `MessageFlags::IS_VOICE_MESSAGE` (`1 << 13`).
pub const IS_VOICE_MESSAGE_FLAG: u64 = 1 << 13;

/// Maximum waveform sample count accepted by Discord (1 byte per sample, 0..=255).
pub const MAX_WAVEFORM_SAMPLES: usize = 256;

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

/// Estimates a Discord waveform (0..=255 bytes, up to `sample_count`) from OGG packet sizes
/// or raw bytes when the caller does not provide precomputed PCM amplitude samples.
///
/// VBR Opus frame sizes correlate strongly with speech energy, producing a clean visual
/// waveform without requiring a C Opus decoder.
pub fn estimate_waveform(bytes: &[u8], sample_count: usize) -> Vec<u8> {
    let count = sample_count.clamp(1, MAX_WAVEFORM_SAMPLES);
    let packet_sizes = collect_ogg_packet_sizes(bytes);

    if packet_sizes.is_empty() {
        return vec![128; count.min(32)];
    }

    let max_size = packet_sizes.iter().copied().max().unwrap_or(1).max(1) as f64;
    let out_len = count.min(packet_sizes.len().max(16));
    let mut result = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let start = i * packet_sizes.len() / out_len;
        let end = ((i + 1) * packet_sizes.len() / out_len)
            .max(start + 1)
            .min(packet_sizes.len());
        let avg = packet_sizes[start..end].iter().sum::<usize>() as f64 / (end - start) as f64;
        let scaled = ((avg / max_size) * 230.0 + 20.0).clamp(0.0, 255.0) as u8;
        result.push(scaled);
    }
    result
}

fn collect_ogg_packet_sizes(bytes: &[u8]) -> Vec<usize> {
    let mut sizes = Vec::new();
    let mut offset = 0usize;
    let mut current_packet = 0usize;

    while offset + 27 <= bytes.len() {
        if &bytes[offset..offset + 4] != b"OggS" {
            offset += 1;
            continue;
        }
        let granule = u64::from_le_bytes(match bytes[offset + 6..offset + 14].try_into() {
            Ok(arr) => arr,
            Err(_) => break,
        });
        let segment_count = usize::from(bytes[offset + 26]);
        let seg_table_end = offset + 27 + segment_count;
        if seg_table_end > bytes.len() {
            break;
        }
        let seg_table = &bytes[offset + 27..seg_table_end];
        let body_len: usize = seg_table.iter().map(|&b| usize::from(b)).sum();
        let body_end = seg_table_end + body_len;
        if body_end > bytes.len() {
            break;
        }

        // Skip header pages (granule == 0).
        if granule > 0 && granule != u64::MAX {
            for &lacing in seg_table {
                current_packet += usize::from(lacing);
                if lacing < 255 {
                    sizes.push(current_packet);
                    current_packet = 0;
                }
            }
        }
        offset = body_end;
    }

    sizes
}

/// Encodes raw 0..=255 waveform samples into Discord's base64 waveform string.
pub fn encode_waveform(samples: &[u8]) -> String {
    let clamped = &samples[..samples.len().min(MAX_WAVEFORM_SAMPLES)];
    STANDARD.encode(clamped)
}

/// Decodes Discord's base64 waveform string into 0..=255 samples.
pub fn decode_waveform(encoded: &str) -> Vec<u8> {
    STANDARD.decode(encoded).unwrap_or_default()
}

/// Converts Discord's 0..=255 waveform samples into crm-chat/Telegram's 0..=31 scale.
pub fn to_page_waveform(samples: &[u8]) -> Vec<u8> {
    samples.iter().map(|&s| s >> 3).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_ogg_page(granule: u64, payload: &[u8]) -> Vec<u8> {
        let mut page = Vec::new();
        page.extend_from_slice(b"OggS");
        page.push(0); // version
        page.push(0); // header type
        page.extend_from_slice(&granule.to_le_bytes());
        page.extend_from_slice(&1u32.to_le_bytes()); // serial
        page.extend_from_slice(&0u32.to_le_bytes()); // sequence
        page.extend_from_slice(&0u32.to_le_bytes()); // crc placeholder
        let mut remaining = payload.len();
        let mut lacing = Vec::new();
        loop {
            let chunk = remaining.min(255);
            lacing.push(chunk as u8);
            remaining -= chunk;
            if chunk < 255 {
                break;
            }
        }
        page.push(lacing.len() as u8);
        page.extend_from_slice(&lacing);
        page.extend_from_slice(payload);
        page
    }

    #[test]
    fn parses_ogg_opus_duration_and_waveform() {
        // OpusHead header: magic(8) + version(1) + channels(1) + pre_skip(2=312) + rate(4) + gain(2) + mapping(1)
        let mut head = Vec::from(&b"OpusHead"[..]);
        head.push(1);
        head.push(1);
        head.extend_from_slice(&312u16.to_le_bytes());
        head.extend_from_slice(&48_000u32.to_le_bytes());
        head.extend_from_slice(&0u16.to_le_bytes());
        head.push(0);

        let mut ogg = Vec::new();
        ogg.extend_from_slice(&make_ogg_page(0, &head));
        ogg.extend_from_slice(&make_ogg_page(
            0,
            b"OpusTags\x00\x00\x00\x00\x00\x00\x00\x00",
        ));
        ogg.extend_from_slice(&make_ogg_page(48_312, &[0xaa; 80]));
        ogg.extend_from_slice(&make_ogg_page(96_312, &[0xbb; 160]));

        let duration = ogg_opus_duration_secs(&ogg).expect("duration");
        assert!(
            (duration - 2.0).abs() < 0.001,
            "expected ~2.0s, got {duration}"
        );

        let wf = estimate_waveform(&ogg, 64);
        assert!(!wf.is_empty());
        let encoded = encode_waveform(&wf);
        assert_eq!(decode_waveform(&encoded), wf);
        assert!(to_page_waveform(&wf).iter().all(|&s| s <= 31));
    }
}
