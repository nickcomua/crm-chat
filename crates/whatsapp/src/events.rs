//! Events: a message that asks who comes, with a name, a time and a place.
//!
//! An answer is a message of its own, encrypted as a vote in a poll is
//! (`polls.rs`): with a key made from the event's secret, its id, its author
//! and the person who answers. A person's last answer counts. Answers are
//! kept where votes are, in a word each ([`GOING`], [`MAYBE`],
//! [`NOT_GOING`]).

use crm_chat_core::{
    ButtonDoes, Card, CardFact, CardKind, CardOpens, MessageButton, NewEvent, PlannedEvent,
};
use whatsapp_rust::proto_helpers::MessageExt;
use whatsapp_rust::wacore::event::decrypt_event_response_with_secret;
use whatsapp_rust::waproto::codec;
use whatsapp_rust::waproto::protobuf::MessageField;
use whatsapp_rust::waproto::whatsapp as wa;
use whatsapp_rust::EventResponseType;

use crate::page::{local, Accounts};
use crate::store::{Db, MessageRow};
use crate::view::{self, ME};
use crate::{ids, parse_chat, polls, store_error, wa_error, Error, WhatsApp};

const GOING: &str = "going";
const MAYBE: &str = "maybe";
const NOT_GOING: &str = "not_going";

/// The answers, in the order they are shown: the word kept, the button, and
/// the line with who gave it.
const ANSWERS: [(&str, &str, &str); 3] = [
    (GOING, "Going", "Going"),
    (MAYBE, "Maybe", "Maybe"),
    (NOT_GOING, "Can't go", "Can't go"),
];

/// The most names a line has.
const NAMES: usize = 12;

/// How many of a chat's newest messages are looked through for events.
const LOOKED_THROUGH: usize = 1000;

/// How long an event with no end is listed once it began.
const LASTS: i64 = 12 * 3600;

/// WhatsApp's limits, as its apps have them.
const TITLE_MAX: usize = 100;
const ABOUT_MAX: usize = 2048;

pub fn of(message: &wa::Message) -> Option<&wa::message::EventMessage> {
    message.get_base_message().event_message.as_option()
}

fn written(text: Option<&String>) -> Option<&str> {
    text.map(|text| text.trim()).filter(|text| !text.is_empty())
}

fn title(event: &wa::message::EventMessage) -> &str {
    written(event.name.as_ref()).unwrap_or("Event")
}

/// The event in a line, as lists show it.
pub fn line(event: &wa::message::EventMessage) -> String {
    match written(event.name.as_ref()) {
        Some(name) => format!("Event: {name}"),
        None => "Event".into(),
    }
}

/// Unix seconds, of a time in seconds or milliseconds.
fn seconds(at: Option<i64>) -> Option<i64> {
    match at? {
        ms if ms > 100_000_000_000 => Some(ms / 1000),
        at if at > 0 => Some(at),
        _ => None,
    }
}

/// Whether nobody answers it any more.
fn over(event: &wa::message::EventMessage, now: i64) -> bool {
    event.is_canceled == Some(true) || seconds(event.end_time).is_some_and(|end| end <= now)
}

fn place(event: &wa::message::EventMessage) -> Option<String> {
    let at = event.location.as_option()?;
    let named: Vec<&str> = [written(at.name.as_ref()), written(at.address.as_ref())]
        .into_iter()
        .flatten()
        .collect();
    if named.is_empty() {
        Some(format!(
            "{:.5}, {:.5}",
            at.degrees_latitude?, at.degrees_longitude?
        ))
    } else {
        Some(named.join(", "))
    }
}

/// The event as a card, with who said what.
pub fn card(
    db: &Db<'_>,
    row: &MessageRow,
    event: &wa::message::EventMessage,
) -> rusqlite::Result<Card> {
    let mut facts = Vec::new();
    if event.is_canceled == Some(true) {
        facts.push(CardFact::new("Now", "Cancelled"));
    }
    for (label, at) in [("Starts", event.start_time), ("Ends", event.end_time)] {
        let at = seconds(at).and_then(|at| i32::try_from(at).ok());
        facts.extend(at.map(|at| CardFact::date(label, at)));
    }
    facts.extend(place(event).map(|place| CardFact::new("Where", place)));
    let answers = db.votes(&row.chat, &row.id)?;
    for (answer, _, label) in ANSWERS {
        let mut names = Vec::new();
        for (who, said) in &answers {
            if said.iter().any(|said| said == answer) {
                names.push(who);
            }
        }
        if names.is_empty() {
            continue;
        }
        let more = names.len().saturating_sub(NAMES);
        let mut shown = names
            .into_iter()
            .take(NAMES)
            .map(|who| {
                if who == ME {
                    Ok("You".to_owned())
                } else {
                    view::person_name(db, who)
                }
            })
            .collect::<rusqlite::Result<Vec<_>>>()?
            .join(", ");
        if more > 0 {
            shown = format!("{shown} and {more} more");
        }
        facts.push(CardFact::new(label, shown));
    }
    let link = written(event.join_link.as_ref())
        .filter(|link| link.starts_with("https://") || link.starts_with("http://"));
    Ok(Card {
        kind: CardKind::Event,
        title: title(event).to_owned(),
        text: written(event.description.as_ref())
            .unwrap_or_default()
            .to_owned(),
        facts,
        media: Vec::new(),
        locked: String::new(),
        opens: link.map(|url| CardOpens::Link {
            url: url.to_owned(),
        }),
    })
}

/// The answers to press, this account's own marked.
pub fn buttons(
    db: &Db<'_>,
    row: &MessageRow,
    body: &wa::Message,
    event: &wa::message::EventMessage,
) -> rusqlite::Result<Vec<Vec<MessageButton>>> {
    if over(event, view::now()) || polls::secret(body).is_none() {
        return Ok(Vec::new());
    }
    let answers = db.votes(&row.chat, &row.id)?;
    let mine = answers.iter().find(|(who, _)| who == ME);
    let row = ANSWERS
        .iter()
        .map(|(answer, text, _)| MessageButton {
            id: (*answer).to_owned(),
            text: if mine.is_some_and(|(_, said)| said.iter().any(|said| said == answer)) {
                format!("✓ {text}")
            } else {
                (*text).to_owned()
            },
            does: ButtonDoes::Answer,
        })
        .collect();
    Ok(vec![row])
}

/// The word an answer is kept in; none for a kind not known here.
fn word(said: &wa::message::EventResponseMessage) -> Option<&'static str> {
    match said.response? {
        EventResponseType::GOING => Some(GOING),
        EventResponseType::MAYBE => Some(MAYBE),
        EventResponseType::NOT_GOING => Some(NOT_GOING),
        _ => None,
    }
}

fn millis(said: &wa::message::EventResponseMessage, ts: i64) -> i64 {
    said.timestamp_ms
        .filter(|at| *at > 0)
        .unwrap_or(ts.saturating_mul(1000))
}

/// Keeps the answer a message carries. The event's id when it changed what
/// the event shows. `sender` is "" in a dialog.
pub fn apply(
    db: &Db<'_>,
    chat: &str,
    from_me: bool,
    sender: &str,
    ts: i64,
    answer: &wa::message::EncEventResponseMessage,
) -> rusqlite::Result<Option<String>> {
    let target = answer
        .event_creation_message_key
        .as_option()
        .and_then(|key| key.id.as_deref());
    let (Some(target), Some(payload), Some(iv)) = (
        target,
        answer.enc_payload.as_deref(),
        answer.enc_iv.as_deref(),
    ) else {
        return Ok(None);
    };
    let Some(row) = db.message(chat, target)? else {
        return Ok(None);
    };
    let body = codec::message_decode(&row.body).unwrap_or_default();
    let (Some(_), Some(secret)) = (of(&body), polls::secret(&body)) else {
        return Ok(None);
    };
    let people = polls::voters(db, chat, from_me, sender)?;
    let mut said = None;
    'found: for author in polls::authors(db, &row)? {
        for person in &people {
            if let Ok(found) =
                decrypt_event_response_with_secret(payload, iv, secret, target, &author, person)
            {
                said = Some(found);
                break 'found;
            }
        }
    }
    let Some(said) = said else {
        // No ids in logs.
        log::warn!("whatsapp: an answer to an event did not decrypt");
        return Ok(None);
    };
    let who = match people.first() {
        _ if from_me => ME.to_owned(),
        Some(person) => view::person_key(db, person)?,
        None => return Ok(None),
    };
    let words: Vec<String> = word(&said).map(str::to_owned).into_iter().collect();
    db.set_vote(chat, target, &who, &words, millis(&said, ts))?;
    Ok(Some(target.to_owned()))
}

/// Keeps the answers a history chunk has with an event, already decrypted
/// by the phone.
pub fn apply_history(
    db: &Db<'_>,
    chat: &str,
    event: &str,
    answers: &[wa::EventResponse],
) -> rusqlite::Result<()> {
    for answer in answers {
        let (Some(key), Some(said)) = (
            answer.event_response_message_key.as_option(),
            answer.event_response_message.as_option(),
        ) else {
            continue;
        };
        let who = if key.from_me == Some(true) {
            ME.to_owned()
        } else {
            match key.participant.as_deref().or(key.remote_jid.as_deref()) {
                Some(who) => view::person_key(db, who)?,
                None => continue,
            }
        };
        let words: Vec<String> = word(said).map(str::to_owned).into_iter().collect();
        let at = answer.timestamp_ms.filter(|at| *at > 0);
        let at = at.unwrap_or_else(|| millis(said, 0));
        db.set_vote(chat, event, &who, &words, at)?;
    }
    Ok(())
}

/// Puts what an event says now (another time, or that it is cancelled) in
/// place of what it said. False when `message` is no event, or not this
/// one's.
pub fn change(
    db: &Db<'_>,
    chat: &str,
    target: &str,
    message: &wa::Message,
) -> rusqlite::Result<bool> {
    let Some(new) = of(message) else {
        return Ok(false);
    };
    let Some(row) = db.message(chat, target)? else {
        return Ok(false);
    };
    let mut body = codec::message_decode(&row.body).unwrap_or_default();
    // The message around it stays: it has the secret the answers need.
    let inner = crate::albums::inner_mut(&mut body);
    let Some(event) = inner.event_message.as_option_mut() else {
        return Ok(false);
    };
    let context = std::mem::take(&mut event.context_info);
    *event = new.clone();
    event.context_info = context;
    db.set_body(chat, target, &codec::message_to_vec(&body))
}

/// The events of a chat that are on or to come, soonest first: those among
/// the newest messages this device has. WhatsApp keeps no list of them.
fn planned(db: &Db<'_>, chat: &str, now: i64) -> rusqlite::Result<Vec<PlannedEvent>> {
    let mut plans = Vec::new();
    for row in db.page(chat, None, LOOKED_THROUGH)? {
        if row.deleted {
            continue;
        }
        let body = codec::message_decode(&row.body).unwrap_or_default();
        let Some(event) = of(&body) else {
            continue;
        };
        let Some(start) = seconds(event.start_time) else {
            continue;
        };
        let end = seconds(event.end_time);
        if over(event, now) || end.unwrap_or(start + LASTS) <= now {
            continue;
        }
        let answers = db.votes(chat, &row.id)?;
        let comes = |said: &[String]| said.iter().any(|said| said == GOING);
        let coming = answers.iter().filter(|(_, said)| comes(said)).count();
        plans.push(PlannedEvent {
            id: row.id,
            title: title(event).to_owned(),
            description: written(event.description.as_ref())
                .unwrap_or_default()
                .to_owned(),
            place: place(event).unwrap_or_default(),
            start: i32::try_from(start).unwrap_or(i32::MAX),
            end: end.and_then(|end| i32::try_from(end).ok()),
            on: start <= now,
            coming: i32::try_from(coming).unwrap_or(i32::MAX),
            mine: answers.iter().any(|(who, said)| who == ME && comes(said)),
        });
    }
    plans.sort_by_key(|plan| plan.start);
    Ok(plans)
}

/// A new event's message, or why WhatsApp would not take it.
fn asking(new: &NewEvent, now: i64) -> Result<wa::Message, Error> {
    let no = |why: String| Err(Error::Unsupported(why));
    let (name, about) = (new.title.trim(), new.description.trim());
    if name.is_empty() || name.chars().count() > TITLE_MAX {
        return no(format!("An event's name has 1 to {TITLE_MAX} characters"));
    }
    if about.chars().count() > ABOUT_MAX {
        return no(format!(
            "An event's description has at most {ABOUT_MAX} characters"
        ));
    }
    if i64::from(new.start) <= now {
        return no("An event starts later than now".into());
    }
    if new.end.is_some_and(|end| end <= new.start) {
        return no("An event ends after it starts".into());
    }
    let mut event = wa::message::EventMessage::default();
    event.is_canceled = Some(false);
    event.name = Some(name.to_owned());
    event.description = Some(about.to_owned()).filter(|about| !about.is_empty());
    event.start_time = Some(new.start.into());
    event.end_time = new.end.map(i64::from);
    event.extra_guests_allowed = Some(false);
    let at = new.place.trim();
    if !at.is_empty() {
        let mut place = wa::message::LocationMessage::default();
        place.name = Some(at.to_owned());
        event.location = MessageField::some(place);
    }
    let mut message = wa::Message::default();
    message.event_message = MessageField::some(event);
    Ok(polls::with_secret(message))
}

impl Accounts {
    pub async fn group_events(&self, id: &str, chat_id: &str) -> Result<Vec<PlannedEvent>, String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        let store = &live.whatsapp.inner.store;
        store
            .read(|db| planned(db, chat, view::now()))
            .map_err(|error| error.to_string())
    }

    /// Says the account comes, or that it cannot.
    pub async fn join_event(
        &self,
        id: &str,
        chat_id: &str,
        event: &str,
        come: bool,
    ) -> Result<(), String> {
        let live = self.live(id).await?;
        let answer = if come { GOING } else { NOT_GOING };
        live.whatsapp
            .press_button(local(id, chat_id)?, event, answer)
            .await
            .map(|_| ())
            .map_err(|error| error.to_string())
    }

    pub async fn make_event(&self, id: &str, chat_id: &str, new: &NewEvent) -> Result<(), String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        let message = asking(new, view::now()).map_err(|error| error.to_string())?;
        live.whatsapp
            .send_asking(chat, message, "event")
            .await
            .map(|_| ())
            .map_err(|error| error.to_string())
    }
}

impl WhatsApp {
    /// Answers an event, in place of an older answer. The people of the
    /// chat see it.
    pub(crate) async fn answer_event(
        &self,
        row: &MessageRow,
        body: &wa::Message,
        answer: &str,
    ) -> Result<(), Error> {
        self.inner.may_send(Some(&row.chat))?;
        let gone = || Error::Unsupported("This event cannot be answered here".into());
        let event = of(body).ok_or_else(gone)?;
        if over(event, view::now()) {
            return Err(Error::Unsupported(
                "This event is over or was cancelled".into(),
            ));
        }
        let secret = polls::secret(body).ok_or_else(gone)?;
        let response = match answer {
            GOING => EventResponseType::GOING,
            MAYBE => EventResponseType::MAYBE,
            NOT_GOING => EventResponseType::NOT_GOING,
            _ => return Err(gone()),
        };
        let client = self.ready_client().await?;
        let author = self
            .inner
            .store
            .read(|db| polls::author(db, row))
            .map_err(store_error)?
            .and_then(|author| ids::parse(&author))
            .ok_or_else(gone)?;
        client
            .events()
            .respond_raw(
                parse_chat(&row.chat)?,
                &row.id,
                &author,
                secret,
                response,
                None,
            )
            .await
            .map_err(wa_error)?;
        let at = view::now().saturating_mul(1000);
        self.inner
            .store
            .write(|db| db.set_vote(&row.chat, &row.id, ME, &[answer.to_owned()], at))
            .map_err(store_error)?;
        self.inner.tell_extras(&row.chat, &row.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;
    use crate::{ChatKind, Receipt};
    use whatsapp_rust::wacore::event::encrypt_event_response_with_secret;

    const CHAT: &str = "15552223333@s.whatsapp.net";
    const ME_JID: &str = "15550001111@s.whatsapp.net";
    const SECRET: [u8; 32] = [7; 32];

    fn dinner() -> wa::Message {
        let mut event = wa::message::EventMessage::default();
        event.name = Some("Dinner".into());
        event.description = Some("Bring wine".into());
        event.start_time = Some(1_900_000_000_000);
        event.join_link = Some("https://call.whatsapp.com/video/x".into());
        let mut place = wa::message::LocationMessage::default();
        place.name = Some("The old mill".into());
        event.location = MessageField::some(place);
        let mut message = wa::Message::default();
        message.event_message = MessageField::some(event);
        let mut context = wa::MessageContextInfo::default();
        context.message_secret = Some(SECRET.to_vec());
        message.message_context_info = MessageField::some(context);
        message
    }

    fn row(body: &wa::Message) -> MessageRow {
        MessageRow {
            chat: CHAT.into(),
            id: "E1".into(),
            sender: String::new(),
            from_me: false,
            ts: 10,
            receipt: Receipt::None,
            edited_text: None,
            deleted: false,
            server_id: None,
            body: codec::message_to_vec(body),
        }
    }

    fn said(
        response: EventResponseType,
        who: &str,
        at: i64,
    ) -> wa::message::EncEventResponseMessage {
        let mut plain = wa::message::EventResponseMessage::default();
        plain.response = Some(response);
        plain.timestamp_ms = Some(at);
        let (payload, iv) =
            encrypt_event_response_with_secret(&plain, &SECRET, "E1", CHAT, who).unwrap();
        let mut key = wa::MessageKey::default();
        key.id = Some("E1".into());
        let mut answer = wa::message::EncEventResponseMessage::default();
        answer.event_creation_message_key = MessageField::some(key);
        answer.enc_payload = Some(payload);
        answer.enc_iv = Some(iv.to_vec());
        answer
    }

    fn fact(card: &Card, label: &str) -> Option<String> {
        let fact = card.facts.iter().find(|fact| fact.label == label)?;
        Some(fact.value.clone())
    }

    #[test]
    fn an_event_is_a_card_with_who_comes() {
        let body = dinner();
        Store::memory()
            .write(|db| {
                db.ensure_chat(CHAT, ChatKind::Dialog)?;
                db.set_meta("account", ME_JID)?;
                db.insert_message(&row(&body))?;
                let shown = view::message(db, &row(&body), ChatKind::Dialog)?;
                assert_eq!(shown.text, "Event: Dinner");
                assert_eq!(shown.unsupported, None);
                let card = shown.about.unwrap();
                assert_eq!(
                    (card.title.as_str(), card.text.as_str()),
                    ("Dinner", "Bring wine")
                );
                assert_eq!(fact(&card, "Starts").as_deref(), Some("1900000000"));
                assert_eq!(fact(&card, "Where").as_deref(), Some("The old mill"));
                assert!(matches!(card.opens, Some(CardOpens::Link { .. })));

                let mine = said(EventResponseType::MAYBE, ME_JID, 2_000);
                assert_eq!(apply(db, CHAT, true, "", 2, &mine)?.as_deref(), Some("E1"));
                let theirs = said(EventResponseType::GOING, CHAT, 3_000);
                apply(db, CHAT, false, "", 3, &theirs)?;
                // One given earlier that came late does not count.
                let late = said(EventResponseType::NOT_GOING, CHAT, 2_500);
                apply(db, CHAT, false, "", 4, &late)?;
                let shown = view::message(db, &row(&body), ChatKind::Dialog)?;
                let card = shown.about.unwrap();
                assert_eq!(fact(&card, "Maybe").as_deref(), Some("You"));
                assert!(fact(&card, "Going").is_some());
                assert_eq!(fact(&card, "Can't go"), None);
                let texts: Vec<_> = shown.buttons[0].iter().map(|b| b.text.as_str()).collect();
                assert_eq!(texts, ["Going", "✓ Maybe", "Can't go"]);

                // An answer that is nobody's here is left out.
                let foreign = said(EventResponseType::GOING, "1555@s.whatsapp.net", 9_000);
                assert_eq!(apply(db, CHAT, false, "", 9, &foreign)?, None);
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn a_cancelled_event_keeps_its_secret_and_has_no_buttons() {
        let body = dinner();
        Store::memory()
            .write(|db| {
                db.ensure_chat(CHAT, ChatKind::Dialog)?;
                db.insert_message(&row(&body))?;
                let mut new = dinner();
                new.message_context_info = MessageField::none();
                new.event_message.as_option_mut().unwrap().is_canceled = Some(true);
                assert!(change(db, CHAT, "E1", &new)?);
                let kept = db.message(CHAT, "E1")?.unwrap();
                let now = codec::message_decode(&kept.body).unwrap();
                assert!(polls::secret(&now).is_some());
                let shown = view::message(db, &kept, ChatKind::Dialog)?;
                assert!(shown.buttons.is_empty() && !shown.edited);
                let card = shown.about.unwrap();
                assert_eq!(fact(&card, "Now").as_deref(), Some("Cancelled"));
                assert!(!change(db, CHAT, "E1", &wa::Message::default())?);
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn a_new_event_is_listed_until_it_is_over() {
        let new = NewEvent {
            title: " Supper ".into(),
            place: "The old mill".into(),
            start: 2_000,
            ..NewEvent::default()
        };
        let body = asking(&new, 1_000).unwrap();
        assert_eq!(polls::secret(&body).map(<[u8]>::len), Some(32));
        assert!(asking(&new, 2_000).is_err(), "it began");
        for wrong in [
            NewEvent {
                end: Some(1_900),
                ..new.clone()
            },
            NewEvent {
                title: " ".into(),
                ..new.clone()
            },
        ] {
            assert!(asking(&wrong, 1_000).is_err());
        }
        Store::memory()
            .write(|db| {
                db.ensure_chat(CHAT, ChatKind::Dialog)?;
                db.insert_message(&row(&body))?;
                db.set_vote(CHAT, "E1", ME, &[GOING.to_owned()], 1)?;
                let plans = planned(db, CHAT, 1_000)?;
                assert_eq!(
                    plans,
                    [PlannedEvent {
                        id: "E1".into(),
                        title: "Supper".into(),
                        place: "The old mill".into(),
                        start: 2_000,
                        coming: 1,
                        mine: true,
                        ..PlannedEvent::default()
                    }]
                );
                assert!(planned(db, CHAT, 2_000)?[0].on);
                assert!(planned(db, CHAT, 2_000 + LASTS)?.is_empty());
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn a_time_comes_in_seconds_or_milliseconds() {
        assert_eq!(seconds(Some(1_800_000_000)), Some(1_800_000_000));
        assert_eq!(seconds(Some(1_800_000_000_000)), Some(1_800_000_000));
        assert_eq!(seconds(Some(0)), None);
        let mut event = wa::message::EventMessage::default();
        event.end_time = Some(100);
        assert!(over(&event, 200) && !over(&event, 50));
    }
}
