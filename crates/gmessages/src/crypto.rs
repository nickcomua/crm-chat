//! What Google's relay cannot read: requests and answers are AES-256-CTR
//! with an HMAC-SHA256 over them, under keys the phone took from the QR
//! code; files are AES-256-GCM in chunks, each file under its own key. A
//! P-256 key proves to the relay that a renewed login is this pairing's.

use aes::cipher::{KeyIvInit, StreamCipher};
use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::Aes256Gcm;
use crm_chat_network::{Error, Result};
use hmac::{Hmac, Mac};
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use p256::pkcs8::EncodePublicKey;
use sha1::{Digest, Sha1};
use sha2::Sha256;

type Ctr = ctr::Ctr128BE<aes::Aes256>;

const IV: usize = 16;
const MAC: usize = 32;
/// A chunk of a file as sent, its nonce and tag included: 2^15 bytes.
const CHUNK_BITS: u8 = 15;
const NONCE: usize = 12;
const TAG: usize = 16;

pub fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).expect("the system has randomness");
    bytes
}

/// The two keys of a pairing.
#[derive(Clone)]
pub struct Keys {
    pub aes: [u8; 32],
    pub hmac: [u8; 32],
}

impl Keys {
    pub fn new() -> Self {
        Self {
            aes: random(),
            hmac: random(),
        }
    }

    fn mac(&self) -> Hmac<Sha256> {
        <Hmac<Sha256> as hmac::KeyInit>::new_from_slice(&self.hmac).expect("any key length")
    }

    /// The text, then its IV, then the HMAC of both.
    pub fn seal(&self, plain: &[u8]) -> Vec<u8> {
        let iv: [u8; IV] = random();
        let mut sealed = plain.to_vec();
        Ctr::new(&self.aes.into(), &iv.into()).apply_keystream(&mut sealed);
        sealed.extend(iv);
        let mut mac = self.mac();
        mac.update(&sealed);
        sealed.extend(mac.finalize().into_bytes());
        sealed
    }

    /// `None` when it was not sealed with these keys.
    pub fn open(&self, sealed: &[u8]) -> Option<Vec<u8>> {
        let (signed, tag) = sealed.split_at_checked(sealed.len().checked_sub(MAC)?)?;
        let mut mac = self.mac();
        mac.update(signed);
        mac.verify_slice(tag).ok()?;
        let (text, iv) = signed.split_at_checked(signed.len().checked_sub(IV)?)?;
        let iv: [u8; IV] = iv.try_into().ok()?;
        let mut plain = text.to_vec();
        Ctr::new(&self.aes.into(), &iv.into()).apply_keystream(&mut plain);
        Some(plain)
    }
}

/// The associated data of a file's chunk: whether it is the last, and its
/// place.
fn place(index: usize, last: bool) -> [u8; 5] {
    let [a, b, c, d] = u32::try_from(index).unwrap_or(u32::MAX).to_be_bytes();
    [u8::from(last), a, b, c, d]
}

/// Encrypts a file under a new key.
pub fn seal_file(plain: &[u8]) -> Result<(Vec<u8>, [u8; 32])> {
    let key: [u8; 32] = random();
    let cipher = Aes256Gcm::new(&key.into());
    let size = (1 << CHUNK_BITS) - NONCE - TAG;
    let count = plain.len().div_ceil(size);
    let mut sealed = vec![0, CHUNK_BITS];
    for (index, chunk) in plain.chunks(size).enumerate() {
        let nonce: [u8; NONCE] = random();
        let aad = place(index, index + 1 == count);
        let text = cipher
            .encrypt(
                &nonce.into(),
                Payload {
                    msg: chunk,
                    aad: &aad,
                },
            )
            .map_err(|_| Error::new("The file could not be encrypted"))?;
        sealed.extend(nonce);
        sealed.extend(text);
    }
    Ok((sealed, key))
}

/// Decrypts a file from the relay.
pub fn open_file(sealed: &[u8], key: &[u8]) -> Result<Vec<u8>> {
    let broken = || Error::new("The file came damaged");
    // Some of the phone's files are not encrypted, and say so by no key.
    if key.is_empty() || sealed.is_empty() {
        return Ok(sealed.to_vec());
    }
    let key: [u8; 32] = key.try_into().map_err(|_| broken())?;
    let cipher = Aes256Gcm::new(&key.into());
    let (header, body) = sealed.split_at_checked(2).ok_or_else(broken)?;
    // The size is the sender's: 4 MB is more than any client uses.
    if header[0] != 0 || !(6..=22).contains(&header[1]) {
        return Err(broken());
    }
    let size = 1usize << header[1];
    let count = body.len().div_ceil(size);
    let mut plain = Vec::with_capacity(body.len());
    for (index, chunk) in body.chunks(size).enumerate() {
        let (nonce, text) = chunk.split_at_checked(NONCE).ok_or_else(broken)?;
        let nonce: [u8; NONCE] = nonce.try_into().map_err(|_| broken())?;
        let aad = place(index, index + 1 == count);
        let opened = cipher.decrypt(
            &nonce.into(),
            Payload {
                msg: text,
                aad: &aad,
            },
        );
        plain.extend(opened.map_err(|_| broken())?);
    }
    Ok(plain)
}

/// Opens what the phone sends with its consent to a pairing through a Google
/// account, under the pairing's first key.
pub fn open_consent(sealed: &[u8], key: &[u8; 32]) -> Option<Vec<u8>> {
    let (nonce, text) = sealed.split_at_checked(NONCE)?;
    let nonce: [u8; NONCE] = nonce.try_into().ok()?;
    Aes256Gcm::new(key.into()).decrypt(&nonce.into(), text).ok()
}

/// How a page of `origin` proves to Google's API that it can read the
/// login's cookie `secret`: the `Authorization` header of Google's web
/// clients. `at` is in Unix seconds.
pub fn cookie_proof(secret: &str, at: i64, origin: &str) -> String {
    let hash: String = Sha1::digest(format!("{at} {secret} {origin}"))
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!("SAPISIDHASH {at}_{hash}")
}

/// The key a pairing's login is renewed with.
#[derive(Clone)]
pub struct RenewalKey(SigningKey);

impl RenewalKey {
    pub fn new() -> Self {
        loop {
            // All but a few of 2^256 values are keys.
            if let Some(key) = Self::from_bytes(&random::<32>()) {
                return key;
            }
        }
    }

    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        SigningKey::from_slice(bytes).ok().map(Self)
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        self.0.to_bytes().to_vec()
    }

    /// The public half, as an X.509 SubjectPublicKeyInfo.
    pub fn public(&self) -> Result<Vec<u8>> {
        self.0
            .verifying_key()
            .to_public_key_der()
            .map(|der| der.as_bytes().to_vec())
            .map_err(|error| Error::new(format!("The pairing key is not usable: {error}")))
    }

    /// Signs a renewal: its request id and its time in microseconds.
    pub fn sign(&self, request: &str, micros: i64) -> Vec<u8> {
        let signature: Signature = self.0.sign(format!("{request}:{micros}").as_bytes());
        signature.to_der().as_bytes().to_vec()
    }
}

#[cfg(test)]
mod tests {
    use p256::ecdsa::signature::Verifier;
    use p256::ecdsa::VerifyingKey;
    use p256::pkcs8::DecodePublicKey;

    use super::*;

    #[test]
    fn only_the_same_keys_open_a_request() {
        let keys = Keys::new();
        let sealed = keys.seal(b"hello");
        assert_eq!(sealed.len(), 5 + IV + MAC);
        assert_eq!(keys.open(&sealed).as_deref(), Some(&b"hello"[..]));
        assert_eq!(Keys::new().open(&sealed), None);
        let mut changed = sealed;
        changed[0] ^= 1;
        assert_eq!(keys.open(&changed), None);
        assert_eq!(keys.open(b"short"), None);
        assert_eq!(keys.open(&keys.seal(b"")).as_deref(), Some(&b""[..]));
    }

    #[test]
    fn files_of_any_size_come_back_and_cannot_be_cut_short() {
        let chunk = (1 << CHUNK_BITS) - NONCE - TAG;
        for size in [1, chunk - 1, chunk, chunk + 1, 3 * chunk] {
            let file: Vec<u8> = (0..size).map(|n| n as u8).collect();
            let (sealed, key) = seal_file(&file).unwrap();
            assert_eq!(sealed[..2], [0, 15]);
            assert_eq!(open_file(&sealed, &key).unwrap(), file, "{size} bytes");
        }
        let (sealed, key) = seal_file(&vec![7; 2 * chunk]).unwrap();
        // Without its last chunk the file is not whole.
        assert!(open_file(&sealed[..2 + (1 << CHUNK_BITS)], &key).is_err());
        assert!(open_file(&sealed, &[0; 32]).is_err());
        assert!(open_file(&[1, 15, 0], &key).is_err());
    }

    /// The hash checked with `printf '1 secret https://messages.google.com' | sha1sum`.
    #[test]
    fn the_cookie_is_proved_without_being_said() {
        assert_eq!(
            cookie_proof("secret", 1, "https://messages.google.com"),
            "SAPISIDHASH 1_b10b6cfecc4899e100152cf91407467930ab0756"
        );
    }

    #[test]
    fn a_renewal_is_signed_by_the_pairings_key() {
        let key = RenewalKey::new();
        let kept = RenewalKey::from_bytes(&key.to_bytes()).unwrap();
        let signature = Signature::from_der(&kept.sign("id", 42)).unwrap();
        let public = VerifyingKey::from_public_key_der(&key.public().unwrap()).unwrap();
        assert!(public.verify(b"id:42", &signature).is_ok());
        assert!(public.verify(b"id:43", &signature).is_err());
    }
}
