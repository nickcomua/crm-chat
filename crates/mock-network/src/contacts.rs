//! Which of A's contacts are on the mock (`matchContacts`): anyone in the
//! directory of [`people`](crate::people) (B, C and the made-up people)
//! by their number, the digits alike; any other number is nobody's. A is
//! never found. Each person comes back as `People::person` gives them.

use async_trait::async_trait;
use crm_chat_core::{Contact, ContactMatch};
use crm_chat_network::{MatchContacts, Result};

use crate::people::{person, DIRECTORY};
use crate::world::{Who, A};
use crate::MockNetwork;

pub(crate) fn digits(phone: &str) -> String {
    phone.chars().filter(char::is_ascii_digit).collect()
}

#[async_trait]
impl MatchContacts for MockNetwork {
    async fn match_contacts(&self, id: &str, contacts: &[Contact]) -> Result<Vec<ContactMatch>> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            let mut found: Vec<ContactMatch> = Vec::new();
            for phone in contacts.iter().flat_map(|contact| &contact.phones) {
                let wanted = digits(phone);
                let Some(hit) = DIRECTORY
                    .iter()
                    .find(|s| s.user != A && !wanted.is_empty() && digits(s.phone) == wanted)
                else {
                    continue;
                };
                let person = person(state, Who::device(id), hit.user);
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
                ("+1 (555) 0102", "user:b", Some("a:b")),
                ("+1 555 0103", "user:c", None)
            ]
        );
        assert!(matcher.match_contacts("nobody", &[]).await.is_err());
        let _ = std::fs::remove_dir_all(&root);
    }
}
