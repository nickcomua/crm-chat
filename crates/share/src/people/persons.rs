//! One person: the accounts and contacts connected to them, and what the
//! person who uses the app gave them (`docs/plans/contacts.md`). Connecting
//! by hand and undoing it, connecting by itself where a number or an address
//! is the same, and what was kept in the file's old form.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::suggest::{email_key, name_key, phone_key, same_phone, Reason};
use super::{mine, Kept, Member, MemberId, Source, Stored};

/// Someone, on any number of accounts and in any number of address books.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Joined {
    pub id: String,
    /// The name that shows ([`settle`]): the own one, else the contact's, else
    /// an account's.
    pub name: String,
    /// The name given to them here.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub own_name: String,
    pub members: Vec<Member>,
    /// The contacts ([`Kept::id`]) that are them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cards: Vec<String>,
    /// Numbers and addresses given here.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub phones: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub emails: Vec<String>,
    /// Those of the contacts that were taken off here.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hidden: Vec<String>,
    /// For this device alone.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// Whose photo shows: a [`Member::key`]; "" for the first that has one.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub photo: String,
}

impl Joined {
    /// Whether there is anything to keep: two things connected, or something
    /// given to them here.
    fn is_kept(&self) -> bool {
        self.members.len() + self.cards.len() > 1
            || ![&self.own_name, &self.note, &self.photo]
                .iter()
                .all(|text| text.is_empty())
            || ![&self.phones, &self.emails, &self.hidden]
                .iter()
                .all(|list| list.is_empty())
    }

    fn has(&self, end: &End) -> bool {
        if !end.person.is_empty() {
            self.id == end.person
        } else if end.card.is_empty() {
            self.members.iter().any(|m| m.same(&end.member()))
        } else {
            self.cards.contains(&end.card)
        }
    }

    /// Every end this person has.
    fn ends(&self) -> Vec<End> {
        let cards = self.cards.iter().map(|card| End {
            card: card.clone(),
            ..End::default()
        });
        // What was given to them here is an end, as a contact of an address
        // book is one.
        let own = (!self.phones.is_empty() || !self.emails.is_empty()).then(|| End {
            person: self.id.clone(),
            ..End::default()
        });
        own.into_iter()
            .chain(cards)
            .chain(self.members.iter().map(End::of))
            .collect()
    }
}

/// What can be connected: a contact, or someone on an account.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct End {
    /// The numbers and addresses given to a person here.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub person: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub card: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub network: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub account: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub chat: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub user: String,
}

impl End {
    pub fn of(member: &Member) -> Self {
        Self {
            network: member.network.clone(),
            account: member.account.clone(),
            chat: member.chat.clone(),
            user: member.user.clone(),
            ..Self::default()
        }
    }

    fn member(&self) -> Member {
        Member {
            network: self.network.clone(),
            account: self.account.clone(),
            chat: self.chat.clone(),
            user: self.user.clone(),
            ..Member::default()
        }
    }

    /// A [`Member::key`] of the file's old form.
    fn of_key(key: &str) -> Option<Self> {
        let mut parts = key.splitn(3, '/');
        let (network, account, id) = (parts.next()?, parts.next()?, parts.next()?);
        let mut end = Self {
            network: network.to_owned(),
            account: account.to_owned(),
            ..Self::default()
        };
        if let Some(chat) = id.strip_prefix("c:") {
            end.chat = chat.to_owned();
        } else {
            end.user = id.strip_prefix("u:")?.to_owned();
        }
        Some(end)
    }
}

/// Whom a command is about: a person kept here, a contact, or someone on an
/// account. The page gives what it knows; any of them finds the person.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Whom {
    pub person: String,
    pub card: String,
    pub member: Option<Member>,
}

/// What a change of the people can be taken back with.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Undo {
    /// The people who were others, as they were.
    people: Vec<Joined>,
    /// Those who were not there, or were others.
    gone: Vec<String>,
    apart: Vec<(End, End)>,
    contacts: Vec<Kept>,
}

impl Undo {
    pub fn between(before: &Stored, after: &Stored) -> Self {
        let kept: HashMap<&str, &Joined> =
            after.people.iter().map(|p| (p.id.as_str(), p)).collect();
        let was: HashMap<&str, &Joined> =
            before.people.iter().map(|p| (p.id.as_str(), p)).collect();
        let cards: HashSet<&str> = after.contacts.iter().map(|c| c.id.as_str()).collect();
        Self {
            people: before
                .people
                .iter()
                .filter(|p| kept.get(p.id.as_str()) != Some(p))
                .cloned()
                .collect(),
            gone: after
                .people
                .iter()
                .filter(|p| was.get(p.id.as_str()) != Some(p))
                .map(|p| p.id.clone())
                .collect(),
            apart: before.apart.clone(),
            contacts: before
                .contacts
                .iter()
                .filter(|c| !cards.contains(c.id.as_str()))
                .cloned()
                .collect(),
        }
    }

    pub fn apply(self, stored: &mut Stored) {
        let back: HashSet<String> = self.people.iter().map(|p| p.id.clone()).collect();
        stored
            .people
            .retain(|p| !self.gone.contains(&p.id) && !back.contains(&p.id));
        // First, so that they have again what somebody else took meanwhile.
        stored.people.splice(0..0, self.people);
        stored.apart = self.apart;
        stored.contacts.extend(self.contacts);
    }
}

/// Where the person is, made of a contact or an account when nothing is kept
/// of them yet.
pub fn person_at(stored: &mut Stored, whom: &Whom) -> Option<usize> {
    if !whom.person.is_empty() {
        if let Some(at) = stored.people.iter().position(|p| p.id == whom.person) {
            return Some(at);
        }
    }
    let mut person = Joined::default();
    if !whom.card.is_empty() && stored.contacts.iter().any(|c| c.id == whom.card) {
        if let Some(at) = stored
            .people
            .iter()
            .position(|p| p.cards.contains(&whom.card))
        {
            return Some(at);
        }
        person.cards.push(whom.card.clone());
    } else {
        let member = whom.member.as_ref()?;
        if let Some(at) = stored
            .people
            .iter()
            .position(|p| p.members.iter().any(|m| m.same(member)))
        {
            return Some(at);
        }
        person.members.push(member.clone());
    }
    person.id = next_id(stored);
    stored.people.push(person);
    Some(stored.people.len() - 1)
}

pub fn next_id(stored: &mut Stored) -> String {
    stored.next += 1;
    format!("p{}", stored.next)
}

/// Makes one person of them all; answers its id. The first one's own name
/// and photo stay, and every note.
pub fn join(stored: &mut Stored, whom: &[Whom]) -> Option<String> {
    let mut into: Option<String> = None;
    for one in whom {
        let at = person_at(stored, one)?;
        let id = stored.people[at].id.clone();
        match &into {
            None => into = Some(id),
            Some(first) if *first == id => {}
            Some(first) => {
                let other = stored.people.remove(at);
                let person = stored.people.iter_mut().find(|p| p.id == *first)?;
                together_again(&mut stored.apart, person, &other);
                absorb(person, other);
            }
        }
    }
    into
}

/// What was said to be apart is one person now.
fn together_again(apart: &mut Vec<(End, End)>, one: &Joined, other: &Joined) {
    apart.retain(|(a, b)| !((one.has(a) && other.has(b)) || (one.has(b) && other.has(a))));
    for (a, b) in apart {
        for end in [a, b] {
            if end.person == other.id {
                end.person.clone_from(&one.id);
            }
        }
    }
}

pub(super) fn absorb(person: &mut Joined, other: Joined) {
    if person.own_name.is_empty() {
        person.own_name = other.own_name;
    }
    if person.photo.is_empty() {
        person.photo = other.photo;
    }
    if !other.note.is_empty() && !person.note.contains(&other.note) {
        if !person.note.is_empty() {
            person.note.push('\n');
        }
        person.note.push_str(&other.note);
    }
    for member in other.members {
        match person.members.iter_mut().find(|m| m.same(&member)) {
            Some(known) => known.absorb(&member),
            None => person.members.push(member),
        }
    }
    for (mine, theirs) in [
        (&mut person.cards, other.cards),
        (&mut person.phones, other.phones),
        (&mut person.emails, other.emails),
        (&mut person.hidden, other.hidden),
    ] {
        for value in theirs {
            if !mine.contains(&value) {
                mine.push(value);
            }
        }
    }
}

/// Takes one account or contact off a person, or everything off each other.
/// The app does not connect them again by itself.
pub fn split(stored: &mut Stored, id: &str, off: Option<&End>) {
    let Some(at) = stored.people.iter().position(|p| p.id == id) else {
        return;
    };
    let person = &mut stored.people[at];
    let ends = person.ends();
    let pairs: Vec<(End, End)> = match off {
        Some(off) => {
            let (gone, left): (Vec<End>, Vec<End>) = ends.into_iter().partition(|end| {
                if off.card.is_empty() {
                    !end.network.is_empty() && end.member().same(&off.member())
                } else {
                    end.card == off.card
                }
            });
            if off.card.is_empty() {
                person.members.retain(|m| !m.same(&off.member()));
            } else {
                person.cards.retain(|card| *card != off.card);
            }
            gone.iter()
                .flat_map(|a| left.iter().map(|b| (a.clone(), b.clone())))
                .collect()
        }
        None => {
            person.members.clear();
            person.cards.clear();
            each_pair(&ends)
        }
    };
    keep_apart(stored, pairs);
}

fn each_pair(ends: &[End]) -> Vec<(End, End)> {
    ends.iter()
        .enumerate()
        .flat_map(|(i, a)| ends[i + 1..].iter().map(|b| (a.clone(), b.clone())))
        .collect()
}

pub fn keep_apart(stored: &mut Stored, pairs: Vec<(End, End)>) {
    for pair in pairs {
        if !stored.apart.contains(&pair) {
            stored.apart.push(pair);
        }
    }
}

/// The person said that these are not one: every pair between two of them.
pub fn not_the_same(stored: &mut Stored, whom: &[Whom]) {
    let ends: Vec<Vec<End>> = whom
        .iter()
        .map(|one| {
            let mut found = stored.people.iter().filter(|p| {
                p.id == one.person
                    || (!one.card.is_empty() && p.cards.contains(&one.card))
                    || one
                        .member
                        .as_ref()
                        .is_some_and(|m| p.members.iter().any(|n| n.same(m)))
            });
            match (found.next(), &one.member) {
                (Some(person), _) => person.ends(),
                (None, Some(member)) => vec![End::of(member)],
                (None, None) => vec![End {
                    card: one.card.clone(),
                    ..End::default()
                }],
            }
        })
        .collect();
    let mut pairs = Vec::new();
    for (i, some) in ends.iter().enumerate() {
        for others in &ends[i + 1..] {
            for a in some {
                pairs.extend(others.iter().map(|b| (a.clone(), b.clone())));
            }
        }
    }
    keep_apart(stored, pairs);
}

/// A number or an address changed (`from` and `to`), added (`to`) or taken
/// off (`from`).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ValueChange {
    pub from: String,
    pub to: String,
}

/// Whether both are one number, or one address.
pub fn same_value(a: &str, b: &str) -> bool {
    a.trim() == b.trim()
        || same_phone(a, b) && !a.contains('@') && !b.contains('@')
        || (email_key(a).is_some() && email_key(a) == email_key(b))
}

pub fn change_values(
    own: &mut Vec<String>,
    hidden: &mut Vec<String>,
    of_cards: &[String],
    changes: &[ValueChange],
) {
    for change in changes {
        let (from, to) = (change.from.trim(), change.to.trim());
        let at = own
            .iter()
            .position(|value| !from.is_empty() && same_value(value, from));
        if let Some(at) = at {
            own.remove(at);
        }
        if of_cards.iter().any(|value| value == from) && !hidden.iter().any(|v| v == from) {
            hidden.push(from.to_owned());
        }
        if !to.is_empty() {
            hidden.retain(|value| value != to);
            let known = own.iter().any(|v| v == to)
                || of_cards
                    .iter()
                    .any(|v| v == to && !hidden.iter().any(|h| h == v));
            if !known {
                own.insert(at.unwrap_or(own.len()).min(own.len()), to.to_owned());
            }
        }
    }
}

/// Puts the people in order after any change: each account and contact with
/// one person only, those with nothing to keep gone, and everyone's name.
pub fn settle(stored: &mut Stored, chats: &[Member]) {
    mine::take_own(stored);
    // The accounts as the page knows them now.
    let mut now: HashMap<MemberId, &Member> = HashMap::new();
    for chat in chats {
        for id in chat.ids() {
            now.entry(id).or_insert(chat);
        }
    }
    let cards: HashMap<&str, &Kept> = stored.contacts.iter().map(|c| (c.id.as_str(), c)).collect();
    let mut taken_cards: HashSet<String> = HashSet::new();
    let mut taken: HashSet<MemberId> = HashSet::new();
    if let Some(me) = &mut stored.me {
        me.cards
            .retain(|card| cards.contains_key(card.as_str()) && taken_cards.insert(card.clone()));
        me.name.clone_from(&me.own_name);
    }
    for person in &mut stored.people {
        person
            .cards
            .retain(|card| cards.contains_key(card.as_str()) && taken_cards.insert(card.clone()));
        for member in &mut person.members {
            let known = member.ids().find_map(|id| now.get(&id).copied());
            if let Some(known) = known {
                if !known.name.trim().is_empty() {
                    member.name.clone_from(&known.name);
                }
                member.absorb(known);
            }
        }
        person.members.retain(|member| {
            let ids: Vec<MemberId> = member.ids().collect();
            let free = !ids.iter().any(|id| taken.contains(id));
            if free {
                taken.extend(ids);
            }
            free
        });
        let here: Vec<&Kept> = person
            .cards
            .iter()
            .filter_map(|id| cards.get(id.as_str()).copied())
            .collect();
        person.hidden.retain(|value| {
            here.iter()
                .any(|kept| kept.card.phones.contains(value) || kept.card.emails.contains(value))
        });
        person.name = shown_name(person, &here);
    }
    stored.people.retain(Joined::is_kept);
    // One that left the address book is kept only for whom it is connected
    // to, should it come back.
    stored
        .contacts
        .retain(|kept| !kept.gone || taken_cards.contains(&kept.id));
}

fn shown_name(person: &Joined, cards: &[&Kept]) -> String {
    let of_cards = |source: fn(Source) -> bool| {
        cards
            .iter()
            .filter(move |kept| source(kept.source))
            .map(|kept| kept.card.name.as_str())
    };
    std::iter::once(person.own_name.as_str())
        .chain(of_cards(|source| source == Source::Phone))
        .chain(of_cards(|source| source != Source::Phone))
        .chain(person.members.iter().map(|m| m.name.as_str()))
        .map(str::trim)
        .find(|name| !name.is_empty())
        .or_else(|| {
            person
                .phones
                .iter()
                .chain(&person.emails)
                .map(String::as_str)
                .next()
        })
        .unwrap_or_default()
        .to_owned()
}

/// One of those who may be one person: a contact, or someone on an account.
pub(super) struct Node {
    pub end: End,
    pub member: Option<Member>,
    /// The address book or account they are in: it has two of them apart.
    pub place: String,
    pub name: String,
    pub username: String,
    pub phones: Vec<String>,
    pub emails: Vec<String>,
}

/// Everyone, each once, and which of them are one person.
pub(super) struct Everyone {
    pub nodes: Vec<Node>,
    parent: Vec<usize>,
    /// The person each group is, if one is kept.
    person: HashMap<usize, String>,
    apart: Vec<(usize, usize)>,
    /// Each person kept, by one of their nodes.
    first: Vec<(String, usize)>,
}

impl Everyone {
    pub fn of(stored: &Stored, chats: &[Member]) -> Self {
        let mut nodes: Vec<Node> = Vec::new();
        let mut parent: Vec<usize> = Vec::new();
        let mut person: HashMap<usize, String> = HashMap::new();
        let mut at_card: HashMap<&str, usize> = HashMap::new();
        let mut at: HashMap<MemberId, usize> = HashMap::new();
        let mut at_own: HashMap<&str, usize> = HashMap::new();
        let hidden: HashMap<&str, &Joined> = stored
            .people
            .iter()
            .flat_map(|p| p.cards.iter().map(move |card| (card.as_str(), p)))
            .collect();
        let of_me = |card: &String| stored.me.as_ref().is_some_and(|me| me.cards.contains(card));
        for kept in stored.contacts.iter().filter(|kept| !of_me(&kept.id)) {
            // What was taken off a person here says nothing of them.
            let left = |values: &[String]| -> Vec<String> {
                let off = hidden.get(kept.id.as_str()).map(|p| p.hidden.as_slice());
                values
                    .iter()
                    .filter(|value| !off.unwrap_or_default().contains(value))
                    .cloned()
                    .collect()
            };
            at_card.insert(&kept.id, nodes.len());
            parent.push(nodes.len());
            nodes.push(Node {
                end: End {
                    card: kept.id.clone(),
                    ..End::default()
                },
                member: None,
                place: if kept.gone {
                    // In no address book now: it says nothing of the others.
                    format!("gone/{}", kept.id)
                } else {
                    format!("card/{:?}/{}", kept.source, kept.account)
                },
                name: kept.card.name.clone(),
                username: String::new(),
                phones: left(&kept.card.phones),
                emails: left(&kept.card.emails),
            });
        }
        let mut add = |member: &Member, nodes: &mut Vec<Node>, parent: &mut Vec<usize>| {
            let ids: Vec<MemberId> = member.ids().collect();
            let known = ids.iter().find_map(|id| at.get(id).copied());
            let index = known.unwrap_or(nodes.len());
            match known.and_then(|index| nodes[index].member.as_mut()) {
                Some(known) => known.absorb(member),
                None => {
                    parent.push(index);
                    nodes.push(Node {
                        end: End::default(),
                        member: Some(member.clone()),
                        place: format!("{}/{}", member.network, member.account),
                        name: String::new(),
                        username: String::new(),
                        phones: Vec::new(),
                        emails: Vec::new(),
                    });
                }
            }
            for id in ids {
                at.entry(id).or_insert(index);
            }
            index
        };
        let mut links: Vec<(usize, usize)> = Vec::new();
        let mut firsts: Vec<(String, usize)> = Vec::new();
        for joined in &stored.people {
            let mut all: Vec<usize> = joined
                .cards
                .iter()
                .filter_map(|card| at_card.get(card.as_str()).copied())
                .collect();
            for member in &joined.members {
                all.push(add(member, &mut nodes, &mut parent));
            }
            if !joined.phones.is_empty() || !joined.emails.is_empty() {
                // What was given to them here counts as a contact's does.
                at_own.insert(&joined.id, nodes.len());
                all.push(nodes.len());
                parent.push(nodes.len());
                nodes.push(Node {
                    end: End::default(),
                    member: None,
                    place: format!("own/{}", joined.id),
                    name: joined.name.clone(),
                    username: String::new(),
                    phones: joined.phones.clone(),
                    emails: joined.emails.clone(),
                });
            }
            if let Some(&first) = all.first() {
                person.insert(first, joined.id.clone());
                firsts.push((joined.id.clone(), first));
                links.extend(all[1..].iter().map(|&other| (first, other)));
            }
        }
        let told = stored.matches.iter().flat_map(|place| {
            place
                .found
                .iter()
                .map(move |found| Member::of_match(place, found))
        });
        for member in chats.iter().cloned().chain(told) {
            // Someone without an id could not be found again; an account
            // logged in here is nobody's but the person's own.
            if member.ids().next().is_some() && !mine::is_member(&stored.own, &member) {
                add(&member, &mut nodes, &mut parent);
            }
        }
        for node in &mut nodes {
            if let Some(member) = &node.member {
                node.end = End::of(member);
                node.name.clone_from(&member.name);
                node.username.clone_from(&member.username);
                node.phones.clone_from(&member.phones);
                node.phones.extend(member.number_in_id());
                node.emails.clone_from(&member.emails);
            }
        }
        let find = |end: &End| {
            if !end.person.is_empty() {
                return at_own.get(end.person.as_str()).copied();
            }
            if !end.card.is_empty() {
                return at_card.get(end.card.as_str()).copied();
            }
            end.member().ids().find_map(|id| at.get(&id).copied())
        };
        let apart = stored
            .apart
            .iter()
            .filter_map(|(a, b)| Some((find(a)?, find(b)?)))
            .collect();
        let mut everyone = Self {
            nodes,
            parent,
            person,
            apart,
            first: firsts,
        };
        for (a, b) in links {
            everyone.link(a, b);
        }
        everyone
    }

    pub fn root(&mut self, mut i: usize) -> usize {
        while self.parent[i] != i {
            self.parent[i] = self.parent[self.parent[i]];
            i = self.parent[i];
        }
        i
    }

    fn link(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        if a == b {
            return;
        }
        self.parent[b] = a;
        if let Some(person) = self.person.remove(&b) {
            self.person.entry(a).or_insert(person);
        }
    }

    /// Whether the person said that these two are not one, or something of
    /// theirs.
    pub fn is_apart(&mut self, a: usize, b: usize) -> bool {
        let (a, b) = (self.root(a), self.root(b));
        (0..self.apart.len()).any(|i| {
            let (x, y) = self.apart[i];
            let (x, y) = (self.root(x), self.root(y));
            (x, y) == (a, b) || (x, y) == (b, a)
        })
    }

    /// The person a group is, if one is kept.
    pub fn person_of(&mut self, i: usize) -> Option<String> {
        let root = self.root(i);
        self.person.get(&root).cloned()
    }
}

/// Those who have a value alike, by [`value_key`].
pub(super) fn by_value(nodes: &[Node], reason: Reason) -> Vec<Vec<usize>> {
    let mut found: HashMap<String, Vec<usize>> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    for (i, node) in nodes.iter().enumerate() {
        let values = if reason == Reason::Phone {
            &node.phones
        } else {
            &node.emails
        };
        for value in values {
            let Some(key) = value_key(reason, value) else {
                continue;
            };
            let some = found.entry(key.clone()).or_insert_with(|| {
                order.push(key);
                Vec::new()
            });
            if !some.contains(&i) {
                some.push(i);
            }
        }
    }
    order
        .into_iter()
        .filter_map(|key| found.remove(&key))
        .filter(|some| some.len() > 1)
        .collect()
}

/// Two numbers that are one have one key: their last nine digits, as one may
/// be written without the country's code.
fn value_key(reason: Reason, value: &str) -> Option<String> {
    if reason != Reason::Phone {
        return email_key(value);
    }
    let digits = phone_key(value)?;
    let from = digits.len().saturating_sub(9);
    Some(digits[from..].to_owned())
}

/// Whether the two are written with one number (or address), not only with
/// the same end of one.
fn have_one(reason: Reason, a: &Node, b: &Node) -> bool {
    if reason != Reason::Phone {
        return true;
    }
    a.phones
        .iter()
        .any(|x| b.phones.iter().any(|y| same_phone(x, y)))
}

/// Whether an address book, or an account, has the value on two people whom
/// it calls by other names: a family's number says nothing of who is who.
fn is_shared(everyone: &mut Everyone, some: &[usize]) -> bool {
    let mut seen: HashMap<String, (Option<String>, usize)> = HashMap::new();
    some.iter().any(|&i| {
        let root = everyone.root(i);
        let node = &everyone.nodes[i];
        let name = name_key(&node.name);
        match seen.get(&node.place) {
            Some((known, group)) => *known != name && *group != root,
            None => {
                seen.insert(node.place.clone(), (name, root));
                false
            }
        }
    })
}

/// Connects by itself those with the same number or address, and the same
/// user of a network seen from two accounts; whom the person took apart
/// stays so.
pub fn connect_alike(stored: &mut Stored, chats: &[Member]) {
    let mut everyone = Everyone::of(stored, chats);
    let mut by: HashMap<usize, Reason> = HashMap::new();
    let mut links: Vec<(usize, usize, Option<Reason>)> = Vec::new();
    let mut users: HashMap<(String, String), usize> = HashMap::new();
    for (i, node) in everyone.nodes.iter().enumerate() {
        let Some(member) = &node.member else {
            continue;
        };
        if member.has_local_ids() {
            continue;
        }
        for id in member.ids() {
            let first = *users.entry((id.network, id.id)).or_insert(i);
            if first != i {
                links.push((first, i, None));
            }
        }
    }
    for reason in [Reason::Phone, Reason::Email] {
        for some in by_value(&everyone.nodes, reason) {
            if is_shared(&mut everyone, &some) {
                continue;
            }
            for (at, &a) in some.iter().enumerate() {
                for &b in &some[at + 1..] {
                    if have_one(reason, &everyone.nodes[a], &everyone.nodes[b]) {
                        links.push((a, b, Some(reason)));
                    }
                }
            }
        }
    }
    let mut changed: HashSet<usize> = HashSet::new();
    for (a, b, reason) in links {
        if everyone.root(a) == everyone.root(b) || everyone.is_apart(a, b) {
            continue;
        }
        everyone.link(a, b);
        changed.insert(a);
        if let Some(reason) = reason {
            by.entry(a).or_insert(reason);
            by.entry(b).or_insert(reason);
        }
    }
    if changed.is_empty() {
        return;
    }
    let roots: HashSet<usize> = changed.into_iter().map(|i| everyone.root(i)).collect();
    let mut groups: Vec<(usize, Vec<usize>)> = Vec::new();
    let mut at: HashMap<usize, usize> = HashMap::new();
    for i in 0..everyone.nodes.len() {
        let root = everyone.root(i);
        if roots.contains(&root) {
            let group = *at.entry(root).or_insert_with(|| {
                groups.push((root, Vec::new()));
                groups.len() - 1
            });
            groups[group].1.push(i);
        }
    }
    // Not by [`join`], which looks for each of thousands among them all.
    let mut theirs: HashMap<usize, Vec<usize>> = HashMap::new();
    for (index, (_, first)) in everyone.first.clone().into_iter().enumerate() {
        theirs.entry(everyone.root(first)).or_default().push(index);
    }
    let places: HashMap<String, usize> = stored
        .people
        .iter()
        .enumerate()
        .map(|(at, person)| (person.id.clone(), at))
        .collect();
    for (root, some) in groups {
        let mut people = theirs
            .get(&root)
            .into_iter()
            .flatten()
            .filter_map(|&index| places.get(&everyone.first[index].0).copied());
        let into = people.next().unwrap_or_else(|| {
            let id = next_id(stored);
            stored.people.push(Joined {
                id,
                ..Joined::default()
            });
            stored.people.len() - 1
        });
        let others: Vec<Joined> = people
            .map(|at| std::mem::take(&mut stored.people[at]))
            .collect();
        for other in others {
            together_again(&mut stored.apart, &stored.people[into], &other);
            absorb(&mut stored.people[into], other);
        }
        let mut loose = Joined::default();
        for i in some {
            let node = &everyone.nodes[i];
            if !node.end.card.is_empty() {
                loose.cards.push(node.end.card.clone());
            } else if let Some(member) = &node.member {
                loose.members.push(Member {
                    by: member.by.or(by.get(&i).copied()),
                    ..member.clone()
                });
            }
        }
        absorb(&mut stored.people[into], loose);
    }
    // Those taken whole into another left an empty place.
    stored.people.retain(|person| !person.id.is_empty());
}

/// What an account's network alone had told is known no more: those
/// connected by it come off, and [`connect_alike`] connects again whom this
/// device knows without it.
pub fn forget_told(stored: &mut Stored, network: &str, account: &str) {
    for person in &mut stored.people {
        person
            .members
            .retain(|m| m.by.is_none() || m.network != network || m.account != account);
    }
}

/// The file's old form: people were what suggestions had joined, their name
/// an account's, and a turned-down suggestion the keys of its accounts.
pub fn from_old(stored: &mut Stored) {
    for at in 0..stored.contacts.len() {
        if stored.contacts[at].id.is_empty() {
            stored.contacts[at].id = next_card(stored);
        }
    }
    for person in &mut stored.people {
        let of_member = person.members.iter().any(|m| m.name.trim() == person.name);
        if !of_member && person.own_name.is_empty() {
            person.own_name.clone_from(&person.name);
        }
    }
    for key in std::mem::take(&mut stored.dismissed) {
        let ends: Option<Vec<End>> = key.split('|').map(End::of_key).collect();
        match ends {
            Some(ends) => keep_apart(stored, each_pair(&ends)),
            None => stored.dismissed.push(key),
        }
    }
}

pub fn next_card(stored: &mut Stored) -> String {
    stored.next += 1;
    format!("c{}", stored.next)
}
