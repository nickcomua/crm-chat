//! Polls: WhatsApp's poll messages with their votes, voting, and new polls.
//!
//! A poll message carries a secret; each vote is a message of its own,
//! encrypted with a key made from that secret, the poll's id, its author
//! and the voter, and names the chosen options by the SHA-256 of their
//! text. The last vote of a person counts, and an empty one takes it back.
//! A person has two ids (number and LID), and the vote may have been made
//! under either, so both are tried.

use std::collections::HashMap;

use crm_chat_core::{NewPoll, Poll, PollOption};
use whatsapp_rust::prelude::{Client, Jid};
use whatsapp_rust::proto_helpers::MessageExt;
use whatsapp_rust::wacore::poll::{
    compute_option_hash, decrypt_poll_vote_with_secret, PollVoteCiphertext,
};
use whatsapp_rust::wacore::types::message::AddressingMode;
use whatsapp_rust::waproto::codec;
use whatsapp_rust::waproto::protobuf::MessageField;
use whatsapp_rust::waproto::whatsapp as wa;
use whatsapp_rust::SendRequest;

use crate::model::Update;
use crate::store::{Db, MessageRow};
use crate::view::{self, ME};
use crate::{
    channels, ids, parse_chat, store_error, timers, wa_error, ChatKind, Error, Message, Receipt,
    WhatsApp, ACK_WAIT,
};

/// WhatsApp's limits, as its apps have them.
const OPTIONS_MAX: usize = 12;
const QUESTION_MAX: usize = 255;
const OPTION_MAX: usize = 100;

/// The poll a message carries, whichever version of it.
pub fn creation(message: &wa::Message) -> Option<&wa::message::PollCreationMessage> {
    let base = message.get_base_message();
    [
        &base.poll_creation_message,
        &base.poll_creation_message_v2,
        &base.poll_creation_message_v3,
        &base.poll_creation_message_v5,
        &base.poll_creation_message_v6,
    ]
    .into_iter()
    .find_map(|poll| poll.as_option())
}

pub fn question(message: &wa::Message) -> Option<String> {
    creation(message).map(|poll| poll.name.clone().unwrap_or_default())
}

pub(crate) fn secret(message: &wa::Message) -> Option<&[u8]> {
    [message, message.get_base_message()]
        .into_iter()
        .find_map(|message| {
            message
                .message_context_info
                .as_option()?
                .message_secret
                .as_deref()
        })
}

fn hash(option: &str) -> String {
    hex(&compute_option_hash(option))
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn names(poll: &wa::message::PollCreationMessage) -> impl Iterator<Item = &str> {
    poll.options
        .iter()
        .map(|option| option.option_name.as_deref().unwrap_or(""))
}

/// The poll of a stored message, with the votes kept for it.
pub fn poll_of(
    db: &Db<'_>,
    row: &MessageRow,
    body: &wa::Message,
) -> rusqlite::Result<Option<Poll>> {
    let Some(poll) = creation(body) else {
        return Ok(None);
    };
    let votes = db.votes(&row.chat, &row.id)?;
    let shown = count(poll, &row.id, &votes, view::now());
    if channels::is(&row.chat) {
        let counts = channels::votes(db, &row.chat, &row.id)?;
        return Ok(Some(recount(shown, &counts)));
    }
    Ok(Some(shown))
}

/// A channel's poll: its server counts the votes and tells no names. How
/// many people voted is not told either, so the votes are summed.
fn recount(mut poll: Poll, counts: &HashMap<String, u64>) -> Poll {
    let of = |option: &PollOption| {
        let told = counts.get(&hash(&option.text)).copied().unwrap_or(0);
        told.max(u64::from(option.chosen))
    };
    let small = |count: u64| i32::try_from(count).unwrap_or(i32::MAX);
    let total: u64 = poll.options.iter().map(of).sum();
    for option in &mut poll.options {
        let voters = of(option);
        option.voters = small(voters);
        option.percent = (voters * 100).checked_div(total).map_or(0, small);
    }
    poll.total = small(total);
    poll
}

/// A quiz's right option: its place among the options. Named by its text,
/// or by the text's hash alone.
fn right_answer(poll: &wa::message::PollCreationMessage) -> Option<usize> {
    if poll.poll_type != Some(wa::message::PollType::QUIZ) {
        return None;
    }
    let answer = poll.correct_answer.as_option()?;
    names(poll).position(|name| {
        answer.option_name.as_deref() == Some(name)
            || answer
                .option_hash
                .as_deref()
                .is_some_and(|known| known.eq_ignore_ascii_case(&hash(name)))
    })
}

fn is_quiz(poll: &wa::message::PollCreationMessage) -> bool {
    poll.poll_type == Some(wa::message::PollType::QUIZ)
}

fn count(
    poll: &wa::message::PollCreationMessage,
    id: &str,
    votes: &[(String, Vec<String>)],
    now: i64,
) -> Poll {
    let total = votes
        .iter()
        .filter(|(_, chosen)| !chosen.is_empty())
        .count();
    let mine = votes.iter().find(|(voter, _)| voter == ME);
    let small = |count: usize| i32::try_from(count).unwrap_or(i32::MAX);
    let options: Vec<PollOption> = names(poll)
        .enumerate()
        .map(|(place, name)| {
            let hash = hash(name);
            let voters = votes
                .iter()
                .filter(|(_, chosen)| chosen.contains(&hash))
                .count();
            PollOption {
                id: small(place),
                text: name.to_owned(),
                voters: small(voters),
                percent: (voters * 100).checked_div(total).map_or(0, small),
                chosen: mine.is_some_and(|(_, chosen)| chosen.contains(&hash)),
                ..PollOption::default()
            }
        })
        .collect();
    // Seconds, or milliseconds in newer versions.
    let end = match poll.end_time.unwrap_or(0) {
        ms if ms > 100_000_000_000 => ms / 1000,
        seconds => seconds,
    };
    let closed = end > 0 && end <= now;
    let quiz = is_quiz(poll);
    let voted = options.iter().any(|option| option.chosen);
    // The answer comes with the question; it is told once there is no more
    // guessing, as WhatsApp's apps do.
    let correct = right_answer(poll)
        .filter(|_| voted || closed)
        .map(small)
        .into_iter()
        .collect();
    Poll {
        id: id.to_owned(),
        question: poll.name.clone().unwrap_or_default(),
        total: small(total),
        multiple: !quiz && poll.selectable_options_count != Some(1),
        quiz,
        correct,
        closed,
        // An answer in a quiz stands.
        revocable: !closed && voted && !quiz,
        close_date: i32::try_from(end).unwrap_or(0),
        options,
        ..Poll::default()
    }
}

/// Every id a person may have voted or asked under.
fn aliases(db: &Db<'_>, id: &str) -> rusqlite::Result<Vec<String>> {
    let Some(jid) = ids::parse(id).map(|jid| ids::bare(&jid)) else {
        return Ok(Vec::new());
    };
    let other = if jid.server.is_lid_family() {
        db.pn_for_lid(&jid.user)?.map(Jid::pn)
    } else {
        db.lid_for_pn(&jid.user)?.map(Jid::lid)
    };
    Ok(std::iter::once(jid)
        .chain(other)
        .map(|jid| jid.to_string())
        .collect())
}

/// This account's ids.
fn own(db: &Db<'_>) -> rusqlite::Result<Vec<String>> {
    Ok(["account", "lid"]
        .into_iter()
        .map(|key| db.meta(key))
        .collect::<rusqlite::Result<Vec<_>>>()?
        .into_iter()
        .flatten()
        .collect())
}

/// Every id the message's author may have written it under.
pub(crate) fn authors(db: &Db<'_>, row: &MessageRow) -> rusqlite::Result<Vec<String>> {
    if row.from_me {
        own(db)
    } else if row.sender.is_empty() {
        aliases(db, &row.chat)
    } else {
        aliases(db, &row.sender)
    }
}

/// Every id the person who votes or answers may have done it under.
pub(crate) fn voters(
    db: &Db<'_>,
    chat: &str,
    from_me: bool,
    sender: &str,
) -> rusqlite::Result<Vec<String>> {
    if from_me {
        own(db)
    } else {
        aliases(db, if sender.is_empty() { chat } else { sender })
    }
}

/// The id a poll or an event went out under, which an answer names.
pub(crate) fn author(db: &Db<'_>, row: &MessageRow) -> rusqlite::Result<Option<String>> {
    if row.from_me {
        if let Some(author) = db.meta(&author_key(&row.chat, &row.id))? {
            return Ok(Some(author));
        }
        return Ok(own(db)?.into_iter().next());
    }
    Ok(Some(if row.sender.is_empty() {
        row.chat.clone()
    } else {
        row.sender.clone()
    }))
}

/// Keeps the vote a message carries. The poll's id when it changed what the
/// poll shows. `sender` is "" in a dialog.
pub fn apply_vote(
    db: &Db<'_>,
    chat: &str,
    from_me: bool,
    sender: &str,
    ts: i64,
    update: &wa::message::PollUpdateMessage,
) -> rusqlite::Result<Option<String>> {
    let target = update
        .poll_creation_message_key
        .as_option()
        .and_then(|key| key.id.as_deref());
    let (Some(target), Some(vote)) = (target, update.vote.as_option()) else {
        return Ok(None);
    };
    let (Some(payload), Some(iv)) = (vote.enc_payload.as_deref(), vote.enc_iv.as_deref()) else {
        return Ok(None);
    };
    let Some(row) = db.message(chat, target)? else {
        return Ok(None);
    };
    let body = codec::message_decode(&row.body).unwrap_or_default();
    let Some(secret) = secret(&body) else {
        return Ok(None);
    };
    let voters = voters(db, chat, from_me, sender)?;
    let mut chosen = None;
    'found: for author in authors(db, &row)? {
        for voter in &voters {
            let ciphertext = PollVoteCiphertext {
                enc_payload: payload,
                enc_iv: iv,
            };
            if let Ok(hashes) =
                decrypt_poll_vote_with_secret(ciphertext, secret, target, &author, voter)
            {
                chosen = Some(hashes);
                break 'found;
            }
        }
    }
    let Some(chosen) = chosen else {
        // No ids in logs.
        log::warn!("whatsapp: a poll vote did not decrypt");
        return Ok(None);
    };
    let voter = match voters.first() {
        _ if from_me => ME.to_owned(),
        Some(voter) => view::person_key(db, voter)?,
        None => return Ok(None),
    };
    // When it was cast, to the millisecond: of two votes the later counts.
    let at = update
        .sender_timestamp_ms
        .filter(|at| *at > 0)
        .unwrap_or(ts.saturating_mul(1000));
    let hashes: Vec<String> = chosen.iter().map(|hash| hex(hash)).collect();
    db.set_vote(chat, target, &voter, &hashes, at)?;
    Ok(Some(target.to_owned()))
}

/// Keeps the votes a history chunk has with a poll, already decrypted by
/// the phone.
pub fn apply_history(
    db: &Db<'_>,
    chat: &str,
    poll: &str,
    updates: &[wa::PollUpdate],
) -> rusqlite::Result<()> {
    for update in updates {
        let (Some(key), Some(vote)) = (
            update.poll_update_message_key.as_option(),
            update.vote.as_option(),
        ) else {
            continue;
        };
        let voter = if key.from_me == Some(true) {
            ME.to_owned()
        } else {
            match key.participant.as_deref().or(key.remote_jid.as_deref()) {
                Some(who) => view::person_key(db, who)?,
                None => continue,
            }
        };
        let hashes: Vec<String> = vote.selected_options.iter().map(|hash| hex(hash)).collect();
        db.set_vote(
            chat,
            poll,
            &voter,
            &hashes,
            update.sender_timestamp_ms.unwrap_or(0),
        )?;
    }
    Ok(())
}

/// A new poll as WhatsApp takes it.
#[derive(Debug, PartialEq, Eq)]
struct Asked {
    question: String,
    options: Vec<String>,
    /// How many options one may choose.
    most: usize,
    /// A quiz's right option: its place in `options`.
    right: Option<usize>,
}

/// A new poll, or why WhatsApp would not take it.
fn checked(poll: &NewPoll) -> Result<Asked, Error> {
    let no = |why: &str| Err(Error::Unsupported(why.to_owned()));
    if poll.duration > 0 {
        return no("WhatsApp has no polls that close by themselves here");
    }
    if poll.quiz && !poll.explanation.trim().is_empty() {
        return no("a quiz on WhatsApp has no explanation");
    }
    if poll.anonymous {
        return no("WhatsApp shows who voted");
    }
    let question = poll.question.trim().to_owned();
    if question.is_empty() || question.chars().count() > QUESTION_MAX {
        return no(&format!(
            "a poll's question has 1 to {QUESTION_MAX} characters"
        ));
    }
    let options: Vec<String> = poll
        .options
        .iter()
        .map(|option| option.trim().to_owned())
        .filter(|option| !option.is_empty())
        .collect();
    if !(2..=OPTIONS_MAX).contains(&options.len()) {
        return no(&format!("a poll has 2 to {OPTIONS_MAX} options"));
    }
    if options
        .iter()
        .any(|option| option.chars().count() > OPTION_MAX)
    {
        return no(&format!("an option has at most {OPTION_MAX} characters"));
    }
    // Votes name an option by its text alone.
    for (place, option) in options.iter().enumerate() {
        if options[..place].contains(option) {
            return no("two options are the same");
        }
    }
    // Its place is counted with the empty options, which are left out.
    let right = poll
        .correct
        .filter(|_| poll.quiz)
        .and_then(|place| poll.options.get(usize::try_from(place).ok()?))
        .and_then(|right| options.iter().position(|option| option == right.trim()));
    if poll.quiz && right.is_none() {
        return no("a quiz needs its right answer");
    }
    Ok(Asked {
        question,
        most: if poll.multiple && !poll.quiz {
            options.len()
        } else {
            1
        },
        options,
        right,
    })
}

fn author_key(chat: &str, poll: &str) -> String {
    format!("poll-author:{chat}:{poll}")
}

/// Remembers which of this account's ids a poll of its own went out under:
/// a vote names it.
pub fn remember_author(db: &Db<'_>, chat: &str, poll: &str, author: &Jid) -> rusqlite::Result<()> {
    db.set_meta(&author_key(chat, poll), &ids::bare(author).to_string())
}

/// A new poll's message with a fresh secret, in the version WhatsApp Web
/// writes: v3 when one option may be chosen, else the first.
fn asking(asked: Asked) -> wa::Message {
    let mut poll = wa::message::PollCreationMessage::default();
    poll.name = Some(asked.question);
    poll.selectable_options_count = Some(u32::try_from(asked.most).unwrap_or(1));
    poll.poll_content_type = Some(wa::message::PollContentType::TEXT);
    if let Some(right) = asked.right.and_then(|place| asked.options.get(place)) {
        // A quiz names its right option twice, by its text and by the hash.
        let mut answer = wa::message::poll_creation_message::Option::default();
        answer.option_name = Some(right.clone());
        answer.option_hash = Some(hash(right));
        poll.poll_type = Some(wa::message::PollType::QUIZ);
        poll.correct_answer = MessageField::some(answer);
    }
    for name in asked.options {
        let mut option = wa::message::poll_creation_message::Option::default();
        option.option_name = Some(name);
        poll.options.push(option);
    }
    let mut message = wa::Message::default();
    if asked.most == 1 {
        message.poll_creation_message_v3 = MessageField::some(poll);
    } else {
        message.poll_creation_message = MessageField::some(poll);
    }
    with_secret(message)
}

/// The message with a fresh secret, which the answers to it are encrypted
/// with.
pub(crate) fn with_secret(mut message: wa::Message) -> wa::Message {
    let mut context = wa::MessageContextInfo::default();
    context.message_secret = Some(rand::random::<[u8; 32]>().to_vec());
    message.message_context_info = MessageField::some(context);
    message
}

impl WhatsApp {
    /// The id a poll of this account goes out under: the LID in a group
    /// that addresses its people so, else the number.
    async fn poll_author(&self, client: &Client, jid: &Jid, kind: ChatKind) -> Result<Jid, Error> {
        let own = self.inner.own();
        let by_lid = kind == ChatKind::Group
            && client
                .groups()
                .fetch_metadata(jid)
                .await
                .map_err(wa_error)?
                .addressing_mode
                == AddressingMode::Lid;
        let author = if by_lid { own.lid.or(own.pn) } else { own.pn };
        author.ok_or(Error::NotLoggedIn)
    }

    pub async fn send_poll(&self, chat_id: &str, poll: &NewPoll) -> Result<Message, Error> {
        self.send_asking(chat_id, asking(checked(poll)?), "poll")
            .await
    }

    /// Sends a message people answer, a poll or an event (`what`), and
    /// remembers under which id it went out: the answers name it. Built
    /// here: the library's own calls have no place for the timer.
    pub(crate) async fn send_asking(
        &self,
        chat_id: &str,
        message: wa::Message,
        what: &str,
    ) -> Result<Message, Error> {
        self.inner.may_write(chat_id)?;
        if channels::is(chat_id) {
            // Nothing is encrypted there, so there is no secret to send.
            let mut message = message;
            message.message_context_info = MessageField::none();
            return self.send(chat_id, message).await;
        }
        let client = self.ready_client().await?;
        let jid = parse_chat(chat_id)?;
        let kind = ids::chat_kind(&jid, &self.inner.own().jids())
            .ok_or_else(|| Error::Unsupported(format!("no {what}s in this chat")))?;
        let seconds = self.inner.timer_of(&client, chat_id, kind).await?;
        let author = self.poll_author(&client, &jid, kind).await?;
        let message = timers::put(message, seconds)?;
        let sent = client
            .send(SendRequest::new(&jid, message))
            .await
            .map_err(wa_error)?;
        let id = sent.message_id.as_str().to_owned();
        let ack = self.inner.acks.wait(&id, ACK_WAIT).await;
        if let Some(code) = ack.as_ref().and_then(|ack| ack.refused.as_ref()) {
            return Err(Error::WhatsApp(format!(
                "WhatsApp refused the {what} (error {code})"
            )));
        }
        self.inner
            .store
            .write(|db| {
                db.ensure_chat(chat_id, kind)?;
                remember_author(db, chat_id, &id, &author)
            })
            .map_err(store_error)?;
        self.keep(
            chat_id,
            kind,
            MessageRow {
                chat: chat_id.to_owned(),
                id,
                sender: String::new(),
                from_me: true,
                ts: ack.and_then(|ack| ack.at).unwrap_or_else(view::now),
                receipt: Receipt::Sent,
                edited_text: None,
                deleted: false,
                server_id: None,
                body: codec::message_to_vec(&sent.message),
            },
        )
    }

    /// Votes for the options with these places; none takes the vote back.
    pub async fn vote(&self, chat_id: &str, poll: &str, choices: &[i32]) -> Result<(), Error> {
        self.inner.may_send(Some(chat_id))?;
        let client = self.ready_client().await?;
        let row = self.message_row(chat_id, poll)?;
        let body = codec::message_decode(&row.body).map_err(wa_error)?;
        let not_a_poll = || Error::Unsupported("this poll cannot be voted in here".into());
        let asked = creation(&body).ok_or_else(not_a_poll)?;
        if is_quiz(asked) && self.voted(chat_id, poll)? {
            return Err(Error::Unsupported(
                "an answer in a quiz cannot be changed".into(),
            ));
        }
        let options: Vec<&str> = names(asked).collect();
        let chosen: Vec<String> = choices
            .iter()
            .map(|place| {
                usize::try_from(*place)
                    .ok()
                    .and_then(|place| options.get(place))
                    .map(|name| (*name).to_owned())
                    .ok_or_else(|| Error::Unsupported("no such option".into()))
            })
            .collect::<Result<_, _>>()?;
        if channels::is(chat_id) {
            let hashes: Vec<[u8; 32]> = chosen
                .iter()
                .map(|option| compute_option_hash(option))
                .collect();
            return self.vote_in_post(chat_id, poll, &hashes).await;
        }
        let secret = secret(&body).ok_or_else(not_a_poll)?;
        let author = self
            .inner
            .store
            .read(|db| author(db, &row))
            .map_err(store_error)?
            .and_then(|author| ids::parse(&author))
            .ok_or_else(not_a_poll)?;
        client
            .polls()
            .vote_raw(parse_chat(chat_id)?, poll, &author, secret, &chosen)
            .await
            .map_err(wa_error)?;
        let hashes: Vec<String> = chosen.iter().map(|option| hash(option)).collect();
        let shown = self
            .inner
            .store
            .write(|db| {
                let at = view::now().saturating_mul(1000);
                db.set_vote(chat_id, poll, ME, &hashes, at)?;
                poll_of(db, &row, &body)
            })
            .map_err(store_error)?;
        if let Some(shown) = shown {
            self.inner.emit(Update::Poll {
                chat_id: chat_id.to_owned(),
                message_id: poll.to_owned(),
                poll: Box::new(shown),
            });
        }
        Ok(())
    }

    /// Whether this account has a vote in the poll.
    fn voted(&self, chat_id: &str, poll: &str) -> Result<bool, Error> {
        let votes = self.inner.store.read(|db| db.votes(chat_id, poll));
        Ok(votes
            .map_err(store_error)?
            .iter()
            .any(|(voter, chosen)| voter == ME && !chosen.is_empty()))
    }

    /// Who chose the option with this place, by name.
    pub fn poll_voters(&self, chat_id: &str, poll: &str, place: i32) -> Result<Vec<String>, Error> {
        if channels::is(chat_id) {
            return Err(Error::Unsupported(
                "WhatsApp does not tell who voted in a channel".into(),
            ));
        }
        let row = self.message_row(chat_id, poll)?;
        let body = codec::message_decode(&row.body).map_err(wa_error)?;
        let Some(option) = creation(&body).and_then(|asked| {
            let place = usize::try_from(place).ok()?;
            names(asked).nth(place).map(hash)
        }) else {
            return Ok(Vec::new());
        };
        self.inner
            .store
            .read(|db| {
                db.votes(chat_id, poll)?
                    .iter()
                    .filter(|(_, chosen)| chosen.contains(&option))
                    .map(|(voter, _)| {
                        if voter == ME {
                            Ok("You".to_owned())
                        } else {
                            view::person_name(db, voter)
                        }
                    })
                    .collect()
            })
            .map_err(store_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;
    use whatsapp_rust::wacore::poll::encrypt_poll_vote_with_secret;

    const CHAT: &str = "15552223333@s.whatsapp.net";
    const SECRET: [u8; 32] = [7; 32];

    fn asked(options: &[&str], most: u32) -> wa::Message {
        let mut poll = wa::message::PollCreationMessage::default();
        poll.name = Some("Lunch?".into());
        poll.selectable_options_count = Some(most);
        for name in options {
            let mut option = wa::message::poll_creation_message::Option::default();
            option.option_name = Some((*name).into());
            poll.options.push(option);
        }
        let mut message = wa::Message::default();
        message.poll_creation_message_v3 = MessageField::some(poll);
        let mut context = wa::MessageContextInfo::default();
        context.message_secret = Some(SECRET.to_vec());
        message.message_context_info = MessageField::some(context);
        message
    }

    fn row(body: &wa::Message, from_me: bool) -> MessageRow {
        MessageRow {
            chat: CHAT.into(),
            id: "P1".into(),
            sender: String::new(),
            from_me,
            ts: 10,
            receipt: Receipt::None,
            edited_text: None,
            deleted: false,
            server_id: None,
            body: codec::message_to_vec(body),
        }
    }

    fn ballot(
        author: &str,
        voter: &str,
        options: &[&str],
        at: i64,
    ) -> wa::message::PollUpdateMessage {
        let hashes: Vec<Vec<u8>> = options
            .iter()
            .map(|option| compute_option_hash(option).to_vec())
            .collect();
        let (payload, iv) =
            encrypt_poll_vote_with_secret(&hashes, &SECRET, "P1", author, voter).unwrap();
        let mut vote = wa::message::PollEncValue::default();
        vote.enc_payload = Some(payload);
        vote.enc_iv = Some(iv.to_vec());
        let mut key = wa::MessageKey::default();
        key.id = Some("P1".into());
        let mut update = wa::message::PollUpdateMessage::default();
        update.poll_creation_message_key = MessageField::some(key);
        update.vote = MessageField::some(vote);
        update.sender_timestamp_ms = Some(at);
        update
    }

    #[test]
    fn votes_are_counted_and_the_last_one_stands() {
        let store = Store::memory();
        let body = asked(&["Pizza", "Sushi"], 1);
        store
            .write(|db| {
                db.ensure_chat(CHAT, ChatKind::Dialog)?;
                db.set_meta("account", "15550001111@s.whatsapp.net")?;
                db.insert_message(&row(&body, true))?;
                let me = "15550001111@s.whatsapp.net";
                let first = ballot(me, CHAT, &["Pizza"], 2_000);
                assert_eq!(
                    apply_vote(db, CHAT, false, "", 2, &first)?.as_deref(),
                    Some("P1")
                );
                let mine = ballot(me, me, &["Sushi"], 2_500);
                apply_vote(db, CHAT, true, "", 2, &mine)?;
                let poll = poll_of(db, &row(&body, true), &body)?.unwrap();
                assert_eq!(
                    (poll.total, poll.multiple, poll.anonymous),
                    (2, false, false)
                );
                let shown = |poll: &Poll| {
                    poll.options
                        .iter()
                        .map(|option| (option.voters, option.percent, option.chosen))
                        .collect::<Vec<_>>()
                };
                assert_eq!(shown(&poll), [(1, 50, false), (1, 50, true)]);
                assert!(poll.revocable);

                apply_vote(db, CHAT, false, "", 3, &ballot(me, CHAT, &["Sushi"], 3_000))?;
                // One that was cast earlier and came late does not count.
                apply_vote(db, CHAT, false, "", 4, &ballot(me, CHAT, &["Pizza"], 2_900))?;
                let poll = poll_of(db, &row(&body, true), &body)?.unwrap();
                assert_eq!(shown(&poll), [(0, 0, false), (2, 100, true)]);

                apply_vote(db, CHAT, false, "", 5, &ballot(me, CHAT, &[], 5_000))?;
                let poll = poll_of(db, &row(&body, true), &body)?.unwrap();
                assert_eq!(poll.total, 1);
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn a_vote_made_under_a_lid_counts_for_the_number() {
        let store = Store::memory();
        let body = asked(&["Pizza", "Sushi"], 1);
        store
            .write(|db| {
                db.ensure_chat(CHAT, ChatKind::Dialog)?;
                db.set_alias("777", "15552223333")?;
                db.set_meta("account", "15550001111@s.whatsapp.net")?;
                db.set_meta("lid", "999@lid")?;
                db.insert_message(&row(&body, true))?;
                let vote = ballot("999@lid", "777@lid", &["Pizza"], 2_000);
                assert!(apply_vote(db, CHAT, false, "", 2, &vote)?.is_some());
                assert_eq!(db.votes(CHAT, "P1")?[0].0, CHAT);
                // One that is nobody's here is left out.
                let foreign = ballot("999@lid", "555@lid", &["Pizza"], 2_000);
                assert!(apply_vote(db, CHAT, false, "", 2, &foreign)?.is_none());
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn a_new_poll_can_carry_a_timer_and_be_voted_in() {
        for (most, single) in [(1, true), (2, false)] {
            let asked = Asked {
                question: "Lunch?".into(),
                options: vec!["Pizza".into(), "Sushi".into()],
                most,
                right: None,
            };
            let message = timers::put(asking(asked), 86_400).unwrap();
            assert_eq!(message.get_ephemeral_expiration(), Some(86_400));
            assert_eq!(message.poll_creation_message_v3.is_set(), single);
            let poll = creation(&message).unwrap();
            assert_eq!(names(poll).collect::<Vec<_>>(), ["Pizza", "Sushi"]);
            assert_eq!(poll.selectable_options_count, Some(most as u32));
            assert_eq!(secret(&message).map(<[u8]>::len), Some(32));
        }
    }

    #[test]
    fn a_quiz_tells_its_answer_once_one_was_given() {
        let new = NewPoll {
            question: "Sky?".into(),
            // The dialog's empty field is not counted.
            options: vec![" ".into(), "Red".into(), "Blue".into()],
            quiz: true,
            multiple: true,
            correct: Some(2),
            ..NewPoll::default()
        };
        let message = asking(checked(&new).unwrap());
        let poll = creation(&message).unwrap();
        assert_eq!(poll.selectable_options_count, Some(1));
        let answer = poll.correct_answer.as_option().unwrap();
        assert_eq!(answer.option_name.as_deref(), Some("Blue"));
        assert_eq!(answer.option_hash.as_deref(), Some(hash("Blue").as_str()));

        let vote = |who: &str, option: &str| (who.to_owned(), vec![hash(option)]);
        let shown = count(poll, "P1", &[vote(CHAT, "Blue")], 0);
        assert!(shown.quiz && !shown.multiple);
        assert!(shown.correct.is_empty());
        let shown = count(poll, "P1", &[vote(CHAT, "Blue"), vote(ME, "Red")], 0);
        assert_eq!(shown.correct, [1]);
        assert!(shown.options[0].chosen && !shown.revocable);

        // Known by the hash alone, and told when the time is over.
        let mut late = poll.clone();
        let mut answer = wa::message::poll_creation_message::Option::default();
        answer.option_hash = Some(hash("Red").to_uppercase());
        late.correct_answer = MessageField::some(answer);
        late.end_time = Some(10);
        assert_eq!(count(&late, "P1", &[], 11).correct, [0]);
        assert!(count(&late, "P1", &[], 9).correct.is_empty());

        for refused in [
            NewPoll {
                correct: None,
                ..new.clone()
            },
            NewPoll {
                correct: Some(0),
                ..new.clone()
            },
            NewPoll {
                explanation: "why".into(),
                ..new.clone()
            },
        ] {
            assert!(checked(&refused).is_err());
        }
    }

    #[test]
    fn a_new_poll_keeps_to_whatsapps_limits() {
        let poll = |options: &[&str]| NewPoll {
            question: " Lunch? ".into(),
            options: options.iter().map(|option| (*option).into()).collect(),
            ..NewPoll::default()
        };
        assert_eq!(
            checked(&poll(&["Pizza", " ", "Sushi "])).unwrap(),
            Asked {
                question: "Lunch?".into(),
                options: vec!["Pizza".into(), "Sushi".into()],
                most: 1,
                right: None,
            }
        );
        assert!(checked(&poll(&["Pizza"])).is_err());
        assert!(checked(&poll(&["Pizza", "Pizza"])).is_err());
        let names: Vec<String> = (0..13).map(|n| n.to_string()).collect();
        let many: Vec<&str> = names.iter().map(String::as_str).collect();
        assert!(checked(&poll(&many[..12])).is_ok());
        assert!(checked(&poll(&many)).is_err());
        for refused in [
            NewPoll {
                quiz: true,
                ..poll(&["a", "b"])
            },
            NewPoll {
                anonymous: true,
                ..poll(&["a", "b"])
            },
            NewPoll {
                duration: 60,
                ..poll(&["a", "b"])
            },
        ] {
            assert!(checked(&refused).is_err());
        }
    }
}
