//! Chat folders, and the notes and names this account gives people: what
//! Signal's devices share of them (`phone`, `vault`).
//!
//! A folder is a record of its own. A deleted one stays among the records,
//! marked so, that the other devices see it go.

use crm_chat_account_kit::files::random_hex;
use crm_chat_account_kit::folders::Folder;
use crm_chat_core::FolderRules;
use crm_chat_network::{Error, Result};
use presage::libsignal_service::prelude::ProtobufMessage;
use presage::libsignal_service::proto::chat_folder_record::FolderType;
use presage::libsignal_service::proto::recipient::{Contact, Identifier};
use presage::libsignal_service::proto::{ChatFolderRecord, Recipient};
use presage::libsignal_service::protocol::{Aci, ServiceId};
use presage::store::{ContentsStore, Thread};

use crate::client::Worker;
use crate::convert::{chat_id, hex};
use crate::numbers;
use crate::phone::{keep, known, unhex};
use crate::wire;

/// The record's kind among the shared ones, and in the list of them.
pub const KIND: u32 = 8;
/// A contact's record, and this account's note in it.
const CONTACT: u32 = 1;
const NOTE: u32 = 23;
/// Signal's own limits, in characters.
const TITLE: usize = 32;
const NOTE_LENGTH: usize = 240;

mod field {
    pub const NAME: u32 = 2;
    pub const POSITION: u32 = 3;
    pub const ONLY_UNREAD: u32 = 4;
    pub const MUTED_TOO: u32 = 5;
    pub const PEOPLE: u32 = 6;
    pub const GROUPS: u32 = 7;
    pub const WITH: u32 = 9;
    pub const WITHOUT: u32 = 10;
    pub const DELETED: u32 = 11;
}

fn unreadable() -> Error {
    Error::new("What your phone shares cannot be read")
}

/// What the kept records' ids have a folder under.
pub fn record_name(key: &str) -> String {
    format!("folder/{key}")
}

fn recipient(thread: &Thread) -> Recipient {
    Recipient {
        identifier: Some(match thread {
            Thread::Contact(id) => Identifier::Contact(Contact {
                service_id: id.service_id_string(),
                service_id_binary: id.service_id_binary(),
                ..Default::default()
            }),
            Thread::Group(key) => Identifier::GroupMasterKey(key.to_vec()),
        }),
    }
}

/// `None` for one known here by nothing, such as a number alone.
fn chat_of(recipient: &Recipient) -> Option<String> {
    let thread = match recipient.identifier.as_ref()? {
        Identifier::Contact(person) => Thread::Contact(
            ServiceId::parse_from_service_id_binary(&person.service_id_binary)
                .or_else(|| ServiceId::parse_from_service_id_string(&person.service_id))?,
        ),
        Identifier::GroupMasterKey(key) => Thread::Group(key.as_slice().try_into().ok()?),
        Identifier::LegacyGroupId(_) => return None,
    };
    Some(chat_id(&thread))
}

/// A folder of the person's own, with its place among them; `None` for
/// "All chats", and for one that was deleted.
pub fn read(record: &ChatFolderRecord) -> Option<(u32, Folder)> {
    if record.folder_type() != FolderType::Custom || record.deleted_at_timestamp_ms != 0 {
        return None;
    }
    let chats = |all: &[Recipient]| all.iter().filter_map(chat_of).collect();
    let folder = Folder {
        key: hex(&record.identifier),
        rules: FolderRules {
            title: record.name.clone(),
            chats: chats(&record.included_recipients),
            without: chats(&record.excluded_recipients),
            contacts: record.include_all_individual_chats,
            others: record.include_all_individual_chats,
            groups: record.include_all_group_chats,
            no_muted: !record.show_muted_chats,
            no_read: record.show_only_unread,
            // Signal lists no archived chat in a folder.
            no_archived: true,
            ..FolderRules::default()
        },
    };
    Some((record.position, folder))
}

/// The folder inside its record.
fn inside(record: &[u8]) -> Result<&[u8]> {
    let found = wire::values(record, KIND).ok_or_else(unreadable)?;
    found.first().copied().ok_or_else(unreadable)
}

fn wrapped(folder: &[u8]) -> Result<Vec<u8>> {
    wire::set_value(&[], KIND, folder).ok_or_else(unreadable)
}

/// The record of a new folder with nothing in it yet.
fn fresh(key: &str, position: u32) -> Result<Vec<u8>> {
    wrapped(
        &ChatFolderRecord {
            identifier: unhex(key),
            position,
            folder_type: FolderType::Custom.into(),
            ..Default::default()
        }
        .encode_to_vec(),
    )
}

/// The record with these rules; what is not in them stays.
fn ruled(
    record: &[u8],
    rules: &FolderRules,
    with: &[Thread],
    without: &[Thread],
) -> Result<Vec<u8>> {
    let list = |bytes: Vec<u8>, number: u32, chats: &[Thread]| {
        // One that is not understood here stays in it.
        let known = |one: &[u8]| {
            let one = Recipient::decode(one).ok();
            one.as_ref().and_then(chat_of).is_some()
        };
        let bytes = wire::change_list(&bytes, number, known, None);
        chats.iter().try_fold(bytes?, |bytes, chat| {
            let one = recipient(chat).encode_to_vec();
            wire::change_list(&bytes, number, |_| false, Some(&one))
        })
    };
    let made = || {
        let new = wire::set_value(inside(record).ok()?, field::NAME, rules.title.as_bytes())?;
        let new = wire::set_number(&new, field::ONLY_UNREAD, rules.no_read.into())?;
        let new = wire::set_number(&new, field::MUTED_TOO, (!rules.no_muted).into())?;
        let new = wire::set_number(&new, field::PEOPLE, rules.contacts.into())?;
        let new = wire::set_number(&new, field::GROUPS, rules.groups.into())?;
        list(list(new, field::WITH, with)?, field::WITHOUT, without)
    };
    wrapped(&made().ok_or_else(unreadable)?)
}

fn placed(record: &[u8], position: u32) -> Result<Vec<u8>> {
    let new = wire::set_number(inside(record)?, field::POSITION, position.into());
    wrapped(&new.ok_or_else(unreadable)?)
}

/// As Signal marks a deleted one.
fn deleted(record: &[u8], now: u64) -> Result<Vec<u8>> {
    let made = || {
        let new = wire::set_number(inside(record).ok()?, field::DELETED, now)?;
        let new = wire::set_number(&new, field::POSITION, u32::MAX.into())?;
        wire::change_list(&new, field::WITH, |_| true, None)
    };
    wrapped(&made().ok_or_else(unreadable)?)
}

/// The places for `count` folders in a new order: those they have now, that
/// "All chats" keeps its own among them.
fn places(now: &[u32], count: usize) -> Vec<u32> {
    let mut places = now.to_vec();
    places.sort_unstable();
    places.dedup();
    if places.len() == count {
        return places;
    }
    (1..).take(count).collect()
}

/// A contact's record with this note.
fn noted(record: &[u8], text: &str) -> Result<Vec<u8>> {
    let contact = wire::values(record, CONTACT).ok_or_else(unreadable)?;
    let contact = contact
        .first()
        .ok_or_else(|| Error::new("Signal keeps notes on people only"))?;
    let new = wire::set_value(contact, NOTE, text.as_bytes()).ok_or_else(unreadable)?;
    wire::set_value(record, CONTACT, &new).ok_or_else(unreadable)
}

fn gone() -> Error {
    Error::new("The folder is not there any more")
}

impl Worker {
    /// Changes the kept folders and shows them so.
    fn refolder(&self, change: impl FnOnce(&mut Vec<(u32, Folder)>)) -> Result<()> {
        let mut known = known(&self.hub);
        change(&mut known.folders);
        known.folders.sort_by_key(|(position, _)| *position);
        keep(&self.hub, &known)?;
        let folders = known.folders.into_iter().map(|(_, folder)| folder);
        self.hub.set_folders(folders.collect())
    }

    pub(crate) async fn save_folder(
        &self,
        key: Option<String>,
        rules: FolderRules,
    ) -> Result<String> {
        if rules.contacts != rules.others {
            return Err(Error::new(
                "Signal puts all private chats in a folder, or only those chosen",
            ));
        }
        if rules.title.chars().count() > TITLE {
            return Err(Error::new("The name is too long for Signal"));
        }
        let threads = |chats: &[String]| -> Result<Vec<Thread>> {
            chats.iter().map(|chat| self.thread(chat)).collect()
        };
        // One the phone put there stays.
        let before = known(&self.hub).folders;
        let before = before
            .iter()
            .find(|(_, one)| Some(&one.key) == key.as_ref());
        for chat in rules.chats.iter().chain(&rules.without) {
            let there = before.is_some_and(|(_, one)| {
                one.rules.chats.contains(chat) || one.rules.without.contains(chat)
            });
            if !there {
                numbers::only_known(chat)?;
            }
        }
        let (with, without) = (threads(&rules.chats)?, threads(&rules.without)?);
        let new = key.is_none();
        let key = key.unwrap_or_else(|| random_hex(32));
        let next = || {
            let known = known(&self.hub);
            let last = known.folders.iter().map(|(position, _)| *position).max();
            last.unwrap_or(0).saturating_add(1)
        };
        self.rewrite_all(&[record_name(&key)], &|_, old| {
            let empty;
            let old = match old {
                Some(old) => old,
                None if new => {
                    empty = fresh(&key, next())?;
                    &empty
                }
                None => return Err(gone()),
            };
            ruled(old, &rules, &with, &without)
        })
        .await?;
        let folder = Folder {
            key: key.clone(),
            rules: FolderRules {
                no_archived: true,
                ..rules
            },
        };
        let place = next();
        self.refolder(|all| match all.iter_mut().find(|(_, one)| one.key == key) {
            Some((_, known)) => *known = folder,
            None => all.push((place, folder)),
        })?;
        Ok(key)
    }

    pub(crate) async fn delete_folder(&self, key: &str) -> Result<()> {
        let now = chrono::Utc::now().timestamp_millis().unsigned_abs();
        self.rewrite_all(&[record_name(key)], &|_, old| {
            deleted(old.ok_or_else(gone)?, now)
        })
        .await?;
        self.refolder(|all| all.retain(|(_, folder)| folder.key != key))
    }

    pub(crate) async fn order_folders(&self, keys: &[String]) -> Result<()> {
        let now = known(&self.hub).folders;
        let now: Vec<u32> = now.iter().map(|(position, _)| *position).collect();
        let places = places(&now, keys.len());
        let names: Vec<String> = keys.iter().map(|key| record_name(key)).collect();
        self.rewrite_all(&names, &|at, old| placed(old.ok_or_else(gone)?, places[at]))
            .await?;
        self.refolder(|all| {
            for (position, folder) in all {
                if let Some(at) = keys.iter().position(|key| *key == folder.key) {
                    *position = places[at];
                }
            }
        })
    }

    pub(crate) async fn set_note(&self, chat: &str, text: &str) -> Result<()> {
        if text.chars().count() > NOTE_LENGTH {
            return Err(Error::new("The note is too long for Signal"));
        }
        self.rewrite(chat, &|record| noted(record, text)).await?;
        let mut known = known(&self.hub);
        if text.is_empty() {
            known.notes.remove(chat);
        } else {
            known.notes.insert(chat.to_owned(), text.to_owned());
        }
        keep(&self.hub, &known)
    }

    /// The groups this account and the other side of a private chat are
    /// both in, from what this device keeps of them.
    pub(crate) async fn common_groups(&self, chat: &str) -> Result<Vec<String>> {
        let Thread::Contact(ServiceId::Aci(who)) = self.thread(chat)? else {
            return Ok(Vec::new());
        };
        let me = Aci::from(self.me);
        let failed = |error: crate::store::Error| Error::new(error.to_string());
        let mut common = Vec::new();
        for (key, group) in self.store.groups().await.map_err(failed)?.flatten() {
            let left = self.store.is_group_left(key).await.map_err(failed)?;
            if !left && who != me && group.is_member(&me) && group.is_member(&who) {
                common.push(chat_id(&Thread::Group(key)));
            }
        }
        Ok(common)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules;
    use presage::libsignal_service::prelude::Uuid;
    use presage::libsignal_service::proto::{storage_record::Record, ContactRecord, StorageRecord};

    fn folder(record: &[u8]) -> ChatFolderRecord {
        match StorageRecord::decode(record).expect("a record").record {
            Some(Record::ChatFolder(folder)) => folder,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_folder_is_made_changed_moved_and_deleted() {
        let ann = Thread::Contact(Aci::from(Uuid::from_u128(2)).into());
        let team = Thread::Group([7; 32]);
        let key = random_hex(32);
        let rules = FolderRules {
            title: "Work".into(),
            chats: vec![chat_id(&ann), chat_id(&team)],
            no_archived: true,
            ..FolderRules::default()
        };
        let broken = |record: &[u8]| rules::of_record(8, record, &rules::tests::own());
        let new = fresh(&key, 3).expect("made");
        // Held back by the write, should it ever come to one.
        assert_eq!(broken(&new), ["a folder without a name"]);
        let new = ruled(&new, &rules, &[ann.clone(), team.clone()], &[]).expect("ruled");
        let read_now = read(&folder(&new)).expect("a folder");
        assert_eq!(read_now.0, 3);
        assert_eq!((&read_now.1.key, &read_now.1.rules), (&key, &rules));

        // Someone by number alone is not known here, and stays.
        let mut there = folder(&new);
        there.included_recipients.push(Recipient {
            identifier: Some(Identifier::Contact(Contact {
                e164: "+15550100".into(),
                ..Default::default()
            })),
        });
        let old = wrapped(&there.encode_to_vec()).expect("a record");
        assert!(broken(&new).is_empty());
        let rules = FolderRules {
            chats: Vec::new(),
            without: vec![chat_id(&team)],
            contacts: true,
            others: true,
            no_muted: true,
            ..rules
        };
        let changed = ruled(&old, &rules, &[], std::slice::from_ref(&team)).expect("ruled");
        assert_eq!(folder(&changed).included_recipients.len(), 1);
        assert_eq!(read(&folder(&changed)).expect("a folder").1.rules, rules);

        let moved = placed(&changed, 1).expect("moved");
        assert_eq!(folder(&moved).position, 1);
        let gone = deleted(&moved, 9).expect("deleted");
        for record in [&moved, &gone] {
            // The one by number alone was there before.
            assert!(rules::newly(&broken(&old), &broken(record)).is_empty());
        }
        let gone = folder(&gone);
        assert_eq!((gone.deleted_at_timestamp_ms, gone.position), (9, u32::MAX));
        assert!(gone.included_recipients.is_empty() && read(&gone).is_none());
    }

    #[test]
    fn folders_change_places_among_themselves() {
        assert_eq!(places(&[4, 1, 2], 3), [1, 2, 4]);
        assert_eq!(places(&[0, 0, 0], 3), [1, 2, 3]);
    }

    #[test]
    fn a_note_is_the_only_thing_that_changes_with_a_person() {
        let record = |note: &str| {
            StorageRecord {
                record: Some(Record::Contact(ContactRecord {
                    given_name: "Ann".into(),
                    archived: true,
                    note: note.into(),
                    ..Default::default()
                })),
            }
            .encode_to_vec()
        };
        assert_eq!(noted(&record(""), "tall"), Ok(record("tall")));
        assert_eq!(noted(&record("tall"), ""), Ok(record("")));
        assert!(noted(&fresh("00", 1).expect("made"), "tall").is_err());
    }
}
