//! A subscription's keys: the P-256 pair and the auth secret.

use p256::{PublicKey, SecretKey};

use crate::{base64url, from_base64, Error, Result};

/// The keys of one push subscription: what decrypts its pushes.
#[derive(Clone)]
pub struct Keys {
    secret: SecretKey,
    /// The public key as Web Push sends it: 0x04, then x and y.
    public: [u8; 65],
    auth: [u8; 16],
}

impl std::fmt::Debug for Keys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Keys")
            .field("p256dh", &self.p256dh())
            .finish_non_exhaustive()
    }
}

impl Keys {
    /// New random keys.
    pub fn generate() -> Result<Self> {
        let mut auth = [0u8; 16];
        random(&mut auth)?;
        loop {
            let mut private = [0u8; 32];
            random(&mut private)?;
            // A scalar of zero or past the order is refused; draw again.
            if let Ok(keys) = Self::from_parts(&private, &auth) {
                return Ok(keys);
            }
        }
    }

    /// The keys with this private scalar (32 bytes, big endian) and auth
    /// secret (16 bytes): kept keys, or a test vector's.
    pub fn from_parts(private: &[u8], auth: &[u8]) -> Result<Self> {
        if private.len() != 32 {
            return Err(Error::new("the private key is not 32 bytes"));
        }
        let secret = SecretKey::from_slice(private)
            .map_err(|_| Error::new("the private key is not a P-256 scalar"))?;
        let auth: [u8; 16] = auth
            .try_into()
            .map_err(|_| Error::new("the auth secret is not 16 bytes"))?;
        let public = uncompressed(&secret.public_key())?;
        Ok(Self {
            secret,
            public,
            auth,
        })
    }

    /// The keys from base64url parts, as a test vector writes them.
    pub fn from_base64(private: &str, auth: &str) -> Result<Self> {
        Self::from_parts(&from_base64(private)?, &from_base64(auth)?)
    }

    /// The private scalar, to keep the keys.
    pub fn private_bytes(&self) -> [u8; 32] {
        let mut out = [0u8; 32];
        out.copy_from_slice(&self.secret.to_bytes());
        out
    }

    /// The public key, uncompressed (65 bytes).
    pub fn public_bytes(&self) -> &[u8; 65] {
        &self.public
    }

    /// The auth secret (16 bytes).
    pub fn auth_bytes(&self) -> &[u8; 16] {
        &self.auth
    }

    /// The public key in base64url: a subscription's `p256dh`.
    pub fn p256dh(&self) -> String {
        base64url(&self.public)
    }

    /// The auth secret in base64url: a subscription's `auth`.
    pub fn auth(&self) -> String {
        base64url(&self.auth)
    }

    /// The ECDH secret with a sender's public key (65 bytes,
    /// uncompressed): the x coordinate of the shared point.
    pub(crate) fn shared(&self, sender: &[u8]) -> Result<[u8; 32]> {
        let sender = point(sender)?;
        let shared =
            p256::ecdh::diffie_hellman(self.secret.to_nonzero_scalar(), sender.as_affine());
        let mut out = [0u8; 32];
        out.copy_from_slice(shared.raw_secret_bytes());
        Ok(out)
    }
}

/// A P-256 point from its uncompressed encoding.
pub(crate) fn point(bytes: &[u8]) -> Result<PublicKey> {
    if bytes.len() != 65 || bytes[0] != 4 {
        return Err(Error::new("the key is not an uncompressed P-256 point"));
    }
    PublicKey::from_sec1_bytes(bytes).map_err(|_| Error::new("the key is not on P-256"))
}

/// A public key's uncompressed encoding.
pub(crate) fn uncompressed(key: &PublicKey) -> Result<[u8; 65]> {
    use p256::elliptic_curve::sec1::ToSec1Point;
    let encoded = key.to_sec1_point(false);
    encoded
        .as_bytes()
        .try_into()
        .map_err(|_| Error::new("the public key does not encode in 65 bytes"))
}

fn random(out: &mut [u8]) -> Result<()> {
    getrandom::fill(out).map_err(|error| Error::new(format!("no randomness: {error}")))
}

#[cfg(test)]
mod tests {
    use super::Keys;

    #[test]
    fn keys_keep_their_parts() {
        let keys = Keys::generate().expect("keys");
        let again = Keys::from_parts(&keys.private_bytes(), keys.auth_bytes()).expect("keys");
        assert_eq!(keys.public_bytes(), again.public_bytes());
        assert_eq!(keys.p256dh().len(), 87);
        assert_eq!(keys.auth().len(), 22);
        assert_eq!(keys.public_bytes()[0], 4);
    }

    #[test]
    fn a_bad_private_key_is_refused() {
        assert!(Keys::from_parts(&[0u8; 32], &[1u8; 16]).is_err());
        assert!(Keys::from_parts(&[1u8; 31], &[1u8; 16]).is_err());
        assert!(Keys::from_parts(&[1u8; 32], &[1u8; 15]).is_err());
    }
}
