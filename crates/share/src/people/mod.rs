//! The person's own contacts and the people they talk to on several
//! networks (`docs/plans/contacts.md`): contacts from the phone's address
//! book and from files, which of them each network has (only where the
//! person switched that on), and who is one person with which accounts and
//! contacts. All of it stays in one file on this device (`Hub::people`);
//! nothing here is sent anywhere but to the networks the person chose to ask.
//!
//! The page passes its private chats, and whom the networks' own lists have
//! (`chats`), with every command: who has the same number is connected by
//! what it shows now, and the suggestions are over them.

#[cfg(not(target_os = "emscripten"))]
pub(crate) mod faces;
pub mod mine;
pub mod moving;
pub mod names;
pub mod persons;
pub mod suggest;
pub mod vcard;

use std::collections::HashMap;
use std::path::PathBuf;

use crm_chat_core::{Contact, ContactMatch, Person, Relation};
use crm_chat_network::{Error, Result};
use serde::{Deserialize, Serialize};

use crate::{aside, Hub};
pub use persons::Joined;
use persons::{change_values, End, Everyone, Undo, ValueChange, Whom};
pub use suggest::Reason;

/// A contact as the app keeps it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Card {
    pub name: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub phones: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub emails: Vec<String>,
}

/// Where a contact came from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    /// The phone's address book, kept up to date while the app may read it.
    Phone,
    /// The phone an account is on (`Kept::account`), kept up to date while
    /// the account is in `Stored::books`.
    Account,
    /// A `.vcf` file.
    #[default]
    File,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Kept {
    #[serde(flatten)]
    pub card: Card,
    pub source: Source,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub account: String,
    /// This app's own, which stays as the contact changes.
    pub id: String,
    /// What the address book knows it by: Android's lookup key, or a
    /// network's id of the person.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub key: String,
    /// Android's number of it, by which it is known when its key changed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contact: Option<i64>,
    /// No longer in the address book, but connected to somebody: should it
    /// come back, it is theirs again.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub gone: bool,
}

/// A contact as the phone hands it over.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PhoneCard {
    #[serde(flatten)]
    card: Card,
    key: String,
    contact: Option<i64>,
}

/// An account of a network.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Place {
    pub network: String,
    pub account: String,
}

/// What one account's network said of the contacts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Matched {
    pub network: String,
    pub account: String,
    pub found: Vec<ContactMatch>,
    /// Why it could not be asked; "" when it answered.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub error: String,
    /// When it was asked (ms).
    pub when: i64,
}

/// Someone on one account: a private chat, or a person a network found.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Member {
    pub network: String,
    pub account: String,
    /// Their private chat, when there is one.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub chat: String,
    /// The network's id of them, when known.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub user: String,
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub username: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub phones: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub emails: Vec<String>,
    /// Why the app connected them by itself; none where the person did, or
    /// where it is the same user of the network.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<Reason>,
}

/// One of the ids someone has on an account.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MemberId {
    pub network: String,
    account: String,
    pub id: String,
}

/// The ids of these networks are one device's alone: the same id on another
/// account is somebody else, and a chat's is not its person's.
const LOCAL_IDS: &[&str] = &["googlemessages"];

impl Member {
    /// Who they are on their account: the chat, else the user.
    pub fn key(&self) -> String {
        if self.chat.is_empty() {
            format!("{}/{}/u:{}", self.network, self.account, self.user)
        } else {
            format!("{}/{}/c:{}", self.network, self.account, self.chat)
        }
    }

    /// The chat's id without its account: on most networks the other's own.
    pub fn peer(&self) -> &str {
        self.chat
            .strip_prefix(&self.account)
            .and_then(|rest| rest.strip_prefix(':'))
            .unwrap_or(&self.chat)
    }

    /// `user:42` in one place is `42` in another.
    fn bare(user: &str) -> &str {
        user.strip_prefix("user:").unwrap_or(user)
    }

    pub fn has_local_ids(&self) -> bool {
        LOCAL_IDS.contains(&self.network.as_str())
    }

    /// What they are known by on their account: by their chat, and by their
    /// user, which some networks say as `user:42` in one place and `42` in
    /// another.
    pub fn ids(&self) -> impl Iterator<Item = MemberId> + '_ {
        let user = Self::bare(&self.user);
        let local = self.has_local_ids();
        [("chat ", self.peer()), ("user ", user)]
            .into_iter()
            .filter(|(_, id)| !id.is_empty())
            .map(move |(kind, id)| MemberId {
                network: self.network.clone(),
                account: self.account.clone(),
                id: if local {
                    format!("{kind}{id}")
                } else {
                    id.to_owned()
                },
            })
    }

    /// Whether both are one account's same someone.
    pub fn same(&self, other: &Self) -> bool {
        self.network == other.network
            && self.account == other.account
            && self.ids().any(|id| other.ids().any(|own| own == id))
    }

    /// The number WhatsApp's id of someone is.
    fn number_in_id(&self) -> Option<String> {
        if self.network != "whatsapp" {
            return None;
        }
        [self.peer(), &self.user].into_iter().find_map(|id| {
            let digits = id.strip_suffix("@s.whatsapp.net")?;
            digits
                .chars()
                .all(|c| c.is_ascii_digit())
                .then(|| format!("+{digits}"))
        })
    }

    /// What the other knows and this does not.
    fn absorb(&mut self, other: &Self) {
        for (mine, theirs) in [
            (&mut self.chat, &other.chat),
            (&mut self.user, &other.user),
            (&mut self.name, &other.name),
            (&mut self.username, &other.username),
        ] {
            if mine.is_empty() {
                mine.clone_from(theirs);
            }
        }
        for (mine, theirs) in [
            (&mut self.phones, &other.phones),
            (&mut self.emails, &other.emails),
        ] {
            for value in theirs {
                if !mine.contains(value) {
                    mine.push(value.clone());
                }
            }
        }
    }

    fn of_match(place: &Matched, found: &ContactMatch) -> Self {
        let Person {
            user,
            name,
            username,
            phones,
            emails,
            chat_id,
            ..
        } = &found.person;
        let mut member = Self {
            network: place.network.clone(),
            account: place.account.clone(),
            chat: chat_id.clone().unwrap_or_default(),
            user: user.clone(),
            name: name.clone(),
            username: username.clone(),
            phones: phones.clone(),
            emails: emails.clone(),
            by: None,
        };
        let by = found.by.trim();
        let list = if by.contains('@') {
            &mut member.emails
        } else {
            &mut member.phones
        };
        if !by.is_empty() && !list.iter().any(|v| v == by) {
            list.push(by.to_owned());
        }
        member
    }
}

/// Who may be one person: one account or contact of each.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    /// The same for the same people, whatever the order.
    pub key: String,
    pub reason: Reason,
    pub name: String,
    pub members: Vec<Member>,
    pub cards: Vec<String>,
    /// Those of them who are kept as people already.
    pub people: Vec<String>,
}

/// What the file keeps.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Stored {
    /// [`VERSION`]; 0 in a file from before the people could be connected by
    /// hand.
    pub version: u32,
    pub contacts: Vec<Kept>,
    /// The accounts whose network may be asked which contacts it has.
    pub matching: Vec<Place>,
    /// The accounts whose phone's contacts are kept here.
    pub books: Vec<Place>,
    pub matches: Vec<Matched>,
    pub people: Vec<Joined>,
    /// The person who uses the app, once a contact held an account of theirs
    /// or something was given to them here.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub me: Option<Joined>,
    /// The accounts logged in here, as the page says them; not kept.
    #[serde(skip)]
    pub own: Vec<mine::Own>,
    /// Who is not one person, as the person said: the app neither connects
    /// nor suggests them.
    pub apart: Vec<(End, End)>,
    /// Of the file's old form: turned-down suggestions whose keys could not
    /// be read.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub dismissed: Vec<String>,
    /// What the last change of who is who can be taken back with.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub undo: Option<Undo>,
    pub next: u64,
}

const VERSION: u32 = 2;

/// The file's name, in the app's data folder.
pub const FILE: &str = ".people.json";

/// What every command answers.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Book {
    pub contacts: Vec<Kept>,
    pub matching: Vec<Place>,
    pub books: Vec<Place>,
    pub matches: Vec<Matched>,
    pub people: Vec<Joined>,
    /// The person's own name, photo and note, and what else was theirs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub me: Option<Joined>,
    pub suggestions: Vec<Suggestion>,
    /// Whether `people_undo` has something to take back.
    pub undo: bool,
    /// How many contacts a file added.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub added: Option<usize>,
    /// The person a command was about, as they are kept now.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub person: Option<String>,
    /// `people_export`: the file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
}

/// The commands, by name.
pub const COMMANDS: &[&str] = &[
    "people_book",
    "people_import",
    "people_phone",
    "people_forget",
    "people_matching",
    "people_account",
    "people_join",
    "people_split",
    "people_apart",
    "people_add",
    "people_change",
    "people_saved",
    "people_delete",
    "people_undo",
    "people_export",
];

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Args {
    /// The page's private chats now, and whom the networks' lists have.
    chats: Vec<Member>,
    /// The accounts logged in here.
    own: Vec<mine::Own>,
    /// `people_import`: the file's text.
    text: String,
    /// `people_phone`: the address book. `people_saved`: a contact the phone
    /// has now, new or with another key.
    cards: Vec<PhoneCard>,
    /// `people_forget`: one source, or all.
    source: Option<Source>,
    /// `people_matching`, `people_account`.
    network: String,
    account: String,
    on: bool,
    /// `people_join` and `people_apart`: who; `people_add`: whom the new
    /// contact is.
    whom: Vec<Whom>,
    /// `people_change`, `people_saved`, `people_delete`.
    who: Whom,
    /// `people_split`: the person, and what comes off them; everything off
    /// each other without it.
    person: String,
    off: Option<End>,
    /// `people_add`, `people_change`: only what is to be another.
    name: Option<String>,
    note: Option<String>,
    photo: Option<String>,
    phones: Vec<ValueChange>,
    emails: Vec<ValueChange>,
    /// `people_delete`: the phone deleted its contact too.
    phone: bool,
}

/// Whether a command says who is who, which can be taken back.
fn is_undone(command: &str) -> bool {
    matches!(
        command,
        "people_join" | "people_split" | "people_apart" | "people_add" | "people_delete"
    )
}

/// Runs one of [`COMMANDS`]. `now` is in milliseconds.
pub async fn run(hub: &dyn Hub, command: &str, args: Args, now: i64) -> Result<Book> {
    let path = hub.people()?;
    // One change at a time, from reading the file to writing it: a second
    // one would write over what the first added. Reading may connect people
    // too.
    static CHANGING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _one = CHANGING.lock().await;
    let mut read = load(path.clone()).await?;
    read.own = args.own;
    let mut stored = read.clone();
    if stored.version < VERSION {
        persons::from_old(&mut stored);
        stored.version = VERSION;
    }
    let chats = args.chats;
    persons::settle(&mut stored, &chats);
    let before = stored.clone();
    let mut person: Option<String> = None;
    let mut file: Option<String> = None;
    let mut added = None;
    let rematch = match command {
        "people_book" => false,
        "people_import" => {
            added = Some(match moving::read(&args.text) {
                Some(moved) => moving::take_in(&mut stored, moved?),
                None => {
                    let cards = vcard::parse(&args.text);
                    if cards.is_empty() {
                        return Err(Error::new("No contacts were found in this file."));
                    }
                    add_cards(&mut stored, cards)
                }
            });
            true
        }
        "people_phone" => {
            let cards = args.cards.into_iter().map(Kept::of_phone).collect();
            replace_cards(&mut stored, Source::Phone, "", cards)
        }
        "people_forget" => {
            stored
                .contacts
                .retain(|kept| args.source.is_some_and(|source| kept.source != source));
            if args.source.is_none_or(|source| source == Source::Account) {
                for book in std::mem::take(&mut stored.books) {
                    forget_matches(&mut stored, &book);
                }
            }
            true
        }
        "people_matching" => {
            let place = Place {
                network: args.network,
                account: args.account,
            };
            stored.matching.retain(|p| *p != place);
            forget_matches(&mut stored, &place);
            if !args.on {
                persons::forget_told(&mut stored, &place.network, &place.account);
            }
            if args.on {
                stored.matching.push(place.clone());
                rematch_place(hub, &mut stored, &place, now).await;
            }
            false
        }
        "people_account" => {
            let place = Place {
                network: args.network,
                account: args.account,
            };
            // First what may fail: the contacts kept stay then.
            let found = if args.on {
                phone_book(hub, &place).await?
            } else {
                Vec::new()
            };
            take_book(&mut stored, &place, args.on.then_some(found), now)
        }
        "people_join" => {
            person = persons::join(&mut stored, &args.whom);
            false
        }
        "people_split" => {
            persons::split(&mut stored, &args.person, args.off.as_ref());
            person = Some(args.person);
            false
        }
        "people_apart" => {
            persons::not_the_same(&mut stored, &args.whom);
            false
        }
        "people_add" => {
            let id = persons::next_id(&mut stored);
            stored.people.push(Joined {
                id: id.clone(),
                ..Joined::default()
            });
            let new = Whom {
                person: id,
                ..Whom::default()
            };
            let whom: Vec<Whom> = std::iter::once(new).chain(args.whom).collect();
            person = persons::join(&mut stored, &whom);
            if let Some(at) = whom
                .first()
                .and_then(|w| persons::person_at(&mut stored, w))
            {
                change(
                    &mut stored,
                    at,
                    &Change {
                        name: args.name,
                        note: args.note,
                        photo: args.photo,
                        phones: args.phones,
                        emails: args.emails,
                    },
                );
            }
            true
        }
        "people_change" => {
            let numbers = !args.phones.is_empty();
            let to = Change {
                name: args.name,
                note: args.note,
                photo: args.photo,
                phones: args.phones,
                emails: args.emails,
            };
            if args.who.person == mine::ME {
                change_me(&mut stored, &to);
            } else {
                let at = persons::person_at(&mut stored, &args.who)
                    .ok_or_else(|| Error::new("This contact is no longer here."))?;
                person = Some(stored.people[at].id.clone());
                change(&mut stored, at, &to);
            }
            numbers
        }
        "people_saved" => {
            person = saved_on_phone(&mut stored, &args.who, args.cards);
            false
        }
        "people_delete" => {
            delete(&mut stored, &args.who, args.phone);
            true
        }
        "people_undo" => {
            if let Some(undo) = stored.undo.take() {
                undo.apply(&mut stored);
            }
            false
        }
        "people_export" => {
            file = Some(moving::write(&stored)?);
            false
        }
        _ => return Err(Error::unsupported(command)),
    };
    if rematch {
        for place in stored.matching.clone() {
            rematch_place(hub, &mut stored, &place, now).await;
        }
    }
    persons::settle(&mut stored, &chats);
    persons::connect_alike(&mut stored, &chats);
    persons::settle(&mut stored, &chats);
    if is_undone(command) {
        stored.undo = Some(Undo::between(&before, &stored));
    } else if !matches!(command, "people_book" | "people_export") {
        // What came after it would be lost with it.
        stored.undo = None;
    }
    if stored != read {
        save(path, stored.clone()).await?;
    }
    let mut everyone = Everyone::of(&stored, &chats);
    let mut suggestions = suggest::suggestions(&mut everyone);
    suggestions.retain(|suggestion| !stored.dismissed.contains(&suggestion.key));
    let person = person.filter(|id| stored.people.iter().any(|p| p.id == *id));
    Ok(Book {
        contacts: stored.contacts.into_iter().filter(|c| !c.gone).collect(),
        matching: stored.matching,
        books: stored.books,
        matches: stored.matches,
        people: stored.people,
        me: stored.me,
        suggestions,
        undo: stored.undo.is_some(),
        added,
        person,
        file,
    })
}

struct Change {
    name: Option<String>,
    note: Option<String>,
    photo: Option<String>,
    phones: Vec<ValueChange>,
    emails: Vec<ValueChange>,
}

/// "Me" has a name, a photo and a note of its own; its numbers are the
/// accounts'.
fn change_me(stored: &mut Stored, to: &Change) {
    let me = stored.me.get_or_insert_with(|| Joined {
        id: mine::ME.to_owned(),
        ..Joined::default()
    });
    give(me, to);
    me.name.clone_from(&me.own_name);
}

/// The name, the note and the photo.
fn give(person: &mut Joined, to: &Change) {
    if let Some(name) = &to.name {
        name.trim().clone_into(&mut person.own_name);
    }
    if let Some(note) = &to.note {
        note.trim().clone_into(&mut person.note);
    }
    if let Some(photo) = &to.photo {
        person.photo.clone_from(photo);
    }
}

fn change(stored: &mut Stored, at: usize, to: &Change) {
    let cards: Vec<&Card> = stored
        .contacts
        .iter()
        .filter(|kept| stored.people[at].cards.contains(&kept.id))
        .map(|kept| &kept.card)
        .collect();
    let phones: Vec<String> = cards.iter().flat_map(|c| c.phones.clone()).collect();
    let emails: Vec<String> = cards.iter().flat_map(|c| c.emails.clone()).collect();
    let person = &mut stored.people[at];
    give(person, to);
    change_values(&mut person.phones, &mut person.hidden, &phones, &to.phones);
    change_values(&mut person.emails, &mut person.hidden, &emails, &to.emails);
}

/// The phone has the change: its contact goes by another key, or is new and
/// the person's.
fn saved_on_phone(stored: &mut Stored, who: &Whom, cards: Vec<PhoneCard>) -> Option<String> {
    let new = Kept::of_phone(cards.into_iter().next()?);
    let known = stored
        .contacts
        .iter_mut()
        .find(|kept| kept.source == Source::Phone && kept.id == who.card);
    let card = match known {
        Some(kept) => {
            kept.key = new.key;
            kept.id.clone()
        }
        None => {
            let id = persons::next_card(stored);
            stored.contacts.push(Kept {
                id: id.clone(),
                ..new
            });
            id
        }
    };
    let theirs = Whom {
        card,
        ..Whom::default()
    };
    persons::join(stored, &[who.clone(), theirs])
}

/// Forgets what is kept of someone. Their chats stay, and so does a contact
/// in an address book, unless the phone deleted it (`phone`).
fn delete(stored: &mut Stored, who: &Whom, phone: bool) {
    let cards = match persons::person_at(stored, who) {
        Some(at) => stored.people.remove(at).cards,
        // A contact that is nobody's yet.
        None => vec![who.card.clone()],
    };
    stored.contacts.retain(|kept| {
        !cards.contains(&kept.id)
            || match kept.source {
                Source::File => false,
                Source::Phone => !phone && !kept.gone,
                Source::Account => true,
            }
    });
}

impl Kept {
    fn of_phone(card: PhoneCard) -> Self {
        Self {
            card: card.card,
            source: Source::Phone,
            key: card.key,
            contact: card.contact,
            ..Self::default()
        }
    }
}

/// Adds a file's cards not kept yet; answers how many.
fn add_cards(stored: &mut Stored, cards: Vec<Card>) -> usize {
    let mut added = 0;
    for card in cards {
        if card_kept(stored, &card).is_none() {
            add_card(stored, card);
            added += 1;
        }
    }
    added
}

fn card_kept(stored: &Stored, card: &Card) -> Option<String> {
    let kept = stored.contacts.iter().find(|kept| kept.card == *card)?;
    Some(kept.id.clone())
}

fn add_card(stored: &mut Stored, card: Card) -> String {
    let id = persons::next_card(stored);
    stored.contacts.push(Kept {
        card,
        id: id.clone(),
        ..Kept::default()
    });
    id
}

/// Puts an address book as it is now in place of what was kept of it. Each
/// contact is known again by its key, by its number, or by being the same,
/// so whom it is connected to stays. Answers whether anything changed.
fn replace_cards(stored: &mut Stored, source: Source, account: &str, new: Vec<Kept>) -> bool {
    let (old, others): (Vec<Kept>, Vec<Kept>) = std::mem::take(&mut stored.contacts)
        .into_iter()
        .partition(|kept| kept.source == source && kept.account == account);
    stored.contacts = others;
    let mut by_key: HashMap<&str, usize> = HashMap::new();
    let mut by_number: HashMap<i64, usize> = HashMap::new();
    let mut by_card: HashMap<&Card, usize> = HashMap::new();
    for (at, kept) in old.iter().enumerate() {
        if !kept.key.is_empty() {
            by_key.entry(&kept.key).or_insert(at);
        }
        if let Some(number) = kept.contact {
            by_number.entry(number).or_insert(at);
        }
        by_card.entry(&kept.card).or_insert(at);
    }
    let elsewhere: std::collections::HashSet<Card> = stored
        .contacts
        .iter()
        .map(|kept| kept.card.clone())
        .collect();
    let mut taken = vec![false; old.len()];
    let mut now: Vec<Kept> = Vec::new();
    // First those that are sure, so that none of them loses its place to one
    // that only looks like it.
    let mut places: Vec<Option<usize>> = new
        .iter()
        .map(|kept| {
            let at = by_key.get(kept.key.as_str()).copied()?;
            (!std::mem::replace(&mut taken[at], true)).then_some(at)
        })
        .collect();
    for (kept, place) in new.iter().zip(&mut places) {
        if place.is_none() {
            let number = kept.contact.and_then(|number| by_number.get(&number));
            let like = |at: &&usize| alike(&old[**at].card, &kept.card);
            let at = number
                .filter(like)
                .into_iter()
                .chain(by_card.get(&kept.card))
                .copied()
                .find(|&at| !taken[at]);
            if let Some(at) = at {
                taken[at] = true;
                *place = Some(at);
            }
        }
    }
    renamed(&old, &new, &mut taken, &mut places);
    for (kept, place) in new.into_iter().zip(places) {
        // One that another address book or a file has just so is kept once.
        if place.is_none() && elsewhere.contains(&kept.card) {
            continue;
        }
        let id = match place {
            Some(at) => {
                follow(&mut stored.people, &old[at], &kept);
                old[at].id.clone()
            }
            None => persons::next_card(stored),
        };
        now.push(Kept {
            id,
            account: account.to_owned(),
            ..kept
        });
    }
    let changed = {
        let mut was: Vec<&Card> = old.iter().filter(|k| !k.gone).map(|k| &k.card).collect();
        let mut is: Vec<&Card> = now.iter().map(|k| &k.card).collect();
        was.sort_unstable();
        is.sort_unstable();
        was != is
    };
    stored.contacts.extend(now);
    // [`persons::settle`] lets go of those connected to nobody.
    let gone = old.into_iter().zip(taken).filter(|(_, taken)| !taken);
    stored
        .contacts
        .extend(gone.map(|(kept, _)| Kept { gone: true, ..kept }));
    changed
}

/// An account's phone says its contacts without a key of theirs: one with
/// another name now is known by a number that only it has, then and now.
fn renamed(old: &[Kept], new: &[Kept], taken: &mut [bool], places: &mut [Option<usize>]) {
    fn by_number<'a>(
        cards: impl Iterator<Item = (usize, &'a Kept)>,
    ) -> HashMap<&'a str, Option<usize>> {
        let mut found: HashMap<&str, Option<usize>> = HashMap::new();
        for (at, kept) in cards {
            for phone in &kept.card.phones {
                found
                    .entry(phone)
                    .and_modify(|known| *known = known.filter(|one| *one == at))
                    .or_insert(Some(at));
            }
        }
        found
    }
    let was = by_number(old.iter().enumerate().filter(|(_, kept)| !kept.gone));
    let is = by_number(new.iter().enumerate());
    for (at, kept) in new.iter().enumerate() {
        if places[at].is_some() || !kept.key.is_empty() {
            continue;
        }
        let place = kept.card.phones.iter().find_map(|phone| {
            let before = was.get(phone.as_str()).copied().flatten()?;
            let alone = is.get(phone.as_str()).copied().flatten().is_some();
            (alone && !taken[before]).then_some(before)
        });
        if let Some(before) = place {
            taken[before] = true;
            places[at] = Some(before);
        }
    }
}

/// Whether two cards may be one contact that was changed.
fn alike(a: &Card, b: &Card) -> bool {
    a.name == b.name
        || a.phones.iter().any(|value| b.phones.contains(value))
        || a.emails.iter().any(|value| b.emails.contains(value))
}

/// A name or a number that was given here and written to the phone is the
/// phone's too: changed there, it changes here.
fn follow(people: &mut [Joined], old: &Kept, new: &Kept) {
    let Some(person) = people.iter_mut().find(|p| p.cards.contains(&old.id)) else {
        return;
    };
    if !person.own_name.is_empty() && person.own_name == old.card.name {
        person.own_name.clone_from(&new.card.name);
    }
    person
        .phones
        .retain(|v| !old.card.phones.contains(v) || new.card.phones.contains(v));
    person
        .emails
        .retain(|v| !old.card.emails.contains(v) || new.card.emails.contains(v));
}

fn forget_matches(stored: &mut Stored, place: &Place) {
    stored
        .matches
        .retain(|m| m.network != place.network || m.account != place.account);
}

async fn phone_book(hub: &dyn Hub, place: &Place) -> Result<Vec<ContactMatch>> {
    let network = hub.network(&place.network)?;
    let book = network
        .address_book()
        .ok_or_else(|| Error::new("This network has no contacts of a phone."))?;
    book.phone_book(&place.account).await
}

/// Puts the contacts of an account's phone in place of those kept of it; none
/// at all with `None`. Answers whether the contacts are others now: only then
/// are the other networks asked again.
fn take_book(
    stored: &mut Stored,
    place: &Place,
    found: Option<Vec<ContactMatch>>,
    now: i64,
) -> bool {
    stored.books.retain(|book| book != place);
    forget_matches(stored, place);
    let Some(found) = found else {
        let count = stored.contacts.len();
        stored.contacts.retain(|kept| kept.account != place.account);
        persons::forget_told(stored, &place.network, &place.account);
        return stored.contacts.len() != count;
    };
    let mut cards: Vec<Kept> = Vec::new();
    for one in &found {
        let card = Card {
            name: one.person.name.clone(),
            phones: one.person.phones.clone(),
            emails: one.person.emails.clone(),
        };
        // One contact comes once for each of its numbers.
        if one.person.relation == Relation::Friend && !cards.iter().any(|kept| kept.card == card) {
            cards.push(Kept {
                card,
                source: Source::Account,
                ..Kept::default()
            });
        }
    }
    let changed = replace_cards(stored, Source::Account, &place.account, cards);
    stored.books.push(place.clone());
    stored.matches.push(Matched {
        network: place.network.clone(),
        account: place.account.clone(),
        found,
        error: String::new(),
        when: now,
    });
    changed
}

/// Asks one account's network which contacts it has, and keeps the answer
/// (or why it could not).
async fn rematch_place(hub: &dyn Hub, stored: &mut Stored, place: &Place, now: i64) {
    let contacts: Vec<Contact> = stored
        .contacts
        .iter()
        .filter(|kept| !kept.gone && !kept.card.phones.is_empty())
        .map(|kept| Contact {
            name: kept.card.name.clone(),
            phones: kept.card.phones.clone(),
            user: String::new(),
        })
        .collect();
    let answer = if contacts.is_empty() {
        Ok(Vec::new())
    } else {
        ask(hub, place, &contacts).await
    };
    let (found, error) = match answer {
        Ok(found) => (found, String::new()),
        Err(error) => (Vec::new(), error.to_string()),
    };
    forget_matches(stored, place);
    stored.matches.push(Matched {
        network: place.network.clone(),
        account: place.account.clone(),
        found,
        error,
        when: now,
    });
}

async fn ask(hub: &dyn Hub, place: &Place, contacts: &[Contact]) -> Result<Vec<ContactMatch>> {
    let network = hub.network(&place.network)?;
    let matcher = network
        .match_contact()
        .ok_or_else(|| Error::new("This network cannot say which contacts it has."))?;
    matcher.match_contacts(&place.account, contacts).await
}

async fn load(path: PathBuf) -> Result<Stored> {
    aside(move || match std::fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|error| Error::new(format!("The contacts file is damaged: {error}"))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Stored::default()),
        Err(error) => Err(Error::new(format!(
            "The contacts could not be read: {error}"
        ))),
    })
    .await
}

async fn save(path: PathBuf, stored: Stored) -> Result<()> {
    aside(move || {
        let bytes = serde_json::to_vec(&stored).map_err(|error| Error::new(error.to_string()))?;
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)
                .map_err(|error| Error::new(format!("The contacts could not be kept: {error}")))?;
        }
        crm_chat_network::whole::write(&path, &bytes)
            .map_err(|error| Error::new(format!("The contacts could not be kept: {error}")))
    })
    .await
}

#[cfg(test)]
mod tests;
