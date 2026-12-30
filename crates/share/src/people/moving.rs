//! The contacts in one file, for another device: everyone kept here with
//! their names, numbers, notes and accounts. Taken in there, it joins with
//! what is there; nothing is asked of a network.

use crm_chat_network::{Error, Result};
use serde::{Deserialize, Serialize};

use super::mine::ME;
use super::persons::{
    absorb, change_values, join, keep_apart, next_id, End, Joined, ValueChange, Whom,
};
use super::{add_card, card_kept, Card, Stored};

/// Says what the file is, before anything else in it.
const FORMAT: &str = "crm-chat-contacts";
const VERSION: u32 = 1;

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Moved {
    format: String,
    version: u32,
    people: Vec<MovedPerson>,
    /// Contacts connected to nobody.
    contacts: Vec<Card>,
    apart: Vec<(End, End)>,
    /// The person's own card.
    #[serde(skip_serializing_if = "Option::is_none")]
    me: Option<Joined>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct MovedPerson {
    #[serde(flatten)]
    person: Joined,
    /// Their contacts, as [`Joined::cards`] here are another device's ids.
    contacts: Vec<Card>,
}

/// The file's text.
pub fn write(stored: &Stored) -> Result<String> {
    let card = |id: &String| -> Option<&Card> {
        let kept = stored.contacts.iter().find(|kept| kept.id == *id)?;
        Some(&kept.card)
    };
    let moved = Moved {
        format: FORMAT.to_owned(),
        version: VERSION,
        people: stored
            .people
            .iter()
            .map(|person| MovedPerson {
                contacts: person.cards.iter().filter_map(card).cloned().collect(),
                person: Joined {
                    cards: Vec::new(),
                    ..person.clone()
                },
            })
            .collect(),
        contacts: stored
            .contacts
            .iter()
            .filter(|kept| !stored.people.iter().any(|p| p.cards.contains(&kept.id)))
            .map(|kept| kept.card.clone())
            .collect(),
        // Only what means the same there.
        apart: stored
            .apart
            .iter()
            .filter(|(a, b)| !a.network.is_empty() && !b.network.is_empty())
            .cloned()
            .collect(),
        me: stored.me.clone().map(|me| Joined {
            cards: Vec::new(),
            ..me
        }),
    };
    serde_json::to_string_pretty(&moved).map_err(|error| Error::new(error.to_string()))
}

/// Such a file; none when the text is something else.
pub fn read(text: &str) -> Option<Result<Moved>> {
    let text = text.trim_start_matches('\u{feff}').trim_start();
    if !text.starts_with('{') {
        return None;
    }
    Some(match serde_json::from_str::<Moved>(text) {
        Ok(moved) if moved.format != FORMAT => {
            Err(Error::new("No contacts were found in this file."))
        }
        Ok(moved) if moved.version > VERSION => Err(Error::new(
            "This file is from a newer version of the app. Update the app here first.",
        )),
        Ok(moved) => Ok(moved),
        Err(_) => Err(Error::new("This contacts file is damaged.")),
    })
}

/// Joins the file with what is here; answers how many people and contacts
/// are new.
pub fn take_in(stored: &mut Stored, moved: Moved) -> usize {
    let mut added = 0;
    for MovedPerson { person, contacts } in moved.people {
        let mut whom: Vec<Whom> = Vec::new();
        let mut known = false;
        for card in contacts {
            let kept = card_kept(stored, &card);
            known |= kept.is_some();
            whom.push(Whom {
                card: kept.unwrap_or_else(|| add_card(stored, card)),
                ..Whom::default()
            });
        }
        for member in person.members {
            known |= stored
                .people
                .iter()
                .any(|p| p.members.iter().any(|m| m.same(&member)));
            whom.push(Whom {
                member: Some(member),
                ..Whom::default()
            });
        }
        // Somebody who is a name alone: the same one was taken in before.
        if whom.is_empty() {
            let same = stored
                .people
                .iter()
                .find(|p| !p.own_name.is_empty() && p.own_name == person.own_name);
            known |= same.is_some();
            let id = match same {
                Some(same) => same.id.clone(),
                None => {
                    let id = next_id(stored);
                    stored.people.push(Joined {
                        id: id.clone(),
                        ..Joined::default()
                    });
                    id
                }
            };
            whom.push(Whom {
                person: id,
                ..Whom::default()
            });
        }
        let Some(id) = join(stored, &whom) else {
            continue;
        };
        added += usize::from(!known);
        let Some(kept) = stored.people.iter_mut().find(|p| p.id == id) else {
            continue;
        };
        // What was given to them here stays.
        if kept.own_name.is_empty() {
            kept.own_name = person.own_name;
        }
        if kept.photo.is_empty() {
            kept.photo = person.photo;
        }
        if !kept.note.contains(&person.note) {
            if !kept.note.is_empty() {
                kept.note.push('\n');
            }
            kept.note.push_str(&person.note);
        }
        let added = |values: Vec<String>| -> Vec<ValueChange> {
            values
                .into_iter()
                .map(|to| ValueChange {
                    to,
                    ..ValueChange::default()
                })
                .collect()
        };
        change_values(
            &mut kept.phones,
            &mut kept.hidden,
            &[],
            &added(person.phones),
        );
        change_values(
            &mut kept.emails,
            &mut kept.hidden,
            &[],
            &added(person.emails),
        );
        for value in person.hidden {
            if !kept.hidden.contains(&value) {
                kept.hidden.push(value);
            }
        }
    }
    for card in moved.contacts {
        if card_kept(stored, &card).is_none() {
            add_card(stored, card);
            added += 1;
        }
    }
    keep_apart(stored, moved.apart);
    if let Some(me) = moved.me {
        // What was given here stays.
        let mine = stored.me.get_or_insert_with(|| Joined {
            id: ME.to_owned(),
            ..Joined::default()
        });
        absorb(mine, me);
    }
    added
}
