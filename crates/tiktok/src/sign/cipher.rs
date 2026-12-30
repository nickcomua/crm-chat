//! The stream cipher and packing both web signatures share: a ChaCha-shaped
//! block function with TikTok's own constants and round count, the 48-byte key
//! spliced into the ciphertext at a position derived from both, and base64
//! with a shuffled alphabet.

use base64::Engine;

/// The constants that replace ChaCha's "expand 32-byte k".
const CONSTANTS: [u32; 4] = [1_196_819_126, 600_974_999, 3_863_347_763, 1_451_689_750];

/// The alphabet the signatures use in place of standard base64's.
const ALPHABET: &[u8; 64] = b"u09tbS3UvgDEe6r-ZVMXzLpsAohTn7mdINQlW412GqBjfYiyk8JORCF5/xKHwacP";
const STANDARD: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// The key: twelve little-endian words, 48 bytes on the wire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key(pub [u32; 12]);

impl Key {
    pub fn random() -> Self {
        let mut bytes = [0u8; 48];
        getrandom::fill(&mut bytes).expect("the system random source failed");
        Self::from_bytes(&bytes)
    }

    pub fn from_bytes(bytes: &[u8; 48]) -> Self {
        let mut words = [0u32; 12];
        for (i, word) in words.iter_mut().enumerate() {
            *word = u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().expect("4 bytes"));
        }
        Key(words)
    }

    pub fn to_bytes(self) -> [u8; 48] {
        let mut out = [0u8; 48];
        for (i, word) in self.0.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&word.to_le_bytes());
        }
        out
    }

    /// Rounds run per block: the key's low nibbles summed, mod 16, plus 5.
    fn rounds(self) -> u32 {
        self.0.iter().fold(0, |acc, w| (acc + (w & 0xF)) & 0xF) + 5
    }
}

fn quarter(s: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize) {
    s[a] = s[a].wrapping_add(s[b]);
    s[d] = (s[d] ^ s[a]).rotate_left(16);
    s[c] = s[c].wrapping_add(s[d]);
    s[b] = (s[b] ^ s[c]).rotate_left(12);
    s[a] = s[a].wrapping_add(s[b]);
    s[d] = (s[d] ^ s[a]).rotate_left(8);
    s[c] = s[c].wrapping_add(s[d]);
    s[b] = (s[b] ^ s[c]).rotate_left(7);
}

/// One keystream block. `rounds` counts single rounds (column, then
/// diagonal), so an odd count ends on a column round.
fn block(state: &[u32; 16], rounds: u32) -> [u32; 16] {
    let mut w = *state;
    let mut r = 0;
    while r < rounds {
        quarter(&mut w, 0, 4, 8, 12);
        quarter(&mut w, 1, 5, 9, 13);
        quarter(&mut w, 2, 6, 10, 14);
        quarter(&mut w, 3, 7, 11, 15);
        r += 1;
        if r >= rounds {
            break;
        }
        quarter(&mut w, 0, 5, 10, 15);
        quarter(&mut w, 1, 6, 11, 12);
        quarter(&mut w, 2, 7, 12, 13);
        quarter(&mut w, 3, 4, 13, 14);
        r += 1;
    }
    for (out, input) in w.iter_mut().zip(state) {
        *out = out.wrapping_add(*input);
    }
    w
}

/// Encrypts or decrypts (the same operation) `data` in place.
pub fn crypt(key: Key, data: &mut [u8]) {
    let mut state = [0u32; 16];
    state[..4].copy_from_slice(&CONSTANTS);
    state[4..].copy_from_slice(&key.0);
    let rounds = key.rounds();

    let mut words = vec![0u32; data.len().div_ceil(4)];
    for (i, byte) in data.iter().enumerate() {
        words[i / 4] |= u32::from(*byte) << (8 * (i % 4));
    }
    let mut offset = 0;
    // The last block is always handled by the tail, even when full.
    while offset + 16 < words.len() {
        let stream = block(&state, rounds);
        state[12] = state[12].wrapping_add(1);
        for (word, k) in words[offset..offset + 16].iter_mut().zip(stream) {
            *word ^= k;
        }
        offset += 16;
    }
    let stream = block(&state, rounds);
    for (word, k) in words[offset..].iter_mut().zip(stream) {
        *word ^= k;
    }
    for (i, byte) in data.iter_mut().enumerate() {
        *byte = (words[i / 4] >> (8 * (i % 4))) as u8;
    }
}

/// Where the key goes inside the ciphertext: a running sum of the key's and
/// then the ciphertext's bytes, modulo the ciphertext length plus one.
pub fn key_position(key: &[u8], cipher: &[u8]) -> usize {
    let modulus = cipher.len() + 1;
    let mut position = 0usize;
    for byte in key.iter().chain(cipher) {
        position = (position + usize::from(*byte)) % modulus;
    }
    position
}

/// `prefix`, then the ciphertext with the key spliced in.
pub fn splice(prefix: u8, key: Key, cipher: &[u8]) -> Vec<u8> {
    let key_bytes = key.to_bytes();
    let position = key_position(&key_bytes, cipher);
    let mut out = Vec::with_capacity(1 + cipher.len() + key_bytes.len());
    out.push(prefix);
    out.extend_from_slice(&cipher[..position]);
    out.extend_from_slice(&key_bytes);
    out.extend_from_slice(&cipher[position..]);
    out
}

/// Finds the key in a spliced body (everything after the prefix byte): the
/// only position whose computed splice point is that position.
pub fn unsplice(body: &[u8]) -> Option<(Key, Vec<u8>)> {
    if body.len() < 48 {
        return None;
    }
    for position in 0..=body.len() - 48 {
        let key: [u8; 48] = body[position..position + 48].try_into().ok()?;
        let mut cipher = body[..position].to_vec();
        cipher.extend_from_slice(&body[position + 48..]);
        if key_position(&key, &cipher) == position {
            return Some((Key::from_bytes(&key), cipher));
        }
    }
    None
}

pub fn encode(bytes: &[u8]) -> String {
    let standard = base64::engine::general_purpose::STANDARD.encode(bytes);
    standard
        .bytes()
        .map(|c| match STANDARD.iter().position(|s| *s == c) {
            Some(i) => ALPHABET[i] as char,
            None => c as char,
        })
        .collect()
}

pub fn decode(text: &str) -> Option<Vec<u8>> {
    let standard: String = text
        .bytes()
        .map(|c| match ALPHABET.iter().position(|s| *s == c) {
            Some(i) => STANDARD[i] as char,
            None => c as char,
        })
        .collect();
    base64::engine::general_purpose::STANDARD
        .decode(standard)
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crypt_round_trips_and_changes_the_bytes() {
        let key = Key([7, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]);
        let plain: Vec<u8> = (0..200u8).collect();
        let mut data = plain.clone();
        crypt(key, &mut data);
        assert_ne!(data, plain);
        crypt(key, &mut data);
        assert_eq!(data, plain);
    }

    #[test]
    fn splice_and_unsplice_agree() {
        let key = Key::random();
        let cipher: Vec<u8> = (0..77u8).map(|b| b.wrapping_mul(37)).collect();
        let spliced = splice(0x4b, key, &cipher);
        let (found, rest) = unsplice(&spliced[1..]).expect("key found");
        assert_eq!(found, key);
        assert_eq!(rest, cipher);
    }

    #[test]
    fn alphabet_round_trips() {
        let bytes: Vec<u8> = (0..=255u8).collect();
        assert_eq!(decode(&encode(&bytes)).unwrap(), bytes);
    }
}
