//! The contacts of A's phone (`phoneBook`), as Google Messages has them: none
//! until the control port puts some in. One whose number is in the directory
//! of [`people`](crate::people) is that person; any other is nobody else.
//!
//! | op (`/world/…`) | body | answers |
//! |---|---|---|
//! | `phone_book` | `{cards: [{name, phones}]}` | `{}`: these are the phone's contacts from now on; A's page hears of it |

use async_trait::async_trait;
use crm_chat_core::{Contact, ContactMatch, LiveEvent, Person, Relation};
use crm_chat_network::{PhoneBook, Result};
use serde_json::{json, Value};

use crate::contacts::digits;
use crate::control::arg;
use crate::people::{person, DIRECTORY};
use crate::world::{Who, A};
use crate::MockNetwork;

#[async_trait]
impl PhoneBook for MockNetwork {
    async fn phone_book(&self, id: &str) -> Result<Vec<ContactMatch>> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            let cards = state.world.phone_book.iter();
            let numbers = cards.flat_map(|card| card.phones.iter().map(move |by| (card, by)));
            Ok(numbers
                .map(|(card, by)| {
                    let known = DIRECTORY.iter().find(|one| digits(one.phone) == digits(by));
                    let known = known.filter(|one| one.user != A);
                    let found = known.map(|one| person(state, Who::device(id), one.user));
                    let found = found.unwrap_or_else(|| Person {
                        user: format!("tel:{by}"),
                        ..Person::default()
                    });
                    ContactMatch {
                        by: by.clone(),
                        person: Person {
                            name: card.name.clone(),
                            phones: card.phones.clone(),
                            relation: Relation::Friend,
                            ..found
                        },
                    }
                })
                .collect())
        })
    }
}

/// The world's operation of the module's table; `None` for any other.
pub(crate) fn world_op(network: &MockNetwork, op: &str, body: &Value) -> Option<Result<Value>> {
    (op == "phone_book").then(|| {
        let cards: Vec<Contact> = arg(body, "cards")?;
        network.put_phone_book(cards)?;
        Ok(json!({}))
    })
}

impl MockNetwork {
    /// These are the contacts of A's phone from now on.
    pub fn put_phone_book(&self, cards: Vec<Contact>) -> Result<()> {
        self.write(|state| {
            state.world.phone_book = cards;
            state.tell_a(|_, _| Some(LiveEvent::Contacts));
            Ok(())
        })
    }
}
