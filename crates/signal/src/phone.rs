//! A chat's mute, archive, pin and unread mark, and who is let in or
//! blocked: the same on every device of the account, through what they
//! share (`vault`).
//!
//! It is read when the account connects and when another device says that
//! something changed. A change made here is written to the one record it is
//! about, and only its own field; then the other devices are told to look.

use std::collections::{BTreeMap, BTreeSet};

use base64::Engine;
use crm_chat_account_kit::folders::Folder;
use crm_chat_account_kit::model::Chat;
use crm_chat_account_kit::Hub;
use crm_chat_network::{Error, Result};
use presage::libsignal_service::content::{Content, ContentBody};
use presage::libsignal_service::master_key::StorageServiceKey;
use presage::libsignal_service::prelude::{ProfileKey, ProtobufMessage, Uuid};
use presage::libsignal_service::proto::account_record::{
    pinned_conversation::{Contact as PinnedContact, Identifier as PinnedId},
    PinnedConversation,
};
use presage::libsignal_service::proto::{
    manifest_record::identifier::Type, storage_record::Record, sync_message, StorageRecord,
    SyncMessage,
};
use presage::libsignal_service::protocol::{Aci, ServiceId};
use presage::store::{ContentsStore, StateStore, Thread};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::client::Worker;
use crate::convert::{chat_id, hex};
use crate::folders;
use crate::numbers;
use crate::own_username;
use crate::rules;
use crate::vault::{Manifest, Vault, Write};
use crate::wire;

const BASE64URL: base64::engine::GeneralPurpose = base64::engine::general_purpose::URL_SAFE_NO_PAD;

/// With a number: what was read before folders, notes and phone
/// book names were is read anew.
const KEPT: &str = "phone/3";
/// The chats whose mute ends: chat, and when (milliseconds).
const MUTED: &str = "muted";
/// The account's own record among the others.
pub const ACCOUNT: &str = "account";
/// Signal pins this many chats at most.
const PINNED: usize = 4;
/// How often a change is made anew when another device's came first.
const TRIES: usize = 3;
/// How many profile keys that may be the new one are kept.
const OFFERED: usize = 3;

/// A chat as the devices share it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shared {
    pub archived: bool,
    pub unread: bool,
    /// Until when (milliseconds); 0: not muted.
    pub muted: i64,
    pub blocked: bool,
    /// The person has let them in: they are no stranger.
    pub accepted: bool,
    pub pinned: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Known {
    /// The version of the list that was read last.
    version: Option<u64>,
    /// The records' ids in hexadecimal, by chat; and the account's.
    ids: BTreeMap<String, String>,
    chats: BTreeMap<String, Shared>,
    /// A muted chat stays archived when something new is said there.
    keep_archived: bool,
    /// The account's username, and its link.
    #[serde(default)]
    username: String,
    #[serde(default)]
    link: String,
    /// This account's notes on people and names for them, by chat.
    pub notes: BTreeMap<String, String>,
    nicknames: BTreeMap<String, String>,
    /// The names the account's phone book has for people, by chat.
    systems: BTreeMap<String, String>,
    /// With their places.
    pub folders: Vec<(u32, Folder)>,
    /// The groups made on this device: they never ask to be let in, also
    /// while the phone does not share them yet, or not as accepted.
    made: BTreeSet<String>,
    /// What was changed in chats the phone does not share yet: here already,
    /// and written once their record is there.
    waiting: Vec<(String, Change)>,
    /// The account's profile key was looked at with the rest. Older builds
    /// did not, and what they read is read once more.
    key_read: bool,
    /// Other profile keys the account's devices named, in hexadecimal: one
    /// is taken over once Signal has the profile under it.
    offered: Vec<String>,
}

impl Known {
    /// Keeps the changes that wait in `old`, over what the records say.
    fn keep_waiting(&mut self, old: &Known) {
        self.waiting.clone_from(&old.waiting);
        for (chat, change) in &self.waiting {
            self.chats.entry(chat.clone()).or_default().change(*change);
        }
    }

    /// No longer waits: something newer of the kind was decided.
    fn forget_waiting(&mut self, chat: &str, change: Change) {
        self.waiting
            .retain(|(of, waits)| of != chat || !waits.same_kind(change));
    }

    /// Whether the phone shares its list, and this chat is not in it yet.
    fn lacks(&self, chat: &str) -> bool {
        self.version.is_some() && !self.ids.contains_key(chat)
    }

    /// Notes a key as one to try; whether it was not noted yet.
    fn offer(&mut self, key: &str) -> bool {
        if self.offered.iter().any(|one| one == key) {
            return false;
        }
        self.offered.push(key.to_owned());
        let old = self.offered.len().saturating_sub(OFFERED);
        self.offered.drain(..old);
        true
    }

    /// Lets in the groups made on this device, as `old` had them.
    fn keep_made(&mut self, old: &Known) {
        self.made.clone_from(&old.made);
        for chat in &self.made {
            self.chats.entry(chat.clone()).or_default().accepted = true;
        }
    }
}

/// A record as it is to be, from its place among those asked for and what
/// it is now.
type Make<'a> = dyn Fn(usize, Option<&[u8]>) -> Result<Vec<u8>> + 'a;

pub fn known(hub: &Hub) -> Known {
    hub.kept(KEPT)
        .and_then(|kept| serde_json::from_str(&kept).ok())
        .unwrap_or_default()
}

pub fn keep(hub: &Hub, known: &Known) -> Result<()> {
    hub.keep(KEPT, &json!(known).to_string())?;
    own_username::know_reach(hub)
}

/// What a chat is to this account, once the phone has shared anything.
pub fn shared(hub: &Hub, chat: &str) -> Option<Shared> {
    let mut known = known(hub);
    known.version?;
    Some(known.chats.remove(chat).unwrap_or_default())
}

/// This account's note on the other side of a chat.
pub fn note(hub: &Hub, chat: &str) -> String {
    known(hub).notes.remove(chat).unwrap_or_default()
}

/// The notes that are others in `new`, by chat; "" for one that is gone.
fn renoted<'a>(old: &'a Known, new: &'a Known) -> Vec<(&'a str, &'a str)> {
    let changed = new
        .notes
        .iter()
        .filter(|(chat, text)| old.notes.get(*chat) != Some(text))
        .map(|(chat, text)| (chat.as_str(), text.as_str()));
    let gone = old
        .notes
        .keys()
        .filter(|chat| !new.notes.contains_key(*chat))
        .map(|chat| (chat.as_str(), ""));
    changed.chain(gone).collect()
}

/// The names this account gave people, by chat: the ones given in Signal, and
/// under them those of the phone book.
pub fn names(hub: &Hub) -> BTreeMap<String, String> {
    let known = known(hub);
    let mut names = known.systems;
    names.extend(known.nicknames);
    names
}

/// The account's username and the link to it, as the phone shared them.
pub fn username(hub: &Hub) -> (String, String) {
    let known = known(hub);
    (known.username, known.link)
}

/// Keeps the username this device wrote to what the devices share.
pub fn note_username(hub: &Hub, username: &str, link: &str) -> Result<()> {
    let mut known = known(hub);
    username.clone_into(&mut known.username);
    link.clone_into(&mut known.link);
    keep(hub, &known)
}

/// Whether the phone shares the account's own record.
pub fn shares_account(hub: &Hub) -> bool {
    known(hub).ids.contains_key(ACCOUNT)
}

/// The link to a username, from its key and its place at Signal.
pub fn link_to(key: &[u8], place: &[u8]) -> String {
    let both = [key, place].concat();
    format!("https://signal.me/#eu/{}", BASE64URL.encode(both))
}

impl Shared {
    pub fn put(&self, row: &mut Chat, now: i64) {
        row.archived = self.archived;
        row.marked_unread = self.unread;
        row.muted = self.muted > now;
        row.pinned = self.pinned;
        row.request = invited(row) || (row.request && self.stranger());
    }

    fn change(&mut self, change: Change) {
        match change {
            Change::Archived(on) => self.archived = on,
            Change::Unread(on) => self.unread = on,
            Change::Muted(until) => self.muted = until,
            Change::Blocked(on) => self.blocked = on,
            Change::Accepted => (self.accepted, self.blocked) = (true, false),
            Change::Pinned(on) => self.pinned = on,
        }
    }

    pub fn stranger(&self) -> bool {
        !self.accepted && !self.blocked
    }
}

/// Whether the group asks this account in (`Worker::people` says so).
pub fn invited(row: &Chat) -> bool {
    row.extra.get("invited").is_some()
}

fn not_shared() -> Error {
    Error::new("Your phone has not shared this chat yet. Try again later")
}

/// A change to what the devices share of a chat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Change {
    Archived(bool),
    Unread(bool),
    Muted(i64),
    Blocked(bool),
    Accepted,
    Pinned(bool),
}

impl Change {
    /// Whether it can wait for the phone to share the chat. An answer to a
    /// person always waits until it is written, see [`Worker::decided`].
    fn waits(self) -> bool {
        matches!(self, Self::Archived(_) | Self::Unread(_) | Self::Muted(_))
    }

    /// An answer to whether somebody may write.
    fn decides(self) -> bool {
        matches!(self, Self::Accepted | Self::Blocked(_))
    }

    /// Letting in and blocking undo each other, so the newer counts alone.
    fn same_kind(self, other: Self) -> bool {
        (self.decides() && other.decides())
            || std::mem::discriminant(&self) == std::mem::discriminant(&other)
    }
}

/// The fields of a kind of record, by their numbers.
struct Numbers {
    /// In the record around it.
    kind: u32,
    archived: u32,
    unread: u32,
    muted: Option<u32>,
    blocked: Option<u32>,
    accepted: Option<u32>,
}

const CONTACT: Numbers = Numbers {
    kind: 1,
    archived: 11,
    unread: 12,
    muted: Some(13),
    blocked: Some(9),
    accepted: Some(10),
};
const GROUP: Numbers = Numbers {
    kind: 3,
    archived: 4,
    unread: 5,
    muted: Some(6),
    blocked: Some(2),
    accepted: Some(3),
};
/// Note to Self, which is part of the account's record.
const OWN: Numbers = Numbers {
    kind: 4,
    archived: 5,
    unread: 10,
    muted: None,
    blocked: None,
    accepted: None,
};
/// The pinned chats in the account's record.
const PINS: u32 = 14;

fn pin_of(thread: &Thread) -> PinnedConversation {
    PinnedConversation {
        identifier: Some(match thread {
            Thread::Contact(id) => PinnedId::Contact(PinnedContact {
                service_id: id.service_id_string(),
                service_id_binary: id.service_id_binary(),
                ..Default::default()
            }),
            Thread::Group(key) => PinnedId::GroupMasterKey(key.to_vec()),
        }),
    }
}

fn pinned_chat(pin: &PinnedConversation) -> Option<String> {
    let thread = match pin.identifier.as_ref()? {
        PinnedId::Contact(person) => Thread::Contact(
            ServiceId::parse_from_service_id_binary(&person.service_id_binary)
                .or_else(|| ServiceId::parse_from_service_id_string(&person.service_id))?,
        ),
        PinnedId::GroupMasterKey(key) => Thread::Group(key.as_slice().try_into().ok()?),
        _ => return None,
    };
    Some(chat_id(&thread))
}

/// A record with `change` made to it, in its bytes.
fn changed(record: &[u8], thread: &Thread, change: Change) -> Result<Vec<u8>> {
    let unreadable = || Error::new("What your phone shares cannot be read");
    let numbers = [CONTACT, GROUP, OWN]
        .into_iter()
        .find(|numbers| wire::values(record, numbers.kind).is_some_and(|all| !all.is_empty()));
    let numbers = numbers.ok_or_else(unreadable)?;
    let inner = wire::values(record, numbers.kind).ok_or_else(unreadable)?[0];
    let set = |number: Option<u32>, value: u64| {
        let number = number.ok_or_else(|| Error::new("Signal has no such setting here"))?;
        wire::set_number(inner, number, value).ok_or_else(unreadable)
    };
    let new = match change {
        Change::Archived(on) => set(Some(numbers.archived), on.into())?,
        Change::Unread(on) => set(Some(numbers.unread), on.into())?,
        Change::Muted(until) => set(numbers.muted, u64::try_from(until).unwrap_or(0))?,
        Change::Blocked(on) => set(numbers.blocked, on.into())?,
        Change::Accepted => {
            let new = set(numbers.accepted, 1)?;
            let blocked = numbers.blocked.ok_or_else(unreadable)?;
            wire::set_number(&new, blocked, 0).ok_or_else(unreadable)?
        }
        Change::Pinned(on) => {
            let chat = chat_id(thread);
            let this = |pin: &[u8]| {
                let pin = PinnedConversation::decode(pin).ok();
                pin.as_ref().and_then(pinned_chat).as_deref() == Some(chat.as_str())
            };
            let pins = wire::values(inner, PINS).ok_or_else(unreadable)?;
            let others = pins.iter().filter(|pin| !this(pin)).count();
            if on && others >= PINNED {
                return Err(Error::new("Signal pins four chats at most"));
            }
            if on && others < pins.len() {
                return Ok(record.to_vec());
            }
            let pin = on.then(|| pin_of(thread).encode_to_vec());
            wire::change_list(inner, PINS, this, pin.as_deref()).ok_or_else(unreadable)?
        }
    };
    wire::set_value(record, numbers.kind, &new).ok_or_else(unreadable)
}

/// The records in the order of the list, with one for each person, group and
/// folder. A list may hold two of one: the phone keeps one of them the next
/// time it writes. The later one counts, as what is written here goes to the
/// end, and is so read again and not the other.
fn one_of_each(ids: &[Vec<u8>], mut records: Vec<(Vec<u8>, Vec<u8>)>) -> Vec<(Vec<u8>, Vec<u8>)> {
    let all = records.len();
    let mut seen = BTreeSet::new();
    records.sort_by_key(|(id, _)| std::cmp::Reverse(ids.iter().position(|one| one == id)));
    records.retain(|(_, bytes)| rules::whose(bytes).is_none_or(|whose| seen.insert(whose)));
    records.reverse();
    if records.len() < all {
        let more = all - records.len();
        tracing::info!("the shared list has {more} records of what has one already");
    }
    records
}

/// What the records say, by chat, for the account `me`.
fn understood(me: Uuid, records: &[(Vec<u8>, Vec<u8>)]) -> Known {
    let mut known = Known::default();
    let mut pins = Vec::new();
    let own = chat_id(&Thread::Contact(Aci::from(me).into()));
    let until = |time: u64| i64::try_from(time).unwrap_or(i64::MAX);
    for (id, bytes) in records {
        let Ok(StorageRecord {
            record: Some(record),
        }) = StorageRecord::decode(&**bytes)
        else {
            continue;
        };
        let (chat, shared) = match record {
            Record::Contact(one) => {
                let who = Uuid::from_slice(&one.aci_binary)
                    .ok()
                    .or_else(|| one.aci.parse().ok());
                let Some(who) = who.filter(|who| *who != me) else {
                    continue;
                };
                let shared = Shared {
                    archived: one.archived,
                    unread: one.marked_unread,
                    muted: until(one.muted_until_timestamp),
                    blocked: one.blocked,
                    accepted: one.whitelisted,
                    pinned: false,
                };
                let chat = chat_id(&Thread::Contact(Aci::from(who).into()));
                if !one.note.is_empty() {
                    known.notes.insert(chat.clone(), one.note.clone());
                }
                let nickname = one.nickname.as_ref().map_or_else(String::new, |name| {
                    format!("{} {}", name.given, name.family).trim().to_owned()
                });
                if !nickname.is_empty() {
                    known.nicknames.insert(chat.clone(), nickname);
                }
                let system = format!("{} {}", one.system_given_name, one.system_family_name);
                if !system.trim().is_empty() {
                    known.systems.insert(chat.clone(), system.trim().to_owned());
                }
                (chat, shared)
            }
            Record::ChatFolder(one) => {
                if let Some((place, folder)) = folders::read(&one) {
                    let name = folders::record_name(&folder.key);
                    known.ids.insert(name, hex(id));
                    known.folders.push((place, folder));
                }
                continue;
            }
            Record::GroupV2(one) => {
                let Ok(key) = one.master_key.as_slice().try_into() else {
                    continue;
                };
                let shared = Shared {
                    archived: one.archived,
                    unread: one.marked_unread,
                    muted: until(one.muted_until_timestamp),
                    blocked: one.blocked,
                    accepted: one.whitelisted,
                    pinned: false,
                };
                (chat_id(&Thread::Group(key)), shared)
            }
            Record::Account(one) => {
                pins.extend(one.pinned_conversations.iter().filter_map(pinned_chat));
                known.keep_archived = one.keep_muted_chats_archived;
                known.ids.insert(ACCOUNT.to_owned(), hex(id));
                known.username.clone_from(&one.username);
                known.link = one
                    .username_link
                    .as_ref()
                    .map_or_else(String::new, |link| link_to(&link.entropy, &link.server_id));
                let shared = Shared {
                    archived: one.note_to_self_archived,
                    unread: one.note_to_self_marked_unread,
                    accepted: true,
                    ..Shared::default()
                };
                (own.clone(), shared)
            }
            _ => continue,
        };
        known.ids.entry(chat.clone()).or_insert_with(|| hex(id));
        known.chats.insert(chat, shared);
    }
    known.folders.sort_by_key(|(place, _)| *place);
    for chat in pins {
        // One that no record is of is nobody this account let in.
        known.chats.entry(chat).or_default().pinned = true;
    }
    known
}

/// The account's own profile key, as the records have it.
pub fn profile_key(records: &[(Vec<u8>, Vec<u8>)]) -> Option<[u8; 32]> {
    records.iter().find_map(
        |(_, bytes)| match StorageRecord::decode(&**bytes).ok()?.record? {
            Record::Account(one) => one.profile_key.as_slice().try_into().ok(),
            _ => None,
        },
    )
}

/// The profile key in a message another device of this account sent.
fn sent_key(content: &Content) -> Option<[u8; 32]> {
    let ContentBody::SynchronizeMessage(sync) = &content.body else {
        return None;
    };
    let Some(sync_message::Content::Sent(sent)) = &sync.content else {
        return None;
    };
    let edited = || sent.edit_message.as_ref()?.data_message.as_ref();
    let data = sent.message.as_ref().or_else(edited)?;
    data.profile_key.as_deref()?.try_into().ok()
}

/// The people and groups the records have as blocked.
fn blocked(records: &[(Vec<u8>, Vec<u8>)]) -> Vec<Thread> {
    let read = records.iter().filter_map(|(_, bytes)| {
        match StorageRecord::decode(&**bytes).ok()?.record? {
            Record::Contact(one) if one.blocked => {
                let who = Uuid::from_slice(&one.aci_binary).ok();
                let who = who.or_else(|| one.aci.parse().ok())?;
                Some(Thread::Contact(Aci::from(who).into()))
            }
            Record::GroupV2(one) if one.blocked => {
                Some(Thread::Group(one.master_key.try_into().ok()?))
            }
            _ => None,
        }
    });
    read.collect()
}

pub fn unhex(text: &str) -> Vec<u8> {
    text.as_bytes()
        .chunks(2)
        .filter_map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok())
        .collect()
}

fn mutes(hub: &Hub) -> Vec<(String, i64)> {
    hub.kept(MUTED)
        .and_then(|kept| serde_json::from_str(&kept).ok())
        .unwrap_or_default()
}

/// The chats whose mute has ended by `now` (milliseconds).
pub fn sweep(hub: &Hub, now: i64) -> Result<()> {
    let muted = mutes(hub);
    let (over, left): (Vec<_>, Vec<_>) = muted.into_iter().partition(|(_, until)| *until <= now);
    if over.is_empty() {
        return Ok(());
    }
    for (chat, _) in over {
        if hub.find_chat(&chat)?.is_some() {
            hub.chat(&chat, |row| row.muted = false)?;
        }
    }
    hub.keep(MUTED, &json!(left).to_string())
}

impl Worker {
    pub(crate) async fn vault(&self) -> Result<Vault> {
        let key = self.store.fetch_master_key().await;
        let key = key.map_err(|error| Error::new(error.to_string()))?;
        let key = key.ok_or_else(|| Error::new("Your phone has not shared its settings yet"))?;
        let key = StorageServiceKey::from_master_key(&key);
        Vault::open(self.service().await?, key.inner).await
    }

    /// Reads what the devices share, if it changed.
    pub(crate) async fn look(&self) -> Result<()> {
        let _one = self.sharing.lock().await;
        let vault = self.vault().await?;
        let known = known(&self.hub);
        let version = known.version.filter(|_| known.key_read);
        match vault.manifest(version).await? {
            Some(manifest) => self.take_shared(&vault, &manifest).await.map(drop),
            None => Ok(()),
        }
    }

    async fn take_shared(&self, vault: &Vault, manifest: &Manifest) -> Result<Known> {
        let wanted = [
            Type::Contact,
            Type::Groupv2,
            Type::Account,
            Type::ChatFolder,
        ];
        let ids: Vec<Vec<u8>> = manifest
            .read
            .identifiers
            .iter()
            .filter(|id| wanted.contains(&id.r#type()))
            .map(|id| id.raw.clone())
            .collect();
        let records = one_of_each(&ids, vault.records(manifest, &ids).await?);
        let mut new = understood(self.me, &records);
        new.version = Some(manifest.read.version);
        let shared = profile_key(&records);
        let own = self.own_key().await?.get_bytes();
        let old = known(&self.hub);
        new.keep_made(&old);
        // As Signal has it, before what still waits here is put over it.
        let count = new.chats.len();
        let now = chrono::Utc::now().timestamp_millis();
        let muted = new.chats.values().filter(|chat| chat.muted > now).count();
        let waits = old.waiting.len();
        tracing::info!("the devices share {count} chats, {muted} muted; {waits} changes wait");
        new.keep_waiting(&old);
        new.offered.clone_from(&old.offered);
        new.key_read = true;
        match shared {
            None => tracing::info!("the phone shares no profile key"),
            Some(key) if key == own => tracing::info!("the shared profile key is the same"),
            Some(key) => {
                tracing::info!("the shared profile key is another one");
                if new.offer(&hex(&key)) {
                    self.look_again();
                }
            }
        }
        let named = old.nicknames != new.nicknames || old.systems != new.systems;
        keep(&self.hub, &new)?;
        // A person is known by their chat's id.
        for (user, text) in renoted(&old, &new) {
            self.hub.note_changed(user, text);
        }
        let folders = new.folders.iter().map(|(_, folder)| folder.clone());
        self.hub.set_folders(folders.collect())?;
        if named {
            self.people().await?;
        }
        self.block_shared(&records, &new.waiting).await?;
        let ends: Vec<(&String, i64)> = new
            .chats
            .iter()
            .filter(|(_, chat)| chat.muted > now && chat.muted < i64::MAX)
            .map(|(chat, shared)| (chat, shared.muted))
            .collect();
        self.hub.keep(MUTED, &json!(ends).to_string())?;
        for (chat, shared) in &new.chats {
            if self.hub.find_chat(chat)?.is_some() {
                // They wrote before this was known, and nobody answered.
                let unasked = shared.stranger() && self.only_heard(chat)?;
                self.hub.chat(chat, |row| {
                    row.request |= unasked && !row.quiet;
                    shared.put(row, now);
                })?;
            }
        }
        Ok(new)
    }

    /// Notes the profile key in a message another device of this account sent,
    /// where it is not the one here: the phone shares its list seldom while
    /// nobody opens it.
    pub(crate) async fn hear_key(&self, content: &Content) -> Result<()> {
        let Some(key) = sent_key(content) else {
            return Ok(());
        };
        if self.own_key().await?.get_bytes() == key {
            return Ok(());
        }
        let mut known = known(&self.hub);
        if known.offer(&hex(&key)) {
            tracing::info!("another device sends another profile key");
            keep(&self.hub, &known)?;
            self.look_again();
        }
        Ok(())
    }

    /// Takes over a profile key that was named, where Signal has the profile
    /// under it now: another device, or the list, may also be behind.
    pub(crate) async fn try_offered(&self) -> Result<()> {
        let me = Aci::from(self.me);
        for offered in known(&self.hub).offered.iter().rev() {
            let Ok(key) = <[u8; 32]>::try_from(unhex(offered)) else {
                continue;
            };
            let current = self.credential(me, ProfileKey::create(key)).await?;
            if current.is_some() {
                return self.adopt_key(key).await;
            }
            tracing::info!("a profile key that was named is not the current one");
        }
        Ok(())
    }

    /// Makes this the account's profile key. With an old one nobody is given
    /// the profile, and no group takes the account in.
    async fn adopt_key(&self, key: [u8; 32]) -> Result<()> {
        let failed = |error: crate::store::Error| Error::new(error.to_string());
        if self.store.take_own_key(key).map_err(failed)? {
            tracing::info!("the account has a new profile key");
            self.rekeyed();
            let mut store = self.store.clone();
            let kept = store.upsert_profile_key(&self.me, ProfileKey::create(key));
            kept.await.map_err(failed)?;
        }
        let mut known = known(&self.hub);
        known.offered.clear();
        keep(&self.hub, &known)
    }

    /// Changes what the devices share of a chat, on all of them.
    pub(crate) async fn share(&self, chat: &str, change: Change) -> Result<()> {
        numbers::only_known(chat)?;
        let thread = self.thread(chat)?;
        let of = match change {
            Change::Pinned(_) => ACCOUNT,
            _ => chat,
        };
        let mut before = known(&self.hub);
        before.forget_waiting(chat, change);
        keep(&self.hub, &before)?;
        let written = self
            .rewrite(of, &|record| changed(record, &thread, change))
            .await;
        if let Err(error) = written {
            // A new chat, whose record the phone makes in its own time.
            let mut known = known(&self.hub);
            if !(change.waits() && known.lacks(of)) {
                return Err(error);
            }
            known.waiting.push((chat.to_owned(), change));
            keep(&self.hub, &known)?;
        }
        self.note(chat, change)
    }

    /// Keeps an answer to a person here, and until it is in the shared list:
    /// a list read before that does not take it back, and neither a lost
    /// connection nor a restart loses it. `write_waiting` writes it.
    pub(crate) fn decided(&self, chat: &str, change: Change) -> Result<()> {
        let mut known = known(&self.hub);
        known.forget_waiting(chat, change);
        known.waiting.push((chat.to_owned(), change));
        keep(&self.hub, &known)?;
        self.note(chat, change)
    }

    /// No answer given here waits any more: another came after it.
    pub(crate) fn undecided(&self, chat: &str) -> Result<()> {
        let mut known = known(&self.hub);
        known.forget_waiting(chat, Change::Accepted);
        keep(&self.hub, &known)
    }

    /// The live tests read the whole list again at each start: what a chat shows
    /// then is what Signal has, not what this device remembers of its writing.
    #[cfg(feature = "testing")]
    pub(crate) fn read_all_again(&self) -> Result<()> {
        let mut known = known(&self.hub);
        known.version = None;
        keep(&self.hub, &known)
    }

    /// Writes the changes that waited. One for a group that was left, or a chat
    /// deleted here, is given up: its record may never come, and would be of
    /// no use. A group that was blocked stays so when it is left.
    pub(crate) async fn write_waiting(&self) -> Result<()> {
        let mut now = known(&self.hub);
        let all = now.waiting.len();
        let mut here = Vec::new();
        for (chat, change) in std::mem::take(&mut now.waiting) {
            let row = self.hub.find_chat(&chat)?;
            if row.is_some_and(|row| !row.left || change.decides()) {
                here.push((chat, change));
            }
        }
        now.waiting = here;
        if now.waiting.len() < all {
            keep(&self.hub, &now)?;
        }
        let mut done = Ok(());
        for (chat, change) in now.waiting.iter().filter(|(chat, _)| !now.lacks(chat)) {
            // Deleted during an earlier write: given up the next time.
            let Ok(thread) = self.thread(chat) else {
                continue;
            };
            let waits = || {
                let waiting = known(&self.hub).waiting;
                waiting.iter().any(|(of, one)| of == chat && one == change)
            };
            let written = self
                .rewrite(chat, &|record| {
                    // Something newer may have been decided meanwhile.
                    if waits() {
                        changed(record, &thread, *change)
                    } else {
                        Ok(record.to_vec())
                    }
                })
                .await;
            if written.is_err() {
                // The others are written all the same, and this one later.
                done = done.and(written);
                continue;
            }
            if waits() {
                let mut known = known(&self.hub);
                known.forget_waiting(chat, *change);
                keep(&self.hub, &known)?;
            }
        }
        done
    }

    /// Changes one of the shared records, as `make` does with its bytes, and
    /// tells the other devices. `of` is the chat it is about, or
    /// [`ACCOUNT`].
    pub(crate) async fn rewrite(
        &self,
        of: &str,
        make: &dyn Fn(&[u8]) -> Result<Vec<u8>>,
    ) -> Result<()> {
        self.rewrite_all(&[of.to_owned()], &|_, old| {
            make(old.ok_or_else(not_shared)?)
        })
        .await
    }

    /// The same for several records in one write; `make` is told which it
    /// is, and gets nothing where there is none: what it makes then is a new
    /// record, and that can only be a folder's.
    pub(crate) async fn rewrite_all(&self, of: &[String], make: &Make<'_>) -> Result<()> {
        let _one = self.sharing.lock().await;
        let vault = self.vault().await?;
        let device = self.device().await;
        let own = self.own_ids().await?;
        for _ in 0..TRIES {
            let manifest = vault.manifest(None).await?.ok_or_else(not_shared)?;
            let mut known = known(&self.hub);
            if known.version != Some(manifest.read.version) {
                known = self.take_shared(&vault, &manifest).await?;
            }
            let ids: Vec<Vec<u8>> = of
                .iter()
                .filter_map(|of| known.ids.get(of))
                .map(|id| unhex(id))
                .collect();
            let records = vault.records(&manifest, &ids).await?;
            let mut changes = Vec::new();
            for (at, of) in of.iter().enumerate() {
                let old = match known.ids.get(of).map(|id| unhex(id)) {
                    None => None,
                    Some(id) => {
                        let mut read = records.iter();
                        Some(read.find(|(read, _)| *read == id).ok_or_else(not_shared)?)
                    }
                };
                let new = make(at, old.map(|(_, bytes)| bytes.as_slice()))?;
                if old.is_none_or(|(_, bytes)| *bytes != new) {
                    let entries = &manifest.read.identifiers;
                    let entry = old.and_then(|(id, _)| entries.iter().find(|one| one.raw == *id));
                    let kind = entry.map_or(folders::KIND.cast_signed(), |one| one.r#type);
                    let before = old.map(|(_, bytes)| rules::of_record(kind, bytes, &own));
                    let after = rules::of_record(kind, &new, &own);
                    let broken = rules::newly(&before.unwrap_or_default(), &after);
                    if !broken.is_empty() {
                        tracing::warn!("a shared record was not written: {broken:?}");
                        return Err(Error::new("Signal would not take this change"));
                    }
                    changes.push((of, Write::new(old.map(|(id, _)| id.clone()), new)));
                }
            }
            if changes.is_empty() {
                return Ok(());
            }
            let (names, changes): (Vec<_>, Vec<_>) = changes.into_iter().unzip();
            let Some(version) = vault.write(&manifest, &changes, device).await? else {
                continue;
            };
            // Read again: a change may have been noted during the write.
            let mut known = self::known(&self.hub);
            for (name, change) in names.into_iter().zip(&changes) {
                let new = hex(&change.id);
                if let Some(old) = change.old.as_deref().map(hex) {
                    for known in known.ids.values_mut().filter(|known| **known == old) {
                        known.clone_from(&new);
                    }
                } else {
                    known.ids.insert(name.clone(), new);
                }
            }
            known.version = Some(version);
            keep(&self.hub, &known)?;
            let look = sync_message::FetchLatest {
                r#type: Some(sync_message::fetch_latest::Type::StorageManifest.into()),
            };
            return self
                .sync(SyncMessage {
                    content: Some(sync_message::Content::FetchLatest(look)),
                    ..SyncMessage::with_padding(&mut rand::rng())
                })
                .await;
        }
        Err(Error::new(
            "Another device was changing the same. Try again",
        ))
    }

    /// Keeps a change here, where the chat's row shows it.
    pub(crate) fn note(&self, chat: &str, change: Change) -> Result<()> {
        let mut known = known(&self.hub);
        let shared = known.chats.entry(chat.to_owned()).or_default();
        shared.change(change);
        let shared = shared.clone();
        keep(&self.hub, &known)?;
        if known.version.is_none() {
            return Ok(());
        }
        let now = chrono::Utc::now().timestamp_millis();
        if let Change::Muted(until) = change {
            let mut ends = mutes(&self.hub);
            ends.retain(|(muted, _)| muted != chat);
            if until > now && until < i64::MAX {
                ends.push((chat.to_owned(), until));
            }
            self.hub.keep(MUTED, &json!(ends).to_string())?;
        }
        self.hub.chat(chat, |row| shared.put(row, now))
    }

    /// Whom presage drops messages from: those the devices share as blocked,
    /// but for what was answered here and is not written yet.
    async fn block_shared(
        &self,
        records: &[(Vec<u8>, Vec<u8>)],
        waiting: &[(String, Change)],
    ) -> Result<()> {
        let failed = |error: crate::store::Error| Error::new(error.to_string());
        let mut wanted = blocked(records);
        for (chat, change) in waiting.iter().filter(|(_, change)| change.decides()) {
            let Ok(thread) = self.thread(chat) else {
                continue;
            };
            wanted.retain(|one| *one != thread);
            if *change == Change::Blocked(true) {
                wanted.push(thread);
            }
        }
        let mut store = self.store.clone();
        let now = store.blocked().await.map_err(failed)?;
        for thread in now.iter().filter(|thread| !wanted.contains(thread)) {
            store.set_blocked(thread, false).await.map_err(failed)?;
        }
        for thread in wanted.iter().filter(|thread| !now.contains(thread)) {
            store.set_blocked(thread, true).await.map_err(failed)?;
        }
        Ok(())
    }

    /// Notes a group this device just made.
    pub(crate) async fn made(&self, chat: &str) -> Result<()> {
        let _one = self.sharing.lock().await;
        let mut known = known(&self.hub);
        let old = Known {
            made: known
                .made
                .iter()
                .cloned()
                .chain([chat.to_owned()])
                .collect(),
            ..Known::default()
        };
        known.keep_made(&old);
        keep(&self.hub, &known)
    }

    /// Something new was said in a chat: it comes out of the archive, as on
    /// the phone, and a stranger's waits to be let in.
    pub(crate) fn said(&self, chat: &str, outgoing: bool) -> Result<()> {
        let Some(row) = self.hub.find_chat(chat)? else {
            return Ok(());
        };
        let known = known(&self.hub);
        let out = row.archived && !outgoing && !(row.muted && known.keep_archived);
        // Until the phone has shared its list, nobody is called a stranger;
        // nor is one this account wrote to.
        let shared = known.chats.get(chat);
        let stranger = shared.map_or(row.request || self.new_here(chat)?, Shared::stranger);
        let asks = invited(&row)
            || (known.version.is_some() && !outgoing && stranger && chat != self.hub.me());
        if out || asks != row.request {
            self.hub.chat(chat, |row| {
                row.archived &= !out;
                row.request = asks;
            })?;
        }
        Ok(())
    }

    /// Whether a chat has messages, and none of this account's.
    fn only_heard(&self, chat: &str) -> Result<bool> {
        let rows = self.hub.newest(chat, usize::MAX)?;
        let said = rows.iter().filter(|row| row.service.is_none());
        Ok(said.clone().count() > 0 && said.clone().all(|row| !row.outgoing))
    }

    /// Whether nothing was said in a chat before its newest message.
    fn new_here(&self, chat: &str) -> Result<bool> {
        Ok(self.hub.newest(chat, 2)?.len() < 2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use presage::libsignal_service::proto::{
        contact_record, AccountRecord, ContactRecord, DataMessage, GroupV2Record,
    };

    const ME: Uuid = Uuid::from_u128(1);
    const ANN: Uuid = Uuid::from_u128(2);

    fn person(who: Uuid) -> Thread {
        Thread::Contact(Aci::from(who).into())
    }

    fn bytes(record: Record) -> Vec<u8> {
        StorageRecord {
            record: Some(record),
        }
        .encode_to_vec()
    }

    #[test]
    fn a_chat_is_read_as_the_phone_shares_it_and_changed_alone() {
        let group = Thread::Group([7; 32]);
        let mut records = vec![
            (
                vec![1; 16],
                bytes(Record::Contact(ContactRecord {
                    aci_binary: ANN.as_bytes().to_vec(),
                    whitelisted: true,
                    archived: true,
                    note: "from school".into(),
                    system_given_name: "Ann".into(),
                    system_family_name: "Lee".into(),
                    nickname: Some(contact_record::Name {
                        given: "Annie".into(),
                        family: String::new(),
                    }),
                    ..Default::default()
                })),
            ),
            (
                vec![2; 16],
                bytes(Record::GroupV2(GroupV2Record {
                    master_key: vec![7; 32],
                    muted_until_timestamp: u64::MAX,
                    ..Default::default()
                })),
            ),
            (
                vec![3; 16],
                bytes(Record::Account(AccountRecord {
                    given_name: "Me".into(),
                    note_to_self_marked_unread: true,
                    pinned_conversations: vec![pin_of(&group)],
                    ..Default::default()
                })),
            ),
        ];
        let known = understood(ME, &records);
        let ann = &known.chats[&chat_id(&person(ANN))];
        assert!(ann.archived && !ann.stranger() && !ann.pinned);
        let there = &known.chats[&chat_id(&group)];
        assert!(there.pinned && there.stranger() && there.muted == i64::MAX);
        assert!(known.chats[&chat_id(&person(ME))].unread);
        assert_eq!(known.notes[&chat_id(&person(ANN))], "from school");
        assert_eq!(known.nicknames[&chat_id(&person(ANN))], "Annie");
        assert_eq!(known.systems[&chat_id(&person(ANN))], "Ann Lee");
        let (ann, none) = (chat_id(&person(ANN)), Known::default());
        assert_eq!(renoted(&none, &known), [(&*ann, "from school")]);
        assert_eq!(renoted(&known, &none), [(&*ann, "")]);
        assert!(renoted(&known, &known).is_empty());
        assert_eq!(known.ids[ACCOUNT], hex(&[3; 16]));
        assert_eq!(unhex(&known.ids[ACCOUNT]), [3; 16]);

        let change = |record: &[u8], thread: &Thread, change| {
            changed(record, thread, change).expect("changed")
        };
        records[0].1 = change(&records[0].1, &person(ANN), Change::Archived(false));
        records[0].1 = change(&records[0].1, &person(ANN), Change::Muted(9));
        records[1].1 = change(&records[1].1, &group, Change::Accepted);
        records[2].1 = change(&records[2].1, &person(ANN), Change::Pinned(true));
        records[2].1 = change(&records[2].1, &group, Change::Pinned(false));
        // Pinned already: nothing to write.
        let again = change(&records[2].1, &person(ANN), Change::Pinned(true));
        assert_eq!(again, records[2].1);
        let known = understood(ME, &records);
        let ann = &known.chats[&chat_id(&person(ANN))];
        assert_eq!((ann.archived, ann.muted, ann.pinned), (false, 9, true));
        let there = &known.chats[&chat_id(&group)];
        assert!(!there.pinned && there.accepted);
        let Ok(StorageRecord {
            record: Some(Record::Contact(ann)),
        }) = StorageRecord::decode(&*records[0].1)
        else {
            panic!("no contact");
        };
        assert_eq!(ann.note, "from school");

        assert!(blocked(&records).is_empty());
        records[0].1 = change(&records[0].1, &person(ANN), Change::Blocked(true));
        records[1].1 = change(&records[1].1, &group, Change::Blocked(true));
        assert_eq!(blocked(&records), [person(ANN), group]);
        // Who is let in is blocked no more.
        records[0].1 = change(&records[0].1, &person(ANN), Change::Accepted);
        assert!(!understood(ME, &records).chats[&chat_id(&person(ANN))].blocked);
    }

    #[test]
    fn of_two_records_of_one_person_the_later_counts() {
        let ann = |archived: bool, blocked: bool| {
            bytes(Record::Contact(ContactRecord {
                aci_binary: vec![5; 16],
                archived,
                blocked,
                ..Default::default()
            }))
        };
        let id = |raw: u8| vec![raw; 16];
        let ids = [id(1), id(2), id(3)];
        let chat = chat_id(&person(Uuid::from_bytes([5; 16])));
        // The server answers in any order.
        let mut read = vec![
            (id(3), ann(true, false)),
            (id(2), bytes(Record::Account(AccountRecord::default()))),
            (id(1), ann(false, true)),
        ];
        for _ in 0..2 {
            let records = one_of_each(&ids, read.clone());
            let left: Vec<_> = records.iter().map(|(id, _)| id.clone()).collect();
            assert_eq!(left, [id(2), id(3)]);
            let known = understood(ME, &records);
            assert_eq!(known.ids[&chat], hex(&id(3)));
            assert!(known.chats[&chat].archived && !known.chats[&chat].blocked);
            assert!(blocked(&records).is_empty());
            read.reverse();
        }
    }

    #[tokio::test]
    async fn a_group_made_here_asks_nobody_when_another_writes_first() {
        let dir = std::env::temp_dir().join(format!("crm-signal-made-{}", std::process::id()));
        let hub = Hub::for_test("signal", &dir, &ME.to_string()).expect("a hub");
        let store = crate::store::SignalStore::in_memory();
        let worker = Worker::new(&dir, store, hub, ME);
        let shares = Known {
            version: Some(1),
            ..Known::default()
        };
        keep(&worker.hub, &shares).expect("kept");
        let (mine, other) = (Thread::Group([7; 32]), Thread::Group([8; 32]));
        let asks = |thread: &Thread| {
            let row = worker.hub.find_chat(&chat_id(thread));
            row.expect("read").expect("a row").request
        };
        for thread in [&mine, &other] {
            worker.open_chat(thread).expect("a row");
        }
        worker.made(&chat_id(&mine)).await.expect("noted");
        for thread in [&mine, &other] {
            let first = crm_chat_account_kit::model::Message {
                id: format!("1-{}", chat_id(thread)),
                chat: chat_id(thread),
                at: 1,
                sender: ANN.to_string(),
                text: "hello".into(),
                ..Default::default()
            };
            worker.hub.message(first, None).expect("kept");
            worker.said(&chat_id(thread), false).expect("told");
        }
        assert!(!asks(&mine));
        assert!(asks(&other), "a stranger's group");

        // The phone shares it, and not as accepted.
        let record = Record::GroupV2(GroupV2Record {
            master_key: vec![7; 32],
            ..Default::default()
        });
        let mut new = understood(ME, &[(vec![1; 16], bytes(record))]);
        assert!(new.chats[&chat_id(&mine)].stranger());
        new.keep_made(&known(&worker.hub));
        assert!(!new.chats[&chat_id(&mine)].stranger());
        std::fs::remove_dir_all(&dir).expect("removed");
    }

    #[test]
    fn a_change_in_a_chat_not_shared_yet_waits_for_its_record() {
        let mine = chat_id(&Thread::Group([7; 32]));
        let mut known = Known {
            version: Some(1),
            waiting: vec![(mine.clone(), Change::Muted(9))],
            ..Known::default()
        };
        assert!(known.lacks(&mine));
        let kept = serde_json::to_string(&known).expect("written");
        assert_eq!(
            serde_json::from_str::<Known>(&kept).expect("read").waiting,
            known.waiting
        );
        // The phone's record comes, without it.
        let record = Record::GroupV2(GroupV2Record {
            master_key: vec![7; 32],
            archived: true,
            ..Default::default()
        });
        let mut new = understood(ME, &[(vec![1; 16], bytes(record))]);
        new.version = Some(2);
        new.keep_waiting(&known);
        assert!(!new.lacks(&mine));
        let shared = &new.chats[&mine];
        assert_eq!((shared.muted, shared.archived), (9, true));

        known.forget_waiting(&mine, Change::Archived(true));
        assert_eq!(known.waiting.len(), 1, "of another kind");
        known.forget_waiting(&mine, Change::Muted(0));
        assert!(known.waiting.is_empty());
        assert!(!Known::default().lacks(&mine));
    }

    #[tokio::test]
    async fn an_answer_waits_until_the_shared_list_has_it() {
        let dir = std::env::temp_dir().join(format!("crm-signal-decided-{}", std::process::id()));
        let hub = Hub::for_test("signal", &dir, &ME.to_string()).expect("a hub");
        let store = crate::store::SignalStore::in_memory();
        let worker = Worker::new(&dir, store.clone(), hub.clone(), ME);
        let ann = person(ANN);
        let chat = chat_id(&ann);
        worker.open_chat(&ann).expect("a row");
        worker
            .hub
            .chat(&chat, |row| row.request = true)
            .expect("asks");
        // The list as the phone has it, without the answer.
        let record = |blocked| {
            let contact = ContactRecord {
                aci: ANN.to_string(),
                blocked,
                ..Default::default()
            };
            vec![(vec![1; 16], bytes(Record::Contact(contact)))]
        };
        let read = |records: &[(Vec<u8>, Vec<u8>)]| {
            let mut new = understood(ME, records);
            new.version = Some(1);
            new.keep_waiting(&known(&hub));
            keep(&hub, &new).expect("kept");
            new.chats[&chat].clone()
        };
        assert!(read(&record(false)).stranger());

        worker.decided(&chat, Change::Accepted).expect("let in");
        // Signal cannot be reached: nothing is lost by the attempt.
        assert!(worker.write_waiting().await.is_err());
        let waits = || known(&hub).waiting;
        assert_eq!(waits(), [(chat.clone(), Change::Accepted)]);
        // The app is started again, and reads the old list once more.
        let worker = Worker::new(&dir, store.clone(), hub.clone(), ME);
        assert!(read(&record(false)).accepted, "still let in");
        assert!(!hub.find_chat(&chat).expect("read").expect("a row").request);

        // Blocked instead: that alone waits, and the old list lets nobody by.
        worker
            .decided(&chat, Change::Blocked(true))
            .expect("blocked");
        assert_eq!(waits(), [(chat.clone(), Change::Blocked(true))]);
        assert!(read(&record(false)).blocked);
        let shut = async || {
            let kept = known(&hub).waiting;
            let shared = record(false);
            worker.block_shared(&shared, &kept).await.expect("done");
            store.is_blocked(&ann).await.expect("read")
        };
        assert!(shut().await);
        // Left meanwhile: a block is written all the same.
        hub.chat(&chat, |row| row.left = true).expect("left");
        assert!(worker.write_waiting().await.is_err());
        assert_eq!(waits().len(), 1);

        // Answered on the phone after that: what it shares counts.
        worker.undecided(&chat).expect("answered there");
        assert!(waits().is_empty());
        assert!(read(&record(false)).stranger());
        assert!(!shut().await);
        std::fs::remove_dir_all(&dir).expect("removed");
    }

    #[tokio::test]
    async fn a_change_waits_no_longer_for_a_group_that_was_left() {
        let dir = std::env::temp_dir().join(format!("crm-signal-waits-{}", std::process::id()));
        let hub = Hub::for_test("signal", &dir, &ME.to_string()).expect("a hub");
        let store = crate::store::SignalStore::in_memory();
        let worker = Worker::new(&dir, store, hub, ME);
        let groups = [7, 8, 9].map(|key| Thread::Group([key; 32]));
        let [stays, left, deleted] = groups.each_ref().map(chat_id);
        for thread in &groups[..2] {
            worker.open_chat(thread).expect("a row");
        }
        worker.hub.chat(&left, |row| row.left = true).expect("left");
        let mute = |chat: &String| (chat.clone(), Change::Muted(i64::MAX));
        let shares = Known {
            version: Some(1),
            waiting: [&stays, &left, &deleted].map(mute).to_vec(),
            ..Known::default()
        };
        keep(&worker.hub, &shares).expect("kept");
        // None has a record: nothing is asked of Signal.
        worker.write_waiting().await.expect("looked at");
        assert_eq!(known(&worker.hub).waiting, [mute(&stays)]);
        std::fs::remove_dir_all(&dir).expect("removed");
    }

    #[tokio::test]
    async fn a_new_profile_key_of_the_phone_is_taken_over() {
        let dir = std::env::temp_dir().join(format!("crm-signal-key-{}", std::process::id()));
        let hub = Hub::for_test("signal", &dir, &ME.to_string()).expect("a hub");
        let store = crate::store::SignalStore::registered(ME);
        let worker = Worker::new(&dir, store, hub, ME);
        let shares = |key: Vec<u8>| {
            let account = AccountRecord {
                profile_key: key,
                ..Default::default()
            };
            profile_key(&[(vec![3; 16], bytes(Record::Account(account)))])
        };
        assert_eq!(shares(vec![]), None);
        assert_eq!(shares(vec![2; 32]), Some([2; 32]));
        let sends = async || {
            let manager = worker.manager().await.expect("a login");
            manager.registration_data().profile_key().get_bytes()
        };
        assert_eq!(sends().await, [1; 32]);
        // Another device's message names one; the same or none is nothing.
        let sent = |key: Option<Vec<u8>>| {
            let message = SyncMessage {
                content: Some(sync_message::Content::Sent(sync_message::Sent {
                    message: Some(DataMessage {
                        profile_key: key,
                        ..Default::default()
                    }),
                    ..Default::default()
                })),
                ..Default::default()
            };
            crate::convert::tests::content(ME, message)
        };
        for key in [
            None,
            Some(vec![1; 32]),
            Some(vec![2; 32]),
            Some(vec![2; 32]),
        ] {
            worker.hear_key(&sent(key)).await.expect("heard");
        }
        assert_eq!(known(&worker.hub).offered, [hex(&[2; 32])]);
        assert!(!worker.new_key(), "not before Signal has it so");
        worker.adopt_key([2; 32]).await.expect("taken");
        assert!(known(&worker.hub).offered.is_empty());
        let now = worker.own_key().await.expect("a key").get_bytes();
        assert_eq!(now, [2; 32]);
        assert!(worker.new_key(), "a new connection for it");
        assert_eq!(sends().await, [1; 32], "not in the middle of anything");
        worker.take_up_key();
        assert_eq!(sends().await, [2; 32]);
        assert!(!worker.new_key());
        // The newest few are tried.
        let mut few = Known::default();
        for key in ["a", "b", "b", "c", "d"] {
            few.offer(key);
        }
        assert_eq!(few.offered, ["b", "c", "d"]);
        std::fs::remove_dir_all(&dir).expect("removed");
    }

    #[test]
    fn no_change_breaks_a_rule_of_signals_apps() {
        let own = rules::tests::own();
        let group = Thread::Group([7; 32]);
        let records = [
            (
                1,
                person(ANN),
                Record::Contact(ContactRecord {
                    aci_binary: ANN.as_bytes().to_vec(),
                    ..Default::default()
                }),
            ),
            (
                3,
                group.clone(),
                Record::GroupV2(GroupV2Record {
                    master_key: vec![7; 32],
                    ..Default::default()
                }),
            ),
            (
                4,
                group,
                Record::Account(AccountRecord {
                    profile_key: vec![1; 32],
                    ..Default::default()
                }),
            ),
        ];
        for (kind, thread, record) in records {
            let mut record = bytes(record);
            let mut made = 0;
            for change in [
                Change::Archived(true),
                Change::Unread(true),
                Change::Muted(i64::MAX),
                Change::Muted(-1),
                Change::Blocked(true),
                Change::Accepted,
                Change::Pinned(true),
                Change::Pinned(true),
                Change::Archived(false),
            ] {
                // The account's own record has the pins, the others not.
                if matches!(change, Change::Pinned(_)) != (kind == 4) {
                    continue;
                }
                record = changed(&record, &thread, change).expect("changed");
                assert!(rules::of_record(kind, &record, &own).is_empty());
                made += 1;
            }
            assert_eq!(made, if kind == 4 { 2 } else { 7 });
        }
    }

    #[test]
    fn a_fifth_pin_and_a_mute_of_oneself_are_refused() {
        let people = (10..14).map(Uuid::from_u128);
        let record = bytes(Record::Account(AccountRecord {
            pinned_conversations: people.map(|who| pin_of(&person(who))).collect(),
            ..Default::default()
        }));
        assert!(changed(&record, &person(ANN), Change::Pinned(true)).is_err());
        assert!(changed(&record, &person(ME), Change::Muted(1)).is_err());
        assert!(changed(b"\xff", &person(ME), Change::Muted(1)).is_err());
    }

    #[test]
    fn a_mute_ends_by_itself() {
        let dir = std::env::temp_dir().join(format!("crm-chat-signal-mute-{}", std::process::id()));
        let hub = Hub::for_test("a", &dir, "me").expect("a hub");
        hub.chat("ann", |row| row.muted = true).expect("a chat");
        hub.keep(MUTED, &json!([("ann", 100), ("bob", 200)]).to_string())
            .expect("kept");
        let muted = || hub.find_chat("ann").expect("read").expect("there").muted;
        sweep(&hub, 99).expect("swept");
        assert!(muted());
        sweep(&hub, 100).expect("swept");
        assert!(!muted());
        assert_eq!(
            hub.kept(MUTED).expect("kept"),
            json!([("bob", 200)]).to_string()
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
