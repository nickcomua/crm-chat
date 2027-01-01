//! `X-Dynosaur`: tagged fields (tags 32 to 56), each value scrambled
//! byte-by-byte, encrypted, the key spliced in after a header byte.

use super::cipher::{self, Key};
use super::gnarly::{length_or_int, time_check};

/// Header byte: sign type 1, flag 8, mode 3.
pub const HEADER: u8 = (1 << 6) | 0x08 | 3;

/// The 32-bit hash the record uses for the query, body and user agent:
/// FNV-1-style with a multiply by 33 after each byte.
pub fn hash(text: &[u8]) -> u32 {
    let mut h: u32 = 2_166_136_260;
    for byte in text {
        let product = (h ^ u32::from(*byte)).wrapping_mul(16_777_619);
        h = product.wrapping_add(product.wrapping_mul(32));
    }
    h
}

/// Scrambles a value's decimal or text form; at least four bytes, then the
/// length in two.
pub fn scramble(text: &str) -> Vec<u8> {
    let chars: Vec<u64> = text.chars().map(u64::from).collect();
    let mut out = vec![0u8; chars.len().max(4) + 2];
    for (idx, ch) in chars.iter().enumerate() {
        let i = idx as u64;
        let mut val = (ch ^ (103 + i)) + ((i & 0xAA) + 1);
        val = (val << 2) + ((val << 2) >> 8);
        out[idx] = ((((val & 0xFF) ^ 0xBB) + 1) & 0xFF) as u8;
    }
    for (idx, slot) in out.iter_mut().enumerate().take(4).skip(chars.len()) {
        *slot = 0xDD + idx as u8;
    }
    let n = out.len();
    out[n - 2..].copy_from_slice(&(chars.len() as u16).to_be_bytes());
    out
}

/// The checksum field's own scramble.
pub fn scramble_check(text: &str) -> Vec<u8> {
    let chars: Vec<u64> = text.chars().map(u64::from).collect();
    let mut out = vec![0u8; chars.len().max(4) + 2];
    for (idx, ch) in chars.iter().enumerate() {
        let i = idx as u64;
        let mut val = ((ch ^ (102 + i)) + (i & 0xAA)) ^ 0xA5;
        val = (val << 1) + ((val << 1) >> 8);
        out[idx] = ((val & 0xFF) ^ 0xBB) as u8;
    }
    for (idx, slot) in out.iter_mut().enumerate().take(4).skip(chars.len()) {
        *slot = 0xDD + idx as u8;
    }
    let n = out.len();
    out[n - 2..].copy_from_slice(&(chars.len() as u16).to_be_bytes());
    out
}

/// Values a page sets from other bundles it loaded; zero on the login page's
/// first requests.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Extra {
    pub proof: u32,
    pub scm_version: String,
    pub bundle_digest: String,
    /// Field 56. `None` hashes the body, which TikTok accepts.
    pub proof_hash: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fields<'a> {
    pub query: &'a [u8],
    pub body: &'a [u8],
    pub user_agent: &'a [u8],
    pub envcode: u32,
    pub ubcode: u32,
    pub canvas: u32,
    pub version: &'a str,
    pub scm_version: &'a str,
    pub timestamp: u32,
    pub field8: u32,
    pub total_requests: u32,
    pub signed_requests: u32,
    /// Host and path of the page making the request.
    pub page: &'a str,
    pub extra: &'a Extra,
}

impl Fields<'_> {
    pub fn record(&self) -> Vec<(u8, Vec<u8>)> {
        let or_zero = |s: &str| {
            if s.is_empty() {
                "0".to_owned()
            } else {
                s.to_owned()
            }
        };
        let fixed = scramble_check("1");
        let mut entries: Vec<(u8, Vec<u8>)> = vec![
            (32, fixed.clone()),
            (33, fixed.clone()),
            (34, fixed),
            (35, scramble("0")),
            (
                36,
                scramble(&time_check(self.envcode, self.timestamp, self.field8).to_string()),
            ),
            (37, scramble(&self.signed_requests.to_string())),
            (38, scramble(&self.envcode.to_string())),
            (39, scramble(&self.timestamp.to_string())),
            (40, scramble(&self.extra.proof.to_string())),
            (41, scramble("0")),
            (42, scramble(self.version)),
            (43, hash(self.body).to_be_bytes().to_vec()),
            (44, scramble(&self.canvas.to_string())),
            (45, scramble("0")),
            (46, hash(self.query).to_be_bytes().to_vec()),
            (47, scramble(&self.total_requests.to_string())),
            (48, hash(self.user_agent).to_be_bytes().to_vec()),
            (49, scramble(self.scm_version)),
            (50, scramble(&or_zero(&self.extra.scm_version))),
            (51, scramble(&or_zero(&self.extra.bundle_digest))),
            (52, scramble(&self.field8.to_string())),
            (53, scramble(self.page)),
            (54, scramble(&self.ubcode.to_string())),
            (55, scramble("0")),
            (
                56,
                self.extra
                    .proof_hash
                    .unwrap_or_else(|| hash(self.body))
                    .to_be_bytes()
                    .to_vec(),
            ),
        ];
        let check = entries.iter().fold(0u8, |acc, (_, v)| acc ^ v[1]);
        entries[0].1 = scramble_check(&check.to_string());
        entries
    }
}

pub fn payload(record: &[(u8, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    for (tag, value) in record {
        out.push(*tag);
        out.extend(length_or_int(value.len() as u32));
        out.extend(value);
    }
    out
}

pub fn seal(payload: &[u8], key: Key) -> String {
    let mut cipher = payload.to_vec();
    cipher::crypt(key, &mut cipher);
    cipher::encode(&cipher::splice(HEADER, key, &cipher))
}

/// The header, key and plaintext of an `X-Dynosaur` value.
pub fn open(text: &str) -> Option<(u8, Key, Vec<u8>)> {
    let raw = cipher::decode(text)?;
    let (key, mut data) = cipher::unsplice(raw.get(1..)?)?;
    cipher::crypt(key, &mut data);
    Some((raw[0], key, data))
}

/// Tag → raw value, in order.
pub fn fields(payload: &[u8]) -> Option<Vec<(u8, Vec<u8>)>> {
    let mut out = Vec::new();
    let mut pos = 0;
    while pos < payload.len() {
        let tag = payload[pos];
        let len = u16::from_be_bytes(payload.get(pos + 1..pos + 3)?.try_into().ok()?) as usize;
        pos += 3;
        out.push((tag, payload.get(pos..pos + len)?.to_vec()));
        pos += len;
    }
    Some(out)
}

/// Reads a scrambled value back to text (by trying printable characters).
pub fn unscramble(data: &[u8]) -> Option<String> {
    let len = u16::from_be_bytes(data.get(data.len().checked_sub(2)?..)?.try_into().ok()?) as usize;
    let mut out = String::new();
    for idx in 0..len {
        let target = *data.get(idx)?;
        let found = (32u8..127).find(|c| {
            let mut probe = String::new();
            for _ in 0..idx {
                probe.push(' ');
            }
            probe.push(*c as char);
            scramble(&probe)[idx] == target
        })?;
        out.push(found as char);
    }
    Some(out)
}
