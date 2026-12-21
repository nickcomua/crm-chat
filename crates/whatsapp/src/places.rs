//! Locations and contact cards: read from WhatsApp's messages, and sent.
//!
//! A live location is only received, and only where it began: WhatsApp
//! sends its moves to phones over a channel of their own, which linked
//! devices are not given (WhatsApp Web says "view it on your phone" too).

use crm_chat_core::{Contact, Degrees, LiveLocation, Location, NewLocation};
use whatsapp_rust::proto_helpers::MessageExt;
use whatsapp_rust::waproto::protobuf::MessageField;
use whatsapp_rust::waproto::whatsapp as wa;
use whatsapp_rust::Jid;

use crate::store::ChatRow;
use crate::{ids, store_error, view, wa_error, Chat, ChatKind, Error, Message, WhatsApp};

/// The location a message carries; `sent` is when it was sent (Unix
/// seconds).
pub fn location_of(message: &wa::Message, sent: i64) -> Option<Location> {
    let base = message.get_base_message();
    if let Some(live) = base.live_location_message.as_option() {
        return Some(Location {
            latitude: Degrees(live.degrees_latitude?),
            longitude: Degrees(live.degrees_longitude?),
            accuracy: metres(live.accuracy_in_meters),
            title: String::new(),
            address: String::new(),
            live: Some(LiveLocation {
                // The message does not say how long it runs.
                until: 0,
                updated: i32::try_from(sent).unwrap_or(0),
                heading: metres(live.degrees_clockwise_from_magnetic_north),
                stopped: false,
            }),
        });
    }
    let place = base.location_message.as_option()?;
    Some(Location {
        latitude: Degrees(place.degrees_latitude?),
        longitude: Degrees(place.degrees_longitude?),
        accuracy: metres(place.accuracy_in_meters),
        title: place.name.clone().unwrap_or_default(),
        address: place.address.clone().unwrap_or_default(),
        live: None,
    })
}

fn metres(value: Option<u32>) -> i32 {
    value
        .and_then(|value| i32::try_from(value).ok())
        .unwrap_or(0)
}

/// The contact cards a message carries.
pub fn contacts_of(message: &wa::Message) -> Vec<Contact> {
    let base = message.get_base_message();
    let one = base.contact_message.as_option();
    let many = base.contacts_array_message.as_option();
    one.into_iter()
        .chain(many.into_iter().flat_map(|many| many.contacts.iter()))
        .map(|card| {
            let vcard = card.vcard.as_deref().unwrap_or("");
            Contact {
                user: account_in(vcard),
                ..Contact::from_vcard(card.display_name.as_deref().unwrap_or(""), vcard)
            }
        })
        .collect()
}

/// The WhatsApp account a card's number is, as WhatsApp marks it
/// (`TEL;…;waid=<digits>:…`); "" when none is.
fn account_in(vcard: &str) -> String {
    let digits: String = vcard
        .split_once("waid=")
        .map(|(_, rest)| rest.chars().take_while(char::is_ascii_digit).collect())
        .unwrap_or_default();
    if digits.is_empty() {
        digits
    } else {
        Jid::pn(digits).to_string()
    }
}

fn location_message(location: &NewLocation) -> Result<wa::Message, Error> {
    if let Some(problem) = location.problem() {
        return Err(Error::Unsupported(problem.into()));
    }
    let named = |text: &str| Some(text.trim().to_owned()).filter(|text| !text.is_empty());
    let mut place = wa::message::LocationMessage::default();
    place.degrees_latitude = Some(location.latitude.0);
    place.degrees_longitude = Some(location.longitude.0);
    place.name = named(&location.title);
    place.address = named(&location.address);
    place.accuracy_in_meters = u32::try_from(location.accuracy).ok().filter(|m| *m > 0);
    let mut message = wa::Message::default();
    message.location_message = MessageField::some(place);
    Ok(message)
}

fn contact_message(contact: &Contact) -> Result<wa::Message, Error> {
    if contact.phones.iter().all(|phone| phone.trim().is_empty()) {
        return Err(Error::Unsupported("a contact needs a number".into()));
    }
    let mut card = wa::message::ContactMessage::default();
    card.display_name = Some(contact.shown().to_owned());
    // The card says a number is a WhatsApp account only where that is known.
    card.vcard = Some(contact.vcard(!contact.user.is_empty()));
    let mut message = wa::Message::default();
    message.contact_message = MessageField::some(card);
    Ok(message)
}

impl WhatsApp {
    pub async fn send_location(
        &self,
        chat_id: &str,
        location: &NewLocation,
    ) -> Result<Message, Error> {
        self.send(chat_id, location_message(location)?).await
    }

    pub async fn send_contact(&self, chat_id: &str, contact: &Contact) -> Result<Message, Error> {
        self.send(chat_id, contact_message(contact)?).await
    }

    /// The account's address book, as its phone synced it, by name.
    pub fn contacts(&self) -> Result<Vec<Contact>, Error> {
        let named = self
            .inner
            .store
            .read(|db| {
                let mut people: Vec<(String, String)> = Vec::new();
                for (jid, name) in db.contacts()? {
                    // A person is kept under the number, the LID or both.
                    let key = view::person_key(db, &jid)?;
                    if !people.iter().any(|(known, _)| *known == key) {
                        people.push((key, name));
                    }
                }
                Ok(people)
            })
            .map_err(store_error)?;
        Ok(named
            .into_iter()
            .filter_map(|(jid, name)| {
                let person = ids::parse(&jid).filter(|jid| jid.server.is_pn_family())?;
                Some(Contact {
                    name,
                    phones: vec![ids::phone(&person)],
                    user: jid,
                })
            })
            .collect())
    }

    /// The dialog with a contact: by who WhatsApp says it is, else asking
    /// WhatsApp for the number. `None` when it has no account. The dialog
    /// is kept only once something is sent in it.
    pub async fn contact_chat(&self, contact: &Contact) -> Result<Option<Chat>, Error> {
        let mut found = ids::parse(&contact.user);
        if found.is_none() {
            let numbers: Vec<Jid> = contact
                .phones
                .iter()
                .map(|phone| phone.chars().filter(char::is_ascii_digit).collect())
                .filter(|digits: &String| !digits.is_empty())
                .map(Jid::pn)
                .collect();
            let client = self.ready_client().await?;
            found = client
                .contacts()
                .is_on_whatsapp(&numbers)
                .await
                .map_err(wa_error)?
                .into_iter()
                .find(|answer| answer.is_registered)
                .map(|answer| answer.pn_jid.unwrap_or(answer.jid));
        }
        let Some(person) = found else {
            return Ok(None);
        };
        let Some(kind @ (ChatKind::Dialog | ChatKind::Saved)) =
            ids::chat_kind(&person, &self.inner.own().jids())
        else {
            return Ok(None);
        };
        self.inner
            .store
            .read(|db| {
                let id = view::chat_key(db, &person)?;
                let row = db.chat(&id)?.unwrap_or_else(|| ChatRow::new(&id, kind));
                view::chat(db, &row)
            })
            .map(Some)
            .map_err(store_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_location_goes_out_and_comes_back() {
        let place = NewLocation {
            latitude: Degrees(1.5),
            longitude: Degrees(-2.5),
            accuracy: 20,
            title: "Buoy".into(),
            address: String::new(),
        };
        let message = location_message(&place).unwrap();
        assert_eq!(location_of(&message, 5), Some(place.sent()));
        let nowhere = NewLocation {
            latitude: Degrees(200.0),
            ..place
        };
        assert!(location_message(&nowhere).is_err());
    }

    #[test]
    fn a_live_location_shows_where_it_began() {
        let mut live = wa::message::LiveLocationMessage::default();
        live.degrees_latitude = Some(1.0);
        live.degrees_longitude = Some(2.0);
        let mut message = wa::Message::default();
        message.live_location_message = MessageField::some(live);
        let shown = location_of(&message, 77).unwrap().live.unwrap();
        assert_eq!((shown.until, shown.updated, shown.stopped), (0, 77, false));
    }

    #[test]
    fn contacts_name_their_whatsapp_account() {
        let ann = Contact {
            name: "Ann".into(),
            phones: vec!["+1 555 0100".into()],
            user: "15550100@s.whatsapp.net".into(),
        };
        assert_eq!(
            contacts_of(&contact_message(&ann).unwrap()),
            std::slice::from_ref(&ann)
        );
        // Not known to be on WhatsApp: the card does not claim it.
        let stranger = Contact {
            user: String::new(),
            ..ann.clone()
        };
        let sent = contact_message(&stranger).unwrap();
        assert_eq!(contacts_of(&sent), [stranger]);

        let mut both = wa::message::ContactsArrayMessage::default();
        for _ in 0..2 {
            let mut card = wa::message::ContactMessage::default();
            card.vcard = Some(ann.vcard(true));
            both.contacts.push(card);
        }
        let mut message = wa::Message::default();
        message.contacts_array_message = MessageField::some(both);
        assert_eq!(contacts_of(&message).len(), 2);
        assert!(contact_message(&Contact::default()).is_err());
    }
}
