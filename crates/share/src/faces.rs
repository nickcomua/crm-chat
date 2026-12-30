//! The photos in notifications: whose it is on a chat's, and at each message
//! in a group's. The app may be closed and the account not connected yet when
//! one is shown, so small copies are kept on this device by chat and by
//! person. [`tell`] adds what is there at once; [`look`] then asks the
//! account for what is missing or old, and says which notifications change.
//!
//! Nothing here asks a network about a person: a chat's photo is in the chat
//! list, and a member's among those a message can name. Nobody is told.

use std::collections::hash_map::Entry;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use crm_chat_core::{ChatKind, ChatPreview};
use crm_chat_network::Network;
use serde_json::{json, Value};

use crate::own_chats::Told;
use crate::people::faces::Chosen;
use crate::within;

/// The folder of the copies, in the app's data folder.
pub const FOLDER: &str = ".notice-faces";

/// A chat's photo is looked at again after this long: its chat list is on
/// this device.
const CHAT_AGE: Duration = Duration::from_secs(10 * 60);
/// A group's member's: the network may be asked who its members are.
const MEMBER_AGE: Duration = Duration::from_secs(24 * 60 * 60);
/// The longest one answer or one photo may take.
const ONE: Duration = Duration::from_secs(8);
/// The longest [`look`] and [`ahead`] take.
const ALL: Duration = Duration::from_secs(25);
/// A small photo is some 10 KB; one larger than this is not one.
const LARGEST: u64 = 2_000_000;
/// As many of an account's newest chats as are kept ahead.
const AHEAD: usize = 40;
/// As many as are kept of an account; those looked at longest ago go.
const KEPT: usize = 300;

/// Marks of an empty copy: they have no photo, or it did not come.
const NONE: &str = "none";
const FAILED: &str = "failed";

/// The network of a name, where it is open in this process.
pub type Networks<'a> = &'a (dyn Fn(&str) -> Option<Arc<dyn Network>> + Send + Sync);

/// Somebody or some chat with a photo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Place {
    pub network: String,
    pub account: String,
    /// A chat's id, or a member's ([`crm_chat_core::Sender::id`]).
    pub key: String,
    /// The group the member wrote in, and their name there.
    pub member: Option<(String, String)>,
}

/// FNV-1a: the same in every process and version of the app.
fn hash(text: &str) -> String {
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{hash:016x}")
}

fn folder(data: &Path, network: &str, account: &str) -> PathBuf {
    data.join(FOLDER).join(network).join(hash(account))
}

/// A copy: when it was last looked at, and which photo it is. An empty one:
/// there is no photo.
struct Copy {
    path: PathBuf,
    mark: String,
    is_photo: bool,
    age: Duration,
}

impl Place {
    fn copy(&self, data: &Path) -> Option<Copy> {
        let begins = format!("{}-", hash(&self.key));
        std::fs::read_dir(folder(data, &self.network, &self.account))
            .ok()?
            .flatten()
            .find_map(|file| {
                let name = file.file_name().into_string().ok()?;
                let mark = name.strip_prefix(&begins)?;
                let about = file.metadata().ok()?;
                let looked = about.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                Some(Copy {
                    path: file.path(),
                    mark: mark.to_owned(),
                    is_photo: about.len() > 0,
                    // From the future: the clock was moved.
                    age: looked.elapsed().unwrap_or(Duration::MAX),
                })
            })
    }

    fn photo(&self, data: &Path) -> Option<PathBuf> {
        self.copy(data)
            .filter(|copy| copy.is_photo)
            .map(|copy| copy.path)
    }

    fn is_due(&self, data: &Path) -> bool {
        self.copy(data).is_none_or(|copy| {
            let limit = match self.member {
                Some(_) if copy.mark != FAILED => MEMBER_AGE,
                _ => CHAT_AGE,
            };
            copy.age >= limit
        })
    }

    /// Whether this is who a network calls `id`, somewhere with "user:" or
    /// the account before it and somewhere without.
    fn is(&self, id: &str) -> bool {
        fn bare<'a>(account: &str, id: &'a str) -> &'a str {
            let id = id.strip_prefix("user:").unwrap_or(id);
            let local = id.strip_prefix(account);
            local.and_then(|id| id.strip_prefix(':')).unwrap_or(id)
        }
        bare(&self.account, &self.key) == bare(&self.account, id)
    }

    /// Keeps `bytes` in place of what was there; none: there is no photo.
    fn keep(&self, data: &Path, mark: &str, bytes: &[u8]) {
        let folder = folder(data, &self.network, &self.account);
        let path = folder.join(format!("{}-{mark}", hash(&self.key)));
        let before = self.copy(data).map(|copy| copy.path);
        let kept = std::fs::create_dir_all(&folder)
            .and_then(|()| crm_chat_network::whole::write(&path, bytes));
        match kept {
            Ok(()) => {
                if let Some(before) = before.filter(|before| *before != path) {
                    let _ = std::fs::remove_file(before);
                }
            }
            Err(error) => eprintln!("a notification's photo was not kept: {error}"),
        }
    }

    /// Takes the photo `found` for this one: `None` where there is none.
    async fn take(&self, data: &Path, network: &dyn Network, found: Option<(i32, Option<&str>)>) {
        let Some((file, mini)) = found else {
            self.keep(data, NONE, &[]);
            return;
        };
        // A network's file numbers may be others after a start of the app;
        // the tiny picture in the chat list is the photo's own.
        let mark = mini.map(|mini| format!("m{}", hash(mini)));
        let same = |copy: &Copy| copy.is_photo && Some(&copy.mark) == mark.as_ref();
        if let Some(copy) = self.copy(data).filter(same) {
            let looked = std::fs::File::options().append(true).open(&copy.path);
            let _ = looked.and_then(|file| file.set_modified(SystemTime::now()));
            return;
        }
        let Some(Ok(path)) = within(ONE, network.file_path(&self.account, file)).await else {
            // Not at every message; an older one stays.
            if self.photo(data).is_none() {
                self.keep(data, FAILED, &[]);
            }
            return;
        };
        let small = std::fs::metadata(&path).is_ok_and(|about| about.len() <= LARGEST);
        if let Some(bytes) = small.then(|| std::fs::read(&path).ok()).flatten() {
            if !bytes.is_empty() {
                let mark = mark.unwrap_or_else(|| format!("f{}", content(&bytes)));
                self.keep(data, &mark, &bytes);
            }
        }
    }
}

fn content(bytes: &[u8]) -> String {
    let hash = bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{hash:016x}")
}

/// Whose photo stands for a notification, and for each message in it: the
/// first of these that has one.
fn places(chosen: &Chosen, network: &str, told: &Told) -> (Vec<Place>, Vec<Vec<Place>>) {
    let group = &told.group;
    let account = group.account.as_str();
    let own = Place {
        network: network.to_owned(),
        account: account.to_owned(),
        key: group.chat_id.clone(),
        member: None,
    };
    if !group.is_group {
        let theirs = chosen.of_chat(&group.chat_id);
        return (theirs.into_iter().chain([own]).collect(), Vec::new());
    }
    let senders = group.notices.iter().map(|notice| {
        if notice.sender_id.is_empty() {
            return Vec::new();
        }
        let mut theirs = chosen.of_user(account, &notice.sender_id);
        theirs.push(Place {
            key: notice.sender_id.clone(),
            member: Some((group.chat_id.clone(), notice.sender.clone())),
            ..own.clone()
        });
        theirs
    });
    let senders = senders.collect();
    (vec![own], senders)
}

/// The photos there are now.
fn photos(
    data: &Path,
    places: &(Vec<Place>, Vec<Vec<Place>>),
) -> (Option<PathBuf>, Vec<Option<PathBuf>>) {
    let first = |of: &Vec<Place>| of.iter().find_map(|place| place.photo(data));
    (first(&places.0), places.1.iter().map(first).collect())
}

/// The notifications as JSON, with the photos kept on this device: `face`, a
/// file, on each, and in a group's on each message; there `who` tells the
/// writers apart. Asks nobody.
pub fn tell(data: &Path, network: &str, told: &[Told]) -> Vec<Value> {
    let chosen = Chosen::read(data);
    told.iter()
        .map(|one| {
            let mut value = json!(one);
            let (face, senders) = photos(data, &places(&chosen, network, one));
            if let Some(face) = face {
                value["face"] = json!(face);
            }
            for (at, face) in senders.into_iter().enumerate() {
                let sender = &one.group.notices[at].sender_id;
                if !sender.is_empty() {
                    value["notices"][at]["who"] =
                        json!(hash(&format!("{}\n{sender}", one.group.account)));
                }
                if let Some(face) = face {
                    value["notices"][at]["face"] = json!(face);
                }
            }
            value
        })
        .collect()
}

/// Asks the accounts for the photos that are missing or old, and answers the
/// notifications that have others now. Connects nothing.
pub async fn look(
    data: &Path,
    network: &str,
    told: Vec<Told>,
    networks: Networks<'_>,
) -> Vec<Told> {
    let chosen = Chosen::read(data);
    let up: Vec<_> = told
        .into_iter()
        .filter(|one| !one.group.notices.is_empty())
        .map(|one| {
            let places = places(&chosen, network, &one);
            let before = photos(data, &places);
            (one, places, before)
        })
        .collect();
    let mut due: Vec<Place> = Vec::new();
    for (_, (chat, senders), _) in &up {
        for place in chat.iter().chain(senders.iter().flatten()) {
            if !due.contains(place) && place.is_due(data) {
                due.push(place.clone());
            }
        }
    }
    let _ = within(ALL, bring(data, &due, networks)).await;
    up.into_iter()
        .filter(|(_, places, before)| photos(data, places) != *before)
        .map(|(one, ..)| one)
        .collect()
}

async fn bring(data: &Path, due: &[Place], networks: Networks<'_>) {
    let mut lists: HashMap<(&str, &str), Option<Vec<ChatPreview>>> = HashMap::new();
    for place in due {
        let Some(network) = networks(&place.network) else {
            continue;
        };
        let account = (place.network.as_str(), place.account.as_str());
        if let Entry::Vacant(list) = lists.entry(account) {
            let asked = within(ONE, network.chat_previews(&place.account)).await;
            list.insert(asked.and_then(Result::ok));
        }
        // An account that is not there says nothing of its photos.
        let Some(Some(chats)) = lists.get(&account) else {
            continue;
        };
        let Some((group, name)) = &place.member else {
            if let Some(chat) = chats.iter().find(|chat| chat.id == place.key) {
                place.take(data, network.as_ref(), photo_of(chat)).await;
            }
            continue;
        };
        // Whoever this account talks to: their chat is on this device.
        let with = chats
            .iter()
            .find(|chat| chat.kind == ChatKind::Dialog && place.is(&chat.id));
        if let Some(photo) = with.and_then(photo_of) {
            place.take(data, network.as_ref(), Some(photo)).await;
            continue;
        }
        let Some(names) = network.name_people() else {
            continue;
        };
        // By their first name; and the first few, as here they may be called
        // what the person calls them.
        let word = name.split_whitespace().next().unwrap_or_default();
        let mut answered = false;
        let mut photo = None;
        for query in [word, ""] {
            let asked = within(ONE, names.mentionable(&place.account, group, query)).await;
            let Some(Ok(people)) = asked else {
                answered = false;
                break;
            };
            answered = true;
            if let Some(them) = people.iter().find(|one| place.is(&one.user)) {
                photo = them.photo;
                break;
            }
            if word.is_empty() {
                break;
            }
        }
        if answered {
            let found = photo.map(|file| (file, None));
            place.take(data, network.as_ref(), found).await;
        }
    }
}

fn photo_of(chat: &ChatPreview) -> Option<(i32, Option<&str>)> {
    chat.photo.map(|file| (file, chat.mini.as_deref()))
}

/// Keeps the photos of the newest chats of `accounts` (network and account)
/// that notify, for when the app is closed; and forgets those of accounts
/// that are gone.
pub async fn ahead(data: &Path, accounts: &[(String, String)], networks: Networks<'_>) {
    forget(data, accounts);
    let each = async {
        for (name, account) in accounts {
            let Some(network) = networks(name) else {
                continue;
            };
            let Some(Ok(mut chats)) = within(ONE, network.chat_previews(account)).await else {
                continue;
            };
            chats.retain(|chat| !chat.muted && !chat.archived && chat.date > 0);
            chats.sort_by_key(|chat| std::cmp::Reverse(chat.date));
            for chat in chats.iter().take(AHEAD) {
                let place = Place {
                    network: name.clone(),
                    account: account.clone(),
                    key: chat.id.clone(),
                    member: None,
                };
                if place.is_due(data) {
                    place.take(data, network.as_ref(), photo_of(chat)).await;
                }
            }
            trim(&folder(data, name, account));
        }
    };
    let _ = within(ALL, each).await;
}

fn forget(data: &Path, accounts: &[(String, String)]) {
    let kept: Vec<PathBuf> = accounts
        .iter()
        .map(|(network, account)| folder(data, network, account))
        .collect();
    let inside = |folder: &Path| -> Vec<PathBuf> {
        let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
        files.map(|file| file.path()).collect()
    };
    for account in inside(&data.join(FOLDER)).iter().flat_map(|of| inside(of)) {
        if !kept.contains(&account) {
            let _ = std::fs::remove_dir_all(account);
        }
    }
}

fn trim(folder: &Path) {
    let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut copies: Vec<(SystemTime, PathBuf)> = files
        .filter_map(|file| Some((file.metadata().ok()?.modified().ok()?, file.path())))
        .collect();
    copies.sort_by_key(|(looked, _)| std::cmp::Reverse(*looked));
    for (_, path) in copies.into_iter().skip(KEPT) {
        let _ = std::fs::remove_file(path);
    }
}
