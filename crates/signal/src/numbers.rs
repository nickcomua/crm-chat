//! Finding someone by their phone number, through Signal's contact discovery
//! service, which reads the numbers where its owner cannot see them
//! (libsignal's own client for it, which checks that). One number, when the
//! person asks for it, and only one this device does not know already: never
//! the address book. How soon the next may be asked is Signal's to say, and
//! is kept.
//!
//! Signal answers with the number's own id (a PNI) and not with the
//! account's: that one a person gives by writing. So the chat is the number's
//! at first. Their answer brings a signed word on whose number it is, which
//! presage checks, and what was written goes to the account's chat
//! (`joined`). Until then nothing about the chat is written to what the
//! devices share: its records are of accounts.

use std::time::Duration;

use crm_chat_account_kit::model::Chat;
use crm_chat_account_kit::Hub;
use crm_chat_core::Person;
use crm_chat_network::{Error, Result};
use libsignal_net::cdsi::LookupError;
use presage::libsignal_service::prelude::ServiceError;
use presage::libsignal_service::protocol::{Pni, ServiceId, E164};
use presage::store::Thread;

use crate::client::{say, SignalError, Worker};
use crate::convert::chat_id;
use crate::people;

/// When Signal may be asked for a number again, in Unix seconds.
const NOT_BEFORE: &str = "numbers/not-before";
/// How long to wait where Signal only says that it was too much.
const REST: i64 = 60 * 60;
/// The longest a search waits for its answer.
const ANSWER: Duration = Duration::from_secs(45);

/// What a search asks for by number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    Whole(E164),
    /// Which country it is in is not said.
    NoCountry,
}

/// `None`: the search is not for a number.
pub fn asked(query: &str) -> Option<Asked> {
    let query = query.trim();
    let written = |c: char| c.is_ascii_digit() || " ()-.\u{a0}".contains(c);
    let (whole, rest) = match (query.strip_prefix('+'), query.strip_prefix("00")) {
        (Some(rest), _) | (None, Some(rest)) => (true, rest),
        (None, None) => (false, query),
    };
    if !rest.chars().all(written) {
        return None;
    }
    // "+44 (0)20": the 0 is for calls within the country, and no part of the
    // whole number.
    let rest = match whole {
        true => rest.replacen("(0)", "", 1),
        false => rest.to_owned(),
    };
    let digits: String = rest.chars().filter(char::is_ascii_digit).collect();
    // The longest a number is anywhere, and shorter than any that is whole.
    if !(7..=15).contains(&digits.len()) {
        return None;
    }
    if !whole || digits.starts_with('0') {
        return Some(Asked::NoCountry);
    }
    digits.parse().ok().map(Asked::Whole)
}

/// Whether a chat is with a number whose account is not known yet.
pub fn is_number(chat: &str) -> bool {
    chat.starts_with("PNI:")
}

/// For what is not done with a number's chat.
pub fn only_known(chat: &str) -> Result<()> {
    if is_number(chat) {
        return Err(Error::new("Signal allows this once they have answered you"));
    }
    Ok(())
}

fn too_many() -> Error {
    Error::new("Signal answers no more searches for now. Wait a while")
}

/// How many seconds Signal wants to be left alone, where that is its answer.
fn rest(error: &SignalError) -> Option<i64> {
    let SignalError::ServiceError(error) = error else {
        return None;
    };
    match error {
        ServiceError::CdsiLookupError(LookupError::RateLimited(later)) => {
            Some(later.retry_after_seconds.into())
        }
        ServiceError::RateLimitExceeded { retry_after } => {
            Some(retry_after.map_or(REST, |after| after.num_seconds()))
        }
        _ => None,
    }
}

/// Whether Signal may be asked at `now` (Unix seconds).
fn may_ask(hub: &Hub, now: i64) -> Result<()> {
    let until = hub.kept(NOT_BEFORE).and_then(|kept| kept.parse().ok());
    if until.is_some_and(|until: i64| now < until) {
        return Err(too_many());
    }
    Ok(())
}

/// The chat of who has this number, where this device knows that.
fn known(hub: &Hub, number: E164) -> Result<Option<Chat>> {
    let number = number.to_string();
    let rows = hub.chats()?;
    let mut all = rows
        .into_iter()
        .filter(|row| people::is_contact(row) && !row.left)
        .filter(|row| hub.kept(&people::phone_key(&row.id)).as_deref() == Some(&*number))
        .collect::<Vec<_>>();
    // The account before its number.
    all.sort_by_key(|row| is_number(&row.id));
    Ok(all.into_iter().next())
}

/// Moves what is in the number's chat to the account's: they are one person.
pub fn join(hub: &Hub, number: &str, account: &str) -> Result<()> {
    let Some(old) = hub.find_chat(number)? else {
        return Ok(());
    };
    if let Some(phone) = hub.kept(&people::phone_key(number)) {
        hub.keep(&people::phone_key(account), &phone)?;
    }
    let messages = hub.newest(number, usize::MAX)?;
    if messages.is_empty() {
        return Ok(());
    }
    for mut message in messages.into_iter().rev() {
        account.clone_into(&mut message.chat);
        hub.old_message(message)?;
    }
    hub.chat(account, |row| {
        row.quiet = false;
        row.date = row.date.max(old.date);
        row.read_in = row.read_in.max(old.read_in);
        row.read_out = row.read_out.max(old.read_out);
        if row.draft.is_empty() {
            row.draft.clone_from(&old.draft);
        }
    })?;
    hub.forget_chat(number)
}

impl Worker {
    /// Who has a number: from what this device knows, or else from Signal.
    pub(crate) async fn by_number(&self, number: E164) -> Result<Person> {
        let own = self.own_ids().await?;
        if own.number == number.to_string() {
            return self.myself();
        }
        if let Some(row) = known(&self.hub, number)? {
            return Ok(self.person_of(&row));
        }
        let now = chrono::Utc::now().timestamp();
        may_ask(&self.hub, now)?;
        let mut manager = self.manager().await.map_err(|error| say(&error))?;
        let asked = Box::pin(manager.discover_contacts_by_phone_number([number]));
        let answer = tokio::time::timeout(ANSWER, asked)
            .await
            .map_err(|_| Error::new("Signal did not answer in time. Try again"))?;
        let found = match answer {
            Ok(found) => found,
            Err(error) => {
                let Some(rest) = rest(&error) else {
                    // The error's own words may have the number in them.
                    tracing::info!("Signal did not say who has a number");
                    return Err(Error::new(
                        "Signal could not search for this number. Try again",
                    ));
                };
                self.hub.keep(NOT_BEFORE, &(now + rest).to_string())?;
                return Err(too_many());
            }
        };
        // One that is not found comes as no entry at all.
        let entries = found.len();
        let who = found.into_iter().find_map(|(_, who)| who);
        let with_id = usize::from(who.is_some());
        tracing::info!("asked for 1 number: {entries} entries, {with_id} with an id");
        let who = who.ok_or_else(|| {
            Error::new(
                "Nobody can be found by this number. They may not be on Signal, or may not want to be found by it",
            )
        })?;
        if [own.aci, own.pni].contains(&who.raw_uuid()) {
            return self.myself();
        }
        self.found_by(number, who)
    }

    /// Keeps whom a number is, without a chat in the list.
    fn found_by(&self, number: E164, who: ServiceId) -> Result<Person> {
        let thread = Thread::Contact(who);
        let id = chat_id(&thread);
        self.note_phone(&who, number)?;
        self.hub
            .keep(&people::phone_key(&id), &number.to_string())?;
        if self.hub.find_chat(&id)?.is_none() {
            self.open_chat(&thread)?;
            self.hub.chat(&id, |chat| {
                chat.quiet = true;
                chat.title = number.to_string();
            })?;
        }
        let row = self.hub.find_chat(&id)?;
        let row = row.ok_or_else(|| Error::new("The chat did not open"))?;
        Ok(self.person_of(&row))
    }

    /// Keeps whose number it is for the copies of what is sent to them.
    pub(crate) fn note_phone(&self, who: &ServiceId, phone: E164) -> Result<()> {
        let kept = self.store.note_phone(who, phone);
        kept.map_err(|error| Error::new(error.to_string()))
    }

    /// Someone showed that a number is theirs (`Metadata::pni_verified`).
    pub(crate) fn joined(&self, number: Pni, who: ServiceId) -> Result<()> {
        let number = chat_id(&Thread::Contact(number.into()));
        let account = Thread::Contact(who);
        let phone = self.hub.kept(&people::phone_key(&number));
        if let Some(phone) = phone.and_then(|phone| phone.parse().ok()) {
            self.note_phone(&who, phone)?;
        }
        let has_words = self.hub.last_message(&number)?.is_some();
        if has_words {
            self.open_chat(&account)?;
        }
        join(&self.hub, &number, &chat_id(&account))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crm_chat_account_kit::model::Message;
    use libsignal_net::infra::errors::RetryLater;

    const NUMBER: &str = "PNI:00000000-0000-4000-8000-000000000002";
    const ANN: &str = "00000000-0000-4000-8000-000000000003";

    fn hub() -> (Hub, std::path::PathBuf) {
        let name = crm_chat_account_kit::files::random_hex(8);
        let dir = std::env::temp_dir().join(format!("crm-chat-signal-number-{name}"));
        (Hub::for_test("signal", &dir, "me").expect("a hub"), dir)
    }

    fn whole(number: &str) -> E164 {
        number.parse().expect("a number")
    }

    #[test]
    fn a_number_is_told_from_a_name_and_is_whole_with_its_country() {
        let ada = Some(Asked::Whole(whole("+15550100123")));
        for query in ["+15550100123", " +1 (555) 010-0123 ", "0015550100123"] {
            assert_eq!(asked(query), ada, "{query}");
        }
        let london = Some(Asked::Whole(whole("+442079460123")));
        for query in ["+44 (0)20 7946 0123", "0044(0)2079460123"] {
            assert_eq!(asked(query), london, "{query}");
        }
        for query in [
            "5550100123",
            "(0)50 010 01 23",
            "050 010 01 23",
            "+0550100123",
        ] {
            assert_eq!(asked(query), Some(Asked::NoCountry), "{query}");
        }
        for query in [
            "",
            "+",
            "42",
            "+1555",
            "Ada",
            "ada.42",
            "+1555010012a",
            "Room 5550100",
        ] {
            assert_eq!(asked(query), None, "{query}");
        }
        assert_eq!(asked("+1234567890123456"), None, "longer than any");
    }

    #[test]
    fn signal_is_left_alone_as_long_as_it_says() {
        let (hub, dir) = hub();
        may_ask(&hub, 100).expect("never refused yet");
        let limited = LookupError::RateLimited(RetryLater {
            retry_after_seconds: 50,
        });
        let seconds = rest(&ServiceError::from(limited).into()).expect("a rest");
        assert_eq!(seconds, 50);
        hub.keep(NOT_BEFORE, &(100 + seconds).to_string())
            .expect("kept");
        let refused = may_ask(&hub, 149).expect_err("too soon");
        assert_eq!(refused.to_string(), too_many().to_string());
        may_ask(&hub, 150).expect("long enough");

        let unsaid = ServiceError::RateLimitExceeded { retry_after: None };
        assert_eq!(rest(&unsaid.into()), Some(REST));
        assert_eq!(rest(&ServiceError::Unauthorized.into()), None);
        let lost = ServiceError::from(LookupError::AllConnectionAttemptsFailed);
        assert_eq!(rest(&lost.into()), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_number_known_here_is_not_asked_for() {
        let (hub, dir) = hub();
        let number = whole("+15550100123");
        assert!(known(&hub, number).expect("read").is_none());
        for id in [NUMBER, ANN] {
            hub.chat(id, |row| row.quiet = true).expect("a chat");
            hub.keep(&people::phone_key(id), "+15550100123")
                .expect("kept");
        }
        let row = known(&hub, number).expect("read").expect("known");
        assert_eq!(row.id, ANN, "the account, not its number");
        assert!(known(&hub, whole("+1555010012")).expect("read").is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn what_was_written_to_a_number_goes_to_who_answers() {
        let (hub, dir) = hub();
        hub.keep(&people::phone_key(NUMBER), "+15550100123")
            .expect("kept");
        for (at, text) in [(5, "hello"), (6, "there")] {
            let message = Message {
                id: format!("{at}:me"),
                chat: NUMBER.to_owned(),
                at,
                outgoing: true,
                sender: "me".to_owned(),
                text: text.to_owned(),
                ..Message::default()
            };
            hub.message(message, None).expect("kept");
        }
        hub.chat(ANN, |row| row.title = "Ann".to_owned())
            .expect("a chat");
        for _ in 0..2 {
            // Each of their messages says it until they are answered.
            join(&hub, NUMBER, ANN).expect("joined");
            let texts: Vec<String> = hub
                .newest(ANN, 9)
                .expect("read")
                .into_iter()
                .map(|message| message.text)
                .collect();
            assert_eq!(texts, ["there", "hello"]);
            assert!(hub.last_message(NUMBER).expect("read").is_none());
        }
        let ann = hub.find_chat(ANN).expect("read").expect("there");
        assert!(!ann.quiet && ann.unread == 0 && ann.title == "Ann");
        assert!(hub.find_chat(NUMBER).expect("read").expect("there").quiet);
        assert_eq!(
            hub.kept(&people::phone_key(ANN)).as_deref(),
            Some("+15550100123")
        );
        join(&hub, "PNI:nobody", ANN).expect("nothing to join");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_number_is_not_taken_for_an_account() {
        assert!(only_known(NUMBER).is_err());
        assert!(only_known(ANN).is_ok() && only_known("group-1").is_ok());
        assert!(crate::rooms::person(NUMBER).is_err(), "in a group");
    }
}
