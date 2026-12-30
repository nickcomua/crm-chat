//! "This chat now goes by RCS": the phone writes that line, and "RCS chat
//! with …", anew before a message though nothing changed. Told here is only
//! a real change: a line that says what the messages and lines before it
//! said already is not kept.

use crm_chat_account_kit::model::Message;
use crm_chat_account_kit::Hub;
use crm_chat_core::{Carriage, ServiceEvent};
use crm_chat_network::Result;

use crate::convert;

/// So many messages on either side tell what was so before a line, and which
/// line after it says the same.
const AROUND: usize = 50;
/// A chat with fewer messages here has them all: that many are fetched at
/// once.
const WHOLE: usize = crate::client::PAGE as usize;
/// That the chats were gone through once ([`settle`]).
const SETTLED: &str = "way lines";

/// Whether a message went through the carrier; `None` where it does not say,
/// or did not go.
fn by_carrier(message: &Message) -> Option<bool> {
    let way = match (&message.service, &message.sending) {
        (Some(ServiceEvent::Carriage { carriage }), _) => Some(*carriage),
        (Some(_), _) | (None, Some(_)) => None,
        (None, None) => convert::way_of(message),
    };
    way.map(Carriage::by_carrier)
}

/// The lines among `rows` (oldest first) that say nothing new. `whole`:
/// nothing came before the first of them, so that no line there can tell of a
/// change.
fn repeats(rows: &[Message], whole: bool) -> Vec<String> {
    let mut found = Vec::new();
    let mut way = None;
    let mut said: Option<&str> = None;
    for row in rows {
        let now = by_carrier(row);
        match &row.service {
            Some(ServiceEvent::Carriage { .. }) if way == now || (way.is_none() && whole) => {
                found.push(row.id.clone());
            }
            Some(ServiceEvent::Note { text }) if tells_way(text) => {
                if said == Some(text) {
                    found.push(row.id.clone());
                }
                said = Some(text);
            }
            _ => {}
        }
        if now.is_some() && now != way {
            if way.is_some() {
                said = None;
            }
            way = now;
        }
    }
    found
}

/// Whether the phone's own words are about the way, in any language.
fn tells_way(words: &str) -> bool {
    ["RCS", "SMS", "MMS"].iter().any(|way| words.contains(way))
}

fn is_line(row: &Message) -> bool {
    match &row.service {
        Some(ServiceEvent::Carriage { .. }) => true,
        Some(ServiceEvent::Note { text }) => tells_way(text),
        _ => false,
    }
}

/// Which of `new`, about to be kept in `chat`, and of the rows kept there
/// around them, say nothing new. `whole`: the phone has nothing older.
pub fn needless(hub: &Hub, chat: &str, new: &[&Message], whole: bool) -> Result<Vec<String>> {
    let times = new.iter().map(|row| row.at);
    let (Some(from), Some(to)) = (times.clone().min(), times.max()) else {
        return Ok(Vec::new());
    };
    let mut rows = hub.around(chat, from, to, AROUND)?;
    if !new.iter().any(|row| is_line(row)) && !rows.iter().any(is_line) {
        return Ok(Vec::new());
    }
    rows.retain(|row| new.iter().all(|new| new.id != row.id));
    rows.extend(new.iter().map(|row| (*row).clone()));
    rows.sort_by(|a, b| (a.at, &a.id).cmp(&(b.at, &b.id)));
    Ok(repeats(&rows, whole))
}

/// Takes such lines out of the chats kept before the app knew them.
pub fn settle(hub: &Hub) -> Result<()> {
    if hub.kept(SETTLED).is_some() {
        return Ok(());
    }
    for chat in hub.chats()? {
        let mut rows = hub.newest(&chat.id, usize::MAX)?;
        rows.reverse();
        hub.deleted(&chat.id, &repeats(&rows, rows.len() < WHOLE))?;
    }
    hub.keep(SETTLED, "1")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(at: i64, service: Option<ServiceEvent>, carriage: Option<Carriage>) -> Message {
        Message {
            id: at.to_string(),
            chat: "7".to_owned(),
            at,
            service,
            carriage,
            ..Message::default()
        }
    }

    fn rcs(at: i64) -> Message {
        let carriage = Carriage::Rcs;
        row(at, Some(ServiceEvent::Carriage { carriage }), None)
    }

    #[test]
    fn a_line_nothing_is_known_before_stays_until_the_older_ones_come() {
        let page = [rcs(5), row(6, None, Some(Carriage::Rcs)), rcs(7)];
        assert_eq!(repeats(&page, false), ["7"]);
        assert_eq!(repeats(&page, true), ["5", "7"]);
        let mut older = vec![row(1, None, Some(Carriage::Rcs))];
        older.extend(page.clone());
        assert_eq!(repeats(&older, false), ["5", "7"]);
        older[0].carriage = Some(Carriage::Mms);
        assert_eq!(repeats(&older, false), ["7"]);
        // A message the phone says no way of, or that did not go, changes
        // nothing.
        let mut failed = row(2, None, Some(Carriage::Sms));
        failed.sending = Some(crm_chat_core::Sending::Pending);
        let rows = [
            row(1, None, Some(Carriage::Rcs)),
            failed,
            row(3, None, None),
            rcs(4),
        ];
        assert_eq!(repeats(&rows, false), ["4"]);
    }

    #[test]
    fn chats_kept_before_are_gone_through_once() {
        let dir = std::env::temp_dir().join(format!(
            "gmessages-ways-{}",
            crm_chat_account_kit::files::random_hex(8)
        ));
        let hub = Hub::for_test("a", &dir, "me").unwrap();
        for at in 0..3 {
            let note = ServiceEvent::Note {
                text: "RCS chat with Ann".to_owned(),
            };
            hub.old_message(row(at * 10, Some(note), None)).unwrap();
            hub.old_message(rcs(at * 10 + 1)).unwrap();
            hub.old_message(row(at * 10 + 2, None, Some(Carriage::Rcs)))
                .unwrap();
        }
        settle(&hub).unwrap();
        let left: Vec<String> = hub
            .newest("7", 100)
            .unwrap()
            .into_iter()
            .map(|m| m.id)
            .collect();
        assert_eq!(left, ["22", "12", "2", "0"]);
        hub.old_message(rcs(31)).unwrap();
        settle(&hub).unwrap();
        assert_eq!(hub.newest("7", 100).unwrap().len(), 5);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
