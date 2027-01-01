//! The encrypted-chat device of one account: its keys, its registration,
//! and its Signal sessions. One device per account, kept across restarts in
//! `e2ee.json` in the account's directory (readable by this user only).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use wacore_libsignal::protocol::{
    Direction, GenericSignedPreKey, IdentityChange, IdentityKey, IdentityKeyPair, IdentityKeyStore,
    KeyPair, PreKeyId, PreKeyRecord, PreKeyStore, PrivateKey, ProtocolAddress, PublicKey,
    SenderKeyName, SenderKeyRecord, SenderKeyStore, SessionRecord, SessionStore,
    SignalProtocolError, SignedPreKeyId, SignedPreKeyRecord, SignedPreKeyStore,
};

use crate::Error;

type SignalResult<T> = Result<T, SignalProtocolError>;

/// A Curve25519 key pair as stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredKeyPair {
    #[serde(with = "hex_bytes")]
    pub private: Vec<u8>,
    #[serde(with = "hex_bytes")]
    pub public: Vec<u8>,
}

impl StoredKeyPair {
    pub fn generate() -> Self {
        Self::from_pair(&KeyPair::generate(&mut rand::rng()))
    }

    pub fn from_pair(pair: &KeyPair) -> Self {
        Self {
            private: pair.private_key.serialize().to_vec(),
            public: pair.public_key.public_key_bytes().to_vec(),
        }
    }

    pub fn pair(&self) -> SignalResult<KeyPair> {
        Ok(KeyPair::new(
            PublicKey::from_djb_public_key_bytes(&self.public)?,
            PrivateKey::deserialize(&self.private)?,
        ))
    }
}

/// The signed pre-key: published with the registration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredSignedPreKey {
    pub id: u32,
    pub key: StoredKeyPair,
    #[serde(with = "hex_bytes")]
    pub signature: Vec<u8>,
}

/// Everything the device keeps.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceState {
    pub user_id: String,
    /// The id the registration gave this device (`<user>:<device>@msgr`).
    pub device: Option<u32>,
    /// The client-side device id sent with the registration (a UUID).
    pub device_uuid: String,
    pub registration_id: u32,
    pub identity: Option<StoredKeyPair>,
    /// The Noise static key of the socket.
    pub noise: Option<StoredKeyPair>,
    pub signed_pre_key: Option<StoredSignedPreKey>,
    /// One-time pre-keys not used yet, by id.
    pub pre_keys: BTreeMap<u32, StoredKeyPair>,
    pub next_pre_key_id: u32,
    /// Pre-keys the server has; uploaded ones are not uploaded again.
    pub uploaded_pre_key_id: u32,
    /// Signal sessions, by address (`<user>.<device>`), serialized.
    #[serde(with = "hex_map")]
    pub sessions: BTreeMap<String, Vec<u8>>,
    /// Other devices' identity keys, by address.
    #[serde(with = "hex_map")]
    pub identities: BTreeMap<String, Vec<u8>>,
    /// Group sender keys, by name, serialized.
    #[serde(with = "hex_map")]
    pub sender_keys: BTreeMap<String, Vec<u8>>,
}

pub const FILE: &str = "e2ee.json";

impl DeviceState {
    /// A new device: fresh identity, Noise and signed pre-keys.
    pub fn new(user_id: &str) -> Result<Self, Error> {
        let mut rng = rand::rng();
        let identity = IdentityKeyPair::generate(&mut rng);
        let signed = KeyPair::generate(&mut rng);
        let signature = identity
            .private_key()
            .calculate_signature(&signed.public_key.serialize(), &mut rng)
            .map_err(|e| Error::Protocol(format!("signing the pre-key: {e}")))?;
        Ok(Self {
            user_id: user_id.to_owned(),
            device: None,
            device_uuid: uuid::Uuid::new_v4().to_string(),
            registration_id: (rand::random::<u32>() % 16380) + 1,
            identity: Some(StoredKeyPair {
                private: identity.private_key().serialize().to_vec(),
                public: identity.public_key().public_key_bytes().to_vec(),
            }),
            noise: Some(StoredKeyPair::generate()),
            signed_pre_key: Some(StoredSignedPreKey {
                id: (rand::random::<u32>() & 0x00ff_ffff).max(1),
                key: StoredKeyPair::from_pair(&signed),
                signature: signature.to_vec(),
            }),
            pre_keys: BTreeMap::new(),
            next_pre_key_id: 1,
            uploaded_pre_key_id: 0,
            sessions: BTreeMap::new(),
            identities: BTreeMap::new(),
            sender_keys: BTreeMap::new(),
        })
    }

    pub fn path(dir: &Path) -> PathBuf {
        dir.join(FILE)
    }

    pub fn load(dir: &Path) -> Result<Option<Self>, Error> {
        match std::fs::read(Self::path(dir)) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map(Some)
                .map_err(|e| Error::Session(format!("{}: {e}", Self::path(dir).display()))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(Error::Io(format!("{}: {e}", Self::path(dir).display()))),
        }
    }

    pub fn save(&self, dir: &Path) -> Result<(), Error> {
        let bytes = serde_json::to_vec(self).expect("a device serializes");
        crate::store::write_private(&Self::path(dir), &bytes)
    }

    pub fn identity_pair(&self) -> SignalResult<IdentityKeyPair> {
        let stored = self.identity.as_ref().ok_or_else(|| {
            SignalProtocolError::InvalidState("identity", "no identity key".into())
        })?;
        let pair = stored.pair()?;
        Ok(IdentityKeyPair::new(
            IdentityKey::new(pair.public_key),
            pair.private_key,
        ))
    }

    /// Makes `count` new one-time pre-keys; returns their ids and public keys.
    pub fn generate_pre_keys(&mut self, count: u32) -> Vec<(u32, Vec<u8>)> {
        (0..count)
            .map(|_| {
                let id = self.next_pre_key_id;
                self.next_pre_key_id = (self.next_pre_key_id % 0x00ff_fffe) + 1;
                let key = StoredKeyPair::generate();
                let public = key.public.clone();
                self.pre_keys.insert(id, key);
                (id, public)
            })
            .collect()
    }
}

/// The device's Signal stores over one shared state. Every change is
/// written to disk at once.
#[derive(Clone)]
pub struct DeviceStore {
    state: Arc<Mutex<DeviceState>>,
    dir: PathBuf,
}

impl DeviceStore {
    pub fn new(state: DeviceState, dir: &Path) -> Self {
        Self {
            state: Arc::new(Mutex::new(state)),
            dir: dir.to_owned(),
        }
    }

    pub fn with<T>(&self, f: impl FnOnce(&DeviceState) -> T) -> T {
        f(&self.state.lock().expect("device lock"))
    }

    /// Changes the state and saves it.
    pub fn update<T>(&self, f: impl FnOnce(&mut DeviceState) -> T) -> Result<T, Error> {
        let mut state = self.state.lock().expect("device lock");
        let out = f(&mut state);
        state.save(&self.dir)?;
        Ok(out)
    }

    fn save(&self, state: &DeviceState) -> SignalResult<()> {
        state
            .save(&self.dir)
            .map_err(|e| SignalProtocolError::InvalidState("save", e.to_string()))
    }
}

fn storage_error(e: impl std::fmt::Display) -> SignalProtocolError {
    SignalProtocolError::InvalidState("store", e.to_string())
}

#[async_trait]
impl SessionStore for DeviceStore {
    async fn load_session(&self, address: &ProtocolAddress) -> SignalResult<Option<SessionRecord>> {
        let bytes = self.with(|s| s.sessions.get(address.as_str()).cloned());
        bytes.map(|b| SessionRecord::deserialize(&b)).transpose()
    }

    async fn store_session(
        &mut self,
        address: &ProtocolAddress,
        record: SessionRecord,
    ) -> SignalResult<()> {
        let bytes = record.serialize()?;
        let mut state = self.state.lock().expect("device lock");
        state.sessions.insert(address.as_str().to_owned(), bytes);
        self.save(&state)
    }
}

#[async_trait]
impl IdentityKeyStore for DeviceStore {
    async fn get_identity_key_pair(&self) -> SignalResult<IdentityKeyPair> {
        self.with(|s| s.identity_pair())
    }

    async fn get_local_registration_id(&self) -> SignalResult<u32> {
        Ok(self.with(|s| s.registration_id))
    }

    async fn save_identity(
        &mut self,
        address: &ProtocolAddress,
        identity: &IdentityKey,
    ) -> SignalResult<IdentityChange> {
        let bytes = identity.public_key().public_key_bytes().to_vec();
        let mut state = self.state.lock().expect("device lock");
        let previous = state
            .identities
            .insert(address.as_str().to_owned(), bytes.clone());
        self.save(&state)?;
        Ok(IdentityChange::from_changed(
            previous.is_some_and(|p| p != bytes),
        ))
    }

    /// Trust on first use, and trust a changed key too: Messenger shows a
    /// changed key as a notice, it does not block the chat.
    async fn is_trusted_identity(
        &self,
        _address: &ProtocolAddress,
        _identity: &IdentityKey,
        _direction: Direction,
    ) -> SignalResult<bool> {
        Ok(true)
    }

    async fn get_identity(&self, address: &ProtocolAddress) -> SignalResult<Option<IdentityKey>> {
        let bytes = self.with(|s| s.identities.get(address.as_str()).cloned());
        bytes
            .map(|b| Ok(IdentityKey::new(PublicKey::from_djb_public_key_bytes(&b)?)))
            .transpose()
    }
}

#[async_trait]
impl PreKeyStore for DeviceStore {
    async fn get_pre_key(&self, id: PreKeyId) -> SignalResult<PreKeyRecord> {
        let key = self
            .with(|s| s.pre_keys.get(&id.0).cloned())
            .ok_or(SignalProtocolError::InvalidPreKeyId)?;
        Ok(PreKeyRecord::new(id, &key.pair()?))
    }

    async fn save_pre_key(&mut self, id: PreKeyId, record: &PreKeyRecord) -> SignalResult<()> {
        let key = StoredKeyPair::from_pair(&record.key_pair()?);
        let mut state = self.state.lock().expect("device lock");
        state.pre_keys.insert(id.0, key);
        self.save(&state)
    }

    async fn remove_pre_key(&mut self, id: PreKeyId) -> SignalResult<()> {
        let mut state = self.state.lock().expect("device lock");
        state.pre_keys.remove(&id.0);
        self.save(&state)
    }
}

#[async_trait]
impl SignedPreKeyStore for DeviceStore {
    async fn get_signed_pre_key(&self, id: SignedPreKeyId) -> SignalResult<SignedPreKeyRecord> {
        let signed = self
            .with(|s| s.signed_pre_key.clone())
            .filter(|k| k.id == id.0)
            .ok_or(SignalProtocolError::InvalidSignedPreKeyId)?;
        SignedPreKeyRecord::new(id, 0u64, &signed.key.pair()?, &signed.signature)
    }

    async fn save_signed_pre_key(
        &mut self,
        id: SignedPreKeyId,
        record: &SignedPreKeyRecord,
    ) -> SignalResult<()> {
        let key = StoredKeyPair::from_pair(&record.key_pair()?);
        let signature = record.signature()?;
        let mut state = self.state.lock().expect("device lock");
        state.signed_pre_key = Some(StoredSignedPreKey {
            id: id.0,
            key,
            signature,
        });
        self.save(&state)
    }
}

#[async_trait]
impl SenderKeyStore for DeviceStore {
    async fn store_sender_key(
        &mut self,
        name: &SenderKeyName,
        record: SenderKeyRecord,
    ) -> SignalResult<()> {
        let bytes = record.serialize().map_err(storage_error)?;
        let mut state = self.state.lock().expect("device lock");
        state.sender_keys.insert(sender_key_id(name), bytes);
        self.save(&state)
    }

    async fn load_sender_key(&self, name: &SenderKeyName) -> SignalResult<Option<SenderKeyRecord>> {
        let bytes = self.with(|s| s.sender_keys.get(&sender_key_id(name)).cloned());
        bytes.map(|b| SenderKeyRecord::deserialize(&b)).transpose()
    }
}

fn sender_key_id(name: &SenderKeyName) -> String {
    format!("{name:?}")
}

mod hex_bytes {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(bytes: &[u8], serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&hex::encode(bytes))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<u8>, D::Error> {
        hex::decode(String::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

mod hex_map {
    use std::collections::BTreeMap;

    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(
        map: &BTreeMap<String, Vec<u8>>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        map.iter()
            .map(|(k, v)| (k.clone(), hex::encode(v)))
            .collect::<BTreeMap<_, _>>()
            .serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<BTreeMap<String, Vec<u8>>, D::Error> {
        BTreeMap::<String, String>::deserialize(deserializer)?
            .into_iter()
            .map(|(k, v)| Ok((k, hex::decode(v).map_err(serde::de::Error::custom)?)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_survives_a_restart() {
        let dir =
            std::env::temp_dir().join(format!("crm-chat-messenger-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut state = DeviceState::new("100").unwrap();
        state.device = Some(13);
        assert_eq!(state.generate_pre_keys(3).len(), 3);
        state.save(&dir).unwrap();
        let loaded = DeviceState::load(&dir).unwrap().unwrap();
        assert_eq!(loaded, state);
        // The signed pre-key verifies under the identity key.
        let identity = loaded.identity_pair().unwrap();
        let signed = loaded.signed_pre_key.unwrap();
        let public = signed.key.pair().unwrap().public_key;
        assert!(identity
            .public_key()
            .verify_signature(&public.serialize(), &signed.signature));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
