//! The phone's SIM cards, and which of them a chat goes by: the phone's own
//! choice for the conversation, until the person takes another one here.

use crm_chat_account_kit::model::Chat;
use crm_chat_account_kit::Hub;
use crm_chat_core::{Carriage, Closed, Reach, SimCard};
use crm_chat_network::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::wire;

/// Kept with the account: what the phone last said of its cards.
const CARDS: &str = "sims";
/// Whether RCS is on on the phone: "1", "0", or never said.
const RCS: &str = "rcs";
/// The person's word on SMS and MMS: "1" once allowed.
const CARRIER_TEXTS: &str = "carrier-texts";

/// One card, by the person id its messages are written under.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Card {
    pub id: String,
    kind: i32,
    slot: i32,
    name: String,
    number: String,
    /// `None` when the phone does not say.
    rcs: Option<bool>,
}

impl Card {
    fn shown(&self) -> SimCard {
        SimCard {
            id: self.id.clone(),
            name: self.name.clone(),
            number: self.number.clone(),
            rcs: self.rcs,
        }
    }
}

/// The cards of the phone's settings.
fn cards(settings: &wire::Settings) -> Vec<Card> {
    let read = |card: &wire::SimCard| {
        let id = card.person.as_ref()?.id.clone();
        let data = card.data.as_ref()?;
        let sim = data.sim.as_ref()?;
        // -1: a place without a card.
        if id.is_empty() || data.subscription < 0 {
            return None;
        }
        let numbers = [&data.shown_number, &data.number];
        let number = numbers.into_iter().find(|number| !number.is_empty());
        Some(Card {
            id,
            kind: sim.kind,
            slot: sim.number,
            name: data.carrier.clone(),
            number: number.cloned().unwrap_or_default(),
            rcs: card.rcs.as_ref().map(|rcs| rcs.enabled),
        })
    };
    let mut cards: Vec<Card> = settings.sims.iter().filter_map(read).collect();
    // Two of one carrier are told apart by their numbers, or by their places.
    let names: Vec<String> = cards.iter().map(|card| card.name.clone()).collect();
    for card in &mut cards {
        let alike = names.iter().filter(|name| **name == card.name).count() > 1;
        if card.name.is_empty() {
            card.name = format!("SIM {}", card.slot);
        } else if alike && card.number.is_empty() {
            card.name = format!("{} (SIM {})", card.name, card.slot);
        }
    }
    cards
}

/// What decides how a chat goes besides its conversation.
#[derive(Debug, Default)]
pub struct Rules {
    /// The person allowed SMS and MMS.
    pub carrier: bool,
    /// RCS is off on the phone, as it last said.
    pub no_rcs: bool,
    pub cards: Vec<Card>,
}

impl Rules {
    pub fn of(hub: &Hub) -> Self {
        let cards = hub.kept(CARDS);
        Self {
            carrier: carrier_allowed(hub),
            no_rcs: hub.kept(RCS).as_deref() == Some("0"),
            cards: cards
                .and_then(|cards| serde_json::from_str(&cards).ok())
                .unwrap_or_default(),
        }
    }

    /// The phone has RCS for none of its cards.
    fn rcs_off(&self) -> bool {
        let without = |card: &Card| card.rcs == Some(false);
        self.no_rcs || (!self.cards.is_empty() && self.cards.iter().all(without))
    }

    fn card(&self, id: &str) -> Option<&Card> {
        self.cards.iter().find(|card| card.id == id)
    }

    /// Settles which card a chat goes by, by which way, and whether that is
    /// closed. `extra` has the conversation's own word on it.
    pub fn settle(&self, chat: &mut Chat) {
        let default = text(&chat.extra["me"]);
        if let Some(chosen) = chat.extra.get("chosen") {
            // The phone took another one for the chat since, or the card is
            // not in it any more: its word counts.
            let (id, over) = (text(&chosen["id"]), text(&chosen["over"]));
            let gone = !self.cards.is_empty() && self.card(&id).is_none();
            if over != default || id == default || gone {
                if let Some(extra) = chat.extra.as_object_mut() {
                    extra.remove("chosen");
                }
            }
        }
        if let Some(mine) = chat.extra.get_mut("mine").and_then(Value::as_array_mut) {
            for card in &self.cards {
                if !mine.iter().any(|id| *id == card.id) {
                    mine.push(json!(card.id));
                }
            }
        }
        let chosen = chat.extra.get("chosen").is_some();
        let card = self.card(&crate::convert::sender_in(chat));
        chat.sim = card.filter(|_| self.cards.len() > 1).map(Card::shown);
        if let (Some(card), false) = (card, chosen) {
            chat.extra["sim"] = json!([card.kind, card.slot]);
        }

        let by_carrier = if chat.group {
            Carriage::Mms
        } else {
            Carriage::Sms
        };
        let own = serde_json::from_value(chat.extra["way"].clone()).ok();
        // Kept by a version that did not tell the ways apart: `rcs` only.
        let own = own.or(chat.carriage).or_else(|| {
            let rcs = chat.extra["rcs"].as_bool()?;
            Some(if rcs { Carriage::Rcs } else { by_carrier })
        });
        if let (Some(own), Some(extra)) = (own, chat.extra.as_object_mut()) {
            extra.insert("way".to_owned(), json!(own));
        }
        // RCS is a number's: a card without it sends SMS. Of a card taken in
        // place of the phone's, RCS has to be known.
        let rcs = !self.no_rcs && card.and_then(|card| card.rcs).unwrap_or(!chosen);
        chat.carriage = match own {
            Some(Carriage::Rcs) if !rcs => Some(by_carrier),
            own => own,
        };
        if chat.closed != Some(Closed::NoReplies) {
            let paid = chat.carriage.is_some_and(Carriage::by_carrier);
            let why = if self.rcs_off() {
                Closed::RcsOff
            } else {
                Closed::CarrierOff
            };
            chat.closed = (paid && !self.carrier).then_some(why);
        }
    }

    /// The cards the chat can go by.
    pub fn choices(&self, chat: &Chat) -> Vec<SimCard> {
        let own = crate::convert::sender_in(chat);
        self.cards
            .iter()
            .filter(|card| !bound(chat) || card.id == own)
            .map(Card::shown)
            .collect()
    }

    pub fn choose(&self, chat: &mut Chat, id: &str) -> Result<()> {
        let card = self
            .card(id)
            .ok_or_else(|| Error::new("Your phone does not have this SIM card any more"))?;
        if bound(chat) && crate::convert::sender_in(chat) != id {
            return Err(Error::new(
                "An RCS group stays with the number you are in it with",
            ));
        }
        chat.extra["chosen"] = json!({
            "id": card.id,
            "kind": card.kind,
            "slot": card.slot,
            "over": text(&chat.extra["me"]),
        });
        self.settle(chat);
        Ok(())
    }
}

/// The others of an RCS group know this account by one number.
fn bound(chat: &Chat) -> bool {
    chat.group && chat.extra["rcs"] == true
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

pub fn carrier_allowed(hub: &Hub) -> bool {
    hub.kept(CARRIER_TEXTS).as_deref() == Some("1")
}

pub fn allow_carrier(hub: &Hub, on: bool) -> Result<()> {
    hub.keep(CARRIER_TEXTS, if on { "1" } else { "" })?;
    settle_chats(hub)
}

/// Keeps what the phone says of its cards and of RCS. Some of its settings
/// leave one or the other out, which says nothing.
pub fn learn(hub: &Hub, settings: &wire::Settings, old: bool) -> Result<()> {
    let cards = cards(settings);
    let cards = (!cards.is_empty()).then(|| json!(cards).to_string());
    let rcs = settings.rcs.as_ref();
    let rcs = rcs.map(|rcs| if rcs.enabled { "1" } else { "0" }.to_owned());
    let mut changed = false;
    for (key, said) in [(CARDS, cards), (RCS, rcs)] {
        let held = hub.kept(key).unwrap_or_default();
        // From before this connection: only where nothing newer is known.
        let Some(said) = said.filter(|said| *said != held && (!old || held.is_empty())) else {
            continue;
        };
        hub.keep(key, &said)?;
        changed = true;
    }
    if changed {
        settle_chats(hub)?;
    }
    know_numbers(hub)
}

/// The numbers of the phone's cards are where others find the account.
pub fn know_numbers(hub: &Hub) -> Result<()> {
    let known = Rules::of(hub).cards;
    let address = Reach {
        // The title is the Google account's address.
        address: hub.title().to_owned(),
        ..Reach::default()
    };
    hub.know_reach(
        known
            .iter()
            .fold(address, |reach, card| reach.with_number(&card.number)),
    )
}

/// Settles every chat anew.
pub fn settle_chats(hub: &Hub) -> Result<()> {
    let rules = Rules::of(hub);
    let rows = hub.chats()?;
    hub.batch(|batch| {
        for row in &rows {
            batch.chat(&row.id, |row| rules.settle(row))?;
        }
        Ok(())
    })
}
