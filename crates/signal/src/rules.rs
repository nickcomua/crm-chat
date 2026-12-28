//! What Signal's apps ask of the list the account's devices share, and of the
//! records in it (`vault`). One that breaks a rule is at best left out by the
//! phone. At worst the phone writes everything anew, so nothing written here
//! may break one that held before.
//!
//! Rules are named in words, without anything of the account in them: they go
//! to the log.

use std::collections::BTreeSet;

use presage::libsignal_service::prelude::{ProtobufMessage, Uuid};
use presage::libsignal_service::proto::account_record::pinned_conversation::Identifier as Pinned;
use presage::libsignal_service::proto::chat_folder_record::FolderType;
use presage::libsignal_service::proto::recipient::Identifier as Chosen;
use presage::libsignal_service::proto::{
    storage_record::Record, AccountRecord, ChatFolderRecord, ContactRecord, ManifestRecord,
    StorageRecord,
};
use presage::libsignal_service::protocol::ServiceId;

use crate::wire;

/// The kinds a record can have, by their numbers: in the list, and as the
/// field of the record. 2, an old group, is left alone by all.
const KINDS: [u32; 8] = [1, 2, 3, 4, 5, 7, 8, 9];
const ACCOUNT: i32 = 4;

type Rule = &'static str;

/// Who the account is: never a contact of its own.
pub struct Own {
    pub aci: Uuid,
    pub pni: Uuid,
    pub number: String,
}

/// The rules `after` breaks and `before` did not.
pub fn newly(before: &[Rule], after: &[Rule]) -> Vec<Rule> {
    let new = after.iter().filter(|rule| !before.contains(rule));
    new.copied().collect()
}

/// The rules the list itself breaks, one for each time.
pub fn of_list(list: &ManifestRecord) -> Vec<Rule> {
    let mut broken = Vec::new();
    let mut ids = BTreeSet::new();
    for one in &list.identifiers {
        if one.raw.is_empty() {
            broken.push("an entry without an id");
        }
        if one.r#type == 0 {
            broken.push("an entry without a kind");
        }
        if !ids.insert(&one.raw) {
            broken.push("two entries with one id");
        }
    }
    let accounts = list.identifiers.iter();
    match accounts.filter(|one| one.r#type == ACCOUNT).count() {
        0 => broken.push("no account record"),
        1 => {}
        _ => broken.push("more than one account record"),
    }
    broken
}

/// The rules a record breaks that the list has as one of `kind`.
pub fn of_record(kind: i32, bytes: &[u8], own: &Own) -> Vec<Rule> {
    let there = |kind: u32| wire::values(bytes, kind).map_or(0, |all| all.len());
    let kinds: Vec<u32> = KINDS.into_iter().filter(|kind| there(*kind) > 0).collect();
    let Ok(record) = StorageRecord::decode(bytes) else {
        return vec!["a record that cannot be read"];
    };
    let Ok(kind) = u32::try_from(kind) else {
        return vec!["an entry without a kind"];
    };
    if !KINDS.contains(&kind) {
        // Of a later version of Signal: left alone.
        return Vec::new();
    }
    if kinds != [kind] || there(kind) != 1 {
        return vec!["a record of another kind than its entry"];
    }
    match record.record {
        Some(Record::Contact(one)) => of_contact(&one, own),
        Some(Record::GroupV2(one)) if one.master_key.len() != 32 => {
            vec!["a group without its key"]
        }
        Some(Record::Account(one)) => of_account(&one),
        Some(Record::ChatFolder(one)) => of_folder(&one),
        _ => Vec::new(),
    }
}

fn id_of(binary: &[u8], text: &str) -> Option<Uuid> {
    let id = Uuid::from_slice(binary).ok();
    let id = id.or_else(|| text.trim_start_matches("PNI:").parse().ok());
    id.filter(|id| !id.is_nil())
}

/// A plus, then 7 to 19 digits, the first of them not 0.
fn is_number(text: &str) -> bool {
    text.strip_prefix('+').is_some_and(|digits| {
        (7..=19).contains(&digits.len())
            && !digits.starts_with('0')
            && digits.bytes().all(|digit| digit.is_ascii_digit())
    })
}

fn of_contact(one: &ContactRecord, own: &Own) -> Vec<Rule> {
    let mut broken = Vec::new();
    let aci = id_of(&one.aci_binary, &one.aci);
    let pni = id_of(&one.pni_binary, &one.pni);
    if aci.is_none() && pni.is_none() {
        broken.push("a contact without an id");
    }
    let number = !one.e164.is_empty() && one.e164 == own.number;
    if aci == Some(own.aci) || pni == Some(own.pni) || number {
        broken.push("the account as a contact of its own");
    }
    if !one.e164.trim().is_empty() && !is_number(&one.e164) {
        broken.push("a contact with a number that is none");
    }
    broken
}

fn is_service(binary: &[u8], text: &str) -> bool {
    ServiceId::parse_from_service_id_binary(binary).is_some()
        || ServiceId::parse_from_service_id_string(text).is_some()
}

fn of_account(one: &AccountRecord) -> Vec<Rule> {
    let mut broken = Vec::new();
    if one.profile_key.len() != 32 {
        broken.push("an account record without a profile key");
    }
    let mut pins = BTreeSet::new();
    for pin in &one.pinned_conversations {
        let valid = match &pin.identifier {
            Some(Pinned::Contact(who)) => is_service(&who.service_id_binary, &who.service_id),
            Some(Pinned::GroupMasterKey(key)) => key.len() == 32,
            Some(_) => true,
            // One of a later version comes out as none as well.
            None => false,
        };
        if !valid {
            broken.push("a pin of no known chat");
        }
        if !pins.insert(pin.encode_to_vec()) {
            broken.push("a chat pinned twice");
        }
    }
    broken
}

fn of_folder(one: &ChatFolderRecord) -> Vec<Rule> {
    let mut broken = Vec::new();
    if one.identifier.len() != 16 {
        broken.push("a folder without an id");
    }
    match one.folder_type() {
        FolderType::Unknown => broken.push("a folder without a type"),
        FolderType::Custom if one.name.is_empty() => broken.push("a folder without a name"),
        _ => {}
    }
    // The place is a signed number to the phone.
    let place = one.position.cast_signed();
    if one.deleted_at_timestamp_ms > 0 && place != -1 {
        broken.push("a deleted folder with a place");
    }
    if one.deleted_at_timestamp_ms == 0 && place < 0 {
        broken.push("a folder without a place");
    }
    let chosen = one
        .included_recipients
        .iter()
        .chain(&one.excluded_recipients);
    for one in chosen {
        if let Some(Chosen::Contact(who)) = &one.identifier {
            if !is_service(&who.service_id_binary, &who.service_id) {
                broken.push("a folder with a chat of nobody");
            }
        }
    }
    broken
}

/// Whom or what a record is about, where each has one record, and the rule two
/// of them break.
pub fn whose(bytes: &[u8]) -> Option<(Rule, Vec<u8>)> {
    Some(match StorageRecord::decode(bytes).ok()?.record? {
        Record::Contact(one) => {
            // The id of an account and that of a number are never the same
            // person, even with the same bytes: so the phone has it.
            let (kind, who) = match id_of(&one.aci_binary, &one.aci) {
                Some(aci) => (0, aci),
                None => (1, id_of(&one.pni_binary, &one.pni)?),
            };
            let who = [&[kind], &who.as_bytes()[..]].concat();
            ("two records of one person", who)
        }
        Record::GroupV2(one) => ("two records of one group", one.master_key),
        Record::ChatFolder(one) => ("two records of one folder", one.identifier),
        _ => return None,
    })
}

/// The rules the records break together: one person, group or folder has one.
#[cfg(test)]
pub fn of_all<'a>(records: impl Iterator<Item = &'a [u8]>) -> Vec<Rule> {
    let mut seen = BTreeSet::new();
    let mut broken = Vec::new();
    for bytes in records {
        let Some((rule, name)) = whose(bytes) else {
            continue;
        };
        // libsignal-service's copies of what was sent make Android take an
        // account's id for a number's.
        if rule == "two records of one person" {
            let other = [&[1 - name[0]], &name[1..]].concat();
            if seen.contains(&(rule, other)) {
                broken.push("an account's id as that of a number");
            }
        }
        if !seen.insert((rule, name)) {
            broken.push(rule);
        }
    }
    broken
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::client::Worker;
    use crate::phone;
    use crm_chat_account_kit::Hub;
    use presage::libsignal_service::prelude::ProfileKey;
    use presage::libsignal_service::proto::account_record::PinnedConversation;
    use presage::libsignal_service::proto::manifest_record::Identifier;
    use presage::libsignal_service::proto::GroupV2Record;
    use presage::store::StateStore;
    use std::collections::BTreeMap;

    pub(crate) fn own() -> Own {
        Own {
            aci: Uuid::from_u128(1),
            pni: Uuid::from_u128(11),
            number: "+15550100".into(),
        }
    }

    fn bytes(record: Record) -> Vec<u8> {
        let record = Some(record);
        StorageRecord { record }.encode_to_vec()
    }

    fn entry(raw: u8, r#type: i32) -> Identifier {
        let raw = if raw == 0 { vec![] } else { vec![raw; 16] };
        Identifier { raw, r#type }
    }

    #[test]
    fn a_list_has_one_account_and_each_id_once() {
        let of = |identifiers: Vec<Identifier>| {
            of_list(&ManifestRecord {
                identifiers,
                ..Default::default()
            })
        };
        assert!(of(vec![entry(1, 4), entry(2, 1), entry(3, 99)]).is_empty());
        assert_eq!(of(vec![entry(1, 1)]), ["no account record"]);
        assert_eq!(
            of(vec![entry(1, 4), entry(2, 4)]),
            ["more than one account record"]
        );
        assert_eq!(
            of(vec![entry(1, 4), entry(2, 1), entry(2, 3)]),
            ["two entries with one id"]
        );
        assert_eq!(
            of(vec![entry(1, 4), entry(0, 0)]),
            ["an entry without an id", "an entry without a kind"]
        );
    }

    #[test]
    fn a_record_is_what_its_entry_says() {
        let group = bytes(Record::GroupV2(GroupV2Record {
            master_key: vec![7; 32],
            ..Default::default()
        }));
        assert!(of_record(3, &group, &own()).is_empty());
        let other = ["a record of another kind than its entry"];
        assert_eq!(of_record(1, &group, &own()), other);
        let twice = [&group[..], &group[..]].concat();
        assert_eq!(of_record(3, &twice, &own()), other);
        assert_eq!(of_record(3, &[], &own()), other);
        assert_eq!(
            of_record(3, b"\xff", &own()),
            ["a record that cannot be read"]
        );
        // What a later version of Signal brings is nobody's fault.
        assert!(of_record(12, &group, &own()).is_empty());
        let keyless = bytes(Record::GroupV2(GroupV2Record::default()));
        assert_eq!(of_record(3, &keyless, &own()), ["a group without its key"]);
    }

    #[test]
    fn a_contact_is_somebody_else() {
        let of = |aci: u128, pni: u128, e164: &str| {
            let id = |id: u128| match id {
                0 => vec![],
                id => Uuid::from_u128(id).as_bytes().to_vec(),
            };
            let contact = ContactRecord {
                aci_binary: id(aci),
                pni_binary: id(pni),
                e164: e164.into(),
                ..Default::default()
            };
            of_record(1, &bytes(Record::Contact(contact)), &own())
        };
        assert!(of(2, 0, "").is_empty() && of(0, 12, "+15550199").is_empty());
        assert_eq!(of(0, 0, "+15550199"), ["a contact without an id"]);
        let itself = ["the account as a contact of its own"];
        assert_eq!(of(1, 0, ""), itself);
        assert_eq!(of(0, 11, ""), itself);
        assert_eq!(of(2, 0, "+15550100"), itself);
        for number in ["15550199", "+0555019", "+1555", "+1555o199"] {
            assert_eq!(of(2, 0, number), ["a contact with a number that is none"]);
        }
    }

    #[test]
    fn an_account_record_has_a_key_and_each_pin_once() {
        let pin = |key: usize| PinnedConversation {
            identifier: Some(Pinned::GroupMasterKey(vec![7; key])),
        };
        let of = |key: usize, pins: Vec<PinnedConversation>| {
            let account = AccountRecord {
                profile_key: vec![1; key],
                pinned_conversations: pins,
                ..Default::default()
            };
            of_record(4, &bytes(Record::Account(account)), &own())
        };
        assert!(of(32, vec![pin(32)]).is_empty());
        assert_eq!(of(0, vec![]), ["an account record without a profile key"]);
        assert_eq!(of(32, vec![pin(32), pin(32)]), ["a chat pinned twice"]);
        let none = PinnedConversation { identifier: None };
        assert_eq!(
            of(32, vec![pin(3), none]),
            ["a pin of no known chat", "a pin of no known chat"]
        );
    }

    #[test]
    fn a_folder_has_a_name_and_a_place_or_is_deleted() {
        let good = ChatFolderRecord {
            identifier: vec![5; 16],
            name: "Work".into(),
            folder_type: FolderType::Custom.into(),
            ..Default::default()
        };
        let of = |change: &dyn Fn(&mut ChatFolderRecord)| {
            let mut folder = good.clone();
            change(&mut folder);
            of_record(8, &bytes(Record::ChatFolder(folder)), &own())
        };
        assert!(of(&|_| {}).is_empty());
        assert_eq!(
            of(&|one| one.identifier.clear()),
            ["a folder without an id"]
        );
        assert_eq!(of(&|one| one.folder_type = 0), ["a folder without a type"]);
        assert_eq!(of(&|one| one.name.clear()), ["a folder without a name"]);
        assert_eq!(
            of(&|one| one.position = u32::MAX),
            ["a folder without a place"]
        );
        let gone = ["a deleted folder with a place"];
        assert_eq!(of(&|one| one.deleted_at_timestamp_ms = 1), gone);
        let nobody = presage::libsignal_service::proto::Recipient {
            identifier: Some(Chosen::Contact(Default::default())),
        };
        assert_eq!(
            of(&|one| one.included_recipients = vec![nobody.clone()]),
            ["a folder with a chat of nobody"]
        );
    }

    #[test]
    fn everybody_has_one_record() {
        let group = |key: u8| {
            bytes(Record::GroupV2(GroupV2Record {
                master_key: vec![key; 32],
                ..Default::default()
            }))
        };
        let of = |all: &[Vec<u8>]| of_all(all.iter().map(Vec::as_slice));
        assert!(of(&[group(1), group(2)]).is_empty());
        assert_eq!(of(&[group(1), group(1)]), ["two records of one group"]);
        assert_eq!(newly(&["a", "b"], &["b", "c", "c"]), ["c", "c"]);
        let person = |aci: &[u8], pni: &[u8]| {
            bytes(Record::Contact(ContactRecord {
                aci_binary: aci.to_vec(),
                pni_binary: pni.to_vec(),
                ..Default::default()
            }))
        };
        let (ann, number) = (person(&[7; 16], &[]), person(&[], &[7; 16]));
        assert_eq!(
            of(&[ann.clone(), ann.clone()]),
            ["two records of one person"]
        );
        let wrong = ["an account's id as that of a number"];
        assert_eq!(of(&[ann.clone(), number.clone()]), wrong);
        assert_eq!(of(&[number, ann]), wrong);
    }

    /// How two records of one person differ: which ids each has, and the names
    /// of the fields that are not the same.
    fn apart(one: &[u8], two: &[u8]) -> Option<String> {
        let read = |bytes| match StorageRecord::decode(bytes).ok()?.record? {
            Record::Contact(one) => Some(one),
            _ => None,
        };
        let both = [read(one)?, read(two)?];
        let ids = both.each_ref().map(|one| {
            let mut has = Vec::new();
            let ids = [
                ("aci", id_of(&one.aci_binary, &one.aci).is_some()),
                ("aci as text", !one.aci.is_empty()),
                ("pni", id_of(&one.pni_binary, &one.pni).is_some()),
                ("number", !one.e164.is_empty()),
                ("unregistered", one.unregistered_at_timestamp > 0),
            ];
            has.extend(ids.iter().filter(|(_, there)| *there).map(|(id, _)| *id));
            has
        });
        let [a, b] = &both;
        let same = [
            (
                "pni",
                id_of(&a.pni_binary, &a.pni) == id_of(&b.pni_binary, &b.pni),
            ),
            ("number", a.e164 == b.e164),
            ("profile key", a.profile_key == b.profile_key),
            ("identity key", a.identity_key == b.identity_key),
            ("identity state", a.identity_state == b.identity_state),
            (
                "name",
                (&a.given_name, &a.family_name) == (&b.given_name, &b.family_name),
            ),
            ("username", a.username == b.username),
            ("blocked", a.blocked == b.blocked),
            ("accepted", a.whitelisted == b.whitelisted),
            ("archived", a.archived == b.archived),
            ("unread", a.marked_unread == b.marked_unread),
            ("mute", a.muted_until_timestamp == b.muted_until_timestamp),
            ("hidden", a.hidden == b.hidden),
            ("nickname", a.nickname == b.nickname),
            ("note", a.note == b.note),
            (
                "unregistered",
                a.unregistered_at_timestamp == b.unregistered_at_timestamp,
            ),
        ];
        let other: Vec<&str> = same
            .iter()
            .filter(|(_, same)| !same)
            .map(|(of, _)| *of)
            .collect();
        Some(format!("ids {ids:?}, not the same: {other:?}"))
    }

    #[test]
    fn two_records_of_one_person_are_told_apart_without_telling_who() {
        let one = |number: &str, note: &str| {
            bytes(Record::Contact(ContactRecord {
                aci_binary: vec![7; 16],
                e164: number.into(),
                note: note.into(),
                ..Default::default()
            }))
        };
        let said = apart(&one("+15550199", ""), &one("", "secret"));
        let ids = r#"ids [["aci", "number"], ["aci"]], not the same: ["number", "note"]"#;
        assert_eq!(said.as_deref(), Some(ids));
    }

    /// What the live tests call the folders they make (`scenarios/`).
    const FOLDERS: [&str; 4] = ["Own folder", "Folder one", "Folder two", "Shared one"];

    /// How many records say what, and nothing of whom.
    fn counted<'a>(records: impl Iterator<Item = &'a [u8]>) -> String {
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        let mut count = |what: &'static str, is: bool| {
            *counts.entry(what).or_default() += usize::from(is);
        };
        for bytes in records {
            match StorageRecord::decode(bytes).ok().and_then(|one| one.record) {
                Some(Record::Contact(one)) => {
                    count("people muted", one.muted_until_timestamp > 0);
                    count("people blocked", one.blocked);
                    count("people archived", one.archived);
                    count("people accepted", one.whitelisted);
                }
                Some(Record::GroupV2(one)) => {
                    count("groups muted", one.muted_until_timestamp > 0);
                    count("groups blocked", one.blocked);
                    count("groups archived", one.archived);
                }
                Some(Record::Account(one)) => {
                    count("the account hides its number", one.unlisted_phone_number);
                }
                Some(Record::ChatFolder(one)) => {
                    let gone = one.deleted_at_timestamp_ms > 0;
                    let ours = FOLDERS.contains(&one.name.as_str());
                    count("folders", true);
                    count("folders: all chats", one.folder_type() == FolderType::All);
                    count("folders: deleted", gone);
                    count("folders: named by the tests", ours);
                    count("folders: named by the tests, not deleted", ours && !gone);
                }
                _ => {}
            }
        }
        format!("{counts:?}")
    }

    #[test]
    fn folders_and_settings_are_counted_and_not_named() {
        let folder = |name: &str, kind: FolderType, gone: u64| {
            bytes(Record::ChatFolder(ChatFolderRecord {
                name: name.into(),
                folder_type: kind.into(),
                deleted_at_timestamp_ms: gone,
                ..Default::default()
            }))
        };
        let ann = bytes(Record::Contact(ContactRecord {
            muted_until_timestamp: 5,
            note: "secret".into(),
            ..Default::default()
        }));
        let all = [
            folder("", FolderType::All, 0),
            folder("Own folder", FolderType::Custom, 9),
            folder("Mine", FolderType::Custom, 0),
            ann,
        ];
        let said = counted(all.iter().map(Vec::as_slice));
        for part in [
            r#""folders": 3"#,
            r#""folders: all chats": 1"#,
            r#""folders: deleted": 1"#,
            r#""folders: named by the tests": 1"#,
            r#""folders: named by the tests, not deleted": 0"#,
            r#""people muted": 1"#,
            r#""people blocked": 0"#,
        ] {
            assert!(said.contains(part), "{said}");
        }
        assert!(!said.contains("Mine") && !said.contains("secret"));
    }

    /// Whether a number can be one, without a digit of it.
    fn form(number: &presage::libsignal_service::prelude::phonenumber::PhoneNumber) -> String {
        let national = number.national().value().to_string();
        let whole = format!("{}{national}", number.code().value());
        let e164 = number
            .format()
            .mode(presage::libsignal_service::prelude::phonenumber::Mode::E164);
        format!(
            "valid: {}, a 0 after the country code: {}, nothing lost: {}",
            number.is_valid(),
            number.national().zeros() > 0,
            e164.to_string() == format!("+{whole}"),
        )
    }

    /// Offline: the number in the file `CRM_SIGNAL_NUMBER_FILE`.
    #[test]
    #[ignore = "needs a file with a number"]
    fn the_number_in_a_file() {
        let file = std::env::var("CRM_SIGNAL_NUMBER_FILE").expect("CRM_SIGNAL_NUMBER_FILE");
        let text = std::fs::read_to_string(file).expect("read");
        let number = presage::libsignal_service::prelude::phonenumber::parse(None, text.trim());
        let number = number.unwrap_or_else(|_| panic!("a number"));
        println!("{}", form(&number));
        let e164 = number
            .format()
            .mode(presage::libsignal_service::prelude::phonenumber::Mode::E164)
            .to_string();
        println!("as it is written: {}", e164 == text.trim());
    }

    /// Asks Signal's directory once for the number of another test account,
    /// past what this device knows, and says what came back in counts.
    /// `CRM_SIGNAL_CHECK_DIR` asks, `CRM_SIGNAL_CHECK_OTHER` is asked for.
    /// `CRM_SIGNAL_ASKED` is made right before: while it is there, nothing is
    /// asked. No messages are received, nothing is sent or kept.
    #[tokio::test]
    #[ignore = "asks Signal, with a real account"]
    async fn the_number_of_a_test_account() {
        let store = |name: &str| {
            let dir = std::env::var(name).expect(name);
            let path = std::path::Path::new(&dir).join("signal.db");
            assert!(path.is_file(), "no Signal account there");
            crate::store::SignalStore::open(&path).expect("opened")
        };
        let (own, other) = (
            store("CRM_SIGNAL_CHECK_DIR"),
            store("CRM_SIGNAL_CHECK_OTHER"),
        );
        let me = own.load_registration_data().await.expect("read");
        let them = other.load_registration_data().await.expect("read");
        let (me, them) = (me.expect("a login"), them.expect("a login"));
        assert!(me.service_ids.aci != them.service_ids.aci, "itself");
        drop(other);
        let number: presage::libsignal_service::protocol::E164 = them
            .phone_number
            .format()
            .mode(presage::libsignal_service::prelude::phonenumber::Mode::E164)
            .to_string()
            .parse()
            .unwrap_or_else(|_| panic!("a number with its country"));
        println!("{}", form(&them.phone_number));
        let mut manager = presage::Manager::load_registered(own)
            .await
            .unwrap_or_else(|_| panic!("a manager"));
        let asked = std::env::var("CRM_SIGNAL_ASKED").expect("CRM_SIGNAL_ASKED");
        let once = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(asked);
        once.expect("asked already");
        println!("asked: 1");
        let search = Box::pin(manager.discover_contacts_by_phone_number([number]));
        let answer = tokio::time::timeout(std::time::Duration::from_secs(45), search).await;
        let found = match answer.expect("no answer in time") {
            Ok(found) => found,
            Err(error) => {
                // No digits: they could be a number.
                let said = format!("{error:?}").replace(|c: char| c.is_ascii_digit(), "#");
                panic!("refused: {said}");
            }
        };
        println!("returned: {}", found.len());
        for (_, who) in found {
            let (pni, aci) = match who {
                Some(ServiceId::Pni(id)) => (Some(Uuid::from(id)), None),
                Some(ServiceId::Aci(id)) => (None, Some(Uuid::from(id))),
                None => (None, None),
            };
            println!(
                "a number's id: {}, theirs: {}; an account's id: {}, theirs: {}",
                pni.is_some(),
                pni == Some(them.service_ids.pni),
                aci.is_some(),
                aci == Some(them.service_ids.aci),
            );
        }
    }

    /// Each record without what it says: its kind, whose it is and its fields
    /// as hashes, and whether it is `other`'s.
    fn marks<'a>(records: impl Iterator<Item = &'a [u8]>, other: Option<Uuid>) -> Vec<String> {
        use sha2::{Digest, Sha256};
        let hash = |bytes: &[u8]| {
            let hash = Sha256::digest(bytes);
            hash[..8]
                .iter()
                .map(|one| format!("{one:02x}"))
                .collect::<String>()
        };
        let mut all: Vec<String> = records
            .map(|bytes| {
                let of = |kind| Some((kind, *wire::values(bytes, kind)?.first()?));
                let (kind, inner) = (1..=30).find_map(of).unwrap_or_default();
                let who = whose(bytes).map(|(_, who)| who);
                let is = who.as_deref().zip(other).is_some_and(|(who, other)| {
                    kind == 1 && who.get(1..) == Some(&other.as_bytes()[..])
                });
                let fields: String = (1..=60)
                    .filter_map(|field| {
                        let all = wire::values(inner, field)?;
                        (!all.is_empty()).then(|| format!(" {field}:{}", hash(&all.concat())))
                    })
                    .collect();
                format!("{kind} {} {is}{fields}", hash(&who.unwrap_or_default()))
            })
            .collect();
        all.sort();
        all
    }

    /// What is another between two looks, in kinds and numbers of fields.
    fn told(before: &[String], now: &[String]) -> Vec<String> {
        let name = |line: &String| line.splitn(4, ' ').take(3).collect::<Vec<_>>().join(" ");
        let what = |line: &str| {
            let mut parts = line.split(' ');
            let kind = parts.next().unwrap_or_default().to_owned();
            match parts.nth(1) {
                Some("true") => format!("kind {kind}, the other test account's"),
                _ => format!("kind {kind}, of something else"),
            }
        };
        let fields = |line: &str| -> BTreeMap<u32, String> {
            let parts = line.split(' ').skip(3);
            let parts = parts.filter_map(|one| one.split_once(':'));
            parts
                .filter_map(|(field, hash)| Some((field.parse().ok()?, hash.to_owned())))
                .collect()
        };
        let mut said = Vec::new();
        let (mut gone, mut new) = (before.to_vec(), Vec::new());
        for line in now {
            match gone.iter().position(|one| one == line) {
                Some(at) => drop(gone.remove(at)),
                None => new.push(line),
            }
        }
        for line in new {
            let Some(at) = gone.iter().position(|one| name(one) == name(line)) else {
                said.push(format!("new: {}", what(line)));
                continue;
            };
            let (was, is) = (fields(&gone.remove(at)), fields(line));
            let other: BTreeSet<u32> = was.keys().chain(is.keys()).copied().collect();
            let other: Vec<u32> = other
                .into_iter()
                .filter(|field| was.get(field) != is.get(field))
                .collect();
            said.push(format!("changed: {}, fields {other:?}", what(line)));
        }
        said.extend(gone.iter().map(|line| format!("gone: {}", what(line))));
        said
    }

    #[test]
    fn two_looks_tell_what_changed_and_not_of_whom() {
        let (ann, ben) = (Uuid::from_u128(2), Uuid::from_u128(3));
        let person = |who: Uuid, whitelisted, note: &str| {
            bytes(Record::Contact(ContactRecord {
                aci_binary: who.as_bytes().to_vec(),
                whitelisted,
                note: note.into(),
                ..Default::default()
            }))
        };
        let look = |all: &[Vec<u8>]| marks(all.iter().map(Vec::as_slice), Some(ann));
        let before = look(&[person(ann, false, "secret"), person(ben, true, "")]);
        assert!(before.iter().all(|line| !line.contains("secret")));
        assert!(told(&before, &before).is_empty());
        let now = look(&[person(ben, true, ""), person(ann, true, "secret")]);
        assert_eq!(
            told(&before, &now),
            ["changed: kind 1, the other test account's, fields [10]"]
        );
        let now = look(&[person(ann, false, "secret"), person(ben, true, "new")]);
        assert!(told(&before, &now)[0].starts_with("changed: kind 1, of something else"));
        assert_eq!(
            told(&before, &look(&[person(ann, false, "secret")])),
            ["gone: kind 1, of something else"]
        );
    }

    /// Looks at a real account's list and changes nothing of it: only what
    /// the device's login may read is asked for, and no connection for
    /// messages is made. Says numbers and rules, nothing of the account.
    /// `CRM_SIGNAL_CHECK_DIR` is the account's directory;
    /// `CRM_SIGNAL_CHECK_OTHER` that of another test account, to say whether
    /// that is who has two records. `CRM_SIGNAL_CHECK_KEEP` is a new file for
    /// what a later look compares with (`marks`), `CRM_SIGNAL_CHECK_BEFORE`
    /// that of an earlier one.
    #[tokio::test]
    #[ignore = "asks Signal, with a real account"]
    async fn the_list_of_a_real_account() {
        // Four requests, none of which writes: the login for the list, the
        // list, its records, and the own profile under a key.
        assert!(
            crate::vault::may_write().is_err(),
            "CRM_SIGNAL_READ_ONLY is not set"
        );
        let dir = std::env::var("CRM_SIGNAL_CHECK_DIR").expect("CRM_SIGNAL_CHECK_DIR");
        let path = std::path::Path::new(&dir).join("signal.db");
        assert!(path.is_file(), "no Signal account there");
        let store = crate::store::SignalStore::open(&path).expect("opened");
        let data = store.load_registration_data().await.expect("read");
        let me = data.expect("a login").service_ids.aci;
        let temp = std::env::temp_dir().join(format!("crm-signal-check-{}", std::process::id()));
        let hub = Hub::for_test("signal", &temp, &me.to_string()).expect("a hub");
        let worker = Worker::new(&temp, store, hub, me);
        let _ = std::fs::remove_dir_all(&temp);

        let vault = worker.vault().await.expect("reached");
        let list = vault.manifest(None).await.expect("read").expect("a list");
        let read = &list.read;
        let device = worker.device().await;
        println!("version {}", read.version);
        println!(
            "written last by device {} (1 is the phone, this is {device})",
            read.source_device
        );
        println!("the records have a secret: {}", !read.record_ikm.is_empty());
        let mut kinds: BTreeMap<i32, usize> = BTreeMap::new();
        for one in &read.identifiers {
            *kinds.entry(one.r#type).or_default() += 1;
        }
        println!("entries by kind: {kinds:?}");
        let own = worker.own_ids().await.expect("a login");
        let ids: Vec<_> = read.identifiers.iter().map(|one| one.raw.clone()).collect();
        let records = vault.all_records(&list, &ids).await.expect("read");
        let mut broken = of_list(read);
        let (mut open, mut locked) = (Vec::new(), 0);
        for (id, record) in &records {
            let Some(record) = record else {
                locked += 1;
                continue;
            };
            let entry = read.identifiers.iter().find(|one| one.raw == *id);
            let kind = entry.map_or(0, |one| one.r#type);
            broken.extend(of_record(kind, record, &own));
            open.push((id.clone(), record.clone()));
        }
        broken.extend(of_all(open.iter().map(|(_, record)| record.as_slice())));
        println!(
            "records: {} asked, {} missing, {locked} that do not open",
            ids.len(),
            ids.len().saturating_sub(records.len())
        );
        let mut rules: BTreeMap<Rule, usize> = BTreeMap::new();
        for rule in &broken {
            *rules.entry(rule).or_default() += 1;
        }
        println!("rules broken: {rules:?}");

        let other = match std::env::var("CRM_SIGNAL_CHECK_OTHER") {
            Ok(dir) => {
                let path = std::path::Path::new(&dir).join("signal.db");
                assert!(path.is_file(), "no Signal account there");
                let store = crate::store::SignalStore::open(&path).expect("opened");
                let data = store.load_registration_data().await.expect("read");
                Some(data.expect("a login").service_ids.aci)
            }
            Err(_) => None,
        };
        for (_, record) in &open {
            let one = StorageRecord::decode(record.as_slice()).ok();
            let Some(Record::Contact(one)) = one.and_then(|one| one.record) else {
                continue;
            };
            let is = |id: Option<Uuid>| id.is_some() && id == other;
            let account = is(id_of(&one.aci_binary, &one.aci));
            if account || is(id_of(&one.pni_binary, &one.pni)) {
                println!(
                    "the other test account, by the id of its {}: accepted {}, blocked {}, hidden {}",
                    if account { "account" } else { "number" },
                    one.whitelisted,
                    one.blocked,
                    one.hidden
                );
            }
        }
        let now = marks(open.iter().map(|(_, record)| record.as_slice()), other);
        if let Ok(path) = std::env::var("CRM_SIGNAL_CHECK_BEFORE") {
            let before = std::fs::read_to_string(path).expect("an earlier look");
            let before: Vec<String> = before.lines().map(str::to_owned).collect();
            println!(
                "since the earlier look, {} things:",
                told(&before, &now).len()
            );
            for one in told(&before, &now) {
                println!("  {one}");
            }
        }
        if let Ok(path) = std::env::var("CRM_SIGNAL_CHECK_KEEP") {
            use std::io::Write;
            let mut file = std::fs::File::create_new(path).expect("a new file");
            file.write_all(now.join("\n").as_bytes()).expect("kept");
        }
        let mut people: BTreeMap<Vec<u8>, Vec<(usize, &[u8])>> = BTreeMap::new();
        for (id, record) in &open {
            let place = ids.iter().position(|one| one == id).unwrap_or(ids.len());
            if let Some(("two records of one person", who)) = whose(record) {
                people
                    .entry(who[1..].to_vec())
                    .or_default()
                    .push((place, record));
            }
        }
        for (who, mut two) in people.into_iter().filter(|(_, all)| all.len() > 1) {
            two.sort_unstable();
            // What this app writes goes to the end of the list.
            let places: Vec<usize> = two.iter().map(|(place, _)| place + 1).collect();
            println!("one person at {places:?} of {}", ids.len());
            println!("  {}", apart(two[0].1, two[1].1).unwrap_or_default());
            let is = other.map(|other| who == other.as_bytes());
            println!("  it is the other test account: {is:?}");
        }
        let all = open.iter().map(|(_, record)| record.as_slice());
        println!("{}", counted(all));
        let account = read
            .identifiers
            .iter()
            .position(|one| one.r#type == ACCOUNT);
        println!(
            "the account's own record is at {:?}",
            account.map(|at| at + 1)
        );

        let here = worker.own_key().await.expect("a key").get_bytes();
        let shared = phone::profile_key(&open);
        println!("the list has this device's key: {}", shared == Some(here));
        let keys = [("this device's", Some(here)), ("the list's", shared)];
        for (whose, key) in keys {
            if let Some(key) = key {
                let key = ProfileKey::create(key);
                let given = worker.credential(me.into(), key).await;
                // The error may name the account in an address.
                let given = given.map(|one| one.is_some()).map_err(|_| "no answer");
                println!("{whose} key is the current one: {given:?}");
            }
        }
    }
}
