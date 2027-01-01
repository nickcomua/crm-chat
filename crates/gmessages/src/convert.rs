//! The phone's conversations and messages as the account kit keeps them.

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use crm_chat_account_kit::files::{extension_of, kind_of, mime_of, safe_name};
use crm_chat_account_kit::model::{Chat, Media, Message, Reaction, Reply};
use crm_chat_account_kit::{Hub, OutFile};
use crm_chat_core::{Carriage, Closed, Contact, LinkPreview, MediaKind, Sending};
use crm_chat_network::Result;
use serde_json::{json, Value};

use crate::rich;
use crate::sims::Rules;
use crate::wire;

/// This account's own person: each conversation has another number for it.
pub const ME: &str = "me";

/// What becomes of a message, by the phone's status for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Sending,
    Sent,
    Delivered,
    Read,
    Failed,
    Incoming,
    /// An attachment the phone has not fetched itself.
    NotFetched,
    /// A line such as "Ann joined" ([`crate::service`]).
    Notice,
    Deleted,
}

pub fn state(status: i32) -> State {
    match status {
        1 => State::Sent,
        2 => State::Delivered,
        11 => State::Read,
        8 | 9 | 12 | 13 | 17 | 18 | 19 | 21 | 22 | 24..=27 => State::Failed,
        23 | 117 | 300 => State::Deleted,
        3..=99 => State::Sending,
        101..=107 | 110..=115 | 118 => State::NotFetched,
        200..=299 => State::Notice,
        _ => State::Incoming,
    }
}

/// Why a message was not sent, in words; and whether the same one can go
/// again.
pub fn failure(status: &wire::Status) -> (String, bool) {
    let (words, again) = match status.status {
        9 | 25 => (
            "This is an emergency number. Write to it on the phone itself",
            false,
        ),
        12 => ("Sending was cancelled on your phone", true),
        13 => ("It is too large to be sent", false),
        17 => ("They have no RCS any more", true),
        18 => ("Your phone could not send it and does not try again", true),
        19 | 22 => ("It arrived, but could not be decrypted there", true),
        21 => ("They have no encryption any more, so it was not sent", true),
        24 => ("It did not reach them", true),
        26 => ("Your phone is not allowed to send this", false),
        27 => ("Your phone could not encrypt it", true),
        _ => ("Your phone could not send it", true),
    };
    let more = status.error.trim();
    let words = if more.is_empty() {
        words.to_owned()
    } else {
        format!("{words}: {more}")
    };
    (words, again)
}

/// What stands for a message the phone does not have whole.
fn missing(status: i32) -> &'static str {
    match status {
        102..=105 => "Your phone is downloading this message",
        106 => "Your phone could not download this message",
        107 => "This message is no longer at your carrier",
        111 => "This message is too large for your phone to download",
        112 => "Your phone's SIM card has no data to download this message",
        113 | 114 => "Your phone could not decrypt this message",
        118 => "Your phone is not allowed to download this message",
        _ => "A message your phone has not downloaded yet",
    }
}

/// The way what is written in a conversation goes. RCS only where the phone
/// says so in both places: anything else may cost money.
pub fn way(conversation: &wire::Conversation) -> Carriage {
    if conversation.kind == 2 && conversation.send_mode == 0 {
        Carriage::Rcs
    } else if conversation.group {
        Carriage::Mms
    } else {
        Carriage::Sms
    }
}

/// Whether the sender takes no answers: the phone has no field to write in
/// there, or takes the sender for a name or for nobody it knows. A new group
/// is read-only for a moment too, which says nothing.
fn takes_no_answers(conversation: &wire::Conversation) -> bool {
    let unanswerable = |person: &wire::Person| {
        let id = person.id.as_ref();
        id.is_some_and(|id| matches!(id.kind, 4 | 13 | 14))
    };
    !conversation.group
        && conversation.folder != 6
        && (conversation.read_only || others(conversation).into_iter().any(unanswerable))
}

/// The way a message went.
fn went(kind: i64) -> Option<Carriage> {
    match kind {
        1 => Some(Carriage::Sms),
        2 | 3 => Some(Carriage::Mms),
        4 => Some(Carriage::Rcs),
        _ => None,
    }
}

/// The same of a message kept here.
pub fn way_of(message: &Message) -> Option<Carriage> {
    let kind = || went(message.extra.get("kind")?.as_i64()?);
    message.carriage.or_else(kind)
}

/// Puts a conversation in its chat.
pub fn chat(hub_chat: &mut Chat, conversation: &wire::Conversation, rules: &Rules) {
    let folder = conversation.folder;
    let mine: Vec<&str> = conversation
        .people
        .iter()
        .filter(|person| person.is_me)
        .filter_map(|person| person.id.as_ref())
        .map(|id| id.id.as_str())
        .chain([conversation.me.as_str()])
        .filter(|id| !id.is_empty())
        .collect();
    let sim = conversation
        .sim
        .as_ref()
        .and_then(|sim| sim.data.as_ref()?.sim.as_ref())
        .or_else(|| {
            let me = conversation.people.iter().find(|person| person.is_me)?;
            me.sim.as_ref()
        });
    let others = others(conversation);
    if !conversation.name.is_empty() {
        hub_chat.title.clone_from(&conversation.name);
    } else if hub_chat.title.is_empty() {
        let people: Vec<String> = others.iter().map(|person| name(person)).collect();
        hub_chat.title = people.join(", ");
    }
    hub_chat.group = conversation.group;
    hub_chat.pinned = conversation.pinned;
    hub_chat.archived = matches!(folder, 2 | 4);
    // Deleted, spam and blocked conversations stay on the phone.
    // So does a group this account left; a new one is read-only for a moment,
    // with this account in it.
    let out = conversation.group
        && conversation.read_only
        && !conversation.people.iter().any(|person| person.is_me);
    hub_chat.left = matches!(folder, 3 | 5..=8) || out;
    let at = conversation.at / 1000;
    hub_chat.date = hub_chat.date.max(at);
    hub_chat.marked_unread =
        conversation.unread && conversation.marked > 0 && conversation.marked >= conversation.at;
    if hub_chat.marked_unread {
        // Nothing new in it.
    } else if conversation.unread {
        hub_chat.unread = hub_chat.unread.max(1);
    } else {
        hub_chat.unread = 0;
        hub_chat.read_in = hub_chat.read_in.max(at);
    }
    let chosen = hub_chat.extra.get("chosen").cloned();
    hub_chat.extra = json!({
        "me": conversation.me,
        "mine": mine,
        "sim": sim.map(|sim| [sim.kind, sim.number]),
        "rcs": conversation.kind == 2,
        "way": way(conversation),
        "encrypted": conversation.encrypted,
        "own": conversation.people.iter().find(|person| person.is_me).map(name),
    });
    if let Some(chosen) = chosen {
        hub_chat.extra["chosen"] = chosen;
    }
    let known: Vec<Value> = others.iter().map(|person| known(person)).collect();
    if conversation.group {
        hub_chat.extra["people"] = json!(known);
    } else if let [other] = known.as_slice() {
        hub_chat.extra["with"] = other.clone();
    }
    hub_chat.extra["blocked"] = json!(folder == 6);
    hub_chat.extra["spam"] = json!(folder == 5);
    hub_chat.closed = takes_no_answers(conversation).then_some(Closed::NoReplies);
    hub_chat.encrypted = conversation.encrypted;
    rules.settle(hub_chat);
}

/// Whom a conversation is with. The phone lists some of them twice, once as
/// someone who is not to be seen.
pub fn others(conversation: &wire::Conversation) -> Vec<&wire::Person> {
    let all = conversation.people.iter().filter(|person| !person.is_me);
    let seen: Vec<&wire::Person> = all.clone().filter(|person| person.visible).collect();
    if seen.is_empty() {
        all.collect()
    } else {
        seen
    }
}

/// What is kept of a person with their conversation.
fn known(person: &wire::Person) -> Value {
    let id = person.id.clone().unwrap_or_default();
    json!({
        "id": id.id,
        "number": id.number,
        "shown": person.shown_number,
        "name": name(person),
        "contact": person.contact,
    })
}

/// The person id this account writes under in a chat.
pub fn sender_in(chat: &Chat) -> String {
    let chosen = chat.extra.get("chosen").and_then(|one| one.get("id"));
    let id = chosen.or_else(|| chat.extra.get("me"));
    id.and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// The SIM a chat goes through.
pub fn sim_of(chat: &Chat) -> Option<wire::Sim> {
    let number = |value: Option<&Value>| i32::try_from(value?.as_i64()?).ok();
    let (kind, slot) = match chat.extra.get("chosen") {
        Some(chosen) => (chosen.get("kind"), chosen.get("slot")),
        None => {
            let sim = chat.extra.get("sim")?;
            (sim.get(0), sim.get(1))
        }
    };
    Some(wire::Sim {
        kind: number(kind)?,
        number: number(slot)?,
    })
}

pub fn is_mine(chat: Option<&Chat>, person: &str) -> bool {
    chat.and_then(|chat| chat.extra.get("mine")?.as_array())
        .is_some_and(|mine| mine.iter().any(|id| id == person))
}

pub fn name(person: &wire::Person) -> String {
    let number = person.id.as_ref().map(|id| id.number.clone());
    [
        person.full_name.clone(),
        person.first_name.clone(),
        person.shown_number.clone(),
        number.unwrap_or_default(),
    ]
    .into_iter()
    .find(|name| !name.is_empty())
    .unwrap_or_default()
}

/// The id of a message's file number `part`: a message with several files is
/// several messages here, each under the first one's id.
pub fn part_id(id: &str, part: usize) -> String {
    if part == 0 {
        id.to_owned()
    } else {
        format!("{id}/{}", part + 1)
    }
}

/// The phone's id of a message.
pub fn whole(id: &str) -> &str {
    id.split_once('/').map_or(id, |(id, _)| id)
}

pub fn text_of(message: &wire::Text) -> String {
    let words = message.parts.iter().filter_map(|part| {
        let place = part.place.as_ref().and_then(|place| place.words.as_ref());
        part.words.as_ref().or(place)
    });
    message
        .subject
        .iter()
        .chain(words.map(|words| &words.text))
        .filter(|text| !text.is_empty())
        .cloned()
        .collect::<Vec<_>>()
        .join("\n")
}

/// A contact's format, whatever its type says.
const CARD: i32 = 24;

fn media(hub: &Hub, message: &str, part: &wire::Part, file: &wire::File) -> Result<Media> {
    let kind = match kind_of(&file.mime) {
        // GIFs come as pictures.
        MediaKind::Photo if file.mime == "image/gif" => MediaKind::Animation,
        kind => kind,
    };
    let mime = if file.format == CARD {
        "text/vcard".to_owned()
    } else if file.mime.is_empty() {
        mime_of(&file.name, kind).to_owned()
    } else {
        file.mime.clone()
    };
    let name = if file.name.is_empty() {
        format!("file.{}", extension_of(&mime))
    } else {
        file.name.clone()
    };
    let part = part.id.clone().unwrap_or_default();
    let source = json!({
        "id": file.id,
        "key": BASE64.encode(&file.key),
        "message": message,
        "part": part,
        "thumb": file.thumb,
        "thumb_key": BASE64.encode(&file.thumb_key),
    });
    let key = if file.id.is_empty() {
        &file.thumb
    } else {
        &file.id
    };
    let key = if key.is_empty() { &part } else { key };
    let number = hub.file(&format!("{message}/{key}"), &name, &source)?;
    let thumb = if file.thumb.is_empty() || file.id.is_empty() {
        None
    } else {
        let source = json!({ "id": file.thumb, "key": BASE64.encode(&file.thumb_key) });
        Some(hub.file(&format!("thumb/{}", file.thumb), "thumb.jpg", &source)?)
    };
    let size = file.size.clone().unwrap_or_default();
    let side = |value: i64| i32::try_from(value).unwrap_or_default();
    Ok(Media {
        kind,
        file: number,
        thumb,
        mini: (!file.inline.is_empty() && file.inline.len() < 20_000)
            .then(|| BASE64.encode(&file.inline)),
        width: side(size.width),
        height: side(size.height),
        duration: 0,
        name,
        mime,
        size: file.length,
        waveform: Vec::new(),
    })
}

/// Fills in the ids some answers leave in their second place.
pub fn complete(message: &mut wire::Text) {
    if message.id.is_empty() {
        message.id = message.other_id.take().unwrap_or_default().id;
    }
    if message.conversation.is_empty() {
        message.conversation = message.other_conversation.take().unwrap_or_default().id;
    }
    // A changed one stays where the first was; the phone acts on the newest.
    if let Some(edited) = message.edited.as_mut().filter(|edited| edited.edited) {
        if let Some(which) = edited.which.as_mut().filter(|which| !which.id.is_empty()) {
            std::mem::swap(&mut which.id, &mut message.id);
        }
    }
}

/// The id the phone acts on a message by.
pub fn phone_id(message: &Message) -> String {
    let newest = message.extra.get("newest").and_then(Value::as_str);
    newest.unwrap_or_else(|| whole(&message.id)).to_owned()
}

/// Whether a message is a contact, which is a file of its own.
pub fn is_card(media: &Media) -> bool {
    matches!(media.mime.as_str(), "text/vcard" | "text/x-vcard")
}

/// Contacts as they go out: one vCard file.
pub fn card_file(contacts: &[Contact]) -> Option<OutFile> {
    let first = contacts.first()?;
    let cards = contacts
        .iter()
        .map(|one| format!("{}\r\n", one.vcard(false)));
    Some(OutFile {
        kind: MediaKind::Document,
        name: safe_name(&format!("{}.vcf", first.shown())),
        mime: "text/vcard".to_owned(),
        bytes: cards.collect::<String>().into_bytes(),
        width: 0,
        height: 0,
        duration: 0,
        waveform: Vec::new(),
        thumb: None,
        source: Value::Null,
    })
}

pub fn complete_conversation(conversation: &mut wire::Conversation) {
    if conversation.id.is_empty() {
        conversation.id = conversation.other_id.take().unwrap_or_default().id;
    }
    if conversation.latest.is_empty() {
        conversation.latest = conversation.other_latest.take().unwrap_or_default().id;
    }
}

/// Without its picture, which only Google's page may fetch.
fn link(link: &wire::Link) -> Option<LinkPreview> {
    let some = !link.title.is_empty() || !link.about.is_empty();
    (some && link.address.starts_with("http")).then(|| LinkPreview {
        url: link.address.clone(),
        site: link.site.clone(),
        title: link.title.clone(),
        description: link.about.clone(),
        ..LinkPreview::default()
    })
}

/// A message as the kit keeps it: one row, and one more for each file after
/// the first.
pub fn message(hub: &Hub, chat: Option<&Chat>, text: &wire::Text) -> Result<Vec<Message>> {
    let status = text.status.clone().unwrap_or_default();
    let state = state(status.status);
    if state == State::Notice {
        return Ok(crate::service::line(chat, text).into_iter().collect());
    }
    let outgoing = !matches!(state, State::Incoming | State::NotFetched);
    let mut words = text_of(text);
    if state == State::NotFetched && words.is_empty() && text.parts.iter().all(|p| p.file.is_none())
    {
        missing(status.status).clone_into(&mut words);
    }
    let mut found = rich::read(&text.parts);
    if words.is_empty() {
        words = std::mem::take(&mut found.words);
    }
    if state == State::NotFetched && rich::can_fetch(status.status) {
        found.buttons.push(vec![rich::fetch_button()]);
    }
    let edited = text.edited.as_ref().filter(|edited| edited.edited);
    let newest = edited.and_then(|edited| edited.which.as_ref());
    let mut extra = json!({ "kind": text.kind });
    if let Some(newest) = newest.filter(|newest| !newest.id.is_empty()) {
        extra["newest"] = json!(newest.id);
    }
    if state == State::NotFetched {
        extra["waits"] = json!(status.status);
    }
    if !status.words.is_empty() {
        extra["status"] = json!(status.words);
    }
    if status.encrypted {
        extra["encrypted"] = json!(true);
    }
    let mut rows = vec![Message {
        id: text.id.clone(),
        chat: text.conversation.clone(),
        at: text.at / 1000,
        outgoing,
        sender: if outgoing {
            ME.to_owned()
        } else {
            text.sender.clone()
        },
        text: words,
        reply: text
            .reply
            .as_ref()
            .filter(|reply| !reply.message.is_empty())
            .map(|reply| Reply {
                id: reply.message.clone(),
                ..Reply::default()
            }),
        reactions: text
            .reactions
            .iter()
            .filter_map(|reacted| Some((reacted.emoji.as_ref()?, &reacted.people)))
            .flat_map(|(emoji, people)| people.iter().map(move |who| (emoji, who)))
            .map(|(emoji, who)| {
                let mine = is_mine(chat, who);
                Reaction {
                    who: if mine { ME.to_owned() } else { who.clone() },
                    emoji: emoji.emoji.clone(),
                    mine,
                }
            })
            .collect(),
        sending: match state {
            State::Sending => Some(Sending::Pending),
            State::Failed => {
                let (error, retry) = failure(&status);
                Some(Sending::Failed { error, retry })
            }
            _ => None,
        },
        carriage: went(text.kind),
        edited: edited.is_some(),
        link: text.link.as_ref().and_then(link),
        card: found.card,
        buttons: found.buttons,
        extra,
        ..Message::default()
    }];
    let files = text.parts.iter().filter_map(|part| {
        let place = part.place.is_some();
        Some((part, part.file.as_ref().filter(|_| !place)?))
    });
    for (index, (part, file)) in files.enumerate() {
        let media = media(hub, &text.id, part, file)?;
        if index > 0 {
            let first = &rows[0];
            rows.push(Message {
                id: part_id(&text.id, index),
                chat: first.chat.clone(),
                // Below the first one.
                at: first.at + i64::try_from(index).unwrap_or_default(),
                outgoing,
                sender: first.sender.clone(),
                sending: first.sending.clone(),
                carriage: first.carriage,
                extra: first.extra.clone(),
                ..Message::default()
            });
        }
        rows[index].media = Some(media);
    }
    Ok(rows)
}

/// The number Google has for a reaction; 8 for any other emoji.
pub fn emoji(text: &str) -> wire::Emoji {
    let kind = match text.trim_end_matches('\u{fe0f}') {
        "👍" => 1,
        "😍" => 2,
        "😂" => 3,
        "😮" => 4,
        "😥" => 5,
        "😠" => 6,
        "👎" => 7,
        "🤔" => 9,
        "😢" => 10,
        "😡" => 11,
        "❤" => 12,
        _ => 8,
    };
    wire::Emoji {
        emoji: text.to_owned(),
        kind,
    }
}

/// The number Google has for a file's type.
pub fn format(mime: &str) -> i32 {
    match mime {
        "image/jpeg" => 1,
        "image/jpg" => 2,
        "image/png" => 3,
        "image/gif" => 4,
        "image/bmp" => 6,
        "video/mp4" => 8,
        "video/3gpp2" => 9,
        "video/3gpp" => 10,
        "video/webm" => 11,
        "video/x-matroska" => 12,
        "audio/aac" => 14,
        "audio/amr" => 15,
        "audio/mp3" => 16,
        "audio/mpeg" => 17,
        "audio/mp4" => 19,
        "audio/3gpp" => 21,
        "audio/ogg" => 22,
        "text/vcard" => 24,
        "application/pdf" => 25,
        "text/html" => 27,
        "application/msword" => 28,
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document" => 29,
        "application/vnd.openxmlformats-officedocument.presentationml.presentation" => 30,
        "application/vnd.ms-powerpoint" => 31,
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" => 32,
        "application/vnd.ms-excel" => 33,
        "application/vnd.android.package-archive" => 34,
        "application/zip" => 35,
        "application/java-archive" => 36,
        "text/calendar" => 40,
        _ => match mime.split('/').next() {
            Some("image") => 7,
            Some("video") => 13,
            Some("audio") => 23,
            Some("text") => 26,
            _ => 37,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(carrier: bool) -> Rules {
        Rules {
            carrier,
            ..Rules::default()
        }
    }

    #[test]
    fn statuses_become_states() {
        let expected = [
            (1, State::Sent),
            (2, State::Delivered),
            (5, State::Sending),
            (8, State::Failed),
            (11, State::Read),
            (14, State::Sending),
            // Scheduled on the phone: it has not gone out yet.
            (16, State::Sending),
            (100, State::Incoming),
            (101, State::NotFetched),
            (108, State::Incoming),
            (216, State::Notice),
            (300, State::Deleted),
        ];
        for (status, wanted) in expected {
            assert_eq!(state(status), wanted, "{status}");
        }
    }

    #[test]
    fn a_conversation_fills_its_chat() {
        let me = wire::Person {
            id: Some(wire::PersonId {
                kind: 1,
                number: "+15550100".into(),
                id: "1".into(),
            }),
            is_me: true,
            sim: Some(wire::Sim { kind: 2, number: 1 }),
            ..Default::default()
        };
        let ann = wire::Person {
            id: Some(wire::PersonId {
                kind: 1,
                number: "+15550101".into(),
                id: "2".into(),
            }),
            full_name: "Ann".into(),
            ..Default::default()
        };
        let conversation = wire::Conversation {
            id: "7".into(),
            at: 5_000_000,
            unread: true,
            me: "1".into(),
            folder: 2,
            kind: 2,
            people: vec![me, ann],
            ..Default::default()
        };
        let mut row = Chat::new("7");
        chat(&mut row, &conversation, &Rules::default());
        assert_eq!((row.title.as_str(), row.date, row.unread), ("Ann", 5000, 1));
        assert!(row.archived && !row.left && !row.group);
        assert_eq!(sender_in(&row), "1");
        assert_eq!(sim_of(&row), Some(wire::Sim { kind: 2, number: 1 }));
        assert!(is_mine(Some(&row), "1") && !is_mine(Some(&row), "2"));
        // Read on the phone, and moved to spam.
        let read = wire::Conversation {
            unread: false,
            folder: 5,
            ..conversation
        };
        chat(&mut row, &read, &Rules::default());
        assert_eq!((row.unread, row.read_in), (0, 5000));
        assert!(row.left && !row.archived);
    }

    #[test]
    fn a_chat_goes_by_rcs_only_where_the_phone_says_so_twice() {
        let of = |kind: i32, send_mode: i32, group: bool| wire::Conversation {
            kind,
            send_mode,
            group,
            ..Default::default()
        };
        assert_eq!(way(&of(2, 0, false)), Carriage::Rcs);
        assert_eq!(way(&of(2, 1, false)), Carriage::Sms);
        assert_eq!(way(&of(2, 2, true)), Carriage::Mms);
        assert_eq!(way(&of(1, 0, false)), Carriage::Sms);
        assert_eq!(way(&of(0, 0, false)), Carriage::Sms);
        assert_eq!(way(&of(9, 0, true)), Carriage::Mms);
    }

    #[test]
    fn a_chat_is_closed_where_nothing_can_or_may_be_written() {
        let closed = |conversation: &wire::Conversation, carrier: bool| {
            let mut row = Chat::new("7");
            chat(&mut row, conversation, &rules(carrier));
            row.closed
        };
        let from = |kind: i32| wire::Conversation {
            kind: 1,
            people: vec![wire::Person {
                id: Some(wire::PersonId {
                    kind,
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        };
        assert_eq!(closed(&from(1), false), Some(Closed::CarrierOff));
        assert_eq!(closed(&from(1), true), None);
        // A short number may take answers.
        assert_eq!(closed(&from(5), true), None);
        for kind in [4, 13, 14] {
            assert_eq!(closed(&from(kind), true), Some(Closed::NoReplies));
        }
        let read_only = wire::Conversation {
            read_only: true,
            ..from(1)
        };
        assert_eq!(closed(&read_only, true), Some(Closed::NoReplies));
        // A new group, for a moment.
        let group = wire::Conversation {
            group: true,
            kind: 2,
            ..read_only
        };
        assert_eq!(closed(&group, false), None);
    }

    #[test]
    fn a_chat_kept_before_the_app_told_the_ways_apart_is_closed_too() {
        let mut row = Chat::new("7");
        row.extra = json!({ "rcs": false });
        rules(false).settle(&mut row);
        assert_eq!(row.closed, Some(Closed::CarrierOff));
        rules(true).settle(&mut row);
        assert_eq!((row.carriage, row.closed), (Some(Carriage::Sms), None));
    }

    #[test]
    fn reactions_have_googles_numbers() {
        assert_eq!(emoji("👍").kind, 1);
        assert_eq!(emoji("❤️").kind, 12);
        assert_eq!(emoji("🦊").kind, 8);
        assert_eq!(format("image/webp"), 7);
        assert_eq!(format("application/x-thing"), 37);
    }
}
