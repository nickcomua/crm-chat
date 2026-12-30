//! `X-Gnarly`: a count-prefixed record of the request's hashes, the time and
//! the client's fixed values, encrypted, with the key spliced in after a `K`.

use super::cipher::{self, Key};

/// One record value: numbers are written big-endian in two bytes (four from
/// 0xFE01 up), strings as their UTF-8 bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Int(u32),
    Text(String),
}

impl Value {
    fn bytes(&self) -> Vec<u8> {
        match self {
            Value::Int(n) => length_or_int(*n),
            Value::Text(s) => s.as_bytes().to_vec(),
        }
    }
}

/// Lengths and numbers share one encoding.
pub(super) fn length_or_int(n: u32) -> Vec<u8> {
    if n < 0xFE01 {
        (n as u16).to_be_bytes().to_vec()
    } else {
        n.to_be_bytes().to_vec()
    }
}

/// The order webmssdk 5.3.3 writes the fields in.
pub const ORDER: [u8; 17] = [4, 13, 0, 12, 7, 1, 2, 9, 8, 11, 6, 16, 10, 14, 15, 3, 5];

/// The fields before the two checks (indices 1 to 15).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fields {
    pub envcode: u32,
    pub ubcode: u32,
    /// MD5, hex, of the query string up to and including `msToken=…`.
    pub query_md5: String,
    pub body_md5: String,
    pub user_agent_md5: String,
    pub timestamp: u32,
    pub canvas: u32,
    /// A per-page-load value (microseconds when the SDK started).
    pub field8: u32,
    pub version: String,
    pub scm_version: String,
    pub total_requests: u32,
    pub signed_requests: u32,
}

impl Fields {
    /// Field index → value, 0 to 16, with both checks filled in.
    pub fn record(&self) -> Vec<(u8, Value)> {
        let mut fields: Vec<(u8, Value)> = vec![
            (1, Value::Int(self.envcode)),
            (2, Value::Int(self.ubcode)),
            (3, Value::Text(self.query_md5.clone())),
            (4, Value::Text(self.body_md5.clone())),
            (5, Value::Text(self.user_agent_md5.clone())),
            (6, Value::Int(self.timestamp)),
            (7, Value::Int(self.canvas)),
            (8, Value::Int(self.field8)),
            (9, Value::Text(self.version.clone())),
            (10, Value::Text(self.scm_version.clone())),
            (11, Value::Int(1)),
            (12, Value::Int(self.total_requests)),
            (13, Value::Int(self.signed_requests)),
            (
                14,
                Value::Int(time_check(self.envcode, self.timestamp, self.field8)),
            ),
            (
                15,
                Value::Int(canvas_check(self.timestamp, self.canvas, self.field8)),
            ),
        ];
        // 16: every field XORed, strings as their first four bytes.
        let all = fields.iter().fold(0u32, |acc, (_, v)| {
            acc ^ match v {
                Value::Int(n) => *n,
                Value::Text(s) => {
                    let mut four = [0u8; 4];
                    let bytes = s.as_bytes();
                    let n = bytes.len().min(4);
                    four[4 - n..].copy_from_slice(&bytes[..n]);
                    u32::from_be_bytes(four)
                }
            }
        });
        fields.push((16, Value::Int(all)));
        // 0: the numbers among 1 to 16 XORed.
        let numbers = fields.iter().fold(0u32, |acc, (_, v)| match v {
            Value::Int(n) => acc ^ n,
            Value::Text(_) => acc,
        });
        fields.push((0, Value::Int(numbers)));
        fields
    }
}

/// `(envcode << 16) | (time and field 8 halves XORed)`, shared with X-Dynosaur.
pub fn time_check(envcode: u32, timestamp: u32, field8: u32) -> u32 {
    let half = (timestamp >> 16) ^ (field8 >> 16) ^ (timestamp & 0xFFFF) ^ (field8 & 0xFFFF);
    (envcode << 16) | half
}

fn canvas_check(timestamp: u32, canvas: u32, field8: u32) -> u32 {
    let low = (timestamp & 0xFFFF) ^ (field8 & 0xFFFF);
    let high = (canvas & 0xFFFF) ^ (field8 >> 16);
    (high << 16) | low
}

/// The plaintext: field count, then index, length and value per field.
pub fn payload(record: &[(u8, Value)], order: &[u8]) -> Vec<u8> {
    let mut out = vec![record.len() as u8];
    for index in order {
        let Some((_, value)) = record.iter().find(|(i, _)| i == index) else {
            continue;
        };
        let bytes = value.bytes();
        out.push(*index);
        out.extend(length_or_int(bytes.len() as u32));
        out.extend(bytes);
    }
    out
}

pub fn seal(payload: &[u8], key: Key) -> String {
    let mut cipher = payload.to_vec();
    cipher::crypt(key, &mut cipher);
    cipher::encode(&cipher::splice(b'K', key, &cipher))
}

/// The key and plaintext of an `X-Gnarly` value.
pub fn open(text: &str) -> Option<(Key, Vec<u8>)> {
    let raw = cipher::decode(text)?;
    if raw.first() != Some(&b'K') {
        return None;
    }
    let (key, mut data) = cipher::unsplice(&raw[1..])?;
    cipher::crypt(key, &mut data);
    Some((key, data))
}

/// Index → raw value bytes, in the order written.
pub fn fields(payload: &[u8]) -> Option<Vec<(u8, Vec<u8>)>> {
    let count = *payload.first()? as usize;
    let mut pos = 1;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let index = *payload.get(pos)?;
        pos += 1;
        let mut len = u16::from_be_bytes(payload.get(pos..pos + 2)?.try_into().ok()?) as usize;
        pos += 2;
        if len >= 0xFE01 {
            pos -= 2;
            len = u32::from_be_bytes(payload.get(pos..pos + 4)?.try_into().ok()?) as usize;
            pos += 4;
        }
        out.push((index, payload.get(pos..pos + len)?.to_vec()));
        pos += len;
    }
    Some(out)
}
