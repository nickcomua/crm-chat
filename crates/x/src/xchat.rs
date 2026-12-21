//! X Chat: conversations encrypted between the devices. This app has none
//! of the keys, which X keeps behind the person's PIN. X tells whom a
//! conversation is with, and of its latest messages who wrote them and
//! when; the words only of those that were never encrypted.

use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD};
use base64::Engine;
use serde_json::{json, Value};

use crate::convert::{list_of, text_of};
use crate::thrift;

pub const LOCKED: &str = "🔒 Encrypted message (X Chat). Read it in X";
pub const CLOSED: &str =
    "This conversation is in X Chat, which is encrypted. This app cannot write there: answer in X";

// The fields of X's events used here, by their numbers.
const ID: &[u16] = &[2];
const SEQUENCE: &[u16] = &[1];
const SENDER: &[u16] = &[3];
const AT: &[u16] = &[6];
const CONTENTS: &[u16] = &[7, 1, 100];
const KEY: &[u16] = &[7, 1, 101];
/// The words of a message, in contents that are not encrypted.
const WORDS: &[u16] = &[1, 1, 1];

/// What the page of these conversations is asked for with.
pub fn question() -> Value {
    json!({
        "query_settings": {
            "inbox_conversation_event_limit": 5,
            "inbox_conversation_limit": 20,
            "conversation_event_limit": 200,
            "user_event_limit": 500,
        },
        "message_pull_version": 1_761_251_295,
    })
}

/// A message as far as this app can know it.
#[derive(Debug, PartialEq, Eq)]
pub struct Note {
    pub id: String,
    pub sender: String,
    pub at: i64,
    pub text: String,
}

fn note(event: &str) -> Option<Note> {
    let bytes = STANDARD
        .decode(event)
        .or_else(|_| STANDARD_NO_PAD.decode(event))
        .ok()?;
    // Other events (keys, names, read marks) have no contents.
    let contents = thrift::find(&bytes, CONTENTS)?;
    let locked = thrift::text(&bytes, KEY).is_some_and(|version| !version.is_empty());
    let words = (!locked).then(|| thrift::text(contents, WORDS)).flatten();
    if !locked && words.is_none() {
        // A reaction, a read mark: not a message.
        return None;
    }
    let id = thrift::text(&bytes, ID).filter(|id| !id.is_empty());
    Some(Note {
        id: id.or_else(|| thrift::text(&bytes, SEQUENCE))?.to_owned(),
        sender: thrift::text(&bytes, SENDER)?.to_owned(),
        at: thrift::text(&bytes, AT)?.parse().ok()?,
        text: words
            .filter(|words| !words.is_empty())
            .unwrap_or(LOCKED)
            .to_owned(),
    })
}

/// A conversation's latest messages, the oldest first.
pub fn notes(item: &Value) -> Vec<Note> {
    let events = list_of(item, "latest_message_events").iter();
    let mut notes: Vec<Note> = events.filter_map(|event| note(event.as_str()?)).collect();
    notes.sort_by(|a, b| (a.at, &a.id).cmp(&(b.at, &b.id)));
    notes.dedup_by(|a, b| a.id == b.id);
    notes
}

/// A person's id, name and picture.
pub fn person(result: &Value) -> Option<(String, String, String)> {
    let user = &result["result"];
    let id = [text_of(result, "rest_id"), text_of(user, "rest_id")]
        .into_iter()
        .find(|id| !id.is_empty())?;
    let core = &user["core"];
    let name = match text_of(core, "name") {
        "" => text_of(core, "screen_name"),
        name => name,
    };
    let picture = text_of(&user["avatar"], "image_url");
    Some((id.to_owned(), name.to_owned(), picture.to_owned()))
}

/// The people of a conversation, whichever kind it is.
pub fn people(detail: &Value) -> Vec<(String, String, String)> {
    ["participants_results", "group_members_results"]
        .iter()
        .flat_map(|key| list_of(detail, key))
        .filter_map(person)
        .collect()
}

/// A conversation's id as the older messages have it, so that one listed
/// there too is one chat here.
pub fn id(detail: &Value) -> String {
    let id = text_of(detail, "conversation_id");
    match id.strip_prefix('g') {
        Some(group) if group.chars().all(|c| c.is_ascii_digit()) => group.to_owned(),
        _ => id.replace(':', "-"),
    }
}

#[cfg(test)]
pub fn event(id: &str, sender: &str, at: i64, words: Option<&str>) -> String {
    use crate::thrift::write::{structure, text, whole};
    let contents = match words {
        Some(words) => {
            let message = structure(1, &[text(1, words.as_bytes())]);
            whole(&[structure(1, &[message])])
        }
        None => vec![7; 40],
    };
    let mut create = vec![text(100, &contents)];
    if words.is_none() {
        create.push(text(101, b"17"));
    }
    let bytes = whole(&[
        text(1, format!("9{id}").as_bytes()),
        text(2, id.as_bytes()),
        text(3, sender.as_bytes()),
        text(6, at.to_string().as_bytes()),
        structure(7, &[structure(1, &create)]),
    ]);
    STANDARD.encode(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_wrote_and_when_is_known_and_the_words_only_when_open() {
        let item = json!({ "latest_message_events": [
            event("b", "7", 20, None), event("a", "8", 10, Some("open words")), "AA==", "?!",
        ]});
        let notes = notes(&item);
        assert_eq!(notes.len(), 2);
        assert_eq!(
            (notes[0].sender.as_str(), notes[0].text.as_str()),
            ("8", "open words")
        );
        assert_eq!((notes[1].at, notes[1].text.as_str()), (20, LOCKED));
    }

    #[test]
    fn conversations_have_the_ids_of_the_older_ones() {
        let id = |id: &str| super::id(&json!({ "conversation_id": id }));
        assert_eq!(id("7:8"), "7-8");
        assert_eq!(id("g123"), "123");
    }
}
