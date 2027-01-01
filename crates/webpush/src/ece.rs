//! Encrypted content-encoding for Web Push: `aes128gcm` (RFC 8291 over
//! RFC 8188) and the older `aesgcm` (draft-ietf-webpush-encryption-04 over
//! draft-ietf-httpbis-encryption-encoding-03), which Telegram and Meta still
//! send. Both: ECDH between the subscription's key and the sender's, mixed
//! with the auth secret, then HKDF-SHA-256 to a content key and a nonce, and
//! AES-128-GCM over records of a fixed size, each with its own nonce.

use aes_gcm::aead::Aead;
use aes_gcm::{Aes128Gcm, KeyInit};
use hkdf::Hkdf;
use sha2::Sha256;

use crate::keys::{point, uncompressed};
use crate::{base64url, from_base64, Error, Keys, Result};

/// How an `aesgcm` push starts once framed (see the crate documentation).
const FRAME: &[u8] = b"aesgcm\n";
/// The `aesgcm` record size when `Encryption` names none.
const DEFAULT_RECORD: usize = 4096;
/// The GCM tag after each record.
const TAG: usize = 16;

/// The two headers an `aesgcm` push carries its salt and sender key in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AesgcmHeaders {
    /// `Encryption`: `salt=…` (and `rs=…`).
    pub encryption: String,
    /// `Crypto-Key`: `dh=…` (and maybe `p256ecdsa=…`).
    pub crypto_key: String,
}

/// Whether a sealed push is a framed `aesgcm` one (else `aes128gcm`).
pub fn is_framed(sealed: &[u8]) -> bool {
    sealed.len() > FRAME.len() && sealed.starts_with(FRAME)
}

/// An `aesgcm` push's headers and body as one sealed push, the way
/// [`decrypt`] reads it.
pub fn frame_aesgcm(encryption: &str, crypto_key: &str, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len() + encryption.len() + crypto_key.len() + 40);
    out.extend_from_slice(FRAME);
    out.extend_from_slice(
        format!("Encryption: {encryption}\nCrypto-Key: {crypto_key}\n").as_bytes(),
    );
    out.extend_from_slice(body);
    out
}

/// The plain text of a sealed push for these keys: a framed `aesgcm` push,
/// else `aes128gcm`.
pub fn decrypt(sealed: &[u8], keys: &Keys) -> Result<Vec<u8>> {
    if is_framed(sealed) {
        decrypt_aesgcm(sealed, keys)
    } else {
        decrypt_aes128gcm(sealed, keys)
    }
}

/// The plain text of a framed `aesgcm` push.
pub fn decrypt_aesgcm(sealed: &[u8], keys: &Keys) -> Result<Vec<u8>> {
    if !is_framed(sealed) {
        return Err(Error::new("aesgcm: not framed with its headers"));
    }
    let mut at = FRAME.len();
    let mut encryption = None;
    let mut crypto_key = None;
    for _ in 0..2 {
        let end = sealed[at..]
            .iter()
            .position(|&byte| byte == b'\n')
            .map(|offset| at + offset)
            .ok_or_else(|| Error::new("aesgcm: a header line is missing"))?;
        let line = std::str::from_utf8(&sealed[at..end])
            .map_err(|_| Error::new("aesgcm: a header line is not text"))?;
        let (name, value) = line
            .split_once(':')
            .filter(|(name, _)| !name.trim().is_empty())
            .ok_or_else(|| Error::new("aesgcm: a header line has no name"))?;
        match name.trim().to_ascii_lowercase().as_str() {
            "encryption" => encryption = Some(value.trim().to_owned()),
            "crypto-key" => crypto_key = Some(value.trim().to_owned()),
            _ => {}
        }
        at = end + 1;
    }
    let body = &sealed[at..];
    let encryption = params(&encryption.ok_or_else(|| Error::new("aesgcm: no Encryption header"))?);
    let crypto_key = params(&crypto_key.ok_or_else(|| Error::new("aesgcm: no Crypto-Key header"))?);
    let salt =
        from_base64(param(&encryption, "salt").ok_or_else(|| Error::new("aesgcm: no salt"))?)?;
    let sender = from_base64(param(&crypto_key, "dh").ok_or_else(|| Error::new("aesgcm: no dh"))?)?;
    let record = match param(&encryption, "rs") {
        Some(rs) => rs
            .parse::<usize>()
            .map_err(|_| Error::new("aesgcm: rs is not a number"))?,
        None => DEFAULT_RECORD,
    };
    if salt.len() != 16 {
        return Err(Error::new("aesgcm: the salt is not 16 bytes"));
    }
    if record < 2 {
        return Err(Error::new("aesgcm: the record size is too small"));
    }
    let (key, nonce) = aesgcm_key(keys, &sender, &salt)?;
    let cipher = cipher(&key)?;
    let mut out = Vec::with_capacity(body.len());
    for (index, chunk) in body.chunks(record + TAG).enumerate() {
        let padded = open(&cipher, &nonce, index, chunk, "aesgcm")?;
        if padded.len() < 2 {
            return Err(Error::new("aesgcm: a record is too short"));
        }
        let padding = usize::from(u16::from_be_bytes([padded[0], padded[1]]));
        if 2 + padding > padded.len() {
            return Err(Error::new("aesgcm: the padding is longer than the record"));
        }
        out.extend_from_slice(&padded[2 + padding..]);
    }
    Ok(out)
}

/// The plain text of an `aes128gcm` push: the salt, record size and sender
/// key are in the body's own header.
pub fn decrypt_aes128gcm(sealed: &[u8], keys: &Keys) -> Result<Vec<u8>> {
    if sealed.len() <= 21 {
        return Err(Error::new("aes128gcm: no header"));
    }
    let salt = &sealed[..16];
    let record = u32::from_be_bytes([sealed[16], sealed[17], sealed[18], sealed[19]]) as usize;
    let id_length = usize::from(sealed[20]);
    if id_length != 65 || sealed.len() <= 21 + id_length {
        return Err(Error::new("aes128gcm: the key id is not a P-256 point"));
    }
    if record <= TAG + 1 {
        return Err(Error::new("aes128gcm: the record size is too small"));
    }
    let sender = &sealed[21..21 + id_length];
    let (key, nonce) = aes128gcm_key(keys, sender, salt)?;
    let cipher = cipher(&key)?;
    let body = &sealed[21 + id_length..];
    let records = body.chunks(record).count();
    let mut out = Vec::with_capacity(body.len());
    for (index, chunk) in body.chunks(record).enumerate() {
        let padded = open(&cipher, &nonce, index, chunk, "aes128gcm")?;
        let last = padded
            .iter()
            .rposition(|&byte| byte != 0)
            .ok_or_else(|| Error::new("aes128gcm: a record has no delimiter"))?;
        let wanted = if index + 1 == records { 2 } else { 1 };
        if padded[last] != wanted {
            return Err(Error::new("aes128gcm: a record ends wrongly"));
        }
        out.extend_from_slice(&padded[..last]);
    }
    Ok(out)
}

/// Seals `plain` as `aes128gcm` for the subscription (`receiver`: its
/// 65-byte public key, `auth`: its secret), from the sender's private key
/// (32 bytes) with `salt` (16 bytes), in records of `record` bytes.
pub fn encrypt_aes128gcm(
    plain: &[u8],
    receiver: &[u8],
    auth: &[u8],
    sender_private: &[u8],
    salt: &[u8],
    record: usize,
) -> Result<Vec<u8>> {
    if salt.len() != 16 {
        return Err(Error::new("aes128gcm: the salt is not 16 bytes"));
    }
    if record <= TAG + 1 || record > u32::MAX as usize {
        return Err(Error::new("aes128gcm: the record size is out of range"));
    }
    let sender = Keys::from_parts(sender_private, auth)?;
    let sender_public = *sender.public_bytes();
    let (key, nonce) = aes128gcm_key_from_sender(&sender, receiver, auth, salt)?;
    let cipher = cipher(&key)?;
    let mut out = Vec::new();
    out.extend_from_slice(salt);
    out.extend_from_slice(&(record as u32).to_be_bytes());
    out.push(65);
    out.extend_from_slice(&sender_public);
    let size = record - TAG - 1;
    let chunks: Vec<&[u8]> = if plain.is_empty() {
        vec![&[]]
    } else {
        plain.chunks(size).collect()
    };
    for (index, chunk) in chunks.iter().enumerate() {
        let mut padded = chunk.to_vec();
        padded.push(if index + 1 == chunks.len() { 2 } else { 1 });
        out.extend(seal(&cipher, &nonce, index, &padded)?);
    }
    Ok(out)
}

/// Seals `plain` as `aesgcm`: the headers and the body. `record` is the
/// plain record size (`rs`), its two padding-length bytes included.
pub fn encrypt_aesgcm(
    plain: &[u8],
    receiver: &[u8],
    auth: &[u8],
    sender_private: &[u8],
    salt: &[u8],
    record: usize,
) -> Result<(AesgcmHeaders, Vec<u8>)> {
    if salt.len() != 16 {
        return Err(Error::new("aesgcm: the salt is not 16 bytes"));
    }
    if record < 3 {
        return Err(Error::new("aesgcm: the record size is too small"));
    }
    let sender = Keys::from_parts(sender_private, auth)?;
    let receiver_keys = point(receiver)?;
    let receiver_public = uncompressed(&receiver_keys)?;
    let shared = sender.shared(&receiver_public)?;
    let (key, nonce) = aesgcm_derive(&shared, auth, salt, &receiver_public, sender.public_bytes())?;
    let cipher = cipher(&key)?;
    let size = record - 2;
    let mut chunks: Vec<&[u8]> = plain.chunks(size).collect();
    // A full last record would say more follow: end with an empty one.
    if chunks.last().is_none_or(|last| last.len() == size) {
        chunks.push(&[]);
    }
    let mut body = Vec::new();
    for (index, chunk) in chunks.iter().enumerate() {
        let mut padded = vec![0u8, 0u8];
        padded.extend_from_slice(chunk);
        body.extend(seal(&cipher, &nonce, index, &padded)?);
    }
    let headers = AesgcmHeaders {
        encryption: format!("salt={};rs={record}", base64url(salt)),
        crypto_key: format!("dh={}", base64url(sender.public_bytes())),
    };
    Ok((headers, body))
}

/// The `aesgcm` content key and nonce for a push to `keys` from `sender`.
fn aesgcm_key(keys: &Keys, sender: &[u8], salt: &[u8]) -> Result<([u8; 16], [u8; 12])> {
    let shared = keys.shared(sender)?;
    aesgcm_derive(
        &shared,
        keys.auth_bytes(),
        salt,
        keys.public_bytes(),
        sender,
    )
}

fn aesgcm_derive(
    shared: &[u8],
    auth: &[u8],
    salt: &[u8],
    receiver: &[u8],
    sender: &[u8],
) -> Result<([u8; 16], [u8; 12])> {
    let ikm = hkdf(auth, shared, &[b"Content-Encoding: auth\0"], 32)?;
    let mut context = b"P-256\0".to_vec();
    for key in [receiver, sender] {
        context.extend_from_slice(&(key.len() as u16).to_be_bytes());
        context.extend_from_slice(key);
    }
    let key = hkdf(salt, &ikm, &[b"Content-Encoding: aesgcm\0", &context], 16)?;
    let nonce = hkdf(salt, &ikm, &[b"Content-Encoding: nonce\0", &context], 12)?;
    Ok((fixed(&key), fixed(&nonce)))
}

/// The `aes128gcm` content key and nonce for a push to `keys` from `sender`.
fn aes128gcm_key(keys: &Keys, sender: &[u8], salt: &[u8]) -> Result<([u8; 16], [u8; 12])> {
    let shared = keys.shared(sender)?;
    aes128gcm_derive(
        &shared,
        keys.auth_bytes(),
        salt,
        keys.public_bytes(),
        sender,
    )
}

fn aes128gcm_key_from_sender(
    sender: &Keys,
    receiver: &[u8],
    auth: &[u8],
    salt: &[u8],
) -> Result<([u8; 16], [u8; 12])> {
    let receiver = uncompressed(&point(receiver)?)?;
    let shared = sender.shared(&receiver)?;
    aes128gcm_derive(&shared, auth, salt, &receiver, sender.public_bytes())
}

fn aes128gcm_derive(
    shared: &[u8],
    auth: &[u8],
    salt: &[u8],
    receiver: &[u8],
    sender: &[u8],
) -> Result<([u8; 16], [u8; 12])> {
    let ikm = hkdf(auth, shared, &[b"WebPush: info\0", receiver, sender], 32)?;
    let key = hkdf(salt, &ikm, &[b"Content-Encoding: aes128gcm\0"], 16)?;
    let nonce = hkdf(salt, &ikm, &[b"Content-Encoding: nonce\0"], 12)?;
    Ok((fixed(&key), fixed(&nonce)))
}

/// HKDF-SHA-256: extract with `salt`, expand `info` (its parts joined) to
/// `length` bytes.
fn hkdf(salt: &[u8], ikm: &[u8], info: &[&[u8]], length: usize) -> Result<Vec<u8>> {
    let mut out = vec![0u8; length];
    Hkdf::<Sha256>::new(Some(salt), ikm)
        .expand_multi_info(info, &mut out)
        .map_err(|_| Error::new("hkdf: the output is too long"))?;
    Ok(out)
}

fn fixed<const N: usize>(bytes: &[u8]) -> [u8; N] {
    let mut out = [0u8; N];
    out.copy_from_slice(&bytes[..N]);
    out
}

fn cipher(key: &[u8; 16]) -> Result<Aes128Gcm> {
    Aes128Gcm::new_from_slice(key).map_err(|_| Error::new("aes: the key is not 16 bytes"))
}

/// The record's nonce: the base nonce with the record's index xored into
/// its last bytes (big endian).
fn record_nonce(nonce: &[u8; 12], index: usize) -> [u8; 12] {
    let mut out = *nonce;
    let counter = (index as u64).to_be_bytes();
    for (at, byte) in counter.iter().enumerate() {
        out[4 + at] ^= byte;
    }
    out
}

fn open(
    cipher: &Aes128Gcm,
    nonce: &[u8; 12],
    index: usize,
    chunk: &[u8],
    what: &str,
) -> Result<Vec<u8>> {
    let nonce = record_nonce(nonce, index);
    cipher
        .decrypt(&nonce.into(), chunk)
        .map_err(|_| Error::new(format!("{what}: record {index} does not decrypt")))
}

fn seal(cipher: &Aes128Gcm, nonce: &[u8; 12], index: usize, plain: &[u8]) -> Result<Vec<u8>> {
    let nonce = record_nonce(nonce, index);
    cipher
        .encrypt(&nonce.into(), plain)
        .map_err(|_| Error::new(format!("record {index} does not encrypt")))
}

/// `name=value` pairs of a header, `;` or `,` between them; names
/// lowercased, quotes taken off.
fn params(header: &str) -> Vec<(String, String)> {
    header
        .split([';', ','])
        .filter_map(|part| {
            let (name, value) = part.split_once('=')?;
            let name = name.trim();
            (!name.is_empty()).then(|| {
                (
                    name.to_ascii_lowercase(),
                    value.trim().trim_matches('"').to_owned(),
                )
            })
        })
        .collect()
}

fn param<'a>(params: &'a [(String, String)], name: &str) -> Option<&'a str> {
    params
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

#[cfg(test)]
mod tests {
    use super::{params, record_nonce};

    #[test]
    fn header_parameters_split_on_either_separator() {
        let parsed = params("salt=\"abc\"; rs=4096, dh=xyz;p256ecdsa=k");
        let names = parsed.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>();
        assert_eq!(names, ["salt", "rs", "dh", "p256ecdsa"]);
        assert_eq!(parsed[0].1, "abc");
    }

    #[test]
    fn the_record_index_goes_into_the_nonce() {
        let nonce = [0u8; 12];
        assert_eq!(record_nonce(&nonce, 0), nonce);
        let second = record_nonce(&nonce, 1);
        assert_eq!(second[11], 1);
        assert_eq!(&second[..11], &[0u8; 11]);
        let big = record_nonce(&[0xff; 12], 0x0102);
        assert_eq!(&big[10..], &[0xfe, 0xfd]);
    }
}
