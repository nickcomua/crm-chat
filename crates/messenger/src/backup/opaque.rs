//! The PIN's login to the vault: OPAQUE, which proves the PIN to the server
//! without sending it.
//!
//! Messenger uses a draft of early 2021, not RFC 9807: ristretto255 and
//! SHA-512 throughout, the OPRF "VOPRF06" in base mode, its output hardened
//! with PBKDF2, the envelope in base mode, 3DH. Ported from the MIT-licensed
//! Go libraries `bytemare/opaque` (16a10d180656), `bytemare/voprf`
//! (f0af88d24d16) and `bytemare/cryptotools` (f9985b05742f), Copyright (c)
//! 2020 Bytemare (notice in `crates/messenger/NOTICE.md`), whose vectors the
//! tests use.

use curve25519_dalek::constants::RISTRETTO_BASEPOINT_POINT as BASE;
use curve25519_dalek::ristretto::{CompressedRistretto, RistrettoPoint};
use curve25519_dalek::scalar::Scalar;
use curve25519_dalek::traits::IsIdentity;
use hkdf::Hkdf;
use hmac::{Hmac, KeyInit, Mac};
use sha2::{Digest, Sha512};
use zeroize::Zeroizing;

/// The vault's hardening of the OPRF output.
const ROUNDS: u32 = 100_000;
const HARDENING_SALT: &[u8] = b"OPAQUE_PBKDF2_SALT";

/// The OPRF's context: mode 0 (base), suite 1 (ristretto255, SHA-512).
const CONTEXT: &[u8] = &[0, 0, 1];

/// The server's answer without its info: element, server key, envelope
/// (mode, nonce, sealed key, tag), nonce, ephemeral key, info length, MAC.
const ANSWER: usize = 32 + 32 + ENVELOPE + 32 + 32 + 2 + 64;
const ENVELOPE: usize = 1 + 32 + 32 + 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpaqueError {
    /// The envelope does not open: the PIN is wrong.
    WrongPin,
    /// The answer is not one this login can have: not the server's fault
    /// alone, and no proof of a wrong PIN.
    Answer,
}

/// A login begun: what the client keeps until the server answers.
pub struct Login {
    pin: Zeroizing<Vec<u8>>,
    blind: Zeroizing<Scalar>,
    ephemeral: Zeroizing<Scalar>,
    message: Vec<u8>,
    harden: fn(&[u8]) -> Zeroizing<[u8; 64]>,
}

/// A login the server has proved itself in.
pub struct Finished {
    /// The client's proof, for the server.
    pub message: [u8; 64],
    pub session_key: Zeroizing<[u8; 64]>,
    pub export_key: Zeroizing<[u8; 64]>,
}

fn random_scalar() -> Zeroizing<Scalar> {
    loop {
        let wide: Zeroizing<[u8; 64]> = Zeroizing::new(rand::random());
        let scalar = Scalar::from_bytes_mod_order_wide(&wide);
        if scalar != Scalar::ZERO {
            return Zeroizing::new(scalar);
        }
    }
}

fn harden(output: &[u8]) -> Zeroizing<[u8; 64]> {
    let mut hardened = Zeroizing::new([0; 64]);
    pbkdf2::pbkdf2_hmac::<Sha512>(output, HARDENING_SALT, ROUNDS, hardened.as_mut_slice());
    hardened
}

impl Login {
    pub fn begin(pin: &[u8]) -> Self {
        let nonce: [u8; 32] = rand::random();
        Self::with(pin, random_scalar(), random_scalar(), nonce, &[], harden)
    }

    fn with(
        pin: &[u8],
        blind: Zeroizing<Scalar>,
        ephemeral: Zeroizing<Scalar>,
        nonce: [u8; 32],
        info: &[u8],
        harden: fn(&[u8]) -> Zeroizing<[u8; 64]>,
    ) -> Self {
        let blinded = hash_to_group(pin) * *blind;
        let message = [
            blinded.compress().as_bytes().as_slice(),
            &nonce,
            &prefixed(info),
            (BASE * *ephemeral).compress().as_bytes(),
        ]
        .concat();
        Self {
            pin: Zeroizing::new(pin.to_vec()),
            blind,
            ephemeral,
            message,
            harden,
        }
    }

    /// The first message, for the server.
    pub fn message(&self) -> &[u8] {
        &self.message
    }

    /// Checks the server's answer and makes the proof. One login takes one
    /// answer.
    pub fn finish(self, answer: &[u8]) -> Result<Finished, OpaqueError> {
        let extra = answer
            .len()
            .checked_sub(ANSWER)
            .ok_or(OpaqueError::Answer)?;
        let (response, rest) = answer.split_at(64 + ENVELOPE);
        let (exchange, rest) = rest.split_at(64);
        let (info, mac) = rest.split_at(2 + extra);
        let length = usize::from(u16::from_be_bytes([info[0], info[1]]));
        let envelope = &response[64..];
        if length != extra || envelope[0] != 1 {
            return Err(OpaqueError::Answer);
        }
        let (element, server_key) = (&response[..32], &response[32..64]);
        let server_ephemeral = &exchange[32..];
        // An echo of the blinded element would open nothing, and tell the
        // server so.
        if element == &self.message[..32] {
            return Err(OpaqueError::Answer);
        }
        let evaluated = point(element)?;
        let (server_point, server_ephemeral_point) = (point(server_key)?, point(server_ephemeral)?);

        let unblinded = evaluated * self.blind.invert();
        let output: Zeroizing<[u8; 64]> = Zeroizing::new(
            Sha512::new()
                .chain_update(prefixed(&self.pin))
                .chain_update(prefixed(unblinded.compress().as_bytes()))
                .chain_update(prefixed(&[b"VOPRF06-Finalize-", CONTEXT].concat()))
                .finalize()
                .into(),
        );
        let hardened = (self.harden)(output.as_slice());

        let (contents, tag) = envelope.split_at(65);
        let (nonce, sealed) = contents[1..].split_at(32);
        let keys = Hkdf::<Sha512>::new(Some(nonce), hardened.as_slice());
        let auth_key: Zeroizing<[u8; 64]> = expand(&keys, b"AuthKey");
        let export_key = expand(&keys, b"ExportKey");
        if !verifies(auth_key.as_slice(), &[contents, server_key], tag) {
            return Err(OpaqueError::WrongPin);
        }
        let mut private: Zeroizing<[u8; 32]> = expand(&keys, b"Pad");
        private
            .iter_mut()
            .zip(sealed)
            .for_each(|(key, byte)| *key ^= byte);
        let private = Option::<Scalar>::from(Scalar::from_canonical_bytes(*private))
            .map(Zeroizing::new)
            .ok_or(OpaqueError::Answer)?;

        let shared = Zeroizing::new(
            [
                server_ephemeral_point * *self.ephemeral,
                server_point * *self.ephemeral,
                server_ephemeral_point * *private,
            ]
            .map(|point| *point.compress().as_bytes())
            .concat(),
        );
        // Each side's identity is its public key.
        let mut transcript = Sha512::new()
            .chain_update(b"3DH")
            .chain_update(prefixed((BASE * *private).compress().as_bytes()))
            .chain_update(&self.message)
            .chain_update(prefixed(server_key))
            .chain_update(response)
            .chain_update(exchange);
        let context = transcript.clone().finalize();
        let secrets = Hkdf::<Sha512>::new(None, &shared);
        let handshake = expand_label(&secrets, b"handshake secret", &context);
        let session_key = expand_label(&secrets, b"session secret", &context);
        let handshake = Hkdf::<Sha512>::from_prk(handshake.as_slice()).expect("64 bytes");
        let server_mac_key = expand_label(&handshake, b"server mac", &[]);
        let client_mac_key = expand_label(&handshake, b"client mac", &[]);
        transcript.update(info);
        let signed = transcript.clone().finalize();
        if !verifies(server_mac_key.as_slice(), &[signed.as_slice()], mac) {
            return Err(OpaqueError::Answer);
        }
        transcript.update(mac);
        let message = mac_of(
            client_mac_key.as_slice(),
            &[transcript.finalize().as_slice()],
        )
        .finalize()
        .into_bytes()
        .into();
        Ok(Finished {
            message,
            session_key,
            export_key,
        })
    }
}

fn point(bytes: &[u8]) -> Result<RistrettoPoint, OpaqueError> {
    CompressedRistretto::from_slice(bytes)
        .ok()
        .and_then(|compressed| compressed.decompress())
        .filter(|point| !point.is_identity())
        .ok_or(OpaqueError::Answer)
}

fn prefixed(bytes: &[u8]) -> Zeroizing<Vec<u8>> {
    let length = u16::try_from(bytes.len()).expect("a short field");
    Zeroizing::new([length.to_be_bytes().as_slice(), bytes].concat())
}

fn mac_of(key: &[u8], parts: &[&[u8]]) -> Hmac<Sha512> {
    let mut mac = Hmac::<Sha512>::new_from_slice(key).expect("HMAC takes any key length");
    parts.iter().for_each(|part| mac.update(part));
    mac
}

fn verifies(key: &[u8], parts: &[&[u8]], tag: &[u8]) -> bool {
    mac_of(key, parts).verify_slice(tag).is_ok()
}

fn expand<const N: usize>(keys: &Hkdf<Sha512>, info: &[u8]) -> Zeroizing<[u8; N]> {
    let mut out = Zeroizing::new([0; N]);
    keys.expand(info, out.as_mut_slice())
        .expect("HKDF makes this many bytes");
    out
}

/// TLS 1.3's labelled expansion, with OPAQUE's prefix; always 64 bytes.
fn expand_label(keys: &Hkdf<Sha512>, label: &[u8], context: &[u8]) -> Zeroizing<[u8; 64]> {
    let short = |length: usize| u8::try_from(length).expect("a short label");
    let label = [b"OPAQUE ", label].concat();
    let info = [
        &[0, 64, short(label.len())],
        label.as_slice(),
        &[short(context.len())],
        context,
    ]
    .concat();
    expand(keys, &info)
}

/// `hash_to_ristretto255` of hash-to-curve draft 9, with the OPRF's domain.
fn hash_to_group(input: &[u8]) -> RistrettoPoint {
    let domain = [b"VOPRF06-HashToGroup-", CONTEXT].concat();
    let domain = [
        domain.as_slice(),
        &[u8::try_from(domain.len()).expect("a short domain")],
    ]
    .concat();
    let seed = Sha512::new()
        .chain_update([0; 128])
        .chain_update(input)
        .chain_update([0, 64, 0])
        .chain_update(&domain)
        .finalize();
    let uniform: [u8; 64] = Sha512::new()
        .chain_update(seed)
        .chain_update([1])
        .chain_update(&domain)
        .finalize()
        .into();
    RistrettoPoint::from_uniform_bytes(&uniform)
}

/// The vault's side, for the tests' made-up server.
#[cfg(test)]
pub mod server {
    use super::*;

    /// What a vault keeps of one PIN.
    pub struct Record {
        oprf: Scalar,
        private: Scalar,
        client_public: [u8; 32],
        envelope: Vec<u8>,
        export_key: [u8; 64],
    }

    pub struct Answer {
        pub message: Vec<u8>,
        /// The proof the right client sends.
        pub expects: [u8; 64],
        pub session_key: [u8; 64],
        pub export_key: [u8; 64],
    }

    impl Record {
        pub fn new(pin: &[u8]) -> Self {
            let (oprf, private, client) = (random_scalar(), random_scalar(), random_scalar());
            let element = hash_to_group(pin) * *oprf;
            let output = Sha512::new()
                .chain_update(prefixed(pin))
                .chain_update(prefixed(element.compress().as_bytes()))
                .chain_update(prefixed(&[b"VOPRF06-Finalize-", CONTEXT].concat()))
                .finalize();
            let nonce: [u8; 32] = rand::random();
            let keys = Hkdf::<Sha512>::new(Some(&nonce), harden(&output).as_slice());
            let mut sealed: Zeroizing<[u8; 32]> = expand(&keys, b"Pad");
            let secret = client.to_bytes();
            sealed.iter_mut().zip(secret).for_each(|(a, b)| *a ^= b);
            let contents = [&[1], nonce.as_slice(), sealed.as_slice()].concat();
            let auth_key: Zeroizing<[u8; 64]> = expand(&keys, b"AuthKey");
            let public = (BASE * *private).compress();
            let tag = mac_of(auth_key.as_slice(), &[&contents, public.as_bytes()]).finalize();
            Self {
                oprf: *oprf,
                private: *private,
                client_public: (BASE * *client).compress().to_bytes(),
                envelope: [contents.as_slice(), &tag.into_bytes()].concat(),
                export_key: *expand(&keys, b"ExportKey"),
            }
        }

        pub fn answer(&self, first: &[u8]) -> Answer {
            assert_eq!(first.len(), 98, "the first message, without info");
            assert_eq!(first[64..66], [0, 0]);
            let blinded = point(&first[..32]).expect("a point");
            let client_ephemeral = point(&first[66..]).expect("a point");
            let client = point(&self.client_public).expect("a point");
            let ephemeral = random_scalar();
            let public = (BASE * self.private).compress().to_bytes();
            let nonce: [u8; 32] = rand::random();
            let response = [
                (blinded * self.oprf).compress().as_bytes().as_slice(),
                &public,
                &self.envelope,
            ]
            .concat();
            let exchange = [nonce.as_slice(), (BASE * *ephemeral).compress().as_bytes()].concat();
            let shared = [
                client_ephemeral * *ephemeral,
                client_ephemeral * self.private,
                client * *ephemeral,
            ]
            .map(|point| point.compress().to_bytes())
            .concat();
            let mut transcript = Sha512::new()
                .chain_update(b"3DH")
                .chain_update(prefixed(&self.client_public))
                .chain_update(first)
                .chain_update(prefixed(&public))
                .chain_update(&response)
                .chain_update(&exchange);
            let context = transcript.clone().finalize();
            let secrets = Hkdf::<Sha512>::new(None, &shared);
            let handshake = expand_label(&secrets, b"handshake secret", &context);
            let handshake = Hkdf::<Sha512>::from_prk(handshake.as_slice()).expect("64 bytes");
            transcript.update([0, 0]);
            let mac: [u8; 64] = mac_of(
                expand_label(&handshake, b"server mac", &[]).as_slice(),
                &[&transcript.clone().finalize()],
            )
            .finalize()
            .into_bytes()
            .into();
            transcript.update(mac);
            Answer {
                message: [response.as_slice(), &exchange, &[0, 0], &mac].concat(),
                expects: mac_of(
                    expand_label(&handshake, b"client mac", &[]).as_slice(),
                    &[&transcript.finalize()],
                )
                .finalize()
                .into_bytes()
                .into(),
                session_key: *expand_label(&secrets, b"session secret", &context),
                export_key: self.export_key,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(text: &str) -> Vec<u8> {
        hex::decode(text).expect("hex")
    }

    fn scalar(text: &str) -> Zeroizing<Scalar> {
        let bytes: [u8; 32] = bytes(text).try_into().expect("32 bytes");
        Zeroizing::new(Scalar::from_canonical_bytes(bytes).expect("a scalar"))
    }

    fn as_it_is(output: &[u8]) -> Zeroizing<[u8; 64]> {
        Zeroizing::new(output.try_into().expect("64 bytes"))
    }

    /// The first vector of `tests/vectors.json` in bytemare/opaque
    /// 16a10d180656 (ristretto255, SHA-512, base mode), which hardens
    /// nothing and carries client and server info.
    #[test]
    fn matches_the_published_vector() {
        let login = Login::with(
            b"CorrectHorseBatteryStaple",
            scalar("c4d5a15f0d5ffc354e340454ec779f575e4573a3886ab5e57e4da2984bdd5306"),
            scalar("de2e98f422bf7b99be19f7da7cac62f1599d35a225ec6340149a0aaff3102003"),
            bytes("f25889a4b888e8e3a71713011f44031d683fcc101d0bd7653499cdaf3001d120")
                .try_into()
                .expect("32 bytes"),
            b"hello bob",
            as_it_is,
        );
        assert_eq!(hex::encode(login.message()), "e06a32011e1b1704eb686b263e5d132fff4e9f6429cd93b98db107485006792cf25889a4b888e8e3a71713011f44031d683fcc101d0bd7653499cdaf3001d120000968656c6c6f20626f62a4084c7296b1a3d5a5e4a24358750489575acfd8fcfa6e787492b98265a5e651");
        let answer = bytes("66f6b5fa1a4eb6bd7a0c93ed2639a31cba0d02e2df744003641d5a30a4a1236466e130c6eb5b41f851b235b03a0eafeaa883f64147bc62cb749c22c762389c3c013a73890048d3f84fa1314ec4baefe33b8c337b1fdc81c6cd1396755deb9a73fa3bd68c61abd44a7a43e776e73093416782cd902e9a49fa47a0bce5ba31ab23fa4663bf977c640dec7cc62988e8d17774619dc518ee1a9b6c3cbc0447300545f35b828a443879e87a7b00fd2ba0ac9a420eb8410c9be3eea44ffef8ddc868ad4642b43b1bd0acbb0094774069c7e264488079dae9ca77fb4ed835889ef8ffb29b5214e3ddc73db786480b79fa2da787f2080b82cbe922c2a9592b44597d9a702e000f1a6f61519cc0f05129f5019bdc8ba0d02893636bdd3574589bdf63ef7076dc4fb28dba73977952a94b088aab4da50d0d40d14e8c746816541b30f89c19a2fab668592b44f9cdb7d781b82de92de70a");
        let finished = login.finish(&answer).expect("finishes");
        assert_eq!(hex::encode(finished.message), "4f4fcf2579b9357486e57de3b99c6d5c04bdaa3c6acaf2d8587f5f23e2c4e445a7e0f60ee0e0f5bf50cbbaa298ecfc182f738c76757dc1da419b698e46412cbb");
        assert_eq!(hex::encode(finished.session_key), "fc9a303ff0d71b7039f29fa74ad74d0594edf57c9930560da08c77d0b4f07d2ad3d80a801ab47bf685b63ae96416d137be13d41c35b886d89a7aaef6638d7c65");
        assert_eq!(hex::encode(finished.export_key), "65538518ef4f8b71ede1b4d38cd65c3ae69d7a932919c5606364a4bffb53bc8b671c488c894f767e718764d3dc1f7ce0b0810809cf50f58a3fb552958f427a7b");
    }

    fn hardened_login(pin: &[u8]) -> Login {
        Login::with(
            pin,
            scalar("0d769aff49ab9dafcc755fbc2c89caf6297acfdcf88acc11a186f48fe7570b03"),
            scalar("bb521fdefe83cd50bcde35d8835b0c50568b6a5f5aa14e464af5b56adabb770e"),
            bytes("cac7868692900d272fbd402256e10cb21d400c7d40b894d359eac6879c493b22")
                .try_into()
                .expect("32 bytes"),
            &[],
            harden,
        )
    }

    const HARDENED_ANSWER: &str = "681c330f67b6991d59f29e0950b1a798348ccd27614656d4b65888a9cf4670439cf03ba70ab2158d095d800b47f1a1124957df8310e6720d82ba5256a6c2ec3901d198d954fed32898b2a8143fd1b50ea7b21f3005733fb92e46a9093cab7317a477209f04a8ebb742795b96a055a4554362138ddfa0560fbff90a9e4072c3d1e951aab1ac4abf00388edb84915c00ee9bc899daedbb818d267a160344e3e312e533e376829475bf2ff52e621ec1f32185b9c18dd620e090cda153e5855117935e353172b8fa0fea6cccc6a7290d0ca57d16bfd6aaf1a70075f8a0176ee6c22ea5206ecd47fd250247272ba620c23578dd02f6d79afd7c25b16e417a16c3e28307000030415546a76f1c6e1ad64072f3fa5339baa3268899ec935160c2ddb4b6220940fdde8a039eda4e9e363999b123f7878346cc0681b6048c151143929d40be0b42";

    /// Made by running the same Go libraries with the vault's PBKDF2
    /// hardening, on made-up keys and the PIN 123456.
    #[test]
    fn matches_the_go_library_with_the_vaults_hardening() {
        let login = hardened_login(b"123456");
        assert_eq!(hex::encode(login.message()), "468a106e1660cb9d5e31738a39ce55857361f41f3b6eecbb478b1d6ac499cd4ecac7868692900d272fbd402256e10cb21d400c7d40b894d359eac6879c493b2200008c4c0f8cb1eb17cd4b8d78ac0379e303cd14108cc2c6180beec136480273df11");
        let finished = login.finish(&bytes(HARDENED_ANSWER)).expect("finishes");
        assert_eq!(hex::encode(finished.message), "ec0bb97ee4375937d25bf32fe4af18131110724ee6fea6d057177297fb94ec01da07d36e82cd108477ec1f2ade5c6cf6a3e022f7d4ffc876234dba41d4f6c7c9");
        assert_eq!(hex::encode(finished.session_key), "4565a413bf7748533adec41b73090e633aaae620386d6986405dee5fa9c200d78740f121a2d276a61a723866da4372e77201489adb2edff3a1bd8f59182433f7");
        assert_eq!(hex::encode(finished.export_key), "94e67b1fafc8188df43fe92983d604ee147cb6dcba438bd19fe97782af020de6c4f46d4073fe7b734278ef3fd6c216765fc42d83a2946af7bf69446d6265de75");
    }

    #[test]
    fn tells_a_wrong_pin_from_a_broken_answer() {
        let good = bytes(HARDENED_ANSWER);
        let finish = |pin: &[u8], answer: &[u8]| hardened_login(pin).finish(answer).err();
        assert_eq!(finish(b"123457", &good), Some(OpaqueError::WrongPin));
        // The server's proof is wrong: the PIN was right.
        let mut proof = good.clone();
        *proof.last_mut().expect("bytes") ^= 1;
        assert_eq!(finish(b"123456", &proof), Some(OpaqueError::Answer));
        let mut zero = good.clone();
        zero[..32].fill(0);
        let mut echo = good.clone();
        echo[..32].copy_from_slice(&hardened_login(b"123456").message()[..32]);
        let mut mode = good.clone();
        mode[64] = 2;
        let mut info = good.clone();
        info[258] = 1;
        for answer in [
            &zero,
            &echo,
            &mode,
            &info,
            &good[..322].to_vec(),
            &Vec::new(),
        ] {
            assert_eq!(finish(b"123456", answer), Some(OpaqueError::Answer));
        }
    }

    #[test]
    fn the_made_up_server_agrees_with_the_client() {
        let record = server::Record::new(b"004217");
        let login = Login::begin(b"004217");
        let answer = record.answer(login.message());
        let finished = login.finish(&answer.message).expect("finishes");
        assert_eq!(finished.message, answer.expects);
        assert_eq!(*finished.session_key, answer.session_key);
        assert_eq!(*finished.export_key, answer.export_key);
        let login = Login::begin(b"004218");
        let answer = record.answer(login.message());
        assert_eq!(
            login.finish(&answer.message).err(),
            Some(OpaqueError::WrongPin)
        );
    }
}
