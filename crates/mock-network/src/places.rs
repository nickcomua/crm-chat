//! Locations, live locations and contacts in the mock: A's side of the
//! three capabilities, and what a peer sends of each.

use async_trait::async_trait;
use crm_chat_core::{
    ChatPreview, Contact, LiveEvent, LiveLocation, LivePoint, LiveShare, Location, Message,
    NewLocation, SendOptions,
};
use crm_chat_network::{Contacts, Error, LiveLocations, Locations, Result};

use crate::peer::{MockPeer, Place};
use crate::world::{keys, mid, name_of, Content, State, Who, A, B, C};
use crate::MockNetwork;

/// B's and C's numbers, from the range set aside for fiction.
pub const B_PHONE: &str = "+1 555 0102";
pub const C_PHONE: &str = "+1 555 0103";

fn bad(text: impl Into<String>) -> Error {
    Error::new(text.into())
}

fn digits(phone: &str) -> String {
    phone.chars().filter(char::is_ascii_digit).collect()
}

pub(crate) fn location_content(location: &NewLocation, options: &SendOptions) -> Result<Content> {
    if let Some(problem) = location.problem() {
        return Err(bad(problem));
    }
    Ok(Content {
        location: Some(location.sent()),
        silent: options.silent,
        schedule: options.schedule,
        ..Content::default()
    })
}

pub(crate) fn contact_content(contact: &Contact, options: &SendOptions) -> Result<Content> {
    if contact.phones.is_empty() {
        return Err(bad("A contact needs a number"));
    }
    Ok(Content {
        contacts: vec![contact.clone()],
        silent: options.silent,
        schedule: options.schedule,
        ..Content::default()
    })
}

/// A live location's message: it runs `seconds` from now.
fn live_content(state: &State, point: &LivePoint, seconds: i32) -> Result<Content> {
    if let Some(problem) = point.problem() {
        return Err(bad(problem));
    }
    if seconds <= 0 {
        return Err(bad("A live location needs a time"));
    }
    let now = state.now();
    Ok(Content {
        location: Some(Location {
            latitude: point.latitude,
            longitude: point.longitude,
            accuracy: point.accuracy,
            live: Some(LiveLocation {
                until: now.saturating_add(seconds),
                updated: now,
                heading: point.heading,
                stopped: false,
            }),
            ..Location::default()
        }),
        ..Content::default()
    })
}

/// Moves (`Some`) or stops (`None`) `who`'s own live location.
fn change_live(
    state: &mut State,
    who: Who,
    key: &str,
    message: u64,
    point: Option<&LivePoint>,
) -> Result<()> {
    let now = state.now();
    let chat = state.chat_mut(key)?;
    let m = chat
        .messages
        .iter_mut()
        .find(|m| m.id == message && m.from == who.user && !m.deleted)
        .ok_or_else(|| bad("No such live location"))?;
    let location = m
        .location
        .as_mut()
        .ok_or_else(|| bad("Not a live location"))?;
    let live = location
        .live
        .as_mut()
        .filter(|live| !live.stopped && live.until > now)
        .ok_or_else(|| bad("The live location has ended"))?;
    match point {
        Some(point) => {
            live.updated = now;
            live.heading = point.heading;
            location.latitude = point.latitude;
            location.longitude = point.longitude;
            location.accuracy = point.accuracy;
        }
        None => live.stopped = true,
    }
    state.tell_a(|state, account| {
        let m = state.world.chats.get(key)?.msg(message)?;
        Some(LiveEvent::Location {
            chat_id: State::chat_id(Who::device(account), key, None),
            message_id: message.to_string(),
            location: m.location.clone()?,
        })
    });
    Ok(())
}

#[async_trait]
impl Locations for MockNetwork {
    async fn send_location(
        &self,
        id: &str,
        chat_id: &str,
        location: &NewLocation,
        options: &SendOptions,
    ) -> Result<Message> {
        let (key, thread) = self.chat(id, chat_id)?;
        let content = location_content(location, options)?;
        self.send(|state| {
            let message = state.post(Who::device(id), &key, thread, content)?;
            Self::message_in(state, id, &key, message)
        })
        .await
    }
}

#[async_trait]
impl LiveLocations for MockNetwork {
    async fn start_live_location(
        &self,
        id: &str,
        chat_id: &str,
        point: &LivePoint,
        seconds: i32,
    ) -> Result<Message> {
        let (key, thread) = self.chat(id, chat_id)?;
        self.send(|state| {
            let content = live_content(state, point, seconds)?;
            let message = state.post(Who::device(id), &key, thread, content)?;
            Self::message_in(state, id, &key, message)
        })
        .await
    }

    async fn move_live_location(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        point: &LivePoint,
    ) -> Result<()> {
        if let Some(problem) = point.problem() {
            return Err(bad(problem));
        }
        let (key, _) = self.chat(id, chat_id)?;
        let message = mid(message)?;
        self.write(|state| change_live(state, Who::device(id), &key, message, Some(point)))
    }

    async fn stop_live_location(&self, id: &str, chat_id: &str, message: &str) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        let message = mid(message)?;
        self.write(|state| change_live(state, Who::device(id), &key, message, None))
    }

    async fn live_shares(&self, id: &str) -> Result<Vec<LiveShare>> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            let now = state.now();
            let mut shares = Vec::new();
            for (key, chat) in &state.world.chats {
                for m in chat
                    .messages
                    .iter()
                    .filter(|m| m.from == A && !m.deleted && !m.pending)
                {
                    let live = m.location.as_ref().and_then(|l| l.live.as_ref());
                    if let Some(live) = live.filter(|live| !live.stopped && live.until > now) {
                        shares.push(LiveShare {
                            chat_id: State::chat_id(Who::device(id), key, m.thread.as_deref()),
                            message_id: crate::manners::shown_id(state.pose, m.id),
                            until: live.until,
                        });
                    }
                }
            }
            Ok(shares)
        })
    }
}

#[async_trait]
impl Contacts for MockNetwork {
    async fn send_contact(
        &self,
        id: &str,
        chat_id: &str,
        contact: &Contact,
        options: &SendOptions,
    ) -> Result<Message> {
        let (key, thread) = self.chat(id, chat_id)?;
        let content = contact_content(contact, options)?;
        self.send(|state| {
            let message = state.post(Who::device(id), &key, thread, content)?;
            Self::message_in(state, id, &key, message)
        })
        .await
    }

    async fn contacts(&self, id: &str) -> Result<Vec<Contact>> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            let direct = state.world.chats.get(keys::DIRECT);
            let bot = direct.is_some_and(|chat| state.says_bot(chat));
            Ok([(B, B_PHONE), (C, C_PHONE)]
                .into_iter()
                .filter(|(user, _)| !(bot && *user == B))
                .map(|(user, phone)| Contact {
                    name: name_of(user).to_owned(),
                    phones: vec![phone.to_owned()],
                    user: String::new(),
                })
                .collect())
        })
    }

    async fn contact_chat(&self, id: &str, contact: &Contact) -> Result<Option<ChatPreview>> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            let is = |known: &str| contact.phones.iter().any(|p| digits(p) == digits(known));
            let key = if is(B_PHONE) {
                keys::DIRECT
            } else if is(C_PHONE) {
                keys::STRANGER
            } else {
                return Ok(None);
            };
            // C has no chat with A until C writes.
            Ok(state
                .world
                .chats
                .get(key)
                .map(|chat| state.preview(chat, Who::device(id))))
        })
    }
}

impl MockPeer {
    /// Sends a location or a venue.
    pub fn send_location(&self, place: &Place, location: &NewLocation) -> Result<String> {
        self.post(place, location_content(location, &SendOptions::default())?)
    }

    pub fn send_contact(&self, place: &Place, contact: &Contact) -> Result<String> {
        self.post(place, contact_content(contact, &SendOptions::default())?)
    }

    /// Starts sharing a live location for `seconds`.
    pub fn start_live(&self, place: &Place, point: &LivePoint, seconds: i32) -> Result<String> {
        let content = self
            .network
            .read(|state| live_content(state, point, seconds))?;
        self.post(place, content)
    }

    /// Moves the peer's newest live location in the chat, or stops it.
    pub fn change_live(&self, place: &Place, point: Option<&LivePoint>) -> Result<()> {
        self.network.write(|state| {
            let (key, _) = self.resolve(state, place)?;
            let who = self.who();
            let id = state
                .find(&key, who, |m| {
                    m.from == who.user && m.location.as_ref().is_some_and(|l| l.live.is_some())
                })
                .ok_or_else(|| bad("No live location here"))?;
            change_live(state, who, &key, id, point)
        })
    }
}
