//! WebM files, as far as a video sticker needs them: one VP9 track whose
//! blocks carry their transparency beside them (`BlockAdditional` 1, the
//! WebM "alpha mode"). Written from the Matroska and WebM container
//! specifications (RFC 9559, webmproject.org/docs/container).

use crate::Error;

/// One frame of the track: its time in milliseconds, the VP9 packet, and the
/// packet of its transparency.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub at: i64,
    pub key: bool,
    pub data: Vec<u8>,
    pub alpha: Option<Vec<u8>>,
}

/// A file: its size, its length in milliseconds (0: not said) and frames.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Movie {
    pub width: u32,
    pub height: u32,
    pub lasts: i64,
    pub blocks: Vec<Block>,
}

mod id {
    pub const EBML: u32 = 0x1A45_DFA3;
    pub const SEGMENT: u32 = 0x1853_8067;
    pub const INFO: u32 = 0x1549_A966;
    pub const TIMESTAMP_SCALE: u32 = 0x2A_D7B1;
    pub const DURATION: u32 = 0x4489;
    pub const TRACKS: u32 = 0x1654_AE6B;
    pub const TRACK_ENTRY: u32 = 0xAE;
    pub const TRACK_NUMBER: u32 = 0xD7;
    pub const TRACK_UID: u32 = 0x73C5;
    pub const TRACK_TYPE: u32 = 0x83;
    pub const CODEC_ID: u32 = 0x86;
    pub const MAX_BLOCK_ADDITION_ID: u32 = 0x55EE;
    pub const VIDEO: u32 = 0xE0;
    pub const PIXEL_WIDTH: u32 = 0xB0;
    pub const PIXEL_HEIGHT: u32 = 0xBA;
    pub const ALPHA_MODE: u32 = 0x53C0;
    pub const CLUSTER: u32 = 0x1F43_B675;
    pub const TIMESTAMP: u32 = 0xE7;
    pub const SIMPLE_BLOCK: u32 = 0xA3;
    pub const BLOCK_GROUP: u32 = 0xA0;
    pub const BLOCK: u32 = 0xA1;
    pub const REFERENCE_BLOCK: u32 = 0xFB;
    pub const BLOCK_ADDITIONS: u32 = 0x75A1;
    pub const BLOCK_MORE: u32 = 0xA6;
    pub const BLOCK_ADD_ID: u32 = 0xEE;
    pub const BLOCK_ADDITIONAL: u32 = 0xA5;
}

/// The elements of a master element's bytes, one after another.
struct Elements<'a>(&'a [u8]);

/// An element's length, `None` when the file leaves it open.
fn length(bytes: &[u8]) -> Option<(Option<usize>, usize)> {
    let first = *bytes.first()?;
    let width = first.leading_zeros() as usize + 1;
    if width > 8 || bytes.len() < width {
        return None;
    }
    let mut value = u64::from(first) & ((1u64 << (8 - width)) - 1);
    for byte in &bytes[1..width] {
        value = value << 8 | u64::from(*byte);
    }
    if value == (1u64 << (7 * width)) - 1 {
        return Some((None, width));
    }
    Some((Some(usize::try_from(value).ok()?), width))
}

impl<'a> Iterator for Elements<'a> {
    type Item = (u32, &'a [u8]);

    fn next(&mut self) -> Option<Self::Item> {
        let first = *self.0.first()?;
        let width = first.leading_zeros() as usize + 1;
        if width > 4 || self.0.len() < width {
            return None;
        }
        let id = self.0[..width]
            .iter()
            .fold(0, |id, byte| id << 8 | u32::from(*byte));
        let rest = &self.0[width..];
        let (size, width) = length(rest)?;
        let rest = &rest[width..];
        // An open or cut-off element goes to the end of what there is.
        let size = size.unwrap_or(rest.len()).min(rest.len());
        let (body, after) = rest.split_at(size);
        self.0 = after;
        Some((id, body))
    }
}

fn number(bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .take(8)
        .fold(0, |value, byte| value << 8 | u64::from(*byte))
}

fn float(bytes: &[u8]) -> f64 {
    match bytes.len() {
        4 => f64::from(f32::from_bits(number(bytes) as u32)),
        8 => f64::from_bits(number(bytes)),
        _ => 0.0,
    }
}

/// A block's track, its time in its cluster, its flags and its frame.
fn block(bytes: &[u8]) -> Option<(u64, i16, u8, &[u8])> {
    let (track, width) = length(bytes)?;
    let head = bytes.get(width..width + 3)?;
    // Laced blocks hold several frames; video does not use them.
    if head[2] & 0x06 != 0 {
        return None;
    }
    Some((
        track? as u64,
        i16::from_be_bytes([head[0], head[1]]),
        head[2],
        &bytes[width + 3..],
    ))
}

impl Movie {
    /// Reads the file's first VP9 track.
    pub fn read(bytes: &[u8]) -> Result<Self, Error> {
        let mut top = Elements(bytes);
        if top.next().map(|(id, _)| id) != Some(id::EBML) {
            return Err(Error::unreadable());
        }
        let segment = top
            .find(|(id, _)| *id == id::SEGMENT)
            .map(|(_, body)| body)
            .ok_or_else(Error::unreadable)?;
        let mut scale = 1_000_000u64;
        let mut lasts = 0.0;
        let mut track = None;
        let mut blocks = Vec::new();
        let (mut width, mut height) = (0, 0);
        for (element, body) in Elements(segment) {
            match element {
                id::INFO => {
                    for (element, body) in Elements(body) {
                        match element {
                            id::TIMESTAMP_SCALE => scale = number(body).max(1),
                            id::DURATION => lasts = float(body),
                            _ => {}
                        }
                    }
                }
                id::TRACKS => {
                    for (_, entry) in Elements(body).filter(|(id, _)| *id == id::TRACK_ENTRY) {
                        let (mut its, mut vp9) = (0, false);
                        let mut size = (0, 0);
                        for (element, body) in Elements(entry) {
                            match element {
                                id::TRACK_NUMBER => its = number(body),
                                id::CODEC_ID => vp9 = body == b"V_VP9",
                                id::VIDEO => {
                                    for (element, body) in Elements(body) {
                                        match element {
                                            id::PIXEL_WIDTH => size.0 = number(body) as u32,
                                            id::PIXEL_HEIGHT => size.1 = number(body) as u32,
                                            _ => {}
                                        }
                                    }
                                }
                                _ => {}
                            }
                        }
                        if vp9 && track.is_none() {
                            track = Some(its);
                            (width, height) = size;
                        }
                    }
                }
                id::CLUSTER => {
                    let track = track.ok_or_else(Error::unreadable)?;
                    read_cluster(body, track, scale, &mut blocks);
                }
                _ => {}
            }
        }
        if blocks.is_empty() {
            return Err(Error::unreadable());
        }
        blocks.sort_by_key(|block| block.at);
        Ok(Self {
            width,
            height,
            lasts: (lasts * scale as f64 / 1e6) as i64,
            blocks,
        })
    }

    /// The file, with one cluster (its times fit: a sticker is seconds long).
    pub fn write(&self) -> Vec<u8> {
        let mut head = Vec::new();
        for (id, value) in [(0x4286, 1), (0x42F7, 1), (0x42F2, 4), (0x42F3, 8)] {
            put_number(&mut head, id, value);
        }
        put(&mut head, 0x4282, b"webm");
        put_number(&mut head, 0x4287, 4);
        put_number(&mut head, 0x4285, 2);

        let mut info = Vec::new();
        put_number(&mut info, id::TIMESTAMP_SCALE, 1_000_000);
        put(
            &mut info,
            id::DURATION,
            &(self.lasts as f64).to_bits().to_be_bytes(),
        );
        put(&mut info, 0x4D80, b"crm-chat");
        put(&mut info, 0x5741, b"crm-chat");

        let mut video = Vec::new();
        put_number(&mut video, id::PIXEL_WIDTH, u64::from(self.width));
        put_number(&mut video, id::PIXEL_HEIGHT, u64::from(self.height));
        let alpha = self.blocks.iter().any(|block| block.alpha.is_some());
        put_number(&mut video, id::ALPHA_MODE, u64::from(alpha));
        let mut entry = Vec::new();
        put_number(&mut entry, id::TRACK_NUMBER, 1);
        put_number(&mut entry, id::TRACK_UID, 1);
        put_number(&mut entry, id::TRACK_TYPE, 1);
        put(&mut entry, id::CODEC_ID, b"V_VP9");
        put_number(&mut entry, id::MAX_BLOCK_ADDITION_ID, u64::from(alpha));
        put(&mut entry, id::VIDEO, &video);
        let mut tracks = Vec::new();
        put(&mut tracks, id::TRACK_ENTRY, &entry);

        let mut cluster = Vec::new();
        put_number(&mut cluster, id::TIMESTAMP, 0);
        let mut before = 0;
        for block in &self.blocks {
            let mut frame = vec![0x81];
            let at = i16::try_from(block.at).unwrap_or(i16::MAX);
            frame.extend_from_slice(&at.to_be_bytes());
            frame.push(0);
            frame.extend_from_slice(&block.data);
            let mut group = Vec::new();
            put(&mut group, id::BLOCK, &frame);
            if let Some(alpha) = &block.alpha {
                let mut more = Vec::new();
                put_number(&mut more, id::BLOCK_ADD_ID, 1);
                put(&mut more, id::BLOCK_ADDITIONAL, alpha);
                let mut additions = Vec::new();
                put(&mut additions, id::BLOCK_MORE, &more);
                put(&mut group, id::BLOCK_ADDITIONS, &additions);
            }
            if !block.key {
                let back = i16::try_from(before - block.at).unwrap_or(-1);
                put(&mut group, id::REFERENCE_BLOCK, &back.to_be_bytes());
            }
            before = block.at;
            put(&mut cluster, id::BLOCK_GROUP, &group);
        }

        let mut segment = Vec::new();
        put(&mut segment, id::INFO, &info);
        put(&mut segment, id::TRACKS, &tracks);
        put(&mut segment, id::CLUSTER, &cluster);
        let mut file = Vec::new();
        put(&mut file, id::EBML, &head);
        put(&mut file, id::SEGMENT, &segment);
        file
    }
}

fn read_cluster(body: &[u8], track: u64, scale: u64, blocks: &mut Vec<Block>) {
    let mut base = 0i64;
    let time = |base: i64, at: i16| {
        let ticks = i128::from(base) + i128::from(at);
        i64::try_from(ticks * i128::from(scale) / 1_000_000).unwrap_or(0)
    };
    for (element, body) in Elements(body) {
        match element {
            id::TIMESTAMP => base = i64::try_from(number(body)).unwrap_or(0),
            id::SIMPLE_BLOCK => {
                if let Some((its, at, flags, data)) = block(body) {
                    if its == track {
                        blocks.push(Block {
                            at: time(base, at),
                            key: flags & 0x80 != 0,
                            data: data.to_vec(),
                            alpha: None,
                        });
                    }
                }
            }
            id::BLOCK_GROUP => {
                let (mut found, mut alpha, mut key) = (None, None, true);
                for (element, body) in Elements(body) {
                    match element {
                        id::BLOCK => found = block(body),
                        id::REFERENCE_BLOCK => key = false,
                        id::BLOCK_ADDITIONS => alpha = alpha.or_else(|| additional(body)),
                        _ => {}
                    }
                }
                if let Some((its, at, _, data)) = found {
                    if its == track {
                        blocks.push(Block {
                            at: time(base, at),
                            key,
                            data: data.to_vec(),
                            alpha: alpha.map(<[u8]>::to_vec),
                        });
                    }
                }
            }
            _ => {}
        }
    }
}

/// A block's transparency: its addition 1 (the default id).
fn additional(additions: &[u8]) -> Option<&[u8]> {
    Elements(additions)
        .filter(|(id, _)| *id == id::BLOCK_MORE)
        .find_map(|(_, more)| {
            let (mut its, mut data) = (1, None);
            for (element, body) in Elements(more) {
                match element {
                    id::BLOCK_ADD_ID => its = number(body),
                    id::BLOCK_ADDITIONAL => data = Some(body),
                    _ => {}
                }
            }
            data.filter(|_| its == 1)
        })
}

fn put(to: &mut Vec<u8>, id: u32, body: &[u8]) {
    let bytes = id.to_be_bytes();
    let start = bytes.iter().position(|byte| *byte != 0).unwrap_or(3);
    to.extend_from_slice(&bytes[start..]);
    // Lengths always take eight bytes: simple, and any size fits.
    to.extend_from_slice(&(0x0100_0000_0000_0000u64 | body.len() as u64).to_be_bytes());
    to.extend_from_slice(body);
}

fn put_number(to: &mut Vec<u8>, id: u32, value: u64) {
    let bytes = value.to_be_bytes();
    let start = bytes.iter().position(|byte| *byte != 0).unwrap_or(7);
    put(to, id, &bytes[start..]);
}

#[cfg(test)]
mod tests {
    use super::{Block, Movie};

    #[test]
    fn a_file_reads_back_as_written() {
        let movie = Movie {
            width: 512,
            height: 300,
            lasts: 66,
            blocks: vec![
                Block {
                    at: 0,
                    key: true,
                    data: vec![1, 2, 3],
                    alpha: Some(vec![9; 300]),
                },
                Block {
                    at: 33,
                    key: false,
                    data: vec![4; 200],
                    alpha: Some(vec![5]),
                },
            ],
        };
        assert_eq!(Movie::read(&movie.write()), Ok(movie));
    }

    #[test]
    fn anything_else_is_refused_without_a_panic() {
        let whole = Movie {
            width: 8,
            height: 8,
            lasts: 1,
            blocks: vec![Block {
                at: 0,
                key: true,
                data: vec![7; 40],
                alpha: None,
            }],
        }
        .write();
        assert!(Movie::read(b"").is_err());
        assert!(Movie::read(b"RIFF....WEBP").is_err());
        for end in 0..whole.len() {
            let _ = Movie::read(&whole[..end]);
        }
    }
}
