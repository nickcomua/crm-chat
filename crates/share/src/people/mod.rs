//! The person's own contacts and the people they talk to on several
//! networks (`docs/plans/people.md`): contacts from the phone's address
//! book and from `.vcf` files, which of them each network has (only where
//! the person switched that on), and people joined across accounts. All of
//! it stays in one file on this device (`Hub::people`); nothing here is
//! sent anywhere but to the networks the person chose to ask.
//!
//! The page passes its private chats (`chats`) with every command, so the
//! suggestions are over what it shows now.

pub mod suggest;
pub mod vcard;

use std::path::PathBuf;

use crm_chat_core::{Contact, ContactMatch, Person, Relation};
use crm_chat_network::{Error, Result};
use serde::{Deserialize, Serialize};

use crate::{aside, Hub};
pub use suggest::Reason;

/// A contact as the app keeps it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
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
}

impl Member {
    /// Who they are on their account: the chat, else the user.
    pub fn key(&self) -> String {
        if self.chat.is_empty() {
            format!("{}/{}/u:{}", self.network, self.account, self.user)
        } else {
            format!("{}/{}/c:{}", self.network, self.account, self.chat)
        }
    }

    /// Whether both are one account's same someone.
    pub fn same(&self, other: &Self) -> bool {
        self.network == other.network
            && self.account == other.account
            && ((!self.chat.is_empty() && self.chat == other.chat)
                || (!self.user.is_empty() && self.user == other.user))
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

/// People the person joined: one someone on several accounts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Joined {
    pub id: String,
    pub name: String,
    pub members: Vec<Member>,
}

/// Accounts that may be one person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    /// What `people_dismiss` takes.
    pub key: String,
    pub reason: Reason,
    pub name: String,
    pub members: Vec<Member>,
}

/// What the file keeps.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Stored {
    pub contacts: Vec<Kept>,
    /// The accounts whose network may be asked which contacts it has.
    pub matching: Vec<Place>,
    /// The accounts whose phone's contacts are kept here.
    pub books: Vec<Place>,
    pub matches: Vec<Matched>,
    pub people: Vec<Joined>,
    /// Suggestions the person said are not one person.
    pub dismissed: Vec<String>,
    pub next: u64,
}

/// What every command answers.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Book {
    #[serde(flatten)]
    pub stored: Stored,
    pub suggestions: Vec<Suggestion>,
    /// How many contacts a file added.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub added: Option<usize>,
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
    "people_dismiss",
];

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Args {
    /// The page's private chats now.
    chats: Vec<Member>,
    /// `people_import`: the file's text.
    text: String,
    /// `people_phone`: the address book.
    cards: Vec<Card>,
    /// `people_forget`: one source, or all.
    source: Option<Source>,
    /// `people_matching`, `people_account`.
    network: String,
    account: String,
    on: bool,
    /// `people_join`, and `people_split` of one member.
    members: Vec<Member>,
    member: Option<Member>,
    /// `people_split`: the person.
    person: String,
    /// `people_dismiss`.
    key: String,
}

/// Runs one of [`COMMANDS`]. `now` is in milliseconds.
pub async fn run(hub: &dyn Hub, command: &str, args: Args, now: i64) -> Result<Book> {
    let path = hub.people()?;
    // One change at a time, from reading the file to writing it: a second
    // one would write over what the first added.
    static CHANGING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _one = match command {
        "people_book" => None,
        _ => Some(CHANGING.lock().await),
    };
    let mut stored = load(path.clone()).await?;
    let mut added = None;
    let rematch = match command {
        "people_book" => false,
        "people_import" => {
            let cards = vcard::parse(&args.text);
            if cards.is_empty() {
                return Err(Error::new("No contacts were found in this file."));
            }
            added = Some(add_cards(&mut stored, cards, Source::File));
            true
        }
        "people_phone" => {
            stored.contacts.retain(|kept| kept.source != Source::Phone);
            add_cards(&mut stored, args.cards, Source::Phone);
            true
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
            join(&mut stored, args.members);
            false
        }
        "people_split" => {
            split(&mut stored, &args.person, args.member.as_ref());
            false
        }
        "people_dismiss" => {
            if !stored.dismissed.contains(&args.key) {
                stored.dismissed.push(args.key);
            }
            false
        }
        _ => return Err(Error::unsupported(command)),
    };
    if rematch {
        for place in stored.matching.clone() {
            rematch_place(hub, &mut stored, &place, now).await;
        }
    }
    if command != "people_book" {
        save(path, stored.clone()).await?;
    }
    let suggestions = suggestions_of(&stored, &args.chats);
    Ok(Book {
        stored,
        suggestions,
        added,
    })
}

/// Adds the cards not kept yet; answers how many.
fn add_cards(stored: &mut Stored, cards: Vec<Card>, source: Source) -> usize {
    let mut added = 0;
    for card in cards {
        if stored.contacts.iter().any(|kept| kept.card == card) {
            continue;
        }
        stored.contacts.push(Kept {
            card,
            source,
            account: String::new(),
        });
        added += 1;
    }
    added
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
    let of = |stored: &Stored| -> Vec<Card> {
        let kept = stored.contacts.iter();
        kept.filter(|kept| kept.account == place.account)
            .map(|kept| kept.card.clone())
            .collect()
    };
    let before = of(stored);
    stored.contacts.retain(|kept| kept.account != place.account);
    stored.books.retain(|book| book != place);
    forget_matches(stored, place);
    let Some(found) = found else {
        return !before.is_empty();
    };
    for one in &found {
        let card = Card {
            name: one.person.name.clone(),
            phones: one.person.phones.clone(),
            emails: one.person.emails.clone(),
        };
        let known = stored.contacts.iter().any(|kept| kept.card == card);
        if one.person.relation == Relation::Friend && !known {
            stored.contacts.push(Kept {
                card,
                source: Source::Account,
                account: place.account.clone(),
            });
        }
    }
    stored.books.push(place.clone());
    stored.matches.push(Matched {
        network: place.network.clone(),
        account: place.account.clone(),
        found,
        error: String::new(),
        when: now,
    });
    of(stored) != before
}

/// Asks one account's network which contacts it has, and keeps the answer
/// (or why it could not).
async fn rematch_place(hub: &dyn Hub, stored: &mut Stored, place: &Place, now: i64) {
    let contacts: Vec<Contact> = stored
        .contacts
        .iter()
        .filter(|kept| !kept.card.phones.is_empty())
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

/// Joins the members into one person: a new one, or the person some of
/// them are in already (and the others' people with it).
fn join(stored: &mut Stored, members: Vec<Member>) {
    if members.len() < 2 {
        return;
    }
    let mut person = Joined::default();
    stored.people.retain(|joined| {
        let shares = joined
            .members
            .iter()
            .any(|m| members.iter().any(|n| m.same(n)));
        if shares {
            if person.id.is_empty() {
                person.id.clone_from(&joined.id);
                person.name.clone_from(&joined.name);
            }
            person.members.extend(joined.members.iter().cloned());
        }
        !shares
    });
    for member in members {
        match person.members.iter_mut().find(|m| m.same(&member)) {
            Some(known) => known.absorb(&member),
            None => person.members.push(member),
        }
    }
    if person.id.is_empty() {
        stored.next += 1;
        person.id = format!("p{}", stored.next);
    }
    if person.name.is_empty() {
        person.name = person
            .members
            .iter()
            .map(|m| m.name.trim())
            .find(|name| !name.is_empty())
            .unwrap_or_default()
            .to_owned();
    }
    stored.people.push(person);
}

/// Takes one member out of a person, or splits the person up altogether.
/// A person of one is no person.
fn split(stored: &mut Stored, person: &str, member: Option<&Member>) {
    for joined in &mut stored.people {
        if joined.id == person {
            match member {
                Some(member) => joined.members.retain(|m| !m.same(member)),
                None => joined.members.clear(),
            }
        }
    }
    stored.people.retain(|joined| joined.members.len() >= 2);
}

/// Every someone the suggestions are over, each once: the page's chats,
/// those the networks found, and those already joined.
fn candidates(stored: &Stored, chats: &[Member]) -> Vec<Member> {
    let mut all: Vec<Member> = Vec::new();
    let mut add = |member: Member| match all.iter_mut().find(|m| m.same(&member)) {
        Some(known) => known.absorb(&member),
        None => all.push(member),
    };
    for joined in &stored.people {
        joined.members.iter().cloned().for_each(&mut add);
    }
    chats.iter().cloned().for_each(&mut add);
    for place in &stored.matches {
        for found in &place.found {
            let mut member = Member::of_match(place, found);
            // Everything the contact has: a network found it by one
            // number, another by its other.
            if let Some(card) = card_of(stored, &found.by) {
                member.absorb(&Member {
                    phones: card.phones.clone(),
                    emails: card.emails.clone(),
                    ..Member::default()
                });
            }
            add(member);
        }
    }
    all
}

/// The contact a number or address belongs to.
fn card_of<'a>(stored: &'a Stored, by: &str) -> Option<&'a Card> {
    stored.contacts.iter().map(|kept| &kept.card).find(|card| {
        card.phones.iter().any(|p| suggest::same_phone(p, by))
            || card.emails.iter().any(|e| {
                suggest::email_key(e).is_some() && suggest::email_key(e) == suggest::email_key(by)
            })
    })
}

fn suggestions_of(stored: &Stored, chats: &[Member]) -> Vec<Suggestion> {
    let all = candidates(stored, chats);
    let person_of = |member: &Member| {
        stored
            .people
            .iter()
            .find(|joined| joined.members.iter().any(|m| m.same(member)))
            .map(|joined| joined.id.clone())
    };
    let mut found = suggest::suggestions(&all, person_of, &stored.dismissed);
    // A contact's own name, where the person has one for them.
    for suggestion in &mut found {
        let card = suggestion.members.iter().find_map(|m| {
            m.phones
                .iter()
                .chain(&m.emails)
                .find_map(|by| card_of(stored, by))
        });
        if let Some(card) = card {
            suggestion.name.clone_from(&card.name);
        }
    }
    found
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
mod tests {
    use super::*;

    fn member(network: &str, chat: &str, name: &str) -> Member {
        Member {
            network: network.to_owned(),
            account: "a".to_owned(),
            chat: chat.to_owned(),
            name: name.to_owned(),
            ..Member::default()
        }
    }

    #[test]
    fn joining_merges_people_and_splitting_undoes_it() {
        let mut stored = Stored::default();
        let (a, b, c) = (
            member("telegram", "a:1", "Jane"),
            member("whatsapp", "a:2", "Jane"),
            member("discord", "a:3", "Jane"),
        );
        join(&mut stored, vec![a.clone(), b.clone()]);
        assert_eq!(stored.people.len(), 1);
        assert_eq!(stored.people[0].id, "p1");
        assert_eq!(stored.people[0].name, "Jane");
        // A third joined to one of them is the same person.
        join(&mut stored, vec![b.clone(), c.clone()]);
        assert_eq!(stored.people.len(), 1);
        assert_eq!(stored.people[0].members.len(), 3);
        split(&mut stored, "p1", Some(&c));
        assert_eq!(stored.people[0].members, [a.clone(), b.clone()]);
        // Two left: one more out, and no person is left.
        split(&mut stored, "p1", Some(&b));
        assert!(stored.people.is_empty());
        join(&mut stored, vec![a, b]);
        assert_eq!(stored.people[0].id, "p2");
        split(&mut stored, "p2", None);
        assert!(stored.people.is_empty());
    }

    #[test]
    fn matches_carry_the_contacts_other_numbers_into_suggestions() {
        let mut stored = Stored::default();
        add_cards(
            &mut stored,
            vec![Card {
                name: "Jane from work".into(),
                phones: vec!["+1 555 0101".into(), "+1 555 0109".into()],
                emails: vec![],
            }],
            Source::File,
        );
        let found = |by: &str, user: &str| ContactMatch {
            by: by.to_owned(),
            person: Person {
                user: user.to_owned(),
                name: "Jane".to_owned(),
                ..Person::default()
            },
        };
        stored.matches = vec![
            Matched {
                network: "telegram".into(),
                account: "t".into(),
                found: vec![found("+1 555 0101", "11")],
                ..Matched::default()
            },
            Matched {
                network: "whatsapp".into(),
                account: "w".into(),
                found: vec![found("+1 555 0109", "22")],
                ..Matched::default()
            },
        ];
        let suggestions = suggestions_of(&stored, &[]);
        assert_eq!(suggestions.len(), 1);
        assert_eq!(suggestions[0].reason, Reason::Phone);
        assert_eq!(suggestions[0].name, "Jane from work");
        // The page's chat with the same someone adds its chat to them.
        let chat = Member {
            network: "telegram".into(),
            account: "t".into(),
            chat: "t:11".into(),
            user: "11".into(),
            name: "Jane".into(),
            ..Member::default()
        };
        let suggestions = suggestions_of(&stored, &[chat]);
        assert_eq!(suggestions[0].members.len(), 2);
        assert!(suggestions[0].members.iter().any(|m| m.chat == "t:11"));
    }

    #[test]
    fn the_same_card_is_kept_once() {
        let mut stored = Stored::default();
        let card = Card {
            name: "One".into(),
            phones: vec!["1".into()],
            emails: vec![],
        };
        assert_eq!(
            add_cards(&mut stored, vec![card.clone(), card.clone()], Source::File),
            1
        );
        assert_eq!(add_cards(&mut stored, vec![card], Source::Phone), 0);
    }
}
