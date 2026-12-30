//! The person who uses the app is no contact of theirs
//! (`docs/plans/own-accounts.md`): the accounts logged in here belong to
//! "Me". A contact made by hand that holds them becomes "Me": its name,
//! photo, note, numbers and address book entries are carried over, and other
//! people's accounts in it stay the contact they were.

use serde::Deserialize;

use super::persons::{absorb, Joined};
use super::suggest::same_phone;
use super::{Card, Member, Stored};

/// The id "Me" goes by in a [`super::Whom`].
pub const ME: &str = "me";

/// An account logged in here.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Own {
    pub network: String,
    /// The network's id of its user, "" when unknown.
    pub user: String,
    pub numbers: Vec<String>,
}

fn is_own_number(own: &[Own], number: &str) -> bool {
    own.iter()
        .flat_map(|one| &one.numbers)
        .any(|mine| same_phone(mine, number))
}

fn are_own_numbers(own: &[Own], numbers: &[String]) -> bool {
    !numbers.is_empty() && numbers.iter().all(|number| is_own_number(own, number))
}

/// Whether a chat, or someone a network found, is one of the accounts here.
/// One with an own number alone is too, though it is not logged in here.
pub fn is_member(own: &[Own], member: &Member) -> bool {
    let by_id = !member.has_local_ids()
        && member.ids().any(|id| {
            own.iter()
                .any(|one| one.network == id.network && Member::bare(&one.user) == id.id)
        });
    by_id || are_own_numbers(own, &member.phones)
}

/// Whether an address book's contact is the person themselves: it has their
/// numbers and nobody else's.
fn is_card(own: &[Own], card: &Card) -> bool {
    are_own_numbers(own, &card.phones)
}

/// Takes what is the person's own out of the contacts.
pub fn take_own(stored: &mut Stored) {
    if stored.own.is_empty() {
        return;
    }
    let own = std::mem::take(&mut stored.own);
    let mine: Vec<String> = stored
        .contacts
        .iter()
        .filter(|kept| is_card(&own, &kept.card))
        .map(|kept| kept.id.clone())
        .collect();
    let mut found = Joined::default();
    let mut left = Vec::with_capacity(stored.people.len());
    for mut person in std::mem::take(&mut stored.people) {
        let (theirs, others): (Vec<Member>, Vec<Member>) = std::mem::take(&mut person.members)
            .into_iter()
            .partition(|member| is_member(&own, member));
        let by_cards = others.is_empty()
            && !person.cards.is_empty()
            && person.cards.iter().all(|card| mine.contains(card));
        if theirs.is_empty() && !by_cards {
            person.members = others;
            left.push(person);
        } else if others.is_empty() {
            person.members = theirs;
            absorb(&mut found, person);
        } else {
            // What was given to the contact may be about either: both keep
            // it. What says whose it is goes there.
            let photo = theirs.iter().any(|member| member.key() == person.photo);
            let (cards, their_cards) = std::mem::take(&mut person.cards)
                .into_iter()
                .partition(|card| mine.contains(card));
            person.cards = their_cards;
            person.members = others;
            let part = Joined {
                own_name: person.own_name.clone(),
                note: person.note.clone(),
                photo: if photo {
                    std::mem::take(&mut person.photo)
                } else {
                    String::new()
                },
                members: theirs,
                cards,
                ..Joined::default()
            };
            absorb(&mut found, part);
            left.push(person);
        }
    }
    stored.people = left;
    for card in mine {
        let taken = found.cards.contains(&card)
            || stored.people.iter().any(|p| p.cards.contains(&card))
            || stored
                .me
                .as_ref()
                .is_some_and(|me| me.cards.contains(&card));
        if !taken {
            found.cards.push(card);
        }
    }
    if found != Joined::default() {
        let me = stored.me.get_or_insert_with(|| Joined {
            id: ME.to_owned(),
            ..Joined::default()
        });
        absorb(me, found);
    }
    stored.own = own;
}
