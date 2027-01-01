//! Locations, venues, live locations and contacts, as Telegram has them.
//!
//! A live location is a message of its own kind that its sender edits
//! (`editMessageLiveLocation`) until its period ends. TDLib keeps the list
//! of those this client has to move (`updateActiveLiveLocationMessages`),
//! also over a restart, so [`Client::live_shares`] answers from it and
//! nothing here follows message ids.

use std::time::{SystemTime, UNIX_EPOCH};

use tdlib_rs::enums::{self, InputMessageContent, MessageContent};
use tdlib_rs::{functions, types};

use crm_chat_core::{
    ChatPreview, Contact, Degrees, LiveLocation, LivePoint, LiveShare, Location, NewLocation,
};

use crate::rights::row;
use crate::schedule::SendOptions;
use crate::{chat_tdlib_id, enrich, message_from_td, public_error, rt, Client, Message};

/// How long Telegram lets a live location run, in seconds; `FOREVER` too.
const LIVE_MIN: i32 = 60;
const LIVE_MAX: i32 = 86_400;
const FOREVER: i32 = i32::MAX;

/// How long a logout waits for one live location to stop.
const LOGOUT_WAIT: std::time::Duration = std::time::Duration::from_secs(3);

pub(crate) fn now() -> i32 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            i32::try_from(since.as_secs()).unwrap_or(i32::MAX)
        })
}

/// The location of a location, venue or live location message; `updated`
/// is when the message was sent or last edited.
pub(crate) fn location_of(content: &MessageContent, updated: i32) -> Option<Location> {
    location_at(content, updated, now())
}

/// A live location's new place: it moved just now.
pub(crate) fn moved(content: &MessageContent) -> Option<Location> {
    location_of(content, now())
}

fn location_at(content: &MessageContent, updated: i32, now: i32) -> Option<Location> {
    match content {
        MessageContent::MessageLocation(message) => Some(point(&message.location)),
        MessageContent::MessageVenue(message) => Some(Location {
            title: message.venue.title.clone(),
            address: message.venue.address.clone(),
            ..point(&message.venue.location)
        }),
        MessageContent::MessageLiveLocation(message) => Some(Location {
            live: Some(LiveLocation {
                until: match message.expires_in {
                    ..=0 => 0,
                    // Shared until stopped.
                    _ if message.location.live_period == FOREVER => FOREVER,
                    left => now.saturating_add(left),
                },
                updated,
                heading: message.location.heading,
                stopped: message.expires_in <= 0,
            }),
            ..point(&message.location.location)
        }),
        _ => None,
    }
}

fn point(location: &types::Location) -> Location {
    Location {
        latitude: Degrees(location.latitude),
        longitude: Degrees(location.longitude),
        // At most 1500 metres, Telegram says.
        accuracy: location.horizontal_accuracy.round().clamp(0.0, 1500.0) as i32,
        ..Location::default()
    }
}

/// The contact of a contact message.
pub(crate) fn contacts_of(content: &MessageContent) -> Vec<Contact> {
    match content {
        MessageContent::MessageContact(message) => vec![contact(&message.contact)],
        _ => Vec::new(),
    }
}

fn contact(contact: &types::Contact) -> Contact {
    let name = format!("{} {}", contact.first_name, contact.last_name);
    let mut phones = vec![contact.phone_number.clone()];
    // The vCard may have more numbers than the one Telegram names.
    phones.extend(Contact::from_vcard("", &contact.vcard).phones);
    let mut shown: Vec<String> = Vec::new();
    for phone in phones.iter().map(|phone| international(phone)) {
        let known = shown.iter().any(|known| digits(known) == digits(&phone));
        if !phone.is_empty() && !known {
            shown.push(phone);
        }
    }
    Contact {
        name: name.trim().to_owned(),
        phones: shown,
        user: user_ref(contact.user_id),
    }
}

/// Telegram gives numbers in full without their `+`.
pub(crate) fn international(phone: &str) -> String {
    if phone.starts_with(|c: char| c.is_ascii_digit() && c != '0') {
        format!("+{phone}")
    } else {
        phone.to_owned()
    }
}

pub(crate) fn digits(phone: &str) -> String {
    phone.chars().filter(char::is_ascii_digit).collect()
}

pub(crate) fn user_ref(user_id: i64) -> String {
    if user_id == 0 {
        String::new()
    } else {
        format!("user:{user_id}")
    }
}

fn td_point(latitude: Degrees, longitude: Degrees, accuracy: i32) -> types::Location {
    types::Location {
        latitude: latitude.0,
        longitude: longitude.0,
        horizontal_accuracy: f64::from(accuracy.clamp(0, 1500)),
    }
}

fn location_content(location: &NewLocation) -> Result<InputMessageContent, String> {
    if let Some(problem) = location.problem() {
        return Err(problem.into());
    }
    let at = td_point(location.latitude, location.longitude, location.accuracy);
    let title = location.title.trim();
    Ok(if title.is_empty() {
        InputMessageContent::InputMessageLocation(types::InputMessageLocation { location: at })
    } else {
        InputMessageContent::InputMessageVenue(types::InputMessageVenue {
            venue: types::Venue {
                location: at,
                title: title.to_owned(),
                address: location.address.trim().to_owned(),
                ..types::Venue::default()
            },
        })
    })
}

fn live_location(point: &LivePoint, seconds: i32) -> types::LiveLocation {
    types::LiveLocation {
        location: td_point(point.latitude, point.longitude, point.accuracy),
        live_period: seconds,
        heading: point.heading.clamp(0, 360),
        proximity_alert_radius: 0,
    }
}

fn live_content(point: &LivePoint, seconds: i32) -> Result<InputMessageContent, String> {
    if let Some(problem) = point.problem() {
        return Err(problem.into());
    }
    if !(LIVE_MIN..=LIVE_MAX).contains(&seconds) {
        return Err("Telegram shares a live location for a minute to a day".into());
    }
    Ok(InputMessageContent::InputMessageLiveLocation(
        types::InputMessageLiveLocation {
            location: live_location(point, seconds),
        },
    ))
}

fn contact_content(contact: &Contact) -> Result<InputMessageContent, String> {
    let phone = contact
        .phones
        .first()
        .map(|phone| phone.trim())
        .filter(|phone| !phone.is_empty())
        .ok_or_else(|| "Telegram sends only a contact with a number".to_owned())?;
    let name: String = contact.shown().chars().take(64).collect();
    // More than one number travels in the vCard, which Telegram limits to
    // 2048 bytes.
    let vcard = Some(contact.vcard(false))
        .filter(|card| contact.phones.len() > 1 && card.len() <= 2048)
        .unwrap_or_default();
    Ok(InputMessageContent::InputMessageContact(
        types::InputMessageContact {
            contact: types::Contact {
                phone_number: phone.to_owned(),
                first_name: name,
                last_name: String::new(),
                vcard,
                user_id: user_id(&contact.user).unwrap_or(0),
            },
        },
    ))
}

pub(crate) fn user_id(user: &str) -> Option<i64> {
    user.strip_prefix("user:")?.parse().ok()
}

/// The live locations TDLib says this client has to move, as
/// `Shared::live_shares` keeps them.
pub(crate) fn shares_of(messages: &[types::Message]) -> Vec<Share> {
    messages
        .iter()
        .filter_map(|message| {
            let updated = message.edit_date.max(message.date);
            let live = location_of(&message.content, updated)?.live?;
            (!live.stopped).then_some(Share {
                chat_id: message.chat_id,
                message_id: message.id,
                until: live.until,
            })
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Share {
    chat_id: i64,
    message_id: i64,
    until: i32,
}

fn message_id(message: &str) -> Result<i64, String> {
    message
        .parse()
        .map_err(|_| "message id is not a Telegram id".to_owned())
}

impl Client {
    async fn send_place(
        &self,
        id: &str,
        chat_id: &str,
        content: InputMessageContent,
        options: &SendOptions,
    ) -> Result<Message, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        functions::get_chat(td_chat_id, client_id)
            .await
            .map_err(public_error)?;
        let enums::Message::Message(sent) = functions::send_message(
            td_chat_id,
            crate::threads::topic_of(chat_id),
            None,
            crate::schedule::send_options(options),
            content,
            client_id,
        )
        .await
        .map_err(public_error)?;
        let mut sent = vec![message_from_td(sent)];
        enrich::enrich(&mut sent, td_chat_id, client_id).await;
        sent.pop().ok_or_else(|| "REQUEST_FAILED".to_owned())
    }

    /// Sends a point, or a venue when it has a title.
    pub async fn send_location(
        &self,
        id: &str,
        chat_id: &str,
        location: &NewLocation,
        options: &SendOptions,
    ) -> Result<Message, String> {
        self.send_place(id, chat_id, location_content(location)?, options)
            .await
    }

    pub async fn send_contact(
        &self,
        id: &str,
        chat_id: &str,
        contact: &Contact,
        options: &SendOptions,
    ) -> Result<Message, String> {
        self.send_place(id, chat_id, contact_content(contact)?, options)
            .await
    }

    /// Shares a live location for `seconds`: a minute to a day.
    pub async fn start_live_location(
        &self,
        id: &str,
        chat_id: &str,
        point: &LivePoint,
        seconds: i32,
    ) -> Result<Message, String> {
        let content = live_content(point, seconds)?;
        self.send_place(id, chat_id, content, &SendOptions::default())
            .await
    }

    pub async fn move_live_location(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        point: &LivePoint,
    ) -> Result<(), String> {
        if let Some(problem) = point.problem() {
            return Err(problem.into());
        }
        let client_id = self.ready_client(id)?;
        let (chat, message) = (chat_tdlib_id(id, chat_id)?, message_id(message)?);
        // The period stays the message's own: read it rather than change
        // when the sharing ends.
        let enums::Message::Message(sent) = functions::get_message(chat, message, client_id)
            .await
            .map_err(public_error)?;
        let MessageContent::MessageLiveLocation(live) = &sent.content else {
            return Err("Not a live location".into());
        };
        if live.expires_in <= 0 {
            return Err("The live location has ended".into());
        }
        let moved = live_location(point, live.location.live_period);
        match functions::edit_message_live_location(chat, message, Some(moved), client_id).await {
            Ok(_) => Ok(()),
            // The same place as before.
            Err(error) if error.message.contains("MESSAGE_NOT_MODIFIED") => Ok(()),
            Err(error) => Err(public_error(error)),
        }
    }

    pub async fn stop_live_location(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
    ) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let (chat, message) = (chat_tdlib_id(id, chat_id)?, message_id(message)?);
        functions::edit_message_live_location(chat, message, None, client_id)
            .await
            .map(|_| ())
            .map_err(public_error)
    }

    /// What this client shares now.
    pub async fn live_shares(&self, id: &str) -> Result<Vec<LiveShare>, String> {
        let client_id = self.ready_client(id)?;
        let now = now();
        let shares = self.shared.live_shares.lock().expect("live shares");
        Ok(shares
            .get(&client_id)
            .into_iter()
            .flatten()
            .filter(|share| share.until > now)
            .map(|share| LiveShare {
                chat_id: format!("{id}:{}", share.chat_id),
                message_id: share.message_id.to_string(),
                until: share.until,
            })
            .collect())
    }

    /// Stops what the account still shares, before it is logged out: nothing
    /// could end it for the others then. A logout does not wait long for it.
    pub(crate) async fn stop_live_shares(&self, id: &str) {
        for share in self.live_shares(id).await.unwrap_or_default() {
            let stop = self.stop_live_location(id, &share.chat_id, &share.message_id);
            let _ = rt::timeout(LOGOUT_WAIT, stop).await;
        }
    }

    /// The account's contacts, by name.
    pub async fn contacts(&self, id: &str) -> Result<Vec<Contact>, String> {
        let client_id = self.ready_client(id)?;
        let enums::Users::Users(users) = functions::get_contacts(client_id)
            .await
            .map_err(public_error)?;
        let mut contacts = Vec::with_capacity(users.user_ids.len());
        for user_id in users.user_ids {
            // From TDLib's memory: it has every contact's user.
            let Ok(enums::User::User(user)) = functions::get_user(user_id, client_id).await else {
                continue;
            };
            // A bot can be among them, and is nobody's contact.
            if crate::rooms::is_bot(&user) {
                continue;
            }
            contacts.push(Contact {
                name: format!("{} {}", user.first_name, user.last_name)
                    .trim()
                    .to_owned(),
                phones: Some(international(&user.phone_number))
                    .filter(|phone| !phone.is_empty())
                    .into_iter()
                    .collect(),
                user: user_ref(user.id),
            });
        }
        contacts.sort_by_key(|contact| contact.name.to_lowercase());
        Ok(contacts)
    }

    /// The private chat with a contact: by who Telegram says it is, else by
    /// its numbers. `None` when Telegram knows nobody by them (or they hide
    /// it).
    pub async fn contact_chat(
        &self,
        id: &str,
        contact: &Contact,
    ) -> Result<Option<ChatPreview>, String> {
        let client_id = self.ready_client(id)?;
        let mut user = user_id(&contact.user);
        for phone in &contact.phones {
            if user.is_some() {
                break;
            }
            match functions::search_user_by_phone_number(digits(phone), false, client_id).await {
                Ok(enums::User::User(found)) => user = Some(found.id),
                Err(error) if error.code == 404 => {}
                Err(error) => return Err(public_error(error)),
            }
        }
        let Some(user) = user else {
            return Ok(None);
        };
        let enums::Chat::Chat(chat) = functions::create_private_chat(user, false, client_id)
            .await
            .map_err(public_error)?;
        Ok(Some(row(
            &self.shared,
            client_id,
            id,
            chat,
            self.me_id(client_id).await,
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn live(expires_in: i32, period: i32) -> MessageContent {
        MessageContent::MessageLiveLocation(types::MessageLiveLocation {
            location: types::LiveLocation {
                location: types::Location {
                    latitude: 1.5,
                    longitude: -2.5,
                    horizontal_accuracy: 12.4,
                },
                live_period: period,
                heading: 90,
                proximity_alert_radius: 0,
            },
            expires_in,
        })
    }

    #[test]
    fn a_live_location_runs_until_its_time_ends() {
        let shown = location_at(&live(600, 900), 1000, 1300).unwrap();
        assert_eq!(
            (shown.latitude.0, shown.longitude.0, shown.accuracy),
            (1.5, -2.5, 12)
        );
        let running = shown.live.unwrap();
        assert_eq!((running.until, running.updated), (1900, 1000));
        assert!(!running.stopped && running.heading == 90);
        let ended = location_at(&live(0, 900), 1000, 1300).unwrap().live;
        assert!(ended.unwrap().stopped);
        let forever = location_at(&live(FOREVER, FOREVER), 1000, 1300).unwrap();
        assert_eq!(forever.live.unwrap().until, FOREVER);
    }

    #[test]
    fn only_running_shares_are_moved() {
        let message = |id: i64, content| {
            let mut message: types::Message = serde_json::from_value(serde_json::json!({
                "@type": "message", "id": id, "chat_id": 5,
                "sender_id": {"@type": "messageSenderUser", "user_id": 1},
                "is_outgoing": true, "is_pinned": false, "is_from_offline": false,
                "can_be_saved": true, "has_timestamped_media": false,
                "is_channel_post": false, "is_paid_star_suggested_post": false,
                "is_paid_gram_suggested_post": false, "contains_unread_mention": false,
                "contains_unread_poll_votes": false, "date": 1_700_000_000, "edit_date": 0,
                "unread_reactions": [], "self_destruct_in": 0.0, "auto_delete_in": 0.0,
                "via_bot_user_id": 0, "sender_business_bot_user_id": 0,
                "sender_boost_count": 0, "sender_tag": "", "paid_message_star_count": 0,
                "author_signature": "", "media_album_id": "0", "effect_id": "0",
                "summary_language_code": "", "content": {"@type": "messageUnsupported"},
                "ephemeral_message_id": 0, "chat_instance": "0"
            }))
            .expect("TDLib message");
            message.content = content;
            message
        };
        let shares = shares_of(&[
            message(1, live(600, 900)),
            message(2, live(0, 900)),
            message(3, MessageContent::MessageUnsupported),
        ]);
        assert_eq!(
            shares
                .iter()
                .map(|share| share.message_id)
                .collect::<Vec<_>>(),
            [1]
        );
    }

    #[test]
    fn a_title_makes_a_venue() {
        let mut place = NewLocation {
            latitude: Degrees(1.0),
            longitude: Degrees(2.0),
            accuracy: 9000,
            ..NewLocation::default()
        };
        let InputMessageContent::InputMessageLocation(bare) = location_content(&place).unwrap()
        else {
            panic!("not a location");
        };
        assert_eq!(bare.location.horizontal_accuracy, 1500.0);
        place.title = " Buoy ".into();
        let InputMessageContent::InputMessageVenue(venue) = location_content(&place).unwrap()
        else {
            panic!("not a venue");
        };
        assert_eq!(venue.venue.title, "Buoy");
        place.latitude = Degrees(91.0);
        assert!(location_content(&place).is_err());
    }

    #[test]
    fn a_live_location_has_telegrams_limits() {
        let point = LivePoint::default();
        assert!(live_content(&point, 59).is_err());
        assert!(live_content(&point, 60).is_ok());
        assert!(live_content(&point, 86_401).is_err());
    }

    #[test]
    fn a_contact_goes_out_and_comes_back() {
        let ann = Contact {
            name: "Ann Lee".into(),
            phones: vec!["+15550100".into(), "+15550101".into()],
            user: "user:42".into(),
        };
        let InputMessageContent::InputMessageContact(sent) = contact_content(&ann).unwrap() else {
            panic!("not a contact");
        };
        assert_eq!(sent.contact.user_id, 42);
        // Telegram answers with the number in full, without its plus.
        let read = contact(&types::Contact {
            phone_number: "15550100".into(),
            ..sent.contact
        });
        assert_eq!(read, ann);
        assert!(contact_content(&Contact::default()).is_err());
    }
}
