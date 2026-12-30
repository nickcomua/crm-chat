//! Format 1.1 of the backup ("Minos", 2026): the sender puts a message into
//! the recipient's backup. Its key (a "MEK") is sealed to the recipient's
//! epoch with X25519 and ML-KEM-768 together, and the message is signed by
//! the sending device.
//!
//! Where Meta's paper and the one working client differ, this follows the
//! client, and the difference is noted. One thing is not checked, here or
//! there: that the signing key is really a device of the sender. A message
//! is as trustworthy as Messenger's server in that respect.

use std::collections::HashMap;

use aes::cipher::{BlockCipherEncrypt, KeyInit};
use aes::Aes256;
use ml_kem::{Ciphertext, Decapsulate, DecapsulationKey768, KeyExport, MlKem768};
use prost::Message as _;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use wacore_libsignal::protocol::{PrivateKey, PublicKey};
use zeroize::Zeroizing;

use super::archive::BackupMessage;
use super::crypto::{agreement, kdf, open_gcm, open_gcm128, Broken, Plain};
use super::epochs::{Epoch, Epochs};
use super::requests::{MekInfo, MessageKey, MinosStanza};

/// Public keys and envelopes for sealing start with this byte, signing keys
/// and signatures with the other.
const SEALING: u8 = 3;
const SIGNING: u8 = 4;

const KEM: &[u8] = b"KEM\x00\x20";
const HPKE: &[u8] = b"HPKE\x00\x02\x00\x01\x00\x02";
const KEM_CIPHERTEXT: usize = 1088;

fn minos_kdf<const N: usize>(secret: &[u8], info: &str) -> Zeroizing<[u8; N]> {
    let salt = Sha256::digest(b"minos encrypted backup protocol\n");
    kdf(secret, &salt, info.as_bytes())
}

/// HPKE's labelled extraction and expansion (RFC 9180, section 4).
fn labeled_extract(suite: &[u8], salt: &[u8], label: &[u8], input: &[u8]) -> hkdf::Hkdf<Sha256> {
    let input = Zeroizing::new([b"HPKE-v1", suite, label, input].concat());
    hkdf::Hkdf::new(Some(salt), &input)
}

fn extracted(suite: &[u8], label: &[u8]) -> Vec<u8> {
    let input = [b"HPKE-v1", suite, label].concat();
    hkdf::Hkdf::<Sha256>::extract(None, &input).0.to_vec()
}

fn labeled_expand<const N: usize>(
    key: &hkdf::Hkdf<Sha256>,
    suite: &[u8],
    label: &[u8],
    info: &[u8],
) -> Zeroizing<[u8; N]> {
    let length = u16::try_from(N).expect("a short key").to_be_bytes();
    let info = [&length, b"HPKE-v1".as_slice(), suite, label, info].concat();
    let mut out = Zeroizing::new([0; N]);
    key.expand(&info, out.as_mut_slice())
        .expect("HKDF makes this many bytes");
    out
}

/// An epoch's two private keys, which message keys are sealed to.
fn mailbox_keys(epoch: &Epoch) -> Result<(PrivateKey, DecapsulationKey768), Broken> {
    let number = epoch.position();
    let info = format!("minos.kdf.export_root_key.encryption_keypair:epoch_number={number}");
    let seed = minos_kdf::<32>(&epoch.root_key, &info);
    let derived = labeled_extract(KEM, &[], b"dkp_prk", seed.as_slice());
    let x25519 = labeled_expand::<32>(&derived, KEM, b"sk", &[]);
    let d = kdf::<32>(seed.as_slice(), &[], b"mlkem768.derive_keypair.d");
    let z = kdf::<32>(seed.as_slice(), &[], b"mlkem768.derive_keypair.z");
    let mut seed = ml_kem::Seed::default();
    seed[..32].copy_from_slice(d.as_slice());
    seed[32..].copy_from_slice(z.as_slice());
    Ok((
        PrivateKey::deserialize(x25519.as_slice()).map_err(|_| Broken)?,
        DecapsulationKey768::from_seed(seed),
    ))
}

/// The public keys and secrets both sides of the sealing arrive at.
struct Exchange<'a> {
    /// The ephemeral key's agreement with the recipient, then the sender's.
    agreements: &'a [u8],
    ephemeral: &'a [u8],
    recipient: &'a [u8],
    sender: &'a [u8],
    kem_secret: &'a [u8],
    kem_ciphertext: &'a [u8],
    kem_key: &'a [u8],
}

impl Exchange<'_> {
    /// The AES-256-GCM key and nonce: HPKE's authenticated key schedule
    /// (mode 2, no info), over both exchanges' secrets.
    fn schedule(&self) -> (Zeroizing<[u8; 32]>, Zeroizing<[u8; 12]>) {
        let derived = labeled_extract(KEM, &[], b"eae_prk", self.agreements);
        let context = [self.ephemeral, self.recipient, self.sender].concat();
        let agreed = labeled_expand::<32>(&derived, KEM, b"shared_secret", &context);
        let both = Zeroizing::new(
            [
                agreed.as_slice(),
                self.kem_secret,
                self.ephemeral,
                self.kem_ciphertext,
                self.kem_key,
            ]
            .concat(),
        );
        let shared = kdf::<32>(&both, &[], b"hawk_final");
        let context = [
            &[2],
            extracted(HPKE, b"psk_id_hash").as_slice(),
            &extracted(HPKE, b"info_hash"),
        ]
        .concat();
        let secret = labeled_extract(HPKE, shared.as_slice(), b"secret", &[]);
        (
            labeled_expand(&secret, HPKE, b"key", &context),
            labeled_expand(&secret, HPKE, b"base_nonce", &context),
        )
    }
}

fn sealing_key(key: &[u8]) -> Result<PublicKey, Broken> {
    let key = key.strip_prefix(&[SEALING]).ok_or(Broken)?;
    PublicKey::from_djb_public_key_bytes(key).map_err(|_| Broken)
}

fn open_mek(epoch: &Epoch, sender: &[u8], envelope: &[u8], aad: &[u8]) -> Result<Plain, Broken> {
    let body = envelope.strip_prefix(&[SEALING]).ok_or(Broken)?;
    if body.len() < 32 + KEM_CIPHERTEXT {
        return Err(Broken);
    }
    let (ephemeral, rest) = body.split_at(32);
    let (kem_ciphertext, sealed) = rest.split_at(KEM_CIPHERTEXT);
    let (private, kem) = mailbox_keys(epoch)?;
    let sender = sealing_key(sender)?;
    let fresh = PublicKey::from_djb_public_key_bytes(ephemeral).map_err(|_| Broken)?;
    let (fresh, shared) = (agreement(&private, &fresh)?, agreement(&private, &sender)?);
    let secret =
        kem.decapsulate(&Ciphertext::<MlKem768>::try_from(kem_ciphertext).map_err(|_| Broken)?);
    let secret = Zeroizing::new(secret.to_vec());
    let own = private.public_key().map_err(|_| Broken)?;
    let (key, nonce) = Exchange {
        agreements: &Zeroizing::new([fresh.as_slice(), shared.as_slice()].concat()),
        ephemeral,
        recipient: own.public_key_bytes(),
        sender: sender.public_key_bytes(),
        kem_secret: &secret,
        kem_ciphertext,
        kem_key: &kem.encapsulation_key().to_bytes(),
    }
    .schedule();
    open_gcm(key.as_slice(), nonce.as_slice(), sealed, aad)
}

/// A device's signature, as format 1.1 writes keys and signatures.
fn signed(key: &[u8], signature: &[u8], message: &[u8]) -> Result<(), Broken> {
    let key = key.strip_prefix(&[SIGNING]).ok_or(Broken)?;
    let signature = signature.strip_prefix(&[SIGNING]).ok_or(Broken)?;
    let key = PublicKey::from_djb_public_key_bytes(key).map_err(|_| Broken)?;
    // A key of small order would let anyone sign.
    agreement(
        &PrivateKey::deserialize(&[1; 32]).map_err(|_| Broken)?,
        &key,
    )?;
    if signature.len() != 64 || !key.verify_signature(message, signature) {
        return Err(Broken);
    }
    Ok(())
}

/// What a sealed message key is bound to. `sender` names the sending side's
/// kind and key.
fn mek_aad(mek: &MekInfo, recipient_head: &[u8], kind: &str, sender: &str) -> Vec<u8> {
    let (suffix, recipient) = match mek.mek_encryption_version {
        Some(2) => (
            "_v2",
            format!(";recipient_epoch={}", hex::encode(recipient_head)),
        ),
        _ => ("", String::new()),
    };
    format!(
        "minos.hpke.mek_distribution_from_{kind}{suffix}:mek_id={}{recipient};recipient_roster_hash={};{sender}",
        hex::encode(&mek.mek_id),
        hex::encode(&mek.roster_hash),
    )
    .into_bytes()
}

/// What the sending device signs of the key it sealed with. The paper
/// writes `k=` for `ephemeral_auth_pubkey=`.
fn ephemeral_text(label: &str, key: &[u8], mek_id: &[u8]) -> Vec<u8> {
    format!(
        "minos.structured_signature.mek_distribution{label}:ephemeral_auth_pubkey={};mek_id={}",
        hex::encode(key),
        hex::encode(mek_id),
    )
    .into_bytes()
}

/// Opens a message key that came to one of `epochs` from the device that
/// signs with `signing_key`.
fn message_key(epochs: &Epochs, entry: &MessageKey, signing_key: &[u8]) -> Result<Plain, Broken> {
    let keys = entry.keys.as_ref().ok_or(Broken)?;
    let (mek, recipient) = (&keys.mek_info, &keys.recipient_info);
    let version = mek.mek_encryption_version;
    let known = mek.mek_id.len() == 12
        && mek.roster_hash.len() == 32
        && (version == Some(1) || version == Some(2) && recipient.epoch_head.len() == 32);
    let epoch = epochs.get(&recipient.epoch_fbid).ok_or(Broken)?;
    if !known || epoch.number.as_bytes() != recipient.epoch_anon_id {
        return Err(Broken);
    }
    let creator = &keys.mek_creator_info;
    let (sender, aad) = match (&creator.minos_keys, &creator.transport_keys) {
        (Some(minos), None) if minos.sender_epoch_head.len() == 32 => {
            let sender = format!("sender_epoch={}", hex::encode(&minos.sender_epoch_head));
            let aad = mek_aad(mek, &recipient.epoch_head, "minos", &sender);
            (&minos.sender_auth_pk, aad)
        }
        (None, Some(transport)) => {
            let sender = &transport.ephm_hpke_pk;
            [".ephemeral_auth", ""]
                .iter()
                .find_map(|label| {
                    let text = ephemeral_text(label, sender, &mek.mek_id);
                    signed(signing_key, &transport.ephm_signature, &text).ok()
                })
                .ok_or(Broken)?;
            let device = format!("sender_transport_pubkey={}", hex::encode(signing_key));
            let aad = mek_aad(mek, &recipient.epoch_head, "transport", &device);
            (sender, aad)
        }
        _ => return Err(Broken),
    };
    open_mek(epoch, sender, &mek.encrypted_mek, &aad)
}

/// DNDK-GCM with a 24-byte nonce and key commitment
/// (draft-gueron-cfrg-dndkgcm): the key and nonce for AES-256-GCM, and the
/// commitment that ends the ciphertext.
fn dndk(key: &[u8; 32], nonce: &[u8; 24]) -> (Zeroizing<[u8; 32]>, [u8; 12], [u8; 32]) {
    let cipher = Aes256::new(key.into());
    let blocks: Zeroizing<[[u8; 16]; 5]> = Zeroizing::new(std::array::from_fn(|at| {
        let mut block = [0; 16];
        block[..15].copy_from_slice(&nonce[..15]);
        block[15] = 224 + u8::try_from(at).expect("five blocks");
        let mut block = block.into();
        cipher.encrypt_block(&mut block);
        block.into()
    }));
    let pair = |first: usize| -> [u8; 32] {
        std::array::from_fn(|at| blocks[0][at % 16] ^ blocks[first + at / 16][at % 16])
    };
    let mut short = [0; 12];
    short[..9].copy_from_slice(&nonce[15..]);
    (Zeroizing::new(pair(1)), short, pair(3))
}

fn open_dndk(key: &[u8; 32], sealed: &[u8], aad: &[u8]) -> Result<Plain, Broken> {
    let (nonce, rest) = sealed.split_first_chunk::<24>().ok_or(Broken)?;
    let (body, commitment) = rest.split_last_chunk::<32>().ok_or(Broken)?;
    let (key, nonce, expected) = dndk(key, nonce);
    if !bool::from(expected.ct_eq(commitment)) {
        return Err(Broken);
    }
    open_gcm(key.as_slice(), &nonce, body, aad)
}

/// What a message is bound to besides its key.
struct Binding<'a> {
    mek_id: &'a [u8],
    message_id: &'a str,
    thread: &'a str,
    timestamp: u64,
    signing_key: &'a [u8],
}

impl Binding<'_> {
    /// The key derivation's info and the cipher's associated data.
    fn texts(&self, version: i64) -> Option<(String, String)> {
        let (mek, thread) = (hex::encode(self.mek_id), hex::encode(self.thread));
        let (id, timestamp) = (self.message_id, self.timestamp);
        match version {
            1 => Some((
                "minos.kdf.mek.sender_key".to_owned(),
                format!("minos.symmetric_enc.message:mek_id={mek};message_id={id};thread_id={thread};timestamp={timestamp}"),
            )),
            2 => {
                let device = hex::encode(self.signing_key);
                Some((
                    format!("minos.kdf.mek.single_message_key:;message_id={id};thread_id={thread};timestamp={timestamp}"),
                    format!("minos.symmetric_enc.message_v2:mek_id={mek};message_id={id};sender_transport_pk={device};thread_id={thread};timestamp={timestamp}"),
                ))
            }
            _ => None,
        }
    }
}

const MESSAGE_SIGNATURE: &[u8] = b"minos.unstructured_signature.message:";

/// Opens the messages of one page.
pub struct Reader<'a> {
    epochs: &'a Epochs,
    keys: HashMap<&'a str, &'a MessageKey>,
    thread: String,
    /// Message keys by their id and the device they came from.
    opened: HashMap<(String, Vec<u8>), Result<Plain, Broken>>,
}

impl<'a> Reader<'a> {
    /// `me` and `peer` are the two people of the chat, by user id.
    pub fn new(epochs: &'a Epochs, keys: &'a [MessageKey], me: &str, peer: &str) -> Self {
        Self {
            epochs,
            keys: keys.iter().map(|key| (key.id.as_str(), key)).collect(),
            thread: thread_id(me, peer),
            opened: HashMap::new(),
        }
    }

    pub fn open(
        &mut self,
        stanza: &MinosStanza,
        message_id: &str,
    ) -> Result<BackupMessage, Broken> {
        if stanza.server_origin_content_type.is_some() || stanza.actor_token.is_empty() {
            return Err(Broken);
        }
        let sent = stanza.protobuf_timestamp.ok_or(Broken)?;
        let timestamp = match stanza.message_metadata_version {
            Some(1) => u64::try_from(sent).map_err(|_| Broken)?,
            Some(2) => message_id.parse::<u64>().map_err(|_| Broken)? >> 22,
            _ => return Err(Broken),
        };
        let signing_key = &stanza.transport_sender_signing_pk;
        let text = [MESSAGE_SIGNATURE, &stanza.encrypted_protobuf].concat();
        signed(
            signing_key,
            &stanza.transport_sender_message_signature,
            &text,
        )?;

        let entry = self.keys.get(stanza.mek_fbid.as_str()).ok_or(Broken)?;
        if entry.keys.as_ref().map(|keys| &keys.mek_info.mek_id) != Some(&stanza.mek_id) {
            return Err(Broken);
        }
        let mek = self
            .opened
            .entry((stanza.mek_fbid.clone(), signing_key.clone()))
            .or_insert_with(|| message_key(self.epochs, entry, signing_key));
        let mek = mek.as_ref().map_err(|broken| *broken)?;
        let binding = Binding {
            mek_id: &stanza.mek_id,
            message_id,
            thread: &self.thread,
            timestamp,
            signing_key,
        };
        let version = stanza.message_encryption_version.ok_or(Broken)?;
        let (info, aad) = binding.texts(version).ok_or(Broken)?;
        let sealed = &stanza.encrypted_protobuf;
        // The key's first byte says which cipher it is for.
        let plain = match (mek.first(), mek.len()) {
            (Some(1), 17) => {
                let key = minos_kdf::<16>(mek, &info);
                let (nonce, body) = sealed.split_first_chunk::<12>().ok_or(Broken)?;
                open_gcm128(key.as_slice(), nonce, body, aad.as_bytes())?
            }
            (Some(2), 33) => open_dndk(&minos_kdf::<32>(mek, &info), sealed, aad.as_bytes())?,
            _ => return Err(Broken),
        };
        let message = BackupMessage::decode(plain.as_slice()).map_err(|_| Broken)?;
        // What the server says beside the message is what is in it.
        let inside = message.metadata.as_ref().ok_or(Broken)?;
        let same = inside.sender_id.as_deref() == Some(&stanza.actor_token)
            && inside.timestamp_ms == Some(sent);
        if !same {
            return Err(Broken);
        }
        Ok(message)
    }
}

/// A dialog's name in what is authenticated: both people, in the order of
/// their ids as text.
fn thread_id(me: &str, peer: &str) -> String {
    let (first, second) = if me < peer { (me, peer) } else { (peer, me) };
    format!("{first}:{second}")
}

/// The sender's side, for the tests' made-up server.
#[cfg(test)]
pub mod sealing {
    use ml_kem::{Encapsulate, EncapsulationKey768};
    use wacore_libsignal::protocol::KeyPair;

    use super::super::crypto::sealing::{seal_gcm, seal_gcm128};
    use super::super::requests::{
        base64, MekCreator, MekRecipient, MessageKeyParts, MinosCreator, TransportCreator,
    };
    use super::*;

    fn seal_mek(
        recipient: &PublicKey,
        kem: &EncapsulationKey768,
        sender: &KeyPair,
        mek: &[u8],
        aad: &[u8],
    ) -> Vec<u8> {
        let fresh = KeyPair::generate(&mut rand::rng());
        let (ciphertext, secret) = kem.encapsulate_with_rng(&mut rand::rng());
        let agree = |pair: &KeyPair| agreement(&pair.private_key, recipient).expect("agrees");
        let ephemeral = fresh.public_key.public_key_bytes();
        let (key, nonce) = Exchange {
            agreements: &[agree(&fresh).as_slice(), agree(sender).as_slice()].concat(),
            ephemeral,
            recipient: recipient.public_key_bytes(),
            sender: sender.public_key.public_key_bytes(),
            kem_secret: &secret,
            kem_ciphertext: &ciphertext,
            kem_key: &kem.to_bytes(),
        }
        .schedule();
        let sealed = seal_gcm(key.as_slice(), *nonce, mek, aad);
        [&[SEALING], ephemeral.as_slice(), &ciphertext, &sealed].concat()
    }

    fn sign(key: &KeyPair, message: &[u8]) -> Vec<u8> {
        let signature = key
            .private_key
            .calculate_signature(message, &mut rand::rng())
            .expect("signs");
        [&[SIGNING], signature.as_ref()].concat()
    }

    /// Which of the format's variants a made-up sender uses.
    #[derive(Clone, Copy)]
    pub struct Variant {
        pub mek_version: i64,
        pub message_version: i64,
        pub metadata_version: i64,
        /// The older 16-byte keys, for AES-128-GCM.
        pub short_key: bool,
        /// Sealed by the sender's own epoch, not by a device.
        pub from_epoch: bool,
    }

    /// What is sent today.
    pub const TODAY: Variant = Variant {
        mek_version: 2,
        message_version: 2,
        metadata_version: 2,
        short_key: false,
        from_epoch: false,
    };

    /// A sending device with one message key, sealed to an epoch.
    pub struct Sender {
        device: KeyPair,
        mek: Vec<u8>,
        mek_id: Vec<u8>,
        variant: Variant,
    }

    impl Sender {
        pub fn new(variant: Variant) -> Self {
            let key: [u8; 32] = rand::random();
            let mek = match variant.short_key {
                true => [&[1], &key[..16]].concat(),
                false => [&[2], key.as_slice()].concat(),
            };
            Self {
                device: KeyPair::generate(&mut rand::rng()),
                mek,
                mek_id: rand::random::<[u8; 12]>().to_vec(),
                variant,
            }
        }

        fn signing_key(&self) -> Vec<u8> {
            [
                &[SIGNING],
                self.device.public_key.public_key_bytes().as_slice(),
            ]
            .concat()
        }

        pub fn key(&self, fbid: &str, epoch_id: &str, epoch: &Epoch) -> MessageKey {
            let (private, kem) = mailbox_keys(epoch).expect("keys");
            let recipient = private.public_key().expect("a key");
            let mut mek = MekInfo {
                mek_id: self.mek_id.clone(),
                roster_hash: vec![9; 32],
                encrypted_mek: Vec::new(),
                mek_encryption_version: Some(self.variant.mek_version),
            };
            let head = vec![8; 32];
            let auth = KeyPair::generate(&mut rand::rng());
            let auth_key = [&[SEALING], auth.public_key.public_key_bytes().as_slice()].concat();
            let (creator, aad) = if self.variant.from_epoch {
                let sender = format!("sender_epoch={}", hex::encode([7; 32]));
                let creator = MekCreator {
                    minos_keys: Some(MinosCreator {
                        sender_auth_pk: auth_key,
                        sender_epoch_head: vec![7; 32],
                    }),
                    transport_keys: None,
                };
                (creator, mek_aad(&mek, &head, "minos", &sender))
            } else {
                let device = hex::encode(self.signing_key());
                let device = format!("sender_transport_pubkey={device}");
                let text = ephemeral_text(".ephemeral_auth", &auth_key, &self.mek_id);
                let creator = MekCreator {
                    minos_keys: None,
                    transport_keys: Some(TransportCreator {
                        ephm_signature: sign(&self.device, &text),
                        ephm_hpke_pk: auth_key,
                    }),
                };
                (creator, mek_aad(&mek, &head, "transport", &device))
            };
            let kem = kem.encapsulation_key();
            mek.encrypted_mek = seal_mek(&recipient, kem, &auth, &self.mek, &aad);
            MessageKey {
                id: fbid.to_owned(),
                keys: Some(MessageKeyParts {
                    mek_info: mek,
                    recipient_info: MekRecipient {
                        epoch_fbid: epoch_id.to_owned(),
                        epoch_anon_id: epoch.number.clone().into_bytes(),
                        epoch_head: head,
                    },
                    mek_creator_info: creator,
                }),
            }
        }

        pub fn stanza(
            &self,
            mek_fbid: &str,
            message: &BackupMessage,
            message_id: &str,
            people: (&str, &str),
        ) -> MinosStanza {
            let metadata = message.metadata.clone().unwrap_or_default();
            let sent = metadata.timestamp_ms.unwrap_or_default();
            let id: u64 = message_id.parse().expect("a number");
            let timestamp = match self.variant.metadata_version {
                2 => id >> 22,
                _ => u64::try_from(sent).expect("a time"),
            };
            let signing_key = self.signing_key();
            let binding = Binding {
                mek_id: &self.mek_id,
                message_id,
                thread: &thread_id(people.0, people.1),
                timestamp,
                signing_key: &signing_key,
            };
            let version = self.variant.message_version;
            let (info, aad) = binding.texts(version).expect("a version");
            let plain = message.encode_to_vec();
            let encrypted_protobuf = if self.variant.short_key {
                let key = minos_kdf::<16>(&self.mek, &info);
                let nonce: [u8; 12] = rand::random();
                let sealed = seal_gcm128(key.as_slice(), nonce, &plain, aad.as_bytes());
                [nonce.as_slice(), &sealed].concat()
            } else {
                let key = minos_kdf::<32>(&self.mek, &info);
                seal_dndk(&key, &rand::random(), &plain, aad.as_bytes())
            };
            let text = [MESSAGE_SIGNATURE, &encrypted_protobuf].concat();
            MinosStanza {
                actor_token: metadata.sender_id.unwrap_or_default(),
                transport_sender_message_signature: sign(&self.device, &text),
                encrypted_protobuf,
                mek_fbid: mek_fbid.to_owned(),
                mek_id: self.mek_id.clone(),
                protobuf_timestamp: Some(sent),
                transport_sender_signing_pk: signing_key,
                message_encryption_version: Some(version),
                message_metadata_version: Some(self.variant.metadata_version),
                server_origin_content_type: None,
                supplemental_otid: String::new(),
            }
        }
    }

    pub fn seal_dndk(key: &[u8; 32], nonce: &[u8; 24], plain: &[u8], aad: &[u8]) -> Vec<u8> {
        let (key, short, commitment) = dndk(key, nonce);
        let sealed = seal_gcm(key.as_slice(), short, plain, aad);
        [nonce.as_slice(), &sealed, &commitment].concat()
    }

    /// As the server writes them.
    pub fn key_json(key: &MessageKey) -> serde_json::Value {
        let keys = key.keys.as_ref().expect("keys");
        let (mek, recipient) = (&keys.mek_info, &keys.recipient_info);
        let creator = &keys.mek_creator_info;
        serde_json::json!({ "id": key.id, "keys": {
            "mek_info": {
                "mek_id": base64(&mek.mek_id),
                "roster_hash": base64(&mek.roster_hash),
                "encrypted_mek": base64(&mek.encrypted_mek),
                "mek_creation_timestamp": "1",
                "mek_encryption_version": mek.mek_encryption_version,
            },
            "recipient_info": {
                "epoch_fbid": recipient.epoch_fbid,
                "epoch_anon_id": base64(&recipient.epoch_anon_id),
                "epoch_head": base64(&recipient.epoch_head),
            },
            "mek_creator_info": {
                "minos_keys": creator.minos_keys.as_ref().map(|keys| serde_json::json!({
                    "sender_auth_pk": base64(&keys.sender_auth_pk),
                    "sender_epoch_head": base64(&keys.sender_epoch_head),
                })),
                "transport_keys": creator.transport_keys.as_ref().map(|keys| serde_json::json!({
                    "ephm_hpke_pk": base64(&keys.ephm_hpke_pk),
                    "ephm_signature": base64(&keys.ephm_signature),
                })),
                "mandrake_keys": null,
            },
        } })
    }

    pub fn stanza_json(stanza: &MinosStanza) -> serde_json::Value {
        serde_json::json!({
            "actor_token": stanza.actor_token,
            "encrypted_protobuf": base64(&stanza.encrypted_protobuf),
            "mek_fbid": stanza.mek_fbid,
            "mek_id": base64(&stanza.mek_id),
            "protobuf_timestamp": stanza.protobuf_timestamp.map(|at| at.to_string()),
            "transport_sender_signing_pk": base64(&stanza.transport_sender_signing_pk),
            "transport_sender_message_signature":
                base64(&stanza.transport_sender_message_signature),
            "message_encryption_version": stanza.message_encryption_version,
            "message_metadata_version": stanza.message_metadata_version,
            "server_origin_content_type": null,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::archive::Metadata;
    use super::sealing::{Sender, Variant, TODAY};
    use super::*;

    const ID: &str = "7300000000000000001";

    fn message() -> BackupMessage {
        BackupMessage {
            metadata: Some(Metadata {
                sender_id: Some("77".to_owned()),
                message_id: Some(ID.to_owned()),
                timestamp_ms: Some(1_740_455_627_000),
            }),
            ..BackupMessage::default()
        }
    }

    fn epochs() -> Epochs {
        let epoch = Epoch::new(b"0012", &[3; 32]).expect("an epoch");
        Epochs::from([("5".to_owned(), epoch)])
    }

    fn open(keys: &[MessageKey], stanza: &MinosStanza, id: &str, people: (&str, &str)) -> bool {
        Reader::new(&epochs(), keys, people.0, people.1)
            .open(stanza, id)
            .is_ok_and(|opened| opened == message())
    }

    #[test]
    fn opens_every_variant() {
        for at in 0..32_u32 {
            let bit = |n: u32| at >> n & 1 == 1;
            let variant = Variant {
                mek_version: 1 + i64::from(bit(0)),
                message_version: 1 + i64::from(bit(1)),
                metadata_version: 1 + i64::from(bit(2)),
                short_key: bit(3),
                from_epoch: bit(4),
            };
            let sender = Sender::new(variant);
            let keys = [sender.key("40", "5", &epochs()["5"])];
            let stanza = sender.stanza("40", &message(), ID, ("9", "77"));
            assert!(open(&keys, &stanza, ID, ("9", "77")), "variant {at}");
            assert!(open(&keys, &stanza, ID, ("77", "9")), "either way round");
        }
    }

    #[test]
    fn opens_nothing_that_was_changed_or_moved() {
        let sender = Sender::new(TODAY);
        let epochs = epochs();
        let keys = [sender.key("40", "5", &epochs["5"])];
        let stanza = || sender.stanza("40", &message(), ID, ("9", "77"));
        assert!(open(&keys, &stanza(), ID, ("9", "77")));
        assert!(!open(&keys, &stanza(), ID, ("9", "78")), "another chat");
        assert!(
            !open(&keys, &stanza(), "7300000000000000002", ("9", "77")),
            "another id"
        );
        assert!(!open(&[], &stanza(), ID, ("9", "77")), "no key");
        let changes: [fn(&mut MinosStanza); 8] = [
            |s| s.encrypted_protobuf[30] ^= 1,
            |s| s.transport_sender_message_signature[10] ^= 1,
            |s| s.transport_sender_signing_pk[5] ^= 1,
            |s| s.transport_sender_signing_pk[1..].fill(0),
            |s| s.actor_token = "9".to_owned(),
            |s| s.protobuf_timestamp = Some(1),
            |s| s.message_encryption_version = Some(3),
            |s| s.server_origin_content_type = Some(serde_json::json!("X")),
        ];
        for (at, change) in changes.iter().enumerate() {
            let mut stanza = stanza();
            change(&mut stanza);
            assert!(!open(&keys, &stanza, ID, ("9", "77")), "change {at}");
        }
        // Another device cannot pass the key on as its own.
        let other = Sender::new(TODAY).stanza("40", &message(), ID, ("9", "77"));
        assert!(!open(&keys, &other, ID, ("9", "77")));
    }

    /// Appendix A1 of draft-gueron-cfrg-dndkgcm-03.
    #[test]
    fn dndk_matches_the_drafts_example() {
        let mut key = [0; 32];
        key[0] = 1;
        let nonce: [u8; 24] = std::array::from_fn(|at| u8::try_from(at).expect("small"));
        let aad = [1, 0, 0, 0, 0x11];
        let sealed = sealing::seal_dndk(&key, &nonce, &[0x11, 0, 0, 1], &aad);
        assert_eq!(
            hex::encode(&sealed[24..]),
            "8eee8a4b8a1c8d0ceb7e07e3c834cafe75aa001f2baf00efd298de13055c9a6c39e05aee571583384357635e144fa21444239968"
        );
        assert_eq!(
            open_dndk(&key, &sealed, &aad).expect("opens").as_slice(),
            [0x11, 0, 0, 1]
        );
        for at in [0, 20, 25, 45, 75] {
            let mut changed = sealed.clone();
            changed[at] ^= 1;
            assert_eq!(open_dndk(&key, &changed, &aad), Err(Broken), "byte {at}");
        }
        assert_eq!(open_dndk(&key, &sealed[..40], &aad), Err(Broken));
    }
}
