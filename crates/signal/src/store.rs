//! What presage keeps for an account, in one table of `signal.db`: keys and
//! sessions, contacts, groups and profiles.
//!
//! Written from the documentation of the traits it implements (presage's
//! `Store`, libsignal's protocol stores). The messages themselves are kept by
//! the account kit (`chats.db`); here only that a message exists is noted,
//! which is all presage asks for (deletes by time and sender).

use std::ops::RangeBounds;
use std::path::Path;
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use base64::Engine as _;
use chrono::{DateTime, TimeZone, Utc};
use crm_chat_network::async_trait;
use presage::libsignal_service::content::{Content, ContentBody, Metadata};
use presage::libsignal_service::libsignal_account_keys::AccountEntropyPool;
use presage::libsignal_service::pre_keys::{
    KyberPreKeyStoreExt, PreKeysStore, SignedPreKeyStoreExt,
};
use presage::libsignal_service::prelude::{MasterKey, ProfileKey, ProtobufMessage, Uuid};
use presage::libsignal_service::proto::{NullMessage, StoryMessage};
use presage::libsignal_service::protocol::{
    Aci, DeviceId, Direction, GenericSignedPreKey, IdentityChange, IdentityKey, IdentityKeyPair,
    IdentityKeyStore, KyberPreKeyId, KyberPreKeyRecord, KyberPreKeyStore, PreKeyId, PreKeyRecord,
    PreKeyStore, ProtocolAddress, ProtocolStore, PublicKey, SenderCertificate, SenderKeyRecord,
    SenderKeyStore, ServiceId, SessionRecord, SessionStore, SignalProtocolError, SignedPreKeyId,
    SignedPreKeyRecord, SignedPreKeyStore, E164,
};
use presage::libsignal_service::push_service::DEFAULT_DEVICE_ID;
use presage::libsignal_service::session_store::SessionStoreExt;
use presage::libsignal_service::zkgroup::GroupMasterKeyBytes;
use presage::libsignal_service::Profile;
use presage::manager::RegistrationData;
use presage::model::contacts::Contact;
use presage::model::groups::Group;
use presage::model::settings::Settings;
use presage::model::stories::Story;
use presage::store::{
    ContentsStore, MessageIterationOrder, MessagesQueryParams, StateStore, Sticker, StickerPack,
    StickerPackManifest, Store, StoreError, StoriesStore, Thread,
};
use presage::AvatarBytes;
use rusqlite::{params, Connection, OptionalExtension};
use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::convert::BASE64;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the Signal store: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("the Signal store holds something unreadable: {0}")]
    Unreadable(String),
}

impl StoreError for Error {}

type Result<T, E = Error> = std::result::Result<T, E>;
type Protocol<T> = std::result::Result<T, SignalProtocolError>;

fn unreadable(error: impl std::fmt::Display) -> Error {
    Error::Unreadable(error.to_string())
}

fn protocol(error: Error) -> SignalProtocolError {
    SignalProtocolError::InvalidState("store", error.to_string())
}

/// One account's table: entries by space and key.
struct Table {
    db: Mutex<Connection>,
    /// People whose identity key changed since [`SignalStore::changed`] was
    /// last asked.
    changed: Mutex<Vec<String>>,
    /// See [`SignalStore::opening`].
    opening: AtomicBool,
}

impl Table {
    fn on(db: Connection) -> Result<Arc<Self>> {
        db.pragma_update(None, "journal_mode", "WAL")?;
        // Keys and ratchets must be on disk before a message is let go of.
        db.pragma_update(None, "synchronous", "FULL")?;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS entries (
               space TEXT NOT NULL, key BLOB NOT NULL, value BLOB NOT NULL,
               stale INTEGER, PRIMARY KEY (space, key)) WITHOUT ROWID;",
        )?;
        Ok(Arc::new(Self {
            db: Mutex::new(db),
            changed: Mutex::default(),
            opening: AtomicBool::new(false),
        }))
    }

    fn db(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn get(&self, space: &str, key: &[u8]) -> Result<Option<Vec<u8>>> {
        Ok(self
            .db()
            .prepare_cached("SELECT value FROM entries WHERE space = ?1 AND key = ?2")?
            .query_row(params![space, key], |row| row.get(0))
            .optional()?)
    }

    fn put(&self, space: &str, key: &[u8], value: &[u8]) -> Result<()> {
        self.db()
            .prepare_cached(
                "INSERT OR REPLACE INTO entries (space, key, value) VALUES (?1, ?2, ?3)",
            )?
            .execute(params![space, key, value])?;
        Ok(())
    }

    fn remove(&self, space: &str, key: &[u8]) -> Result<bool> {
        Ok(self
            .db()
            .prepare_cached("DELETE FROM entries WHERE space = ?1 AND key = ?2")?
            .execute(params![space, key])?
            > 0)
    }

    fn all(&self, space: &str) -> Result<Vec<(Vec<u8>, Vec<u8>)>> {
        let db = self.db();
        let mut query =
            db.prepare_cached("SELECT key, value FROM entries WHERE space = ?1 ORDER BY key")?;
        let rows = query.query_map([space], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    fn clear(&self, space: &str) -> Result<usize> {
        Ok(self
            .db()
            .execute("DELETE FROM entries WHERE space = ?1", [space])?)
    }

    fn get_json<T: DeserializeOwned>(&self, space: &str, key: &[u8]) -> Result<Option<T>> {
        self.get(space, key)?
            .map(|value| serde_json::from_slice(&value).map_err(unreadable))
            .transpose()
    }

    fn put_json<T: Serialize>(&self, space: &str, key: &[u8], value: &T) -> Result<()> {
        self.put(space, key, &serde_json::to_vec(value).map_err(unreadable)?)
    }

    fn all_json<T: DeserializeOwned>(&self, space: &str) -> Result<Vec<Result<T>>> {
        Ok(self
            .all(space)?
            .into_iter()
            .map(|(_, value)| serde_json::from_slice(&value).map_err(unreadable))
            .collect())
    }

    /// Marks what is not yet marked as replaced at `at`.
    fn mark_stale(&self, space: &str, at: DateTime<Utc>) -> Result<()> {
        self.db().execute(
            "UPDATE entries SET stale = ?2 WHERE space = ?1 AND stale IS NULL",
            params![space, at.timestamp_millis()],
        )?;
        Ok(())
    }

    /// Removes what was replaced before `threshold`, but never so much that
    /// fewer than `keep` are left (the newest ones stay).
    fn remove_stale(&self, space: &str, threshold: DateTime<Utc>, keep: usize) -> Result<()> {
        self.db().execute(
            "DELETE FROM entries WHERE space = ?1 AND stale < ?2 AND key NOT IN (
               SELECT key FROM entries WHERE space = ?1
               ORDER BY stale IS NULL DESC, stale DESC, key DESC LIMIT ?3)",
            params![
                space,
                threshold.timestamp_millis(),
                i64::try_from(keep).unwrap_or(i64::MAX)
            ],
        )?;
        Ok(())
    }
}

/// An account's store. Clones share it.
#[derive(Clone)]
pub struct SignalStore(Arc<Table>);

const STATE: &str = "state";
const CONTACTS: &str = "contacts";
const GROUPS: &str = "groups";
const LEFT: &str = "left-groups";
const BLOCKED: &str = "blocked";
const PROFILE_KEYS: &str = "profile-keys";
const PROFILES: &str = "profiles";
const PROFILE_TIMES: &str = "profile-times";
const AVATARS: &str = "avatars";
const MESSAGES: &str = "messages";
const STICKERS: &str = "stickers";
const STORIES: &str = "stories";
const HIDDEN: &str = "hidden-stories";

const REGISTRATION: &[u8] = b"registration";
const SETTINGS: &[u8] = b"settings";
const CERTIFICATE: &[u8] = b"sender-certificate";
const MASTER_KEY: &[u8] = b"master-key";
const ENTROPY_POOL: &[u8] = b"account-entropy-pool";

fn thread_key(thread: &Thread) -> Vec<u8> {
    match thread {
        Thread::Contact(id) => [b"c", id.service_id_binary().as_slice()].concat(),
        Thread::Group(key) => [b"g", key.as_slice()].concat(),
    }
}

fn parse_thread(key: &[u8]) -> Option<Thread> {
    match key.split_first()? {
        (b'c', id) => ServiceId::parse_from_service_id_binary(id).map(Thread::Contact),
        (b'g', key) => key.try_into().ok().map(Thread::Group),
        _ => None,
    }
}

/// A message's key: its thread, then its time so they sort by it.
fn message_key(thread: &Thread, timestamp: u64) -> Vec<u8> {
    let mut key = thread_key(thread);
    key.extend(timestamp.to_be_bytes());
    key
}

fn time_of(key: &[u8]) -> Option<u64> {
    let start = key.len().checked_sub(8)?;
    key[start..].try_into().ok().map(u64::from_be_bytes)
}

fn story_key(sender: &Aci, timestamp: u64) -> Vec<u8> {
    let mut key = timestamp.to_be_bytes().to_vec();
    key.extend(ServiceId::from(*sender).service_id_binary());
    key
}

fn profile_id(uuid: &Uuid, key: &ProfileKey) -> Vec<u8> {
    [uuid.as_bytes().as_slice(), &key.get_bytes()].concat()
}

/// A noted message as presage reads it back: who and when, no words.
fn noted(timestamp: u64, sender: &[u8]) -> Result<Content> {
    let sender = ServiceId::parse_from_service_id_binary(sender)
        .ok_or_else(|| unreadable("a message's sender"))?;
    let time = Utc
        .timestamp_millis_opt(i64::try_from(timestamp).unwrap_or(i64::MAX))
        .single()
        .unwrap_or_default();
    Ok(Content {
        metadata: Metadata {
            sender,
            destination: sender,
            sender_device: *DEFAULT_DEVICE_ID,
            pni_verified: None,
            client_timestamp: time,
            server_timestamp: time,
            needs_receipt: false,
            unidentified_sender: false,
            was_plaintext: false,
            server_guid: None,
        },
        body: ContentBody::NullMessage(NullMessage::default()),
    })
}

impl SignalStore {
    pub fn open(path: &Path) -> Result<Self> {
        Ok(Self(Table::on(Connection::open(path)?)?))
    }

    #[cfg(test)]
    pub fn in_memory() -> Self {
        Self(Table::on(Connection::open_in_memory().expect("memory")).expect("table"))
    }

    /// One with a login in it, whose profile key is all ones.
    #[cfg(test)]
    pub fn registered(uuid: Uuid) -> Self {
        let store = Self::in_memory();
        let phone = presage::libsignal_service::prelude::phonenumber::parse(None, "+15550100");
        let data = serde_json::json!({
            "signal_servers": "Production",
            "device_name": "test",
            "phone_number": phone.expect("a number"),
            "uuid": uuid,
            "password": "not a password",
            "device_id": 2,
            "registration_id": 7,
            "pni_registration_id": 8,
            "profile_key": BASE64.encode([1; 32]),
        });
        store
            .0
            .put_json(STATE, REGISTRATION, &data)
            .expect("written");
        store
    }

    /// Makes this the account's own profile key; whether it was another.
    /// presage has no way to change it, so it is changed where it is kept.
    pub fn take_own_key(&self, key: [u8; 32]) -> Result<bool> {
        let Some(mut data) = self.0.get_json::<serde_json::Value>(STATE, REGISTRATION)? else {
            return Ok(false);
        };
        let new = serde_json::Value::from(BASE64.encode(key));
        if data.get("profile_key") == Some(&new) {
            return Ok(false);
        }
        data["profile_key"] = new;
        // Never leaves a login behind that cannot be read. From its bytes, as
        // it is read later: presage's keys cannot be read from a `Value`.
        let data = serde_json::to_vec(&data).map_err(unreadable)?;
        serde_json::from_slice::<RegistrationData>(&data).map_err(unreadable)?;
        self.0.put(STATE, REGISTRATION, &data)?;
        Ok(true)
    }

    /// People whose safety number changed since this was last asked.
    pub fn changed(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.changed.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// Whether something that came in is being opened, or was and has not been
    /// handed on yet. Its key is used up by then: it cannot be opened again,
    /// so what is cut off here is lost.
    pub fn opening(&self) -> bool {
        self.0.opening.load(Ordering::Relaxed)
    }

    #[cfg(test)]
    pub fn open_something(&self) {
        self.0.opening.store(true, Ordering::Relaxed);
    }

    /// What was being opened is handed on.
    pub fn opened(&self) {
        self.0.opening.store(false, Ordering::Relaxed);
    }

    /// Keeps whose number a number is: it goes with what is sent to them to
    /// the account's other devices, as Signal's own apps do.
    pub fn note_phone(&self, who: &ServiceId, phone: E164) -> Result<()> {
        let who = who.service_id_string();
        let space = self.keys("aci").space(PHONES);
        self.0
            .put(&space, who.as_bytes(), phone.to_string().as_bytes())
    }

    /// Somebody received what was sent to them at `times`. Where they had
    /// written to this account's number before, that told them whose it is.
    pub fn received(&self, who: &ServiceId, times: &[u64]) -> Result<()> {
        let who = who.service_id_string();
        let space = self.keys("pni").space(WROTE_TO_NUMBER);
        let wrote: Option<u64> = self.0.get_json(&space, who.as_bytes())?;
        if wrote.is_some_and(|wrote| times.iter().any(|time| *time > wrote)) {
            self.0.remove(&space, who.as_bytes())?;
        }
        Ok(())
    }

    /// Whether a phone has scanned a code and this device is being linked: its
    /// first keys are made before Signal is asked.
    pub fn linking(&self) -> bool {
        ["aci", "pni"].into_iter().any(|who| {
            let made = self.keys(who).all(SIGNED);
            made.is_ok_and(|made| !made.is_empty())
        })
    }

    fn keys(&self, who: &'static str) -> Keys {
        Keys {
            table: self.0.clone(),
            who,
        }
    }
}

impl StateStore for SignalStore {
    type StateStoreError = Error;

    /// Without the second registration id, which is not for presage to have:
    /// with it, presage writes the settings of the whole account anew each
    /// time it connects. That takes away the registration lock, lets anybody
    /// find the account by its number, and names the profile key this device
    /// has, old or not. A linked device has no business there; without the id
    /// presage logs an error and goes on. What this device can do is told by
    /// `Worker::tell_abilities`.
    async fn load_registration_data(&self) -> Result<Option<RegistrationData>> {
        let mut data: Option<RegistrationData> = self.0.get_json(STATE, REGISTRATION)?;
        if let Some(data) = &mut data {
            data.pni_registration_id = None;
        }
        Ok(data)
    }

    async fn set_aci_identity_key_pair(&self, pair: IdentityKeyPair) -> Result<()> {
        self.0.put(STATE, b"aci/identity", &pair.serialize())
    }

    async fn set_pni_identity_key_pair(&self, pair: IdentityKeyPair) -> Result<()> {
        self.0.put(STATE, b"pni/identity", &pair.serialize())
    }

    async fn save_registration_data(&mut self, state: &RegistrationData) -> Result<()> {
        self.0.put_json(STATE, REGISTRATION, state)
    }

    async fn sender_certificate(&self) -> Result<Option<SenderCertificate>> {
        self.0
            .get(STATE, CERTIFICATE)?
            .map(|value| SenderCertificate::deserialize(&value).map_err(unreadable))
            .transpose()
    }

    async fn save_sender_certificate(&self, certificate: &SenderCertificate) -> Result<()> {
        let value = certificate.serialized().map_err(unreadable)?;
        self.0.put(STATE, CERTIFICATE, value)
    }

    async fn load_settings(&self) -> Result<Option<Settings>> {
        self.0.get_json(STATE, SETTINGS)
    }

    async fn save_settings(&mut self, settings: &Settings) -> Result<()> {
        self.0.put_json(STATE, SETTINGS, settings)
    }

    async fn is_registered(&self) -> bool {
        matches!(self.0.get(STATE, REGISTRATION), Ok(Some(_)))
    }

    async fn clear_registration(&mut self) -> Result<()> {
        self.0.clear(STATE)?;
        for who in ["aci", "pni"] {
            let keys = self.keys(who);
            for kind in KEY_SPACES {
                self.0.clear(&keys.space(kind))?;
            }
        }
        Ok(())
    }

    async fn fetch_master_key(&self) -> Result<Option<MasterKey>> {
        self.0
            .get(STATE, MASTER_KEY)?
            .map(|value| MasterKey::from_slice(&value).map_err(unreadable))
            .transpose()
    }

    async fn store_master_key(&self, key: Option<&MasterKey>) -> Result<()> {
        match key {
            Some(key) => self.0.put(STATE, MASTER_KEY, &key.inner),
            None => self.0.remove(STATE, MASTER_KEY).map(drop),
        }
    }

    async fn fetch_account_entropy_pool(&self) -> Result<Option<AccountEntropyPool>> {
        self.0
            .get(STATE, ENTROPY_POOL)?
            .map(|value| {
                let text = String::from_utf8(value).map_err(unreadable)?;
                AccountEntropyPool::from_str(&text).map_err(unreadable)
            })
            .transpose()
    }

    async fn store_account_entropy_pool(&self, pool: Option<&AccountEntropyPool>) -> Result<()> {
        match pool {
            Some(pool) => self.0.put(STATE, ENTROPY_POOL, pool.to_string().as_bytes()),
            None => self.0.remove(STATE, ENTROPY_POOL).map(drop),
        }
    }
}

type Items<T> = std::vec::IntoIter<Result<T>>;

impl ContentsStore for SignalStore {
    type ContentsStoreError = Error;
    type ContactsIter = Items<Contact>;
    type GroupsIter = Items<(GroupMasterKeyBytes, Group)>;
    type MessagesIter = Items<Content>;
    type StickerPacksIter = Items<StickerPack>;

    async fn clear_profiles(&mut self) -> Result<()> {
        for space in [PROFILE_KEYS, PROFILES, PROFILE_TIMES, AVATARS] {
            self.0.clear(space)?;
        }
        Ok(())
    }

    async fn clear_contents(&mut self) -> Result<()> {
        for space in [MESSAGES, CONTACTS, GROUPS, LEFT, BLOCKED, STICKERS] {
            self.0.clear(space)?;
        }
        Ok(())
    }

    async fn clear_messages(&mut self) -> Result<()> {
        self.0.clear(MESSAGES).map(drop)
    }

    async fn clear_thread(&mut self, thread: &Thread) -> Result<()> {
        let prefix = thread_key(thread);
        for (key, _) in self.0.all(MESSAGES)? {
            if key.len() == prefix.len() + 8 && key.starts_with(&prefix) {
                self.0.remove(MESSAGES, &key)?;
            }
        }
        Ok(())
    }

    async fn save_message(&self, thread: &Thread, message: Content) -> Result<()> {
        use presage::store::ContentExt;
        // Receipts and calls are not messages one can delete.
        if !matches!(
            message.body,
            ContentBody::DataMessage(_)
                | ContentBody::EditMessage(_)
                | ContentBody::SynchronizeMessage(_)
                | ContentBody::NullMessage(_)
        ) {
            return Ok(());
        }
        self.0.put(
            MESSAGES,
            &message_key(thread, message.timestamp()),
            &message.metadata.sender.service_id_binary(),
        )
    }

    async fn delete_message(&mut self, thread: &Thread, timestamp: u64) -> Result<bool> {
        self.0.remove(MESSAGES, &message_key(thread, timestamp))
    }

    async fn message(&self, thread: &Thread, timestamp: u64) -> Result<Option<Content>> {
        self.0
            .get(MESSAGES, &message_key(thread, timestamp))?
            .map(|sender| noted(timestamp, &sender))
            .transpose()
    }

    async fn thread_for_sender_and_timestamp(
        &self,
        sender: &ServiceId,
        timestamp: u64,
    ) -> Result<Option<Thread>> {
        let sender = sender.service_id_binary();
        Ok(self.0.all(MESSAGES)?.into_iter().find_map(|(key, who)| {
            (time_of(&key) == Some(timestamp) && who == sender)
                .then(|| parse_thread(&key[..key.len() - 8]))
                .flatten()
        }))
    }

    async fn messages<R: RangeBounds<u64>, P: Into<MessagesQueryParams<R>>>(
        &self,
        thread: &Thread,
        params: P,
    ) -> Result<Self::MessagesIter> {
        let params = params.into();
        let prefix = thread_key(thread);
        let mut found: Vec<Result<Content>> = self
            .0
            .all(MESSAGES)?
            .into_iter()
            .filter(|(key, _)| key.len() == prefix.len() + 8 && key.starts_with(&prefix))
            .filter_map(|(key, sender)| Some((time_of(&key)?, sender)))
            .filter(|(time, _)| params.range.contains(time))
            .map(|(time, sender)| noted(time, &sender))
            .collect();
        if params.order == MessageIterationOrder::TimestampDescending {
            found.reverse();
        }
        if let Some(limit) = params.limit {
            found.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
        }
        Ok(found.into_iter())
    }

    async fn clear_contacts(&mut self) -> Result<()> {
        self.0.clear(CONTACTS).map(drop)
    }

    async fn save_contact(&mut self, contact: &Contact) -> Result<()> {
        self.0.put_json(CONTACTS, contact.uuid.as_bytes(), contact)
    }

    async fn contacts(&self) -> Result<Self::ContactsIter> {
        Ok(self.0.all_json(CONTACTS)?.into_iter())
    }

    async fn contact_by_id(&self, id: &ServiceId) -> Result<Option<Contact>> {
        match id {
            ServiceId::Aci(_) => self.0.get_json(CONTACTS, id.raw_uuid().as_bytes()),
            ServiceId::Pni(_) => Ok(None),
        }
    }

    async fn clear_groups(&mut self) -> Result<()> {
        self.0.clear(LEFT)?;
        self.0.clear(GROUPS).map(drop)
    }

    async fn save_group(&self, key: GroupMasterKeyBytes, group: impl Into<Group>) -> Result<()> {
        self.0.remove(LEFT, &key)?;
        self.0.put_json(GROUPS, &key, &group.into())
    }

    async fn groups(&self) -> Result<Self::GroupsIter> {
        let groups: Vec<_> = self
            .0
            .all(GROUPS)?
            .into_iter()
            .map(|(key, value)| {
                let key = key
                    .try_into()
                    .map_err(|_| unreadable("a group's key length"))?;
                Ok((key, serde_json::from_slice(&value).map_err(unreadable)?))
            })
            .collect();
        Ok(groups.into_iter())
    }

    async fn group(&self, key: GroupMasterKeyBytes) -> Result<Option<Group>> {
        self.0.get_json(GROUPS, &key)
    }

    async fn mark_group_left(&self, key: GroupMasterKeyBytes) -> Result<()> {
        self.0.put(LEFT, &key, b"")
    }

    async fn is_group_left(&self, key: GroupMasterKeyBytes) -> Result<bool> {
        Ok(self.0.get(LEFT, &key)?.is_some())
    }

    async fn set_blocked(&mut self, thread: &Thread, blocked: bool) -> Result<()> {
        if blocked {
            self.0.put(BLOCKED, &thread_key(thread), b"")
        } else {
            self.0.remove(BLOCKED, &thread_key(thread)).map(drop)
        }
    }

    async fn is_blocked(&self, thread: &Thread) -> Result<bool> {
        Ok(self.0.get(BLOCKED, &thread_key(thread))?.is_some())
    }

    async fn blocked(&self) -> Result<Vec<Thread>> {
        Ok(self
            .0
            .all(BLOCKED)?
            .iter()
            .filter_map(|(key, _)| parse_thread(key))
            .collect())
    }

    async fn save_group_avatar(
        &self,
        key: GroupMasterKeyBytes,
        path: &str,
        avatar: &AvatarBytes,
    ) -> Result<()> {
        self.0
            .put(AVATARS, &[&key[..], path.as_bytes()].concat(), avatar)
    }

    async fn group_avatar(
        &self,
        key: GroupMasterKeyBytes,
        path: &str,
    ) -> Result<Option<AvatarBytes>> {
        self.0.get(AVATARS, &[&key[..], path.as_bytes()].concat())
    }

    async fn upsert_profile_key(&mut self, uuid: &Uuid, key: ProfileKey) -> Result<bool> {
        let known = self.0.get(PROFILE_KEYS, uuid.as_bytes())?;
        let new = key.get_bytes();
        if known.as_deref() == Some(&new[..]) {
            return Ok(false);
        }
        self.0.put(PROFILE_KEYS, uuid.as_bytes(), &new)?;
        Ok(true)
    }

    async fn profile_key(&self, id: &ServiceId) -> Result<Option<ProfileKey>> {
        self.0
            .get(PROFILE_KEYS, id.raw_uuid().as_bytes())?
            .map(|value| {
                let bytes = value.try_into().map_err(|_| unreadable("a profile key"))?;
                Ok(ProfileKey::create(bytes))
            })
            .transpose()
    }

    async fn save_profile(
        &mut self,
        uuid: Uuid,
        key: ProfileKey,
        profile: Profile,
        fetched_at: DateTime<Utc>,
    ) -> Result<()> {
        let id = profile_id(&uuid, &key);
        self.0.put_json(PROFILES, &id, &profile)?;
        self.0
            .put_json(PROFILE_TIMES, &id, &fetched_at.timestamp_millis())
    }

    async fn profile(&self, uuid: Uuid, key: ProfileKey) -> Result<Option<Profile>> {
        self.0.get_json(PROFILES, &profile_id(&uuid, &key))
    }

    async fn profile_fetched_at(
        &self,
        uuid: Uuid,
        key: ProfileKey,
    ) -> Result<Option<DateTime<Utc>>> {
        let time: Option<i64> = self.0.get_json(PROFILE_TIMES, &profile_id(&uuid, &key))?;
        Ok(time.and_then(|time| Utc.timestamp_millis_opt(time).single()))
    }

    async fn save_profile_avatar(
        &mut self,
        uuid: Uuid,
        key: ProfileKey,
        path: &str,
        avatar: &AvatarBytes,
    ) -> Result<()> {
        let id = [profile_id(&uuid, &key).as_slice(), path.as_bytes()].concat();
        self.0.put(AVATARS, &id, avatar)
    }

    async fn profile_avatar(
        &self,
        uuid: Uuid,
        key: ProfileKey,
        path: &str,
    ) -> Result<Option<AvatarBytes>> {
        let id = [profile_id(&uuid, &key).as_slice(), path.as_bytes()].concat();
        self.0.get(AVATARS, &id)
    }

    async fn add_sticker_pack(&mut self, pack: &StickerPack) -> Result<()> {
        // Without the pictures: each is fetched when it is first seen.
        let plain = |sticker: &Sticker| Sticker {
            id: sticker.id,
            emoji: sticker.emoji.clone(),
            content_type: sticker.content_type.clone(),
            bytes: None,
        };
        let manifest = StickerPackManifest {
            title: pack.manifest.title.clone(),
            author: pack.manifest.author.clone(),
            cover: pack.manifest.cover.as_ref().map(plain),
            stickers: pack.manifest.stickers.iter().map(plain).collect(),
        };
        let kept = StickerPack {
            id: pack.id.clone(),
            key: pack.key.clone(),
            manifest,
        };
        self.0.put_json(STICKERS, &pack.id, &kept)
    }

    async fn sticker_pack(&self, id: &[u8]) -> Result<Option<StickerPack>> {
        self.0.get_json(STICKERS, id)
    }

    async fn remove_sticker_pack(&mut self, id: &[u8]) -> Result<bool> {
        self.0.remove(STICKERS, id)
    }

    async fn sticker_packs(&self) -> Result<Self::StickerPacksIter> {
        Ok(self.0.all_json(STICKERS)?.into_iter())
    }
}

/// Stories, as presage keeps them for a day (`stories.rs` shows them).
impl StoriesStore for SignalStore {
    async fn save_story(&mut self, story: &Story) -> Result<()> {
        let key = story_key(&story.sender, story.timestamp);
        let seen = self
            .0
            .get(STORIES, &key)?
            .is_some_and(|value| value.first() == Some(&1));
        let mut value = vec![u8::from(story.viewed || seen)];
        value.extend(story.message.encode_to_vec());
        self.0.put(STORIES, &key, &value)
    }

    async fn story(&self, sender: &Aci, timestamp: u64) -> Result<Option<Story>> {
        self.0
            .get(STORIES, &story_key(sender, timestamp))?
            .map(|value| read_story(*sender, timestamp, &value))
            .transpose()
    }

    async fn stories(&self) -> Result<Vec<Story>> {
        self.0
            .all(STORIES)?
            .into_iter()
            .map(|(key, value)| {
                let (time, sender) = key
                    .split_first_chunk::<8>()
                    .ok_or_else(|| unreadable("a story's key"))?;
                match ServiceId::parse_from_service_id_binary(sender) {
                    Some(ServiceId::Aci(sender)) => {
                        read_story(sender, u64::from_be_bytes(*time), &value)
                    }
                    _ => Err(unreadable("a story's sender")),
                }
            })
            .collect()
    }

    async fn mark_story_viewed(&mut self, sender: &Aci, timestamp: u64) -> Result<bool> {
        let key = story_key(sender, timestamp);
        match self.0.get(STORIES, &key)? {
            Some(mut value) if value.first() == Some(&0) => {
                value[0] = 1;
                self.0.put(STORIES, &key, &value)?;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    async fn delete_story(&mut self, sender: &Aci, timestamp: u64) -> Result<bool> {
        self.0.remove(STORIES, &story_key(sender, timestamp))
    }

    async fn delete_stories_before(&mut self, timestamp: u64) -> Result<u64> {
        Ok(self.0.db().execute(
            "DELETE FROM entries WHERE space = ?1 AND key < ?2",
            params![STORIES, timestamp.to_be_bytes().as_slice()],
        )? as u64)
    }

    async fn clear_stories(&mut self) -> Result<()> {
        self.0.clear(STORIES).map(drop)
    }

    async fn set_stories_hidden(&mut self, thread: &Thread, hidden: bool) -> Result<()> {
        if hidden {
            self.0.put(HIDDEN, &thread_key(thread), b"")
        } else {
            self.0.remove(HIDDEN, &thread_key(thread)).map(drop)
        }
    }

    async fn are_stories_hidden(&self, thread: &Thread) -> Result<bool> {
        Ok(self.0.get(HIDDEN, &thread_key(thread))?.is_some())
    }
}

fn read_story(sender: Aci, timestamp: u64, value: &[u8]) -> Result<Story> {
    let (viewed, message) = value
        .split_first()
        .ok_or_else(|| unreadable("an empty story"))?;
    Ok(Story {
        sender,
        timestamp,
        message: StoryMessage::decode(message).map_err(unreadable)?,
        viewed: *viewed == 1,
    })
}

impl Store for SignalStore {
    type Error = Error;
    type AciStore = Keys;
    type PniStore = Keys;

    async fn clear(&mut self) -> Result<()> {
        self.0.db().execute("DELETE FROM entries", [])?;
        Ok(())
    }

    fn aci_protocol_store(&self) -> Keys {
        self.keys("aci")
    }

    fn pni_protocol_store(&self) -> Keys {
        self.keys("pni")
    }
}

const PRE_KEYS: &str = "pre-keys";
const SIGNED: &str = "signed-pre-keys";
const KYBER: &str = "kyber-pre-keys";
const LAST_RESORT: &str = "last-resort-kyber-pre-keys";
const USED: &str = "used-base-keys";
const SESSIONS: &str = "sessions";
const IDENTITIES: &str = "identities";
const SENDER_KEYS: &str = "sender-keys";
const NUMBERS: &str = "numbers";
/// People's phone numbers (the account's), and when somebody wrote to this
/// account's own number (the number's).
const PHONES: &str = "phones";
const WROTE_TO_NUMBER: &str = "wrote-to-number";
const KEY_SPACES: [&str; 11] = [
    PRE_KEYS,
    SIGNED,
    KYBER,
    LAST_RESORT,
    USED,
    SESSIONS,
    IDENTITIES,
    SENDER_KEYS,
    NUMBERS,
    PHONES,
    WROTE_TO_NUMBER,
];

/// The keys of one of the account's two identities: the account (ACI) or its
/// phone number (PNI).
#[derive(Clone)]
pub struct Keys {
    table: Arc<Table>,
    who: &'static str,
}

fn address_key(address: &ProtocolAddress) -> Vec<u8> {
    format!("{}/{}", address.name(), u32::from(address.device_id())).into_bytes()
}

impl Keys {
    fn space(&self, kind: &str) -> String {
        format!("{}/{kind}", self.who)
    }

    fn get(&self, kind: &str, key: &[u8]) -> Protocol<Option<Vec<u8>>> {
        self.table.get(&self.space(kind), key).map_err(protocol)
    }

    fn put(&self, kind: &str, key: &[u8], value: &[u8]) -> Protocol<()> {
        self.table
            .put(&self.space(kind), key, value)
            .map_err(protocol)
    }

    fn remove(&self, kind: &str, key: &[u8]) -> Protocol<bool> {
        self.table.remove(&self.space(kind), key).map_err(protocol)
    }

    fn all(&self, kind: &str) -> Protocol<Vec<(Vec<u8>, Vec<u8>)>> {
        self.table.all(&self.space(kind)).map_err(protocol)
    }

    fn number(&self, name: &str) -> Protocol<Option<i64>> {
        self.table
            .get_json(&self.space(NUMBERS), name.as_bytes())
            .map_err(protocol)
    }

    fn set_number(&self, name: &str, value: i64) -> Protocol<()> {
        self.table
            .put_json(&self.space(NUMBERS), name.as_bytes(), &value)
            .map_err(protocol)
    }

    fn id(&self, name: &str) -> Protocol<Option<u32>> {
        Ok(self.number(name)?.and_then(|id| u32::try_from(id).ok()))
    }
}

fn number_key(id: impl Into<u32>) -> [u8; 4] {
    id.into().to_be_bytes()
}

#[async_trait(?Send)]
impl IdentityKeyStore for Keys {
    async fn get_identity_key_pair(&self) -> Protocol<IdentityKeyPair> {
        let key = format!("{}/identity", self.who);
        let value = self
            .table
            .get(STATE, key.as_bytes())
            .map_err(protocol)?
            .ok_or_else(|| protocol(unreadable("no identity key")))?;
        IdentityKeyPair::try_from(value.as_slice())
    }

    async fn get_local_registration_id(&self) -> Protocol<u32> {
        let data: RegistrationData = self
            .table
            .get_json(STATE, REGISTRATION)
            .map_err(protocol)?
            .ok_or_else(|| protocol(unreadable("not registered")))?;
        Ok(match self.who {
            "pni" => data.pni_registration_id.unwrap_or(data.registration_id),
            _ => data.registration_id,
        })
    }

    async fn save_identity(
        &mut self,
        address: &ProtocolAddress,
        identity: &IdentityKey,
    ) -> Protocol<IdentityChange> {
        let key = address_key(address);
        let new = identity.serialize();
        let known = self.get(IDENTITIES, &key)?;
        if known.as_deref() == Some(&new[..]) {
            return Ok(IdentityChange::NewOrUnchanged);
        }
        self.put(IDENTITIES, &key, &new)?;
        let changed = known.is_some();
        if changed {
            self.table
                .changed
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(address.name().to_owned());
        }
        Ok(IdentityChange::from_changed(changed))
    }

    /// Every identity is trusted, a changed one too, as Signal's own apps do
    /// for a contact nobody marked as verified: they say it changed (see
    /// [`SignalStore::changed`]) and go on.
    async fn is_trusted_identity(
        &self,
        _address: &ProtocolAddress,
        _identity: &IdentityKey,
        direction: Direction,
    ) -> Protocol<bool> {
        // Asked for whatever is opened, before its key is used up.
        if matches!(direction, Direction::Receiving) {
            self.table.opening.store(true, Ordering::Relaxed);
        }
        Ok(true)
    }

    async fn get_identity(&self, address: &ProtocolAddress) -> Protocol<Option<IdentityKey>> {
        self.get(IDENTITIES, &address_key(address))?
            .map(|value| IdentityKey::decode(&value))
            .transpose()
    }
}

#[async_trait(?Send)]
impl PreKeyStore for Keys {
    async fn get_pre_key(&self, id: PreKeyId) -> Protocol<PreKeyRecord> {
        let value = self
            .get(PRE_KEYS, &number_key(id))?
            .ok_or(SignalProtocolError::InvalidPreKeyId)?;
        PreKeyRecord::deserialize(&value)
    }

    async fn save_pre_key(&mut self, id: PreKeyId, record: &PreKeyRecord) -> Protocol<()> {
        self.put(PRE_KEYS, &number_key(id), &record.serialize()?)
    }

    async fn remove_pre_key(&mut self, id: PreKeyId) -> Protocol<()> {
        self.remove(PRE_KEYS, &number_key(id)).map(drop)
    }
}

#[async_trait(?Send)]
impl SignedPreKeyStore for Keys {
    async fn get_signed_pre_key(&self, id: SignedPreKeyId) -> Protocol<SignedPreKeyRecord> {
        let value = self
            .get(SIGNED, &number_key(id))?
            .ok_or(SignalProtocolError::InvalidSignedPreKeyId)?;
        SignedPreKeyRecord::deserialize(&value)
    }

    async fn save_signed_pre_key(
        &mut self,
        id: SignedPreKeyId,
        record: &SignedPreKeyRecord,
    ) -> Protocol<()> {
        self.put(SIGNED, &number_key(id), &record.serialize()?)
    }
}

#[async_trait(?Send)]
impl SignedPreKeyStoreExt for Keys {
    async fn load_signed_pre_keys(&self) -> Protocol<Vec<SignedPreKeyRecord>> {
        self.all(SIGNED)?
            .iter()
            .map(|(_, value)| SignedPreKeyRecord::deserialize(value))
            .collect()
    }

    async fn remove_signed_pre_key(&mut self, id: SignedPreKeyId) -> Protocol<()> {
        self.remove(SIGNED, &number_key(id)).map(drop)
    }
}

#[async_trait(?Send)]
impl KyberPreKeyStore for Keys {
    async fn get_kyber_pre_key(&self, id: KyberPreKeyId) -> Protocol<KyberPreKeyRecord> {
        let key = number_key(id);
        let value = match self.get(KYBER, &key)? {
            Some(value) => value,
            None => self
                .get(LAST_RESORT, &key)?
                .ok_or(SignalProtocolError::InvalidKyberPreKeyId)?,
        };
        KyberPreKeyRecord::deserialize(&value)
    }

    async fn save_kyber_pre_key(
        &mut self,
        id: KyberPreKeyId,
        record: &KyberPreKeyRecord,
    ) -> Protocol<()> {
        self.put(KYBER, &number_key(id), &record.serialize()?)
    }

    /// A one-time key goes. The last-resort key stays, but the same first
    /// message (its signed key and base key) must not be taken twice.
    async fn mark_kyber_pre_key_used(
        &mut self,
        id: KyberPreKeyId,
        signed: SignedPreKeyId,
        base: &PublicKey,
    ) -> Protocol<()> {
        if self.remove(KYBER, &number_key(id))? {
            return Ok(());
        }
        let used = [
            &number_key(id)[..],
            &number_key(signed)[..],
            &base.serialize(),
        ]
        .concat();
        if self.get(USED, &used)?.is_some() {
            return Err(SignalProtocolError::InvalidMessage(
                presage::libsignal_service::protocol::CiphertextMessageType::PreKey,
                "the same first message was seen before".to_owned(),
            ));
        }
        self.put(USED, &used, b"")
    }
}

#[async_trait(?Send)]
impl KyberPreKeyStoreExt for Keys {
    async fn store_last_resort_kyber_pre_key(
        &mut self,
        id: KyberPreKeyId,
        record: &KyberPreKeyRecord,
    ) -> Protocol<()> {
        self.put(LAST_RESORT, &number_key(id), &record.serialize()?)
    }

    async fn load_last_resort_kyber_pre_keys(&self) -> Protocol<Vec<KyberPreKeyRecord>> {
        self.all(LAST_RESORT)?
            .iter()
            .map(|(_, value)| KyberPreKeyRecord::deserialize(value))
            .collect()
    }

    async fn remove_kyber_pre_key(&mut self, id: KyberPreKeyId) -> Protocol<()> {
        let key = number_key(id);
        self.remove(KYBER, &key)?;
        self.remove(LAST_RESORT, &key)?;
        for (used, _) in self.all(USED)? {
            if used.starts_with(&key) {
                self.remove(USED, &used)?;
            }
        }
        Ok(())
    }

    async fn mark_stale_one_time_kyber_pre_keys(&mut self, at: DateTime<Utc>) -> Protocol<()> {
        self.table
            .mark_stale(&self.space(KYBER), at)
            .map_err(protocol)
    }

    async fn delete_all_stale_one_time_kyber_pre_keys(
        &mut self,
        threshold: DateTime<Utc>,
        keep: usize,
    ) -> Protocol<()> {
        self.table
            .remove_stale(&self.space(KYBER), threshold, keep)
            .map_err(protocol)
    }
}

#[async_trait(?Send)]
impl PreKeysStore for Keys {
    async fn last_pre_key_id(&self) -> Protocol<u32> {
        Ok(self.id("last-pre-key")?.unwrap_or(0))
    }

    async fn last_signed_pre_key_id(&self) -> Protocol<u32> {
        Ok(self.id("last-signed")?.unwrap_or(0))
    }

    async fn last_pq_pre_key_id(&self) -> Protocol<u32> {
        Ok(self.id("last-kyber")?.unwrap_or(0))
    }

    async fn set_last_pre_key_id(&mut self, id: u32) -> Protocol<()> {
        self.set_number("last-pre-key", id.into())
    }

    async fn set_last_signed_pre_key_id(&mut self, id: u32) -> Protocol<()> {
        self.set_number("last-signed", id.into())
    }

    async fn set_last_pq_pre_key_id(&mut self, id: u32) -> Protocol<()> {
        self.set_number("last-kyber", id.into())
    }

    async fn active_signed_prekey_id(&self) -> Protocol<Option<SignedPreKeyId>> {
        Ok(self.id("active-signed")?.map(Into::into))
    }

    async fn active_last_resort_kyber_prekey_id(&self) -> Protocol<Option<KyberPreKeyId>> {
        Ok(self.id("active-kyber")?.map(Into::into))
    }

    async fn set_active_signed_prekey_id(&mut self, id: SignedPreKeyId) -> Protocol<()> {
        self.set_number("active-signed", u32::from(id).into())
    }

    async fn set_active_last_resort_kyber_prekey_id(&mut self, id: KyberPreKeyId) -> Protocol<()> {
        self.set_number("active-kyber", u32::from(id).into())
    }

    async fn last_prekey_rotation(&self) -> Protocol<Option<DateTime<Utc>>> {
        Ok(self
            .number("rotated")?
            .and_then(|time| Utc.timestamp_millis_opt(time).single()))
    }

    async fn set_last_prekey_rotation(&mut self, at: DateTime<Utc>) -> Protocol<()> {
        self.set_number("rotated", at.timestamp_millis())
    }

    async fn mark_stale_one_time_ec_pre_keys(&mut self, at: DateTime<Utc>) -> Protocol<()> {
        self.table
            .mark_stale(&self.space(PRE_KEYS), at)
            .map_err(protocol)
    }

    async fn delete_all_stale_one_time_ec_pre_keys(
        &mut self,
        threshold: DateTime<Utc>,
        keep: usize,
    ) -> Protocol<()> {
        self.table
            .remove_stale(&self.space(PRE_KEYS), threshold, keep)
            .map_err(protocol)
    }
}

#[async_trait(?Send)]
impl SessionStore for Keys {
    async fn load_session(&self, address: &ProtocolAddress) -> Protocol<Option<SessionRecord>> {
        self.get(SESSIONS, &address_key(address))?
            .map(|value| SessionRecord::deserialize(&value))
            .transpose()
    }

    async fn store_session(
        &mut self,
        address: &ProtocolAddress,
        record: &SessionRecord,
    ) -> Protocol<()> {
        self.put(SESSIONS, &address_key(address), &record.serialize()?)?;
        // Only what comes in is under the number's keys: whoever wrote there
        // knows the number, and not whose account it is.
        if self.who == "pni" {
            let now = Utc::now().timestamp_millis();
            let space = self.space(WROTE_TO_NUMBER);
            self.table
                .put_json(&space, address.name().as_bytes(), &now)
                .map_err(protocol)?;
        }
        Ok(())
    }
}

impl Keys {
    /// The devices of `name` with a session.
    fn devices(&self, name: &ServiceId) -> Protocol<Vec<u32>> {
        let prefix = format!("{}/", name.service_id_string());
        Ok(self
            .all(SESSIONS)?
            .into_iter()
            .filter_map(|(key, _)| String::from_utf8(key).ok())
            .filter_map(|key| key.strip_prefix(&prefix)?.parse().ok())
            .collect())
    }
}

#[async_trait(?Send)]
impl SessionStoreExt for Keys {
    async fn get_sub_device_sessions(&self, name: &ServiceId) -> Protocol<Vec<DeviceId>> {
        Ok(self
            .devices(name)?
            .into_iter()
            .filter_map(|id| DeviceId::try_from(id).ok())
            .filter(|id| *id != *DEFAULT_DEVICE_ID)
            .collect())
    }

    async fn delete_session(&self, address: &ProtocolAddress) -> Protocol<()> {
        self.remove(SESSIONS, &address_key(address)).map(drop)
    }

    async fn delete_all_sessions(&self, name: &ServiceId) -> Protocol<usize> {
        let devices = self.devices(name)?;
        for device in &devices {
            let key = format!("{}/{device}", name.service_id_string());
            self.remove(SESSIONS, key.as_bytes())?;
        }
        Ok(devices.len())
    }

    async fn phone_number(&self, recipient: &ServiceId) -> Protocol<Option<E164>> {
        let phone = self.get(PHONES, recipient.service_id_string().as_bytes())?;
        let phone = phone.and_then(|phone| String::from_utf8(phone).ok());
        Ok(phone.and_then(|phone| phone.parse().ok()))
    }

    async fn needs_pni_signature(&self, recipient: &ServiceId) -> Protocol<bool> {
        let space = format!("pni/{WROTE_TO_NUMBER}");
        let who = recipient.service_id_string();
        let wrote = self.table.get(&space, who.as_bytes()).map_err(protocol)?;
        Ok(wrote.is_some())
    }
}

#[async_trait(?Send)]
impl SenderKeyStore for Keys {
    async fn store_sender_key(
        &mut self,
        sender: &ProtocolAddress,
        distribution: Uuid,
        record: &SenderKeyRecord,
    ) -> Protocol<()> {
        // A group's message is opened with this alone.
        self.table.opening.store(true, Ordering::Relaxed);
        let key = [&address_key(sender)[..], b"/", distribution.as_bytes()].concat();
        self.put(SENDER_KEYS, &key, &record.serialize()?)
    }

    async fn load_sender_key(
        &mut self,
        sender: &ProtocolAddress,
        distribution: Uuid,
    ) -> Protocol<Option<SenderKeyRecord>> {
        let key = [&address_key(sender)[..], b"/", distribution.as_bytes()].concat();
        self.get(SENDER_KEYS, &key)?
            .map(|value| SenderKeyRecord::deserialize(&value))
            .transpose()
    }
}

impl ProtocolStore for Keys {}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use presage::libsignal_service::protocol::{
        kem, message_decrypt, message_encrypt, process_prekey_bundle, CiphertextMessage, KeyPair,
        Pni, PreKeyBundle, Timestamp,
    };

    use super::*;

    #[tokio::test]
    async fn a_number_goes_with_what_is_sent_to_who_has_it() {
        let store = SignalStore::in_memory();
        let keys = store.aci_protocol_store();
        let number = ServiceId::from(Pni::from(Uuid::from_u128(1)));
        let account = ServiceId::from(Aci::from(Uuid::from_u128(1)));
        assert_eq!(keys.phone_number(&number).await.unwrap(), None);
        let phone: E164 = "+15550100123".parse().unwrap();
        store.note_phone(&number, phone).unwrap();
        assert_eq!(keys.phone_number(&number).await.unwrap(), Some(phone));
        assert_eq!(keys.phone_number(&account).await.unwrap(), None);
    }

    #[tokio::test]
    async fn who_wrote_to_the_number_is_told_whose_it_is_until_they_know() {
        let store = SignalStore::in_memory();
        let ann = ServiceId::from(Aci::from(Uuid::from_u128(1)));
        let bob = ServiceId::from(Aci::from(Uuid::from_u128(2)));
        let session = SessionRecord::new_fresh();
        let at = |who: &ServiceId| who.to_protocol_address(*DEFAULT_DEVICE_ID);
        let before = u64::try_from(Utc::now().timestamp_millis()).unwrap() - 1;
        let (mut account, mut number) = (store.aci_protocol_store(), store.pni_protocol_store());
        account.store_session(&at(&bob), &session).await.unwrap();
        number.store_session(&at(&ann), &session).await.unwrap();
        assert!(account.needs_pni_signature(&ann).await.unwrap());
        assert!(!account.needs_pni_signature(&bob).await.unwrap());
        // A receipt for something older says nothing.
        store.received(&ann, &[before]).unwrap();
        assert!(account.needs_pni_signature(&ann).await.unwrap());
        store.received(&ann, &[before, before + 60_000]).unwrap();
        assert!(!account.needs_pni_signature(&ann).await.unwrap());
    }

    /// A store of its own, registered as `name`.
    struct Person {
        store: SignalStore,
        address: ProtocolAddress,
    }

    impl Person {
        async fn new(number: u128) -> Self {
            let uuid = Uuid::from_u128(number);
            let store = SignalStore::registered(uuid);
            let pair = IdentityKeyPair::generate(&mut rand::rng());
            store.set_aci_identity_key_pair(pair).await.unwrap();
            let address = ProtocolAddress::new(uuid.to_string(), DeviceId::new(2).unwrap());
            Self { store, address }
        }

        /// Keys as a server would hand them out, with this person's private
        /// halves in their store: one-time, or last-resort Kyber.
        async fn bundle(&self, last_resort: bool) -> PreKeyBundle {
            let mut rng = rand::rng();
            let mut keys = self.store.aci_protocol_store();
            let identity = keys.get_identity_key_pair().await.unwrap();
            let mut sign = |bytes: &[u8]| {
                let signed = identity.private_key().calculate_signature(bytes, &mut rng);
                signed.unwrap().to_vec()
            };
            let mut rng = rand::rng();
            let (one, signed) = (KeyPair::generate(&mut rng), KeyPair::generate(&mut rng));
            let kyber = kem::KeyPair::generate(kem::KeyType::Kyber1024, &mut rng);
            let signature = sign(&signed.public_key.serialize());
            let kyber_signature = sign(&kyber.public_key.serialize());
            keys.save_pre_key(1.into(), &PreKeyRecord::new(1.into(), &one))
                .await
                .unwrap();
            let time = Timestamp::from_epoch_millis(1);
            let record = SignedPreKeyRecord::new(2.into(), time, &signed, &signature);
            keys.save_signed_pre_key(2.into(), &record).await.unwrap();
            let record = KyberPreKeyRecord::new(3.into(), time, &kyber, &kyber_signature);
            if last_resort {
                keys.store_last_resort_kyber_pre_key(3.into(), &record)
                    .await
                    .unwrap();
            } else {
                keys.save_kyber_pre_key(3.into(), &record).await.unwrap();
            }
            PreKeyBundle::new(
                7,
                self.address.device_id(),
                (!last_resort).then_some((1.into(), one.public_key)),
                2.into(),
                signed.public_key,
                signature,
                3.into(),
                kyber.public_key,
                kyber_signature,
                *identity.identity_key(),
            )
            .unwrap()
        }

        async fn seal(&self, to: &Self, text: &str) -> CiphertextMessage {
            let (mut sessions, mut identities) = (
                self.store.aci_protocol_store(),
                self.store.aci_protocol_store(),
            );
            message_encrypt(
                text.as_bytes(),
                &to.address,
                &self.address,
                &mut sessions,
                &mut identities,
                SystemTime::now(),
                &mut rand::rng(),
            )
            .await
            .unwrap()
        }

        async fn open(&self, from: &Self, sealed: &CiphertextMessage) -> Protocol<String> {
            let keys = || self.store.aci_protocol_store();
            let text = message_decrypt(
                sealed,
                &from.address,
                &self.address,
                &mut keys(),
                &mut keys(),
                &mut keys(),
                &keys(),
                &mut keys(),
                &mut rand::rng(),
            )
            .await?;
            Ok(String::from_utf8(text).unwrap())
        }

        async fn meet(&self, other: &Self, bundle: &PreKeyBundle) {
            let (mut sessions, mut identities) = (
                self.store.aci_protocol_store(),
                self.store.aci_protocol_store(),
            );
            process_prekey_bundle(
                &other.address,
                &self.address,
                &mut sessions,
                &mut identities,
                bundle,
                SystemTime::now(),
                &mut rand::rng(),
            )
            .await
            .unwrap();
        }
    }

    #[tokio::test]
    async fn two_stores_talk_and_one_time_keys_are_used_up() {
        let (ann, bob) = (Person::new(1).await, Person::new(2).await);
        ann.meet(&bob, &bob.bundle(false).await).await;
        let first = ann.seal(&bob, "hello").await;
        assert_eq!(bob.open(&ann, &first).await.unwrap(), "hello");
        let keys = bob.store.aci_protocol_store();
        assert!(keys.get_pre_key(1.into()).await.is_err());
        assert!(keys.get_kyber_pre_key(3.into()).await.is_err());
        assert!(keys.get_signed_pre_key(2.into()).await.is_ok());
        for turn in 0..3 {
            let text = format!("answer {turn}");
            let answer = bob.seal(&ann, &text).await;
            assert_eq!(ann.open(&bob, &answer).await.unwrap(), text);
            bob.store.opened();
            let again = ann.seal(&bob, &text).await;
            let _ = bob.seal(&ann, "sending opens nothing").await;
            assert!(!bob.store.opening());
            assert_eq!(bob.open(&ann, &again).await.unwrap(), text);
            assert!(bob.store.opening(), "until it is handed on");
            // The same message twice is refused.
            assert!(bob.open(&ann, &again).await.is_err());
        }
        let ann_id = ServiceId::parse_from_service_id_string(ann.address.name()).unwrap();
        assert_eq!(keys.delete_all_sessions(&ann_id).await.unwrap(), 1);
        assert!(keys.load_session(&ann.address).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn a_device_being_linked_is_told_from_one_that_waits() {
        let mut ann = Person::new(1).await;
        assert!(!ann.store.linking());
        ann.bundle(false).await;
        assert!(ann.store.linking());
        ann.store.clear_registration().await.expect("cleared");
        assert!(!ann.store.linking());
    }

    #[tokio::test]
    async fn the_last_resort_key_stays_but_takes_a_first_message_once() {
        let (ann, bob) = (Person::new(1).await, Person::new(2).await);
        ann.meet(&bob, &bob.bundle(true).await).await;
        let first = ann.seal(&bob, "hello").await;
        assert_eq!(bob.open(&ann, &first).await.unwrap(), "hello");
        let keys = bob.store.aci_protocol_store();
        assert!(keys.get_kyber_pre_key(3.into()).await.is_ok());
        let bob_forgot = ServiceId::parse_from_service_id_string(ann.address.name()).unwrap();
        keys.delete_all_sessions(&bob_forgot).await.unwrap();
        assert!(bob.open(&ann, &first).await.is_err());
    }

    #[tokio::test]
    async fn a_changed_safety_number_is_noted_once() {
        let (ann, bob) = (Person::new(1).await, Person::new(2).await);
        let mut keys = ann.store.aci_protocol_store();
        for expected in [Vec::new(), vec![bob.address.name().to_owned()]] {
            let pair = IdentityKeyPair::generate(&mut rand::rng());
            keys.save_identity(&bob.address, pair.identity_key())
                .await
                .unwrap();
            keys.save_identity(&bob.address, pair.identity_key())
                .await
                .unwrap();
            assert_eq!(ann.store.changed(), expected);
        }
        assert!(ann.store.changed().is_empty());
    }

    #[tokio::test]
    async fn stale_one_time_keys_go_after_a_while() {
        let bob = Person::new(2).await;
        bob.bundle(false).await;
        let mut keys = bob.store.aci_protocol_store();
        let then = Utc.timestamp_opt(1000, 0).single().unwrap();
        keys.mark_stale_one_time_ec_pre_keys(then).await.unwrap();
        keys.delete_all_stale_one_time_ec_pre_keys(then, 0)
            .await
            .unwrap();
        assert!(keys.get_pre_key(1.into()).await.is_ok(), "not old enough");
        let later = then + chrono::Duration::days(100);
        keys.delete_all_stale_one_time_ec_pre_keys(later, 1)
            .await
            .unwrap();
        assert!(keys.get_pre_key(1.into()).await.is_ok(), "one is kept");
        keys.delete_all_stale_one_time_ec_pre_keys(later, 0)
            .await
            .unwrap();
        assert!(keys.get_pre_key(1.into()).await.is_err());
    }

    /// With the id, presage would write the settings of the whole account.
    #[tokio::test]
    async fn presage_does_not_get_the_id_it_writes_the_account_with() {
        let bob = Person::new(2).await;
        for key in [[1; 32], [9; 32]] {
            bob.store.take_own_key(key).unwrap();
            let data = bob.store.load_registration_data().await.unwrap().unwrap();
            assert_eq!(data.pni_registration_id, None);
            // The keys still go by it.
            let keys = bob.store.pni_protocol_store();
            assert_eq!(keys.get_local_registration_id().await.unwrap(), 8);
            let keys = bob.store.aci_protocol_store();
            assert_eq!(keys.get_local_registration_id().await.unwrap(), 7);
        }
    }

    #[tokio::test]
    async fn an_unlinked_device_keeps_no_registration() {
        let mut bob = Person::new(2).await;
        assert!(bob.store.is_registered().await);
        bob.store.clear_registration().await.unwrap();
        assert!(!bob.store.is_registered().await);
    }
}
