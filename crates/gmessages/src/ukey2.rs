//! UKEY2, Google's published handshake (github.com/google/ukey2, under the
//! Apache licence; its README is the specification): two strangers agree on
//! a secret, and on a proof both sides can compare by eye. Between this app
//! and a phone Google's relay stands in the middle; the emoji made of the
//! proof tells the person that nobody else does.
//!
//! What follows the handshake, how a pairing's two keys come out of the
//! secret, is Google Messages' own (`docs/plans/new-networks.md`).

use crm_chat_network::{Error, Result};
use hkdf::Hkdf;
use p256::elliptic_curve::sec1::ToSec1Point;
use p256::{PublicKey, SecretKey};
use prost::Message;
use sha2::{Digest, Sha256, Sha512};

use crate::crypto::{random, Keys};

pub const VERSION: i32 = 1;
/// P-256 for the keys, SHA-512 for the promise of one.
pub const CIPHER: i32 = 100;
const NEXT: &str = "AES_256_CBC-HMAC_SHA256";

const CLIENT_INIT: i32 = 2;
pub const SERVER_INIT: i32 = 3;
const CLIENT_FINISH: i32 = 4;

/// How a pairing's keys come from the secret, in the revision asked for.
pub const KEYS_REVISION: i32 = 1;

#[derive(Clone, PartialEq, Message)]
pub struct Envelope {
    #[prost(int32, tag = "1")]
    pub kind: i32,
    #[prost(bytes = "vec", tag = "2")]
    pub data: Vec<u8>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Promise {
    #[prost(int32, tag = "1")]
    pub cipher: i32,
    #[prost(bytes = "vec", tag = "2")]
    pub hash: Vec<u8>,
}

#[derive(Clone, PartialEq, Message)]
pub struct ClientInit {
    #[prost(int32, tag = "1")]
    pub version: i32,
    #[prost(bytes = "vec", tag = "2")]
    pub random: Vec<u8>,
    #[prost(message, repeated, tag = "3")]
    pub promises: Vec<Promise>,
    #[prost(string, tag = "4")]
    pub next: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct ServerInit {
    #[prost(int32, tag = "1")]
    pub version: i32,
    #[prost(bytes = "vec", tag = "2")]
    pub random: Vec<u8>,
    #[prost(int32, tag = "3")]
    pub cipher: i32,
    #[prost(bytes = "vec", tag = "4")]
    pub key: Vec<u8>,
}

#[derive(Clone, PartialEq, Message)]
pub struct ClientFinish {
    #[prost(bytes = "vec", tag = "1")]
    pub key: Vec<u8>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Point {
    #[prost(bytes = "vec", tag = "1")]
    pub x: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub y: Vec<u8>,
}

#[derive(Clone, PartialEq, Message)]
pub struct AnyKey {
    /// 1: P-256.
    #[prost(int32, tag = "1")]
    pub kind: i32,
    #[prost(message, optional, tag = "2")]
    pub point: Option<Point>,
}

pub fn envelope(kind: i32, message: &impl Message) -> Vec<u8> {
    let data = message.encode_to_vec();
    Envelope { kind, data }.encode_to_vec()
}

/// A public key as UKEY2 writes it: the coordinates as Java's signed
/// numbers, so with a zero before them.
pub fn write_key(key: &PublicKey) -> Vec<u8> {
    let point = key.to_sec1_point(false);
    let signed = |coordinate: &[u8]| [&[0], coordinate].concat();
    let bytes = point.as_bytes();
    AnyKey {
        kind: 1,
        point: Some(Point {
            x: signed(&bytes[1..33]),
            y: signed(&bytes[33..]),
        }),
    }
    .encode_to_vec()
}

/// Reads one, with or without that zero, and with its own zeros left out.
pub fn read_key(bytes: &[u8]) -> Option<PublicKey> {
    let key = AnyKey::decode(bytes).ok().filter(|key| key.kind == 1)?;
    let point = key.point?;
    let mut sec1 = vec![4];
    for coordinate in [&point.x, &point.y] {
        let start = coordinate.iter().take_while(|byte| **byte == 0).count();
        let digits = &coordinate[start..];
        sec1.resize(sec1.len() + 32usize.checked_sub(digits.len())?, 0);
        sec1.extend(digits);
    }
    PublicKey::from_sec1_bytes(&sec1).ok()
}

pub fn secret_key() -> SecretKey {
    loop {
        // All but a few of 2^256 values are keys.
        if let Ok(key) = SecretKey::from_slice(&random::<32>()) {
            return key;
        }
    }
}

fn derive(key: &[u8], salt: &[u8], info: &[u8]) -> [u8; 32] {
    let mut out = [0; 32];
    Hkdf::<Sha256>::new(Some(salt), key)
        .expand(info, &mut out)
        .expect("32 bytes are not too many");
    out
}

/// What both sides hold once the first two messages have gone over.
#[derive(Clone, PartialEq, Eq)]
pub struct Agreed {
    /// The same on both sides only if nobody is in between.
    pub proof: [u8; 32],
    next: [u8; 32],
}

impl Agreed {
    /// From one side's own key, the other's, and the two messages as sent.
    pub fn new(own: &SecretKey, theirs: &PublicKey, first: &[u8], second: &[u8]) -> Self {
        let shared = p256::ecdh::diffie_hellman(own.to_nonzero_scalar(), theirs.as_affine());
        let secret = Sha256::digest(shared.raw_secret_bytes());
        let both = [first, second].concat();
        Self {
            proof: derive(&secret, b"UKEY2 v1 auth", &both),
            next: derive(&secret, b"UKEY2 v1 next", &both),
        }
    }

    /// The pairing's keys; `None` for a revision this app does not know.
    pub fn keys(&self, revision: i32) -> Option<Keys> {
        let salt = Sha256::digest(b"D2D");
        let client = derive(&self.next, &salt, b"client");
        let server = derive(&self.next, &salt, b"server");
        match revision {
            0 => Some(Keys {
                aes: client,
                hmac: server,
            }),
            1 => {
                let (first, second) = if order(&client) < order(&server) {
                    (client, server)
                } else {
                    (server, client)
                };
                let both = Sha256::digest([&salt[..], &first, &second].concat());
                Some(Keys {
                    aes: derive(&both, b"Ditto salt 1", b"Ditto info 1"),
                    hmac: derive(&both, b"Ditto salt 2", b"Ditto info 2"),
                })
            }
            _ => None,
        }
    }
}

/// Java's hash of a byte array, by which the two keys are put in order.
fn order(bytes: &[u8]) -> i32 {
    bytes.iter().fold(1i32, |hash, byte| {
        let signed = i32::from(i8::from_be_bytes([*byte]));
        hash.wrapping_mul(31).wrapping_add(signed)
    })
}

/// This app's side, which speaks first: it promises its key before it sees
/// the phone's, so neither side can choose one to fit.
pub struct Handshake {
    key: SecretKey,
    first: Vec<u8>,
    last: Vec<u8>,
}

impl Handshake {
    pub fn new() -> Self {
        let key = secret_key();
        let last = envelope(
            CLIENT_FINISH,
            &ClientFinish {
                key: write_key(&key.public_key()),
            },
        );
        let first = envelope(
            CLIENT_INIT,
            &ClientInit {
                version: VERSION,
                random: random::<32>().to_vec(),
                promises: vec![Promise {
                    cipher: CIPHER,
                    hash: Sha512::digest(&last).to_vec(),
                }],
                next: NEXT.to_owned(),
            },
        );
        Self { key, first, last }
    }

    pub fn first(&self) -> &[u8] {
        &self.first
    }

    pub fn last(&self) -> &[u8] {
        &self.last
    }

    /// Takes the phone's answer to [`Self::first`].
    pub fn answered(&self, second: &[u8]) -> Result<Agreed> {
        let odd = || Error::new("Your phone answered in a way this app does not know");
        let message = Envelope::decode(second).map_err(|_| odd())?;
        if message.kind != SERVER_INIT {
            return Err(odd());
        }
        let answer = ServerInit::decode(&message.data[..]).map_err(|_| odd())?;
        if answer.version != VERSION || answer.cipher != CIPHER || answer.random.len() != 32 {
            return Err(odd());
        }
        let theirs = read_key(&answer.key).ok_or_else(odd)?;
        Ok(Agreed::new(&self.key, &theirs, &self.first, second))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(key: &SecretKey) -> Vec<u8> {
        envelope(
            SERVER_INIT,
            &ServerInit {
                version: VERSION,
                random: vec![7; 32],
                cipher: CIPHER,
                key: write_key(&key.public_key()),
            },
        )
    }

    #[test]
    fn both_sides_come_to_the_same_proof_and_keys() {
        let here = Handshake::new();
        let phone = secret_key();
        let second = answer(&phone);
        let ours = here.answered(&second).unwrap();
        let finish = Envelope::decode(here.last()).unwrap();
        let finish = ClientFinish::decode(&finish.data[..]).unwrap();
        let theirs = Agreed::new(
            &phone,
            &read_key(&finish.key).unwrap(),
            here.first(),
            &second,
        );
        assert!(ours == theirs);
        for revision in [0, 1] {
            let (ours, theirs) = (ours.keys(revision).unwrap(), theirs.keys(revision).unwrap());
            assert_eq!(theirs.open(&ours.seal(b"hi")).unwrap(), b"hi");
        }
        assert!(ours.keys(2).is_none());
        // Somebody in the middle, with a key of their own.
        let other = here.answered(&answer(&secret_key())).unwrap();
        assert_ne!(other.proof, ours.proof);
    }

    #[test]
    fn the_key_is_promised_before_the_phones_is_seen() {
        let here = Handshake::new();
        let first = Envelope::decode(here.first()).unwrap();
        assert_eq!(first.kind, 2);
        let init = ClientInit::decode(&first.data[..]).unwrap();
        assert_eq!(init.promises[0].hash, Sha512::digest(here.last()).to_vec());
        assert_eq!(init.random.len(), 32);
    }

    #[test]
    fn coordinates_come_with_or_without_leading_zeros() {
        // A key whose x begins with a zero byte.
        let key = loop {
            let key = secret_key().public_key();
            if key.to_sec1_point(false).as_bytes()[1] == 0 {
                break key;
            }
        };
        let written = write_key(&key);
        assert_eq!(read_key(&written).unwrap(), key);
        let mut short = AnyKey::decode(&written[..]).unwrap();
        let point = short.point.as_mut().unwrap();
        point.x.drain(..2);
        assert_eq!(read_key(&short.encode_to_vec()).unwrap(), key);
        // Not on the curve, and too long.
        short.point.as_mut().unwrap().x[3] ^= 1;
        assert!(read_key(&short.encode_to_vec()).is_none());
        short.point.as_mut().unwrap().x = vec![1; 34];
        assert!(read_key(&short.encode_to_vec()).is_none());
    }

    #[test]
    fn an_odd_answer_is_refused() {
        let here = Handshake::new();
        assert!(here.answered(b"").is_err());
        assert!(here.answered(&envelope(1, &ServerInit::default())).is_err());
        assert!(here
            .answered(&envelope(SERVER_INIT, &ServerInit::default()))
            .is_err());
    }

    /// The salt as UKEY2's library has it, and the hash as Java counts it.
    #[test]
    fn the_constants_are_ukey2s() {
        let salt: String = Sha256::digest(b"D2D")
            .iter()
            .map(|byte| format!("{byte:02X}"))
            .collect();
        assert_eq!(
            salt,
            "82AA55A0D397F88346CA1CEE8D3909B95F13FA7DEB1D4AB38376B8256DA85510"
        );
        assert_eq!(order(&[]), 1);
        assert_eq!(order(&[1, 255]), (31 + 1) * 31 - 1);
        assert_eq!(order(&[0x80; 32]), {
            let mut hash = 1i64;
            for _ in 0..32 {
                hash = (hash * 31 - 128) as i32 as i64;
            }
            hash as i32
        });
    }
}
