//! The backup's ciphers, as the Labyrinth paper defines them
//! ("Primitives"): HKDF-SHA256, AES-GCM-Extended with a length prefix and
//! padding, and Labyrinth HPKE.

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes128Gcm, Aes256Gcm};
use hkdf::Hkdf;
use sha2::Sha256;
use wacore_libsignal::protocol::{PrivateKey, PublicKey};
use zeroize::Zeroizing;

/// Something did not decrypt, or was not made as the paper says. It never
/// says what: the reason would be the attacker's to learn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Broken;

pub type Plain = Zeroizing<Vec<u8>>;

/// `N` bytes of HKDF-SHA256.
pub fn kdf<const N: usize>(secret: &[u8], salt: &[u8], info: &[u8]) -> Zeroizing<[u8; N]> {
    let mut out = Zeroizing::new([0; N]);
    Hkdf::<Sha256>::new(Some(salt), secret)
        .expand(info, out.as_mut_slice())
        .expect("HKDF makes this many bytes");
    out
}

fn gcm256(key: &[u8]) -> Result<Aes256Gcm, Broken> {
    Aes256Gcm::new_from_slice(key).map_err(|_| Broken)
}

/// AES-256-GCM.
pub fn open_gcm(key: &[u8], nonce: &[u8], sealed: &[u8], aad: &[u8]) -> Result<Plain, Broken> {
    let nonce: [u8; 12] = nonce.try_into().map_err(|_| Broken)?;
    let payload = Payload { msg: sealed, aad };
    let plain = gcm256(key)?.decrypt(&nonce.into(), payload);
    plain.map(Zeroizing::new).map_err(|_| Broken)
}

/// AES-128-GCM, which only the PIN vault's answer and the oldest message
/// keys of format 1.1 use.
pub fn open_gcm128(key: &[u8], nonce: &[u8], sealed: &[u8], aad: &[u8]) -> Result<Plain, Broken> {
    let nonce: [u8; 12] = nonce.try_into().map_err(|_| Broken)?;
    let payload = Payload { msg: sealed, aad };
    let cipher = Aes128Gcm::new_from_slice(key).map_err(|_| Broken)?;
    let plain = cipher.decrypt(&nonce.into(), payload);
    plain.map(Zeroizing::new).map_err(|_| Broken)
}

fn extended_key(key: &[u8], salt: &[u8]) -> Result<Zeroizing<[u8; 32]>, Broken> {
    let key: &[u8; 32] = key.try_into().map_err(|_| Broken)?;
    let salt: &[u8; 16] = salt.try_into().map_err(|_| Broken)?;
    let derived = chacha20::hchacha::<chacha20::R20>(key.into(), salt.into());
    Ok(Zeroizing::new(derived.into()))
}

/// AES-GCM-Extended: 16 bytes salt, 12 bytes nonce, ciphertext. HChaCha20
/// of the key and the salt is the AES key. The plaintext is prefixed with
/// its length (4 bytes, big-endian) and padded behind.
pub fn open(key: &[u8], sealed: &[u8], aad: &[u8]) -> Result<Plain, Broken> {
    if sealed.len() < 28 + 16 + 4 {
        return Err(Broken);
    }
    let key = extended_key(key, &sealed[..16])?;
    let padded = open_gcm(key.as_slice(), &sealed[16..28], &sealed[28..], aad)?;
    let (length, rest) = padded.split_first_chunk::<4>().ok_or(Broken)?;
    let length = usize::try_from(u32::from_be_bytes(*length)).map_err(|_| Broken)?;
    let plain = rest.get(..length).ok_or(Broken)?;
    Ok(Zeroizing::new(plain.to_vec()))
}

/// Labyrinth HPKE's key and the data it authenticates, for either side:
/// `shared` is the sender's and the recipient's key agreement, `fresh` the
/// ephemeral key's with the recipient.
fn hpke(
    shared: &[u8; 32],
    fresh: &[u8; 32],
    psk: &[u8],
    sender: &[u8],
    recipient: &[u8],
    ephemeral: &[u8],
    aad: &[u8],
) -> (Zeroizing<[u8; 32]>, Vec<u8>) {
    let secret = Zeroizing::new([shared.as_slice(), fresh].concat());
    let bound = [&[1], sender, recipient, ephemeral, aad].concat();
    (kdf(&secret, psk, &bound), bound)
}

/// Opens a Labyrinth HPKE envelope: version 1, the ephemeral key, the
/// ciphertext.
///
/// The paper gives `aad` as the cipher's associated data; the working
/// clients bind the whole `inner_aad` there, as this does.
pub fn open_hpke(
    recipient: &PrivateKey,
    sender: &[u8],
    psk: &[u8],
    aad: &[u8],
    envelope: &[u8],
) -> Result<Plain, Broken> {
    let Some((1, rest)) = envelope.split_first().map(|(v, rest)| (*v, rest)) else {
        return Err(Broken);
    };
    let (ephemeral, sealed) = rest.split_first_chunk::<32>().ok_or(Broken)?;
    let agree = |public: &[u8]| {
        let public = PublicKey::from_djb_public_key_bytes(public).map_err(|_| Broken)?;
        agreement(recipient, &public)
    };
    let shared = agree(sender)?;
    let fresh = agree(ephemeral)?;
    let own = recipient.public_key().map_err(|_| Broken)?;
    let own = own.public_key_bytes();
    let (key, bound) = hpke(&shared, &fresh, psk, sender, own, ephemeral, aad);
    open_gcm(key.as_slice(), &[0; 12], sealed, &bound)
}

/// X25519, refusing a public key that forces the result to zero.
pub fn agreement(private: &PrivateKey, public: &PublicKey) -> Result<Zeroizing<[u8; 32]>, Broken> {
    let shared = private.calculate_agreement(public).map_err(|_| Broken)?;
    if shared == [0; 32] {
        return Err(Broken);
    }
    Ok(Zeroizing::new(shared))
}

/// The other direction, which this client never needs: what the tests' made
/// up server sends.
#[cfg(test)]
pub mod sealing {
    use super::*;
    use wacore_libsignal::protocol::KeyPair;

    pub fn seal_gcm(key: &[u8], nonce: [u8; 12], plain: &[u8], aad: &[u8]) -> Vec<u8> {
        let payload = Payload { msg: plain, aad };
        let cipher = gcm256(key).expect("a 32-byte key");
        cipher.encrypt(&nonce.into(), payload).expect("encrypts")
    }

    pub fn seal_gcm128(key: &[u8], nonce: [u8; 12], plain: &[u8], aad: &[u8]) -> Vec<u8> {
        let payload = Payload { msg: plain, aad };
        let cipher = Aes128Gcm::new_from_slice(key).expect("a 16-byte key");
        cipher.encrypt(&nonce.into(), payload).expect("encrypts")
    }

    pub fn seal(key: &[u8], plain: &[u8], aad: &[u8]) -> Vec<u8> {
        let salt: [u8; 16] = rand::random();
        let nonce: [u8; 12] = rand::random();
        let mut padded = u32::try_from(plain.len())
            .expect("short")
            .to_be_bytes()
            .to_vec();
        padded.extend(plain);
        padded.resize(padded.len().max(14) + 5, 0);
        let key = extended_key(key, &salt).expect("a 32-byte key");
        let sealed = seal_gcm(key.as_slice(), nonce, &padded, aad);
        [salt.as_slice(), &nonce, &sealed].concat()
    }

    pub fn seal_hpke(
        recipient: &PublicKey,
        sender: &KeyPair,
        psk: &[u8],
        aad: &[u8],
        plain: &[u8],
    ) -> Vec<u8> {
        let ephemeral = KeyPair::generate(&mut rand::rng());
        let shared = agreement(&sender.private_key, recipient).expect("agrees");
        let fresh = agreement(&ephemeral.private_key, recipient).expect("agrees");
        let public = ephemeral.public_key.public_key_bytes();
        let (key, bound) = hpke(
            &shared,
            &fresh,
            psk,
            sender.public_key.public_key_bytes(),
            recipient.public_key_bytes(),
            public,
            aad,
        );
        let sealed = seal_gcm(key.as_slice(), [0; 12], plain, &bound);
        [&[1], public.as_slice(), &sealed].concat()
    }
}

#[cfg(test)]
mod tests {
    use super::sealing::*;
    use super::*;
    use wacore_libsignal::protocol::KeyPair;

    /// The HChaCha20 example of draft-irtf-cfrg-xchacha, section 2.2.1.
    #[test]
    fn derives_the_extended_key_as_hchacha20() {
        let key: Vec<u8> = (0..32).collect();
        let salt = hex::decode("000000090000004a0000000031415927").expect("hex");
        assert_eq!(
            hex::encode(extended_key(&key, &salt).expect("derives")),
            "82413b4227b27bfed30e42508a877d73a0f9e4d58a74a853c12ec41326d3ecdc"
        );
    }

    #[test]
    fn opens_what_was_sealed_and_nothing_changed() {
        let key = [7; 32];
        let sealed = seal(&key, b"hello", b"thread");
        assert_eq!(
            open(&key, &sealed, b"thread").expect("opens").as_slice(),
            b"hello"
        );
        assert_eq!(open(&key, &sealed, b"other"), Err(Broken));
        assert_eq!(open(&[8; 32], &sealed, b"thread"), Err(Broken));
        for at in [0, 16, 28, sealed.len() - 1] {
            let mut changed = sealed.clone();
            changed[at] ^= 1;
            assert_eq!(open(&key, &changed, b"thread"), Err(Broken), "byte {at}");
        }
        for length in [0, 27, 28, 47] {
            assert_eq!(open(&key, &sealed[..length], b"thread"), Err(Broken));
        }
    }

    #[test]
    fn a_length_past_the_plaintext_is_broken() {
        let (salt, nonce) = ([1; 16], [2; 12]);
        let key = extended_key(&[7; 32], &salt).expect("derives");
        let sealed = seal_gcm(key.as_slice(), nonce, &[0, 0, 0, 9, 1, 2, 3, 4], b"");
        let sealed = [salt.as_slice(), &nonce, &sealed].concat();
        assert_eq!(open(&[7; 32], &sealed, b""), Err(Broken));
    }

    #[test]
    fn hpke_binds_both_keys_the_psk_and_the_data() {
        let mut rng = rand::rng();
        let (sender, recipient) = (KeyPair::generate(&mut rng), KeyPair::generate(&mut rng));
        let sealed = seal_hpke(
            &recipient.public_key,
            &sender,
            &[5; 32],
            b"epoch__1",
            b"entropy",
        );
        let from = sender.public_key.public_key_bytes();
        let opened = open_hpke(&recipient.private_key, from, &[5; 32], b"epoch__1", &sealed);
        assert_eq!(opened.expect("opens").as_slice(), b"entropy");
        let other = KeyPair::generate(&mut rng);
        let not_from = other.public_key.public_key_bytes();
        for wrong in [
            open_hpke(&other.private_key, from, &[5; 32], b"epoch__1", &sealed),
            open_hpke(
                &recipient.private_key,
                not_from,
                &[5; 32],
                b"epoch__1",
                &sealed,
            ),
            open_hpke(&recipient.private_key, from, &[6; 32], b"epoch__1", &sealed),
            open_hpke(&recipient.private_key, from, &[5; 32], b"epoch__2", &sealed),
            open_hpke(
                &recipient.private_key,
                from,
                &[5; 32],
                b"epoch__1",
                &sealed[..40],
            ),
            open_hpke(
                &recipient.private_key,
                &[0; 32],
                &[5; 32],
                b"epoch__1",
                &sealed,
            ),
        ] {
            assert_eq!(wrong, Err(Broken));
        }
    }
}
