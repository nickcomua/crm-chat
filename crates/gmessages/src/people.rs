//! Who is on the phone: its contacts, typed numbers, the conversations begun
//! with them, and their pictures.
//!
//! Someone is named by the id the phone has for them in conversations and
//! contacts; a number nobody there has is named `tel:<number>`.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use crm_chat_account_kit::model::Chat;
use crm_chat_core::{Contact, ContactMatch, Person, PersonAction, PhotoPage, Relation};
use crm_chat_network::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::client::{lock, Phone};
use crate::wire::{self, Action};

/// How long the phone's contacts are held before they are asked for again.
const FRESH: Duration = Duration::from_secs(300);
/// Pages of contacts asked for at most, of 50 or more each.
const PAGES: usize = 200;
/// People a search answers at most.
const FOUND: usize = 50;
/// Of those written to most, as many as Messages for web asks for.
const TOP: i32 = 8;
/// Chats whose people's pictures are fetched after connecting, and how many
/// the phone is asked for at a time.
const FACES: usize = 50;
const FACES_AT_ONCE: usize = 10;

/// Kept with the account: the phone's contacts, for while it does not answer.
const CONTACTS: &str = "contacts";

const TYPED: &str = "tel:";
/// The phone's answer that these people make an RCS group.
const AS_RCS_GROUP: i32 = 3;

/// A number as a person types it, without what only makes it readable;
/// `None` when it is none. Short ones are services'.
pub fn typed_number(text: &str) -> Option<String> {
    let text = text.trim();
    let digits: String = text
        .chars()
        .filter(|c| !matches!(c, ' ' | '\u{a0}' | '-' | '.' | '/' | '(' | ')'))
        .collect();
    let bare = digits.strip_prefix('+').unwrap_or(&digits);
    let good = (3..=15).contains(&bare.len()) && bare.bytes().all(|b| b.is_ascii_digit());
    good.then_some(digits)
}

fn digits(text: &str) -> String {
    text.chars().filter(char::is_ascii_digit).collect()
}

/// How well someone answers a search: lower is better, `None` not at all.
fn fit(name: &str, number: &str, query: &str) -> Option<u8> {
    let (name, query) = (name.to_lowercase(), query.trim().to_lowercase());
    if query.is_empty() {
        return None;
    }
    if name.starts_with(&query) {
        return Some(0);
    }
    if name.split_whitespace().any(|word| word.starts_with(&query)) {
        return Some(1);
    }
    if name.contains(&query) {
        return Some(2);
    }
    // Any part of a number, once it says enough.
    let wanted = typed_number(&query).map(|number| digits(&number))?;
    let number = digits(number);
    // At home a number begins with a 0 that it does not have abroad.
    let at_home = wanted.strip_prefix('0').filter(|rest| rest.len() > 5);
    (number.contains(&wanted) || at_home.is_some_and(|rest| number.ends_with(rest))).then_some(3)
}

/// Someone the phone knows, or a number typed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Someone {
    pub user: String,
    pub name: String,
    pub number: String,
    /// The number as the phone shows it.
    shown: String,
    /// The phone's id of their contact; "" for one who is none.
    contact: String,
}

impl Someone {
    fn typed(number: &str) -> Self {
        Self {
            user: format!("{TYPED}{number}"),
            name: number.to_owned(),
            number: number.to_owned(),
            ..Self::default()
        }
    }

    /// As [`crate::convert`] keeps them with a chat.
    pub(crate) fn kept(value: &Value) -> Self {
        let text = |key: &str| value[key].as_str().unwrap_or_default().to_owned();
        Self {
            user: text("id"),
            name: text("name"),
            number: text("number"),
            shown: text("shown"),
            contact: text("contact"),
        }
    }

    pub(crate) fn contact(contact: &wire::Contact) -> Option<Self> {
        let number = contact.number.clone().unwrap_or_default();
        let shown = number.shown.unwrap_or_default();
        let number = [number.number, number.again, shown.clone()]
            .into_iter()
            .find(|number| !number.is_empty())?;
        let mut someone = Self::typed(&number);
        if !contact.person.is_empty() {
            someone.user.clone_from(&contact.person);
        }
        let names = [&contact.name, &contact.other_name, &shown];
        if let Some(name) = names.into_iter().find(|name| !name.is_empty()) {
            someone.name.clone_from(name);
        }
        someone.shown = shown;
        someone.contact.clone_from(&contact.id);
        Some(someone)
    }

    /// The number as people read it.
    fn readable(&self) -> &str {
        if self.shown.is_empty() {
            &self.number
        } else {
            &self.shown
        }
    }

    pub(crate) fn person(self, chat: Option<&Chat>) -> Person {
        let blocked = chat.is_some_and(|chat| chat.extra["blocked"] == true);
        let number = self.readable().to_owned();
        Person {
            user: self.user,
            name: self.name,
            phones: Some(number).into_iter().filter(|n| !n.is_empty()).collect(),
            photo: chat.and_then(|chat| chat.photo),
            relation: if blocked {
                Relation::Blocked
            } else {
                Relation::None
            },
            // The phone blocks someone from their conversation.
            actions: match (chat, blocked) {
                (None, _) => Vec::new(),
                (Some(_), true) => vec![PersonAction::Unblock],
                (Some(_), false) => vec![PersonAction::Block],
            },
            chat_id: chat
                .filter(|chat| chat.listed())
                .map(|chat| chat.id.clone()),
            ..Person::default()
        }
    }
}

/// The phone's contacts, as of a moment ago.
pub(crate) struct Book {
    at: Instant,
    contacts: Vec<wire::Contact>,
}

/// The private chats by whom they are with. Of several with one person the
/// one in the chat list counts, else the one they are blocked in, else the
/// latest.
pub(crate) fn private(rows: Vec<Chat>) -> HashMap<String, Chat> {
    let rank = |row: &Chat| (row.listed(), row.extra["blocked"] == true, row.date);
    let mut with: HashMap<String, Chat> = HashMap::new();
    for row in rows {
        let Some(user) = row.extra["with"]["id"].as_str().filter(|_| !row.group) else {
            continue;
        };
        if with.get(user).is_none_or(|held| rank(held) < rank(&row)) {
            with.insert(user.to_owned(), row);
        }
    }
    with
}

/// What a chat is called that has no name of its own.
fn title_of(chat: &Chat) -> String {
    let group = chat.extra["people"].as_array().into_iter().flatten();
    let people = group.chain(chat.extra.get("with"));
    let names: Vec<&str> = people.filter_map(|one| one["name"].as_str()).collect();
    names.join(", ")
}

impl Phone {
    /// The one-to-one conversation with someone, also a blocked one.
    pub(crate) fn with(&self, user: &str) -> Result<Option<Chat>> {
        Ok(private(self.hub.chats()?).remove(user))
    }

    /// The phone's contacts, every page of them, as Messages for web asks
    /// for them when a conversation is begun there.
    async fn contacts(&self) -> Result<Vec<wire::Contact>> {
        let mut book = self.book.lock().await;
        if let Some(book) = book.as_ref().filter(|book| book.at.elapsed() < FRESH) {
            return Ok(book.contacts.clone());
        }
        self.awake().await?;
        let mut contacts = Vec::new();
        let mut seen = HashSet::from([String::new()]);
        let mut page = String::new();
        for _ in 0..PAGES {
            let answer: wire::Contacts = self
                .ask(
                    Action::ListContacts,
                    &wire::ListContacts {
                        page,
                        one: 1,
                        most: 350,
                        count: 50,
                    },
                )
                .await?;
            contacts.extend(answer.contacts);
            page = answer.next;
            if !seen.insert(page.clone()) {
                break;
            }
        }
        *book = Some(Book {
            at: Instant::now(),
            contacts: contacts.clone(),
        });
        Ok(contacts)
    }

    /// The phone's contacts changed: asked for anew when next wanted.
    pub(crate) async fn contacts_changed(&self) {
        *self.book.lock().await = None;
        self.book_changed.notify_one();
    }

    /// Keeps the phone's contacts, and gives people in chats and groups the
    /// names they have now.
    pub(crate) async fn refresh_contacts(&self) -> Result<()> {
        let contacts = self.contacts().await?;
        let mut people: Vec<Someone> = contacts.iter().filter_map(Someone::contact).collect();
        people.sort_by(|a, b| (&a.contact, &a.number).cmp(&(&b.contact, &b.number)));
        let text = json!(people).to_string();
        if self.hub.kept(CONTACTS).as_deref() == Some(&text) {
            return Ok(());
        }
        self.rename(&people)?;
        self.hub.keep(CONTACTS, &text)?;
        self.hub.contacts_changed();
        Ok(())
    }

    fn rename(&self, people: &[Someone]) -> Result<()> {
        let now: HashMap<&str, &Someone> =
            people.iter().map(|one| (one.user.as_str(), one)).collect();
        let mut named: Vec<Someone> = Vec::new();
        let mut rename = |value: &mut Value| {
            let kept = Someone::kept(value);
            let mut new = kept.clone();
            match now.get(kept.user.as_str()) {
                Some(contact) => {
                    new.name.clone_from(&contact.name);
                    new.contact.clone_from(&contact.contact);
                }
                // No contact any more: the number is what is left.
                None if !kept.contact.is_empty() => {
                    new.contact.clear();
                    new.name = kept.readable().to_owned();
                }
                None => {}
            }
            if new != kept {
                value["name"] = json!(new.name);
                value["contact"] = json!(new.contact);
                named.push(new);
            }
        };
        let mut rows = self.hub.chats()?;
        rows.retain_mut(|row| {
            let before = row.clone();
            let old = title_of(row);
            if let Some(with) = row.extra.get_mut("with") {
                rename(with);
            }
            if let Some(group) = row.extra.get_mut("people").and_then(Value::as_array_mut) {
                group.iter_mut().for_each(&mut rename);
            }
            // A group's own name stays.
            if row.title == old {
                row.title = title_of(row);
            }
            *row != before
        });
        self.hub.batch(|batch| {
            for one in &named {
                batch.person(&one.user, &one.name)?;
                if !one.number.is_empty() {
                    batch.person(&one.number, &one.name)?;
                }
            }
            for new in &rows {
                batch.chat(&new.id, |row| {
                    row.title.clone_from(&new.title);
                    for key in ["with", "people"] {
                        if let Some(value) = new.extra.get(key) {
                            row.extra[key] = value.clone();
                        }
                    }
                })?;
            }
            Ok(())
        })
    }

    /// The phone's contacts for the app's own, and those written to who are
    /// none, by number. What is kept answers at once: `LiveEvent::Contacts`
    /// follows where the phone has something newer.
    pub(crate) async fn phone_contacts(&self) -> Result<Vec<ContactMatch>> {
        if self.hub.kept(CONTACTS).is_none() {
            self.refresh_contacts().await?;
        }
        let kept = self.hub.kept(CONTACTS).unwrap_or_default();
        let people: Vec<Someone> = serde_json::from_str(&kept).unwrap_or_default();
        let with = private(self.hub.chats()?);
        let mut numbers: HashMap<String, Vec<String>> = HashMap::new();
        for one in &people {
            let phones = numbers.entry(one.contact.clone()).or_default();
            phones.push(one.readable().to_owned());
        }
        let met = with.values().map(|row| Someone::kept(&row.extra["with"]));
        let known: HashSet<&str> = people.iter().map(|one| one.user.as_str()).collect();
        let met: Vec<Someone> = met
            .filter(|one| !one.number.is_empty() && !known.contains(one.user.as_str()))
            .collect();
        let of = |one: &Someone, contact: bool| {
            let by = one.readable().to_owned();
            let mut person = one.clone().person(with.get(&one.user));
            if contact {
                person.relation = Relation::Friend;
                let all = numbers
                    .get(&one.contact)
                    .filter(|_| !one.contact.is_empty());
                person.phones = all.cloned().unwrap_or_else(|| vec![by.clone()]);
            }
            ContactMatch { by, person }
        };
        let contacts = people.iter().map(|one| of(one, true));
        Ok(contacts
            .chain(met.iter().map(|one| of(one, false)))
            .collect())
    }

    /// Whom the phone says one writes to most, as Messages for web asks
    /// before a new conversation.
    pub(crate) async fn top(&self) -> Result<Vec<Person>> {
        self.awake().await?;
        let answer: wire::TopContacts = self
            .ask(
                Action::ListTopContacts,
                &wire::ListTopContacts { count: TOP },
            )
            .await?;
        let with = private(self.hub.chats()?);
        let mut seen = HashSet::new();
        let people = answer.contacts.iter().filter_map(Someone::contact);
        Ok(people
            .filter(|one| seen.insert(one.user.clone()))
            .map(|one| {
                let chat = with.get(&one.user);
                one.person(chat)
            })
            .collect())
    }

    /// The phone's contacts, each with all its numbers. Nothing of them is
    /// kept here, unlike [`Self::phone_contacts`].
    pub(crate) async fn cards(&self) -> Result<Vec<Contact>> {
        let contacts = self.contacts().await?;
        let mut cards: Vec<(String, Contact)> = Vec::new();
        for one in contacts.iter().filter_map(Someone::contact) {
            let number = one.readable().to_owned();
            let same = cards
                .iter_mut()
                .find(|(id, _)| !id.is_empty() && *id == one.contact);
            match same {
                Some((_, card)) if card.phones.contains(&number) => {}
                Some((_, card)) => card.phones.push(number),
                None => {
                    let card = Contact {
                        name: one.name,
                        phones: vec![number],
                        user: one.user,
                    };
                    cards.push((one.contact, card));
                }
            }
        }
        let mut cards: Vec<Contact> = cards.into_iter().map(|(_, card)| card).collect();
        cards.sort_by_cached_key(|card| card.name.to_lowercase());
        Ok(cards)
    }

    /// The chat with a contact: any number can be written to.
    pub(crate) async fn chat_of(&self, contact: &Contact) -> Result<String> {
        if !contact.user.is_empty() {
            return self.chat_with(&contact.user).await;
        }
        let number = contact.phones.iter().find_map(|phone| typed_number(phone));
        let number = number.ok_or_else(|| Error::new("This contact has no number"))?;
        self.chat_with(&format!("{TYPED}{number}")).await
    }

    /// Among the phone's contacts, and a number as it was typed.
    pub(crate) async fn search(&self, query: &str) -> Result<Vec<Person>> {
        let typed = typed_number(query);
        let contacts = match self.contacts().await {
            Ok(contacts) => contacts,
            // A number needs no contact.
            Err(error) if typed.is_some() => {
                tracing::debug!("the contacts were not fetched: {error}");
                Vec::new()
            }
            Err(error) => return Err(error),
        };
        let with = private(self.hub.chats()?);
        // Someone written to who is no contact is found too.
        let met = with
            .values()
            .map(|row| Someone::kept(&row.extra["with"]))
            .filter(|someone| someone.contact.is_empty());
        let mut found: Vec<(u8, Someone)> = contacts
            .iter()
            .filter_map(Someone::contact)
            .chain(met)
            .filter_map(|one| Some((fit(&one.name, &one.number, query)?, one)))
            .collect();
        found.sort_by_cached_key(|(fit, one)| (*fit, one.name.to_lowercase(), one.number.clone()));
        let mut seen = HashSet::new();
        found.retain(|(_, one)| seen.insert(one.user.clone()));
        found.truncate(FOUND);
        if let Some(number) = typed {
            if !found.iter().any(|(_, one)| one.number == number) {
                found.insert(0, (0, Someone::typed(&number)));
            }
        }
        Ok(found
            .into_iter()
            .map(|(_, one)| {
                let chat = with.get(&one.user);
                one.person(chat)
            })
            .collect())
    }

    /// By a chat, a group they are in, or the phone's contacts.
    pub(crate) async fn someone(&self, user: &str) -> Result<Someone> {
        let typed = user.strip_prefix(TYPED);
        let is = |one: &Someone| match typed {
            Some(number) => one.number == number,
            None => one.user == user,
        };
        let rows = self.hub.chats()?;
        let kept = rows.iter().flat_map(|row| {
            let group = row.extra["people"].as_array().into_iter().flatten();
            group.chain(row.extra.get("with"))
        });
        // The same people of a private chat first: it is what they are known
        // by for good.
        let known = kept.map(Someone::kept).find(|one| is(one));
        if let Some(known) = known.filter(|one| !one.number.is_empty()) {
            return Ok(known);
        }
        let contacts = self.contacts().await;
        if let Ok(contacts) = &contacts {
            let mut contacts = contacts.iter().filter_map(Someone::contact);
            if let Some(found) = contacts.find(|one| is(one)) {
                return Ok(found);
            }
        }
        match typed {
            Some(number) => Ok(Someone::typed(number)),
            None => {
                contacts?;
                Err(Error::new(
                    "Your phone does not know them any more: look for them by number",
                ))
            }
        }
    }

    pub(crate) async fn who(&self, user: &str) -> Result<Person> {
        let someone = self.someone(user).await?;
        let chat = self.with(&someone.user)?;
        Ok(someone.person(chat.as_ref()))
    }

    /// Asks the phone for the conversation with these numbers, which it makes
    /// when there is none.
    async fn converse(&self, numbers: Vec<String>, name: Option<&str>) -> Result<String> {
        self.awake().await?;
        let group = numbers.len() > 1;
        let mut ask = wire::Converse {
            numbers: numbers
                .into_iter()
                .map(|number| wire::Number {
                    kind: 2,
                    again: number.clone(),
                    number,
                    shown: None,
                })
                .collect(),
            name: name.filter(|name| !name.is_empty()).map(str::to_owned),
            rcs_group: None,
        };
        let mut answer: wire::Conversed = self.ask(Action::Converse, &ask).await?;
        if group && answer.status == AS_RCS_GROUP {
            ask.name.get_or_insert_default();
            ask.rcs_group = Some(true);
            answer = self.ask(Action::Converse, &ask).await?;
        }
        let mut conversation = answer.conversation.unwrap_or_default();
        crate::convert::complete_conversation(&mut conversation);
        let id = conversation.id.clone();
        if id.is_empty() {
            return Err(Error::new(if group {
                "Your phone did not make the group. Check that everyone in it has a mobile number"
            } else {
                "Your phone did not begin this conversation. Check the number"
            }));
        }
        let listed = self.hub.find_chat(&id)?.is_some_and(|row| row.listed());
        if !listed {
            // Not in the list until something is said in it.
            self.hub.chat(&id, |row| row.quiet = true)?;
        }
        let said = !conversation.latest.is_empty();
        self.keep_chat(conversation)?;
        if !listed && said {
            // Begun long ago perhaps: what was said there lists it.
            if let Err(error) = self.fetch(&id, None, None).await {
                tracing::debug!("a chat's messages were not fetched: {error}");
            }
        }
        Ok(id)
    }

    /// The private chat with someone. The phone keeps an empty one when it
    /// is new; nothing goes to them.
    pub(crate) async fn chat_with(&self, user: &str) -> Result<String> {
        let someone = self.someone(user).await?;
        if let Some(row) = self.with(&someone.user)? {
            if row.extra["blocked"] == true {
                return Err(Error::new("You blocked them. Unblock them first"));
            }
            if row.extra["spam"] == true {
                return Err(Error::new(
                    "This chat is with the spam. Take it out of there first",
                ));
            }
            if row.listed() {
                return Ok(row.id);
            }
            // One deleted here or on the phone is no place to write to: the
            // phone says which it is now.
        }
        self.converse(vec![someone.number], None).await
    }

    /// A group of RCS or MMS: the phone says which these people can have.
    pub(crate) async fn group_of(&self, title: &str, members: &[String]) -> Result<String> {
        let mut numbers: Vec<String> = Vec::new();
        for user in members {
            let number = self.someone(user).await?.number;
            if !numbers.contains(&number) {
                numbers.push(number);
            }
        }
        if numbers.len() < 2 {
            return Err(Error::new("Choose at least two people for a group"));
        }
        let id = self.converse(numbers, Some(title.trim())).await?;
        self.hub.chat(&id, |row| {
            row.quiet = false;
            if row.date == 0 {
                row.date = crate::session::now();
            }
        })?;
        Ok(id)
    }

    /// Only RCS groups can be left.
    pub(crate) async fn leave(&self, chat: &Chat) -> Result<()> {
        if chat.extra["rcs"] != true {
            return Err(Error::new(
                "Nobody can leave an MMS group. Mute it, or delete it on this account",
            ));
        }
        self.awake().await?;
        let ask = wire::LeaveGroup {
            conversation: chat.id.clone(),
            sim: crate::convert::sim_of(chat),
        };
        let answer: wire::Success2 = self.ask(Action::LeaveGroup, &ask).await?;
        if answer.success {
            Ok(())
        } else {
            Err(Error::new("Your phone did not leave the group"))
        }
    }

    // Pictures.

    async fn faces(&self, action: Action, ids: Vec<String>) -> Result<Vec<wire::Face>> {
        let answer: wire::Faces = self.ask(action, &wire::WantedFaces { ids }).await?;
        let mut faces = answer.faces;
        faces.retain(|face| {
            face.data
                .as_ref()
                .is_some_and(|data| !data.image.is_empty())
        });
        Ok(faces)
    }

    /// Names a picture's file. The picture is held until the page wants it.
    fn face_file(&self, user: &str, contact: &str, image: Vec<u8>) -> Result<(String, Value)> {
        let hash = Sha256::digest(&image);
        let mark: String = hash[..8].iter().map(|b| format!("{b:02x}")).collect();
        let key = format!("person/{user}/{mark}");
        let source = json!({ "face": user, "contact": contact, "key": key });
        lock(&self.held_faces).insert(key.clone(), image);
        Ok((key, source))
    }

    /// Fetches a picture again, when the one held is gone.
    pub(crate) async fn face(&self, source: &Value) -> Result<Vec<u8>> {
        let text = |key: &str| source[key].as_str().unwrap_or_default();
        let held = lock(&self.held_faces).remove(text("key"));
        if let Some(image) = held {
            return Ok(image);
        }
        self.face_of(text("face"), text("contact"))
            .await?
            .and_then(|face| face.data)
            .map(|data| data.image)
            .ok_or_else(|| Error::new("Your phone does not have this picture any more"))
    }

    async fn face_of(&self, user: &str, contact: &str) -> Result<Option<wire::Face>> {
        if !user.is_empty() && !user.starts_with(TYPED) {
            let ids = vec![user.to_owned()];
            if let Some(face) = self.faces(Action::Faces, ids).await?.pop() {
                return Ok(Some(face));
            }
        }
        if contact.is_empty() {
            return Ok(None);
        }
        let ids = vec![contact.to_owned()];
        Ok(self.faces(Action::ContactFaces, ids).await?.pop())
    }

    /// The picture the phone's contact has.
    pub(crate) async fn photos(&self, user: &str) -> Result<PhotoPage> {
        let someone = self.someone(user).await?;
        let face = self.face_of(&someone.user, &someone.contact).await?;
        let Some(data) = face.and_then(|face| face.data) else {
            return Ok(PhotoPage::default());
        };
        let side = |value: i64| i32::try_from(value).unwrap_or_default();
        let size = data.size.unwrap_or_default();
        let (key, source) = self.face_file(&someone.user, &someone.contact, data.image)?;
        let size = (side(size.width), side(size.height));
        let photo = self.hub.photo_of(&someone.user, &key, &source, size)?;
        if let Some(row) = self.with(&someone.user)? {
            let file = self.hub.find_file(&key)?;
            self.hub.chat(&row.id, |row| row.photo = file)?;
        }
        Ok(PhotoPage {
            photos: vec![photo],
            next: None,
        })
    }

    /// The pictures of those the latest private chats are with, where the
    /// phone has a contact for them and none is held here; `all`: also those
    /// that have one, which may be another by now or gone.
    pub(crate) async fn chat_faces(&self, all: bool) -> Result<()> {
        let mut rows: Vec<Chat> = private(self.hub.chats()?).into_values().collect();
        rows.retain(|row| {
            let contact = row.extra["with"]["contact"].as_str().unwrap_or_default();
            let wanted = row.photo.is_none() && !contact.is_empty();
            row.listed() && (wanted || (all && (row.photo.is_some() || !contact.is_empty())))
        });
        rows.sort_by_key(|row| std::cmp::Reverse(row.date));
        rows.truncate(FACES);
        for rows in rows.chunks(FACES_AT_ONCE) {
            let people: Vec<Someone> = rows
                .iter()
                .map(|row| Someone::kept(&row.extra["with"]))
                .collect();
            let ids = people.iter().map(|one| one.user.clone()).collect();
            let faces = self.faces(Action::Faces, ids).await?;
            for (row, one) in rows.iter().zip(&people) {
                if row.photo.is_some() && !faces.iter().any(|face| face.id == one.user) {
                    self.hub.chat(&row.id, |row| row.photo = None)?;
                }
            }
            for face in faces {
                let at = people.iter().position(|one| one.user == face.id);
                let (Some(at), Some(data)) = (at, face.data) else {
                    continue;
                };
                let one = &people[at];
                let (key, source) = self.face_file(&one.user, &one.contact, data.image)?;
                let file = self.hub.file(&key, "photo.jpg", &source)?;
                self.hub.chat(&rows[at].id, |row| row.photo = Some(file))?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_read_as_people_write_them() {
        let good = [
            ("+1 (555) 010-1234", "+15550101234"),
            ("0555.010.12", "055501012"),
            (" 12345 ", "12345"),
        ];
        for (text, number) in good {
            assert_eq!(typed_number(text).as_deref(), Some(number), "{text}");
        }
        for text in [
            "",
            "12",
            "Ann",
            "+",
            "555-CALL",
            "1+555",
            "1234567890123456",
        ] {
            assert_eq!(typed_number(text), None, "{text}");
        }
    }

    #[test]
    fn names_come_before_numbers_and_beginnings_first() {
        let number = "+49 555 0101";
        assert_eq!(fit("Ann Example", number, "ann"), Some(0));
        assert_eq!(fit("Ann Example", number, "Exam"), Some(1));
        assert_eq!(fit("Ann Example", number, "ample"), Some(2));
        assert_eq!(fit("Ann Example", number, "555 01"), Some(3));
        assert_eq!(fit("Ann Example", number, "0555 0101"), Some(3));
        assert_eq!(fit("Ann Example", number, "0101 9"), None);
        assert_eq!(fit("Ann Example", number, "Bob"), None);
        assert_eq!(fit("Ann Example", number, "55"), None);
    }
}
