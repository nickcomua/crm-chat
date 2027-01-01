//! This client as one more device of the backup: its new keys, and the
//! request that adds it.
//!
//! The server believes the request because it shows the current epoch's key
//! (an HMAC), and because the device key and the encrypted chats' identity
//! key sign each other.

use curve25519_dalek::scalar::Scalar;
use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use zeroize::Zeroizing;

use super::crypto::{Broken, Plain};
use super::requests::VirtualDeviceInfo;
use super::secret::VirtualDevice;
use super::state::{Device, Saved};
use crate::e2ee::media::base64_bytes;
use crate::e2ee::store::StoredKeyPair;

/// The request that adds the device, as it is sent and as it is kept while
/// its answer is awaited. It has public keys and proofs only.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeviceInfo {
    backup_id: String,
    base_epoch_id: String,
    #[serde(with = "base64_bytes")]
    device_epoch_hmac: Vec<u8>,
    #[serde(with = "base64_bytes")]
    device_public_key: Vec<u8>,
    device_registration_id: String,
    #[serde(with = "base64_bytes")]
    epoch_storage_pubkey: Vec<u8>,
    #[serde(with = "base64_bytes")]
    epoch_storage_pubkey_sig: Vec<u8>,
    #[serde(with = "base64_bytes")]
    epoch_auth_pubkey: Vec<u8>,
    #[serde(with = "base64_bytes")]
    epoch_auth_pubkey_sig: Vec<u8>,
    #[serde(with = "base64_bytes")]
    epoch_root_key_fingerprint: Vec<u8>,
    #[serde(with = "base64_bytes")]
    ocmf_rotation_token: Vec<u8>,
    #[serde(with = "base64_bytes")]
    virtual_device_id: Vec<u8>,
    /// The encrypted chats' identity key.
    #[serde(with = "base64_bytes")]
    armadillo_public_key: Vec<u8>,
    #[serde(with = "base64_bytes")]
    armadillo_key_signature: Vec<u8>,
    #[serde(with = "base64_bytes")]
    labyrinth_key_signature: Vec<u8>,
    /// Uncertain what it means; the one working client sends it.
    occam_only_eligible: bool,
    pub trace_id: String,
}

fn sign(key: &StoredKeyPair, message: &[u8]) -> Result<Vec<u8>, Broken> {
    let pair = key.pair().map_err(|_| Broken)?;
    let signature = pair
        .private_key
        .calculate_signature(message, &mut rand::rng())
        .map_err(|_| Broken)?;
    Ok(signature.to_vec())
}

/// The device key's signature of another key; `domain` says which.
fn vouch(device_key: &StoredKeyPair, domain: u8, key: &[u8]) -> Result<Vec<u8>, Broken> {
    let signature = sign(device_key, &[&[domain], key].concat())?;
    Ok([&[0xff, 3], signature.as_slice()].concat())
}

/// A key of this device's own for an oblivious function the server computes
/// with it: the virtual device's, times a random factor. The server gets
/// the factor's inverse, so both come to the same results.
fn evolve(state: &[u8]) -> Result<(Vec<u8>, Vec<u8>), Broken> {
    let state: [u8; 32] = state.try_into().map_err(|_| Broken)?;
    let state = Option::<Scalar>::from(Scalar::from_canonical_bytes(state)).ok_or(Broken)?;
    if state == Scalar::ZERO {
        return Err(Broken);
    }
    let factor = loop {
        let wide: Zeroizing<[u8; 64]> = Zeroizing::new(rand::random());
        let factor = Scalar::from_bytes_mod_order_wide(&wide);
        if factor != Scalar::ZERO {
            break factor;
        }
    };
    let own = state * factor;
    Ok((own.to_bytes().into(), factor.invert().to_bytes().into()))
}

/// Opens the backup with the virtual device and makes a new device of it:
/// what to keep, and in it what to send. Sends nothing.
pub fn prepare(
    virtual_device: &VirtualDevice,
    info: &VirtualDeviceInfo,
    backup_id: &str,
    registration_id: &str,
    identity: &StoredKeyPair,
) -> Result<Saved, Broken> {
    let secrets = &info.encrypted_secret_values;
    let epochs = virtual_device.epochs(info)?;
    let epoch = epochs.get(&info.last_epoch_id).ok_or(Broken)?;
    let mailbox_root_key: Plain =
        virtual_device.open("mailbox_root_key", &secrets.encrypted_mailbox_root_key_blob)?;
    let ocmf: Plain =
        virtual_device.open("ocmf_client_state", &secrets.encrypted_ocmf_client_state)?;
    let (ocmf_client_state, ocmf_rotation_token) = evolve(&ocmf)?;

    let [device_key, storage_key, auth_key] = std::array::from_fn(|_| StoredKeyPair::generate());
    let device_public_key = [&[0xff, 1], device_key.public.as_slice()].concat();
    let mut proof = Hmac::<Sha256>::new_from_slice(epoch.key("epoch_devices").as_slice())
        .expect("HMAC takes any key length");
    proof.update(&device_public_key);
    let pending = DeviceInfo {
        backup_id: backup_id.to_owned(),
        base_epoch_id: info.last_epoch_id.clone(),
        device_epoch_hmac: proof.finalize().into_bytes().to_vec(),
        device_registration_id: registration_id.to_owned(),
        epoch_storage_pubkey: storage_key.public.clone(),
        epoch_storage_pubkey_sig: vouch(&device_key, b'0', &storage_key.public)?,
        epoch_auth_pubkey: auth_key.public.clone(),
        epoch_auth_pubkey_sig: vouch(&device_key, b'1', &auth_key.public)?,
        epoch_root_key_fingerprint: epoch.fingerprint().to_vec(),
        ocmf_rotation_token,
        virtual_device_id: virtual_device.id.clone(),
        armadillo_public_key: identity.public.clone(),
        armadillo_key_signature: vouch(&device_key, b'3', &identity.public)?,
        labyrinth_key_signature: sign(identity, &device_public_key)?,
        device_public_key,
        occam_only_eligible: true,
        trace_id: uuid::Uuid::new_v4().to_string(),
    };
    Ok(Saved {
        device: Device {
            id: String::new(),
            backup_id: backup_id.to_owned(),
            device_key,
            storage_key,
            auth_key,
            mailbox_root_key: mailbox_root_key.to_vec(),
            ocmf_client_state,
            epochs,
        },
        pending: Some(pending),
    })
}

/// The server's side of the request, for the tests: everything in it that
/// can be checked.
#[cfg(test)]
pub fn check(
    info: &serde_json::Value,
    epoch: &super::epochs::Epoch,
    identity: &[u8],
    ocmf: Scalar,
) {
    use wacore_libsignal::protocol::PublicKey;
    let info: DeviceInfo = serde_json::from_value(info.clone()).expect("the request's shape");
    let device_key = info
        .device_public_key
        .strip_prefix(&[0xff, 1])
        .expect("a prefix");
    let key = PublicKey::from_djb_public_key_bytes(device_key).expect("a key");
    for (domain, signed, signature) in [
        (
            0x30,
            &info.epoch_storage_pubkey,
            &info.epoch_storage_pubkey_sig,
        ),
        (0x31, &info.epoch_auth_pubkey, &info.epoch_auth_pubkey_sig),
        (
            0x33,
            &info.armadillo_public_key,
            &info.armadillo_key_signature,
        ),
    ] {
        let signature = signature.strip_prefix(&[0xff, 3]).expect("a prefix");
        let message = [&[domain], signed.as_slice()].concat();
        assert!(key.verify_signature(&message, signature), "domain {domain}");
    }
    assert_eq!(info.armadillo_public_key, identity);
    let identity = PublicKey::from_djb_public_key_bytes(identity).expect("a key");
    assert!(identity.verify_signature(&info.device_public_key, &info.labyrinth_key_signature));
    let mut proof = Hmac::<Sha256>::new_from_slice(epoch.key("epoch_devices").as_slice())
        .expect("HMAC takes any key length");
    proof.update(&info.device_public_key);
    proof
        .verify_slice(&info.device_epoch_hmac)
        .expect("knows the epoch's key");
    assert_eq!(info.epoch_root_key_fingerprint, epoch.fingerprint());
    let token: [u8; 32] = info.ocmf_rotation_token.try_into().expect("a scalar");
    let token = Option::<Scalar>::from(Scalar::from_canonical_bytes(token)).expect("a scalar");
    assert_ne!(ocmf * token, Scalar::ZERO);
    assert_ne!(token, Scalar::ONE);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rotated_key_and_its_token_come_to_the_old_one() {
        let old = Scalar::from(12345u64);
        let (own, token) = evolve(old.as_bytes()).expect("evolves");
        let scalar = |bytes: Vec<u8>| {
            let bytes: [u8; 32] = bytes.try_into().expect("32 bytes");
            Option::<Scalar>::from(Scalar::from_canonical_bytes(bytes)).expect("a scalar")
        };
        let (own, token) = (scalar(own), scalar(token));
        assert_ne!(own, old);
        assert_eq!(own * token, old);
    }

    #[test]
    fn a_key_that_is_no_scalar_is_refused() {
        for wrong in [&[0; 32][..], &[0xff; 32], &[1; 31]] {
            assert!(evolve(wrong).is_err());
        }
    }
}
