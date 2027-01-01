//! The vault's keys and its answer. The vault ("Vesta") is a fleet of
//! hardware security modules; each has an RSA and an Ed25519 key signed by
//! one of four root keys. The PIN's login goes on only with such a vault.

use prost::Message as _;
use ring::signature::{UnparsedPublicKey, ED25519, RSA_PKCS1_2048_8192_SHA256};

use super::crypto::{open_gcm128, Broken, Plain};
use super::opaque::Finished;
use super::requests::{from_base64, VaultInit};
use super::secret::RecoveryCode;

/// The vault's root keys: RSA-3072, in base64 of their SPKI form.
///
/// They are public keys of Meta's, known to us through one other client
/// only (mautrix-meta, `securehistory/roots.go`), so it is uncertain that
/// they are all and current: Meta can also send new ones, in bundles signed
/// by Cloudflare, which this client does not read. A vault outside them is
/// refused before anything is sent to it.
pub const ROOTS: &[&str] = &[
    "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",
];

/// What comes before the PKCS#1 key in the SPKI form of an RSA-3072 key.
const SPKI_PREFIX: usize = 24;

fn signed_by_a_root(roots: &[&str], key: &[u8], signature: &[u8]) -> bool {
    !key.is_empty()
        && roots
            .iter()
            .filter_map(|root| from_base64(root))
            .any(|root| {
                let Some(root) = root.get(SPKI_PREFIX..) else {
                    return false;
                };
                UnparsedPublicKey::new(&RSA_PKCS1_2048_8192_SHA256, root)
                    .verify(key, signature)
                    .is_ok()
            })
}

/// A vault whose keys the roots vouch for.
pub struct Vault {
    signing_key: Vec<u8>,
}

impl Vault {
    pub fn check(roots: &[&str], init: &VaultInit) -> Result<Self, Broken> {
        let signing_key = &init.base64url_encoded_island_ed25519_pub;
        let vouched = signed_by_a_root(
            roots,
            &init.base64url_encoded_island_rsa_pub,
            &init.base64url_encoded_island_rsa_pub_signature,
        ) && signed_by_a_root(
            roots,
            signing_key,
            &init.base64url_encoded_island_ed25519_pub_signature,
        );
        if !vouched || signing_key.len() != 32 {
            return Err(Broken);
        }
        Ok(Self {
            signing_key: signing_key.clone(),
        })
    }

    /// The login's second message is the vault's: signed with a leading 2.
    pub fn signed(&self, message: &[u8], signature: &[u8]) -> Result<(), Broken> {
        UnparsedPublicKey::new(&ED25519, &self.signing_key)
            .verify(&[&[2], message].concat(), signature)
            .map_err(|_| Broken)
    }
}

/// A ciphertext and its nonce: both layers of the login's payload.
#[derive(Clone, PartialEq, prost::Message)]
pub struct Sealed {
    #[prost(bytes = "vec", tag = "1")]
    pub ciphertext: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub nonce: Vec<u8>,
}

fn open(key: &[u8; 64], sealed: &[u8]) -> Result<Plain, Broken> {
    let sealed = Sealed::decode(sealed).map_err(|_| Broken)?;
    open_gcm128(&key[..16], &sealed.nonce, &sealed.ciphertext, &[])
}

/// The recovery code the vault hands out after the login: under the PIN's
/// export key, inside the session's key.
pub fn recovery_code(login: &Finished, payload: &[u8]) -> Result<RecoveryCode, Broken> {
    let inner = open(&login.session_key, payload)?;
    let code = open(&login.export_key, &inner)?;
    RecoveryCode::parse(&code).ok_or(Broken)
}

/// A made-up vault for the tests. Its root's private key was thrown away
/// once the two signatures were made.
#[cfg(test)]
pub mod made_up {
    use ring::signature::Ed25519KeyPair;

    use super::super::crypto::sealing::seal_gcm128;
    use super::*;

    include!("made_up_vault.rs");

    pub const ROOTS: &[&str] = &[ROOT];

    pub fn init() -> VaultInit {
        VaultInit {
            base64url_encoded_island_rsa_pub: RSA_KEY.to_vec(),
            base64url_encoded_island_rsa_pub_signature: from_base64(RSA_SIGNATURE).expect("base64"),
            base64url_encoded_island_ed25519_pub: from_base64(ED25519_KEY).expect("base64"),
            base64url_encoded_island_ed25519_pub_signature: from_base64(ED25519_SIGNATURE)
                .expect("base64"),
            is_registered: true,
            ..VaultInit::default()
        }
    }

    pub fn sign(message: &[u8]) -> Vec<u8> {
        let key = Ed25519KeyPair::from_seed_unchecked(&ED25519_SEED).expect("a seed");
        key.sign(&[&[2], message].concat()).as_ref().to_vec()
    }

    pub fn payload(session_key: &[u8; 64], export_key: &[u8; 64], code: &[u8]) -> Vec<u8> {
        let seal = |key: &[u8; 64], plain: &[u8]| {
            let nonce: [u8; 12] = rand::random();
            let ciphertext = seal_gcm128(&key[..16], nonce, plain, &[]);
            let nonce = nonce.to_vec();
            Sealed { ciphertext, nonce }.encode_to_vec()
        };
        seal(session_key, &seal(export_key, code))
    }
}

#[cfg(test)]
mod tests {
    use zeroize::Zeroizing;

    use super::*;

    #[test]
    fn the_pinned_roots_are_rsa_3072_keys() {
        let prefix = "MIIBojANBgkqhkiG9w0BAQEFAAOCAY8A";
        assert_eq!(ROOTS.len(), 4);
        for root in ROOTS {
            assert!(root.starts_with(prefix));
            let key = from_base64(root).expect("base64");
            // SEQUENCE { INTEGER n (385 bytes), INTEGER 65537 }
            assert_eq!(
                key[SPKI_PREFIX..][..8],
                [0x30, 0x82, 1, 0x8a, 2, 0x82, 1, 0x81]
            );
            assert!(key.ends_with(&[2, 3, 1, 0, 1]));
            assert_eq!(key.len(), SPKI_PREFIX + 398);
        }
    }

    #[test]
    fn only_a_vouched_vault_is_spoken_to() {
        let vault = Vault::check(made_up::ROOTS, &made_up::init()).expect("vouched");
        let signature = made_up::sign(b"answer");
        assert_eq!(vault.signed(b"answer", &signature), Ok(()));
        assert_eq!(vault.signed(b"other", &signature), Err(Broken));
        assert_eq!(vault.signed(b"answer", &[]), Err(Broken));
        // The real roots do not know it, nor do none.
        assert!(Vault::check(ROOTS, &made_up::init()).is_err());
        assert!(Vault::check(&[], &made_up::init()).is_err());
        let changes: [fn(&mut VaultInit); 5] = [
            |init| init.base64url_encoded_island_rsa_pub[0] ^= 1,
            |init| init.base64url_encoded_island_rsa_pub_signature[0] ^= 1,
            |init| init.base64url_encoded_island_ed25519_pub[0] ^= 1,
            |init| init.base64url_encoded_island_ed25519_pub_signature.clear(),
            // A signed key of the other kind in the signing key's place.
            |init| {
                init.base64url_encoded_island_ed25519_pub =
                    init.base64url_encoded_island_rsa_pub.clone();
                init.base64url_encoded_island_ed25519_pub_signature =
                    init.base64url_encoded_island_rsa_pub_signature.clone();
            },
        ];
        for change in changes {
            let mut init = made_up::init();
            change(&mut init);
            assert!(Vault::check(made_up::ROOTS, &init).is_err());
        }
    }

    #[test]
    fn the_code_opens_with_both_keys_only() {
        let login = |session, export| Finished {
            message: [0; 64],
            session_key: Zeroizing::new([session; 64]),
            export_key: Zeroizing::new([export; 64]),
        };
        let code = b"20ACDEFHJKLMNPQRSTUVWXYZ0123456789ACDEFH";
        let payload = made_up::payload(&[1; 64], &[2; 64], code);
        assert!(recovery_code(&login(1, 2), &payload).is_ok());
        assert!(recovery_code(&login(3, 2), &payload).is_err());
        assert!(recovery_code(&login(1, 3), &payload).is_err());
        assert!(recovery_code(&login(1, 2), b"\x0a\x01").is_err());
        let not_a_code = made_up::payload(&[1; 64], &[2; 64], b"short");
        assert!(recovery_code(&login(1, 2), &not_a_code).is_err());
    }
}
