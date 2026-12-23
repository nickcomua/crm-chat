//! What businesses send by RCS besides text: cards, and answers and actions
//! offered as buttons. They come as JSON in a part of the message, in the
//! shape of the GSMA's "RCS Business Messaging". Also the button under an
//! MMS the phone has not downloaded.

use crm_chat_core::{ButtonDoes, Card, CardKind, MessageButton};
use serde_json::{json, Value};

use crate::wire;

/// The button that has the phone download an MMS.
pub const FETCH: &str = "fetch";
/// The kinds of a [`wire::Rich`]: an answer taken, and answers offered.
/// Anything else is a card.
const TAKEN: i32 = 2;
const OFFERED: i32 = 3;

/// The MMS waits at the carrier for someone to ask for it, or the phone
/// failed to get it.
pub fn can_fetch(status: i32) -> bool {
    matches!(status, 101 | 106 | 110 | 115)
}

pub fn fetch_button() -> MessageButton {
    MessageButton {
        id: FETCH.to_owned(),
        text: "Download".to_owned(),
        does: ButtonDoes::Answer,
    }
}

/// What a message's parts hold of all this.
#[derive(Default)]
pub struct Found {
    pub card: Option<Card>,
    pub buttons: Vec<Vec<MessageButton>>,
    /// The words of an answer this account took.
    pub words: String,
}

pub fn read(parts: &[wire::Part]) -> Found {
    let mut found = Found::default();
    for rich in parts.iter().filter_map(|part| part.rich.as_ref()) {
        let Ok(value) = serde_json::from_str::<Value>(&rich.json) else {
            continue;
        };
        match rich.kind {
            TAKEN => {
                let response = &value["response"];
                let words = ["reply", "action"]
                    .into_iter()
                    .find_map(|kind| response[kind]["displayText"].as_str());
                words.unwrap_or_default().clone_into(&mut found.words);
            }
            OFFERED => found.offer(&value["suggestions"]),
            _ => found.cards(&value["message"]),
        }
    }
    found
}

impl Found {
    fn offer(&mut self, suggestions: &Value) {
        let all = suggestions.as_array().into_iter().flatten();
        self.buttons
            .extend(all.filter_map(button).map(|button| vec![button]));
    }

    /// One card; of several, the others' words follow the first's.
    fn cards(&mut self, message: &Value) {
        let one = &message["generalPurposeCard"]["content"];
        let several = message["generalPurposeCardCarousel"]["content"].as_array();
        let all: Vec<&Value> = match several {
            Some(several) => several.iter().collect(),
            None if one.is_object() => vec![one],
            None => return,
        };
        let words = |card: &Value, key: &str| card[key].as_str().unwrap_or_default().to_owned();
        let mut title = String::new();
        let mut text = Vec::new();
        for (at, card) in all.into_iter().enumerate() {
            if at == 0 {
                title = words(card, "title");
            } else {
                text.push(words(card, "title"));
            }
            text.push(words(card, "description"));
            self.offer(&card["suggestions"]);
        }
        text.retain(|line| !line.is_empty());
        if title.is_empty() && text.is_empty() {
            "Picture".clone_into(&mut title);
        }
        self.card = Some(Card {
            kind: CardKind::Other,
            title,
            text: text.join("\n\n"),
            facts: Vec::new(),
            // On the business's own servers: loading them would tell it.
            media: Vec::new(),
            locked: String::new(),
            opens: None,
        });
    }
}

fn button(suggestion: &Value) -> Option<MessageButton> {
    if let Some(reply) = suggestion.get("reply") {
        return Some(MessageButton {
            // All that goes back to the business, as it wrote it.
            id: json!({ "reply": reply }).to_string(),
            text: reply["displayText"].as_str()?.to_owned(),
            does: ButtonDoes::Answer,
        });
    }
    let action = suggestion.get("action")?;
    let text = action["displayText"].as_str()?.to_owned();
    Some(MessageButton {
        id: text.clone(),
        does: does(action),
        text,
    })
}

/// What an action does here. The business is not told that it was used, as
/// Google's page does.
fn does(action: &Value) -> ButtonDoes {
    let unavailable = |reason: &str| ButtonDoes::Unavailable {
        reason: reason.to_owned(),
    };
    if let Some(url) = action["urlAction"]["openUrl"]["url"].as_str() {
        if url.starts_with("https://") || url.starts_with("http://") {
            return ButtonDoes::Link {
                url: url.to_owned(),
            };
        }
    }
    if let Some(text) = action["copyAction"]["copyText"]["text"].as_str() {
        return ButtonDoes::Copy {
            text: text.to_owned(),
        };
    }
    let dial = &action["dialerAction"];
    let number = ["dialPhoneNumber", "dialEnrichedCall", "dialVideoCall"]
        .into_iter()
        .find_map(|kind| dial[kind]["phoneNumber"].as_str());
    if let Some(number) = number {
        return ButtonDoes::Copy {
            text: number.to_owned(),
        };
    }
    if !action["mapAction"]["requestLocationPush"].is_null() {
        return unavailable("Where you are is shared from your phone only");
    }
    unavailable("Use this button on your phone")
}

/// The part that takes an offered answer, from its button; `None` for any
/// other button.
pub fn taking(button: &str) -> Option<wire::Part> {
    let value: Value = serde_json::from_str(button).ok()?;
    let reply = value.get("reply")?;
    let mut taken = json!({ "displayText": reply["displayText"] });
    if let Some(data) = reply["postback"]["data"].as_str() {
        taken["postback"] = json!({ "data": data });
    }
    Some(wire::Part {
        rich: Some(wire::Rich {
            json: json!({ "response": { "reply": taken } }).to_string(),
            kind: TAKEN,
        }),
        ..Default::default()
    })
}
