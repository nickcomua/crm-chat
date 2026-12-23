//! Contacts sent in a message, and the ones the phone shared.

use crm_chat_core::{Contact, ContactMatch};
use crm_chat_network::Result;
use presage::libsignal_service::proto::data_message::contact::{Name, Phone};
use presage::libsignal_service::proto::data_message::{self, contact::phone};

use crate::client::Worker;
use crate::people;

/// A contact as Signal sends it. Its apps want a name.
pub fn made(contact: &Contact) -> data_message::Contact {
    let shown = contact.shown();
    let (given, family) = shown.split_once(' ').unwrap_or((shown, ""));
    data_message::Contact {
        name: Some(Name {
            given_name: Some(given.to_owned()),
            family_name: (!family.is_empty()).then(|| family.trim().to_owned()),
            ..Default::default()
        }),
        number: contact
            .phones
            .iter()
            .filter(|number| !number.trim().is_empty())
            .map(|number| Phone {
                value: Some(number.trim().to_owned()),
                r#type: Some(phone::Type::Mobile.into()),
                label: None,
            })
            .collect(),
        ..Default::default()
    }
}

pub fn read(contact: &data_message::Contact) -> Contact {
    let words = |parts: &[&str]| -> String {
        let parts = parts.iter().map(|part| part.trim());
        let parts: Vec<&str> = parts.filter(|part| !part.is_empty()).collect();
        parts.join(" ")
    };
    let name = contact.name.as_ref().map_or_else(String::new, |name| {
        let full = words(&[
            name.prefix(),
            name.given_name(),
            name.middle_name(),
            name.family_name(),
            name.suffix(),
        ]);
        if full.is_empty() {
            name.nickname().trim().to_owned()
        } else {
            full
        }
    });
    let phones: Vec<String> = contact
        .number
        .iter()
        .map(|number| number.value().trim().to_owned())
        .filter(|number| !number.is_empty())
        .collect();
    // One that has only an address still says it.
    let mail = contact.email.first().map(|mail| mail.value().trim());
    let name = [name.as_str(), contact.organization().trim()]
        .into_iter()
        .find(|name| !name.is_empty())
        .unwrap_or_default();
    Contact {
        name: match mail.filter(|mail| phones.is_empty() && !mail.is_empty()) {
            Some(mail) => words(&[name, mail]),
            None => name.to_owned(),
        },
        phones,
        user: String::new(),
    }
}

fn digits(number: &str) -> String {
    number.chars().filter(char::is_ascii_digit).collect()
}

impl Worker {
    pub(crate) fn contacts(&self) -> Result<Vec<Contact>> {
        let mut found = Vec::new();
        for row in self.hub.chats()? {
            if !people::is_contact(&row) || row.left || row.id == self.hub.me() {
                continue;
            }
            let phone = self.hub.kept(&people::phone_key(&row.id));
            found.push(Contact {
                name: row.title,
                phones: phone
                    .into_iter()
                    .filter(|phone| !phone.is_empty())
                    .collect(),
                user: row.id,
            });
        }
        Ok(found)
    }

    /// Those the phone found among its own contacts: it shares everyone it
    /// knows on Signal. Asking Signal about other numbers takes its contact
    /// discovery service, which this app does not have.
    pub(crate) fn match_contacts(&self, contacts: &[Contact]) -> Result<Vec<ContactMatch>> {
        let mut found = Vec::new();
        for contact in contacts {
            for by in &contact.phones {
                let one = Contact {
                    phones: vec![by.clone()],
                    ..Contact::default()
                };
                let Some(user) = self.contact_chat(&one)? else {
                    continue;
                };
                if let Some(row) = self.hub.find_chat(&user)? {
                    let (by, person) = (by.clone(), self.person_of(&row));
                    found.push(ContactMatch { by, person });
                }
            }
        }
        Ok(found)
    }

    /// A contact's chat, among the people this device knows.
    pub(crate) fn contact_chat(&self, contact: &Contact) -> Result<Option<String>> {
        let numbers: Vec<String> = contact.phones.iter().map(|phone| digits(phone)).collect();
        let found = self.contacts()?.into_iter().find(|known| {
            let same =
                |phone: &String| numbers.contains(&digits(phone)) && !digits(phone).is_empty();
            (known.user == contact.user && !contact.user.is_empty())
                || known.phones.iter().any(same)
        });
        Ok(found.map(|known| known.user))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use presage::libsignal_service::proto::data_message::contact::Email;

    #[test]
    fn a_contact_is_read_as_it_was_sent() {
        let ada = Contact {
            name: "Ada Example Two".into(),
            phones: vec!["+1 555 0100".into(), "+15550101".into()],
            user: String::new(),
        };
        assert_eq!(read(&made(&ada)), ada);
        let bare = Contact {
            phones: vec!["+15550100".into()],
            ..Contact::default()
        };
        assert_eq!(read(&made(&bare)).name, "+15550100");
        let mail = data_message::Contact {
            organization: Some("Example Ltd".into()),
            email: vec![Email {
                value: Some("a@example.com".into()),
                ..Default::default()
            }],
            ..Default::default()
        };
        assert_eq!(read(&mail).name, "Example Ltd a@example.com");
    }
}
