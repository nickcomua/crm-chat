//! Which of A's contacts are on the mock (`matchContacts`): B by
//! [`B_PHONE`], C by [`C_PHONE`]; any other number is nobody's.

use async_trait::async_trait;
use crm_chat_core::{Contact, ContactMatch, Person, Relation};
use crm_chat_network::{MatchContacts, Result};

use crate::places::{B_PHONE, C_PHONE};
use crate::world::{keys, name_of, State, Who, B, C};
use crate::MockNetwork;

fn digits(phone: &str) -> String {
    phone.chars().filter(char::is_ascii_digit).collect()
}

/// Who has the number, as A's account sees them.
fn owner(state: &State, id: &str, phone: &str) -> Option<Person> {
    let (user, own, key) = if digits(phone) == digits(B_PHONE) {
        (B, B_PHONE, keys::DIRECT)
    } else if digits(phone) == digits(C_PHONE) {
        (C, C_PHONE, keys::STRANGER)
    } else {
        return None;
    };
    // C has no chat with A until C writes.
    let chat_id = state
        .world
        .chats
        .contains_key(key)
        .then(|| State::chat_id(Who::device(id), key, None));
    Some(Person {
        user: user.to_owned(),
        name: name_of(user).to_owned(),
        username: user.to_owned(),
        phones: vec![own.to_owned()],
        relation: if user == B {
            Relation::Friend
        } else {
            Relation::None
        },
        chat_id,
        ..Person::default()
    })
}

#[async_trait]
impl MatchContacts for MockNetwork {
    async fn match_contacts(&self, id: &str, contacts: &[Contact]) -> Result<Vec<ContactMatch>> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            let mut found: Vec<ContactMatch> = Vec::new();
            for phone in contacts.iter().flat_map(|contact| &contact.phones) {
                let Some(person) = owner(state, id, phone) else {
                    continue;
                };
                // One answer per someone, by the first number that found them.
                if found.iter().all(|m| m.person.user != person.user) {
                    found.push(ContactMatch {
                        by: phone.clone(),
                        person,
                    });
                }
            }
            Ok(found)
        })
    }
}

#[cfg(test)]
mod tests {
    use crm_chat_core::Contact;
    use crm_chat_network::Network;

    use crate::MockNetwork;

    fn contact(name: &str, phone: &str) -> Contact {
        Contact {
            name: name.to_owned(),
            phones: vec![phone.to_owned()],
            user: String::new(),
        }
    }

    #[tokio::test]
    async fn finds_b_and_c_by_their_numbers_and_nobody_else() {
        let root = std::env::temp_dir().join(format!("mock-contacts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let mock = MockNetwork::new(root.clone());
        mock.restore().await.expect("restored");
        let matcher = mock.match_contact().expect("the mock matches contacts");
        let found = matcher
            .match_contacts(
                "a",
                &[
                    contact("Bee", "+1 (555) 0102"),
                    contact("Bee again", "+1 555 0102"),
                    contact("Nobody", "+1 555 0199"),
                    contact("Cee", "+1 555 0103"),
                ],
            )
            .await
            .expect("it answers");
        let users: Vec<(&str, &str, Option<&str>)> = found
            .iter()
            .map(|m| {
                (
                    m.by.as_str(),
                    m.person.user.as_str(),
                    m.person.chat_id.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            users,
            [
                ("+1 (555) 0102", "b", Some("a:b")),
                ("+1 555 0103", "c", None)
            ]
        );
        assert!(matcher.match_contacts("nobody", &[]).await.is_err());
        let _ = std::fs::remove_dir_all(&root);
    }
}
