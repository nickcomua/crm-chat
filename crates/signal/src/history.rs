//! Older messages, which the phone passes on when it links this device.
//!
//! The code it scans says that this app takes them; the phone then asks the
//! person whether to pass them on. If so it gives this device a key while it
//! links it, puts its archive (`archive.rs`) on Signal's server, and tells
//! where. The key is used once and then erased here. Without an archive the
//! account begins empty, as before.

use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use crm_chat_account_kit::{files, Far};
use crm_chat_account_kit::model::{Message, Reaction};
use crm_chat_account_kit::polls::Vote;
use crm_chat_account_kit::Hub;
use crm_chat_core::{Sender, ServiceEvent};
use crm_chat_network::{Error, Result};
use futures::AsyncReadExt;
use presage::libsignal_service::attachment_cipher::decrypt_in_place;
use presage::libsignal_service::configuration::Endpoint;
use presage::libsignal_service::content::AttachmentPointerFlags;
use presage::libsignal_service::prelude::{AttachmentIdentifier, AttachmentPointer, Uuid};
use presage::libsignal_service::proto::data_message::{self, contact, quote::QuotedAttachment};
use presage::libsignal_service::proto::{body_range, BodyRange, DataMessage, Preview};
use presage::libsignal_service::protocol::{Aci, Pni, ServiceId};
use presage::libsignal_service::push_service::HttpAuthOverride;
use presage::store::{ContentsStore, Thread};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::archive::{self, Frames, Item};
use crate::client::Worker;
use crate::convert::{self, chat_id, hex, with_files, Attached, Fact, BASE64};
use crate::{calls, lines, timer};
use base64::Engine;

/// The key, in the account's directory until the archive was read.
const KEPT: &str = "history.json";
/// How long one question for the archive waits, in seconds. The library
/// gives up on a silent answer after 65.
const WAIT: u64 = 50;
/// How long the phone is waited for in all, in milliseconds.
const PATIENCE: i64 = 24 * 60 * 60 * 1000;
/// How long until the next try after a failure.
const AGAIN: Duration = Duration::from_secs(30);
/// How often the archive is fetched when that fails.
const TRIES: usize = 5;
/// Messages kept in one write.
const TOGETHER: usize = 300;

#[derive(Serialize, Deserialize)]
struct Offer {
    key: String,
    /// When this device was linked (milliseconds).
    since: i64,
}

fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// Notes the key the phone gave with the link.
pub fn expect(dir: &Path, key: &[u8; 32]) -> Result<()> {
    let offer = Offer {
        key: BASE64.encode(key),
        since: now(),
    };
    files::write_json(dir, KEPT, &offer)
}

/// The link of the code to scan, saying that this app takes older messages.
pub fn asking(mut link: url::Url) -> url::Url {
    link.query_pairs_mut()
        .append_pair("capabilities", "backup5");
    link
}

/// What Signal says of the archive.
#[derive(Debug, PartialEq, Eq)]
enum Told {
    Here(Box<AttachmentPointer>),
    /// The phone could not make it, or the person said no.
    Never,
}

fn told(answer: &[u8]) -> Option<Told> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Answer {
        Here { cdn: u32, key: String },
        Never { error: String },
    }
    match serde_json::from_slice(answer).ok()? {
        Answer::Here { cdn, key } => Some(Told::Here(Box::new(AttachmentPointer {
            attachment_identifier: Some(AttachmentIdentifier::CdnKey(key)),
            cdn_number: Some(cdn),
            ..Default::default()
        }))),
        Answer::Never { error } => {
            tracing::info!("the phone passes no older messages on: {error}");
            Some(Told::Never)
        }
    }
}

/// One message of the archive, or one line.
#[derive(Debug, Clone, Default)]
struct Old {
    message: Message,
    files: Vec<Attached>,
    card: Option<Preview>,
    /// When its later versions were sent.
    edits: Vec<u64>,
    /// When its timer began (milliseconds).
    started: Option<i64>,
}

/// What is known of a chat once its messages were read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Tally {
    title: String,
    newest: i64,
    /// The newest incoming message that was read, or own one.
    read: i64,
    /// Whether one came after that.
    unread: bool,
    delivered: i64,
    read_out: i64,
    /// When each was pinned, and its id.
    pins: Vec<(u64, String)>,
    timer: Option<(u32, u32)>,
}

enum Whose {
    Person(ServiceId),
    Group([u8; 32]),
}

/// Follows the frames: those a message refers to come before it.
struct Reading<'a> {
    me: Uuid,
    /// A name this device has for someone.
    known: &'a dyn Fn(Uuid) -> Option<String>,
    whose: HashMap<u64, Whose>,
    names: HashMap<Uuid, String>,
    titles: HashMap<String, String>,
    threads: HashMap<u64, Thread>,
    tallies: HashMap<String, (Thread, Tally)>,
}

fn at(time: u64) -> i64 {
    i64::try_from(time).unwrap_or(i64::MAX)
}

fn seconds(millis: u64) -> u32 {
    u32::try_from(millis / 1000).unwrap_or(u32::MAX)
}

fn full(given: &str, family: &str) -> String {
    format!("{given} {family}").trim().to_owned()
}

fn uuid(bytes: &[u8]) -> Uuid {
    Uuid::from_slice(bytes).unwrap_or_default()
}

fn ranges(text: &archive::Text) -> Vec<BodyRange> {
    use body_range::AssociatedValue;
    let ranges = text.ranges.iter().map(|range| BodyRange {
        start: Some(range.start),
        length: Some(range.length),
        associated_value: match (&range.mention, range.style) {
            (Some(who), _) => Some(AssociatedValue::MentionAciBinary(who.clone())),
            (None, Some(style)) => Some(AssociatedValue::Style(style)),
            (None, None) => None,
        },
    });
    ranges.collect()
}

/// A file as messages name it; `None` when Signal's server has it no more.
fn pointer(file: &archive::File, flags: u32) -> Option<AttachmentPointer> {
    let place = file.place.as_ref()?;
    let key = place.cdn_key.clone().filter(|key| !key.is_empty())?;
    Some(AttachmentPointer {
        attachment_identifier: Some(AttachmentIdentifier::CdnKey(key)),
        cdn_number: Some(place.cdn.unwrap_or(0)),
        key: Some(place.key.clone()),
        digest: place.locked.clone(),
        size: Some(place.size),
        content_type: file.mime.clone(),
        file_name: file.name.clone(),
        width: file.width,
        height: file.height,
        flags: Some(flags),
        ..Default::default()
    })
}

fn attached(file: &archive::Attachment) -> Option<AttachmentPointer> {
    let flags = match file.flag {
        1 => AttachmentPointerFlags::VoiceMessage as u32,
        2 => AttachmentPointerFlags::Borderless as u32,
        3 => AttachmentPointerFlags::Gif as u32,
        _ => 0,
    };
    pointer(file.file.as_ref()?, flags)
}

fn shared(contact: &archive::CardOf) -> data_message::Contact {
    let words = |text: &str| Some(text.to_owned()).filter(|text| !text.is_empty());
    data_message::Contact {
        name: contact.name.as_ref().map(|name| contact::Name {
            given_name: words(&name.given),
            family_name: words(&name.family),
            prefix: words(&name.prefix),
            suffix: words(&name.suffix),
            middle_name: words(&name.middle),
            nickname: words(&name.nickname),
        }),
        number: contact
            .numbers
            .iter()
            .map(|number| contact::Phone {
                value: words(&number.value),
                ..Default::default()
            })
            .collect(),
        email: contact
            .mails
            .iter()
            .map(|mail| contact::Email {
                value: words(&mail.value),
                ..Default::default()
            })
            .collect(),
        organization: words(&contact.organization),
        ..Default::default()
    }
}

/// The hashes of open files, by their names on the server: a file the phone
/// has opened comes without the hash of the locked one.
fn hashes(item: &Item) -> HashMap<&str, String> {
    let standard = item.standard.iter().flat_map(|message| {
        let files = message.files.iter().filter_map(|file| file.file.as_ref());
        files.chain(message.long.as_ref())
    });
    let sticker = item.sticker.iter().filter_map(|sent| {
        let sticker = sent.sticker.as_ref()?;
        sticker.file.as_ref()
    });
    let once = item.once.iter().filter_map(|once| {
        let file = once.file.as_ref()?;
        file.file.as_ref()
    });
    standard
        .chain(sticker)
        .chain(once)
        .filter_map(|file| {
            let place = file.place.as_ref()?;
            Some((place.cdn_key.as_deref()?, hex(place.open.as_ref()?)))
        })
        .collect()
}

impl<'a> Reading<'a> {
    fn new(me: Uuid, known: &'a dyn Fn(Uuid) -> Option<String>) -> Self {
        Self {
            me,
            known,
            whose: HashMap::new(),
            names: HashMap::new(),
            titles: HashMap::new(),
            threads: HashMap::new(),
            tallies: HashMap::new(),
        }
    }

    fn recipient(&mut self, recipient: &archive::Recipient) {
        let whose = if recipient.own.is_some() {
            Whose::Person(Aci::from(self.me).into())
        } else if let Some(contact) = &recipient.contact {
            let id = |bytes: &Option<Vec<u8>>| Uuid::from_slice(bytes.as_deref()?).ok();
            let who: ServiceId = match (id(&contact.aci), id(&contact.pni)) {
                (Some(aci), _) => Aci::from(aci).into(),
                (None, Some(pni)) => Pni::from(pni).into(),
                (None, None) => return,
            };
            let nickname = contact.nickname.as_ref();
            let names = [
                nickname.map_or_else(String::new, |name| full(&name.given, &name.family)),
                full(&contact.book_given, &contact.book_family),
                full(
                    contact.given.as_deref().unwrap_or_default(),
                    contact.family.as_deref().unwrap_or_default(),
                ),
            ];
            if let Some(name) = names.into_iter().find(|name| !name.is_empty()) {
                self.titles
                    .insert(chat_id(&Thread::Contact(who)), name.clone());
                self.names.insert(who.raw_uuid(), name);
            }
            Whose::Person(who)
        } else if let Some(group) = &recipient.group {
            let Ok(key) = <[u8; 32]>::try_from(group.key.as_slice()) else {
                return;
            };
            let title = group.snapshot.as_ref().and_then(|all| all.title.as_ref());
            if let Some(title) = title.filter(|title| !title.text.is_empty()) {
                self.titles
                    .insert(chat_id(&Thread::Group(key)), title.text.clone());
            }
            Whose::Group(key)
        } else {
            return;
        };
        self.whose.insert(recipient.id, whose);
    }

    fn chat(&mut self, chat: &archive::Chat) {
        let thread = match self.whose.get(&chat.recipient) {
            Some(Whose::Person(who)) => Thread::Contact(*who),
            Some(Whose::Group(key)) => Thread::Group(*key),
            None => return,
        };
        let id = chat_id(&thread);
        let tally = Tally {
            title: self.titles.get(&id).cloned().unwrap_or_default(),
            timer: chat
                .timer
                .filter(|timer| *timer > 0)
                .map(|timer| (seconds(timer), chat.timer_version)),
            ..Tally::default()
        };
        self.threads.insert(chat.id, thread.clone());
        self.tallies.insert(id, (thread, tally));
    }

    fn person(&self, id: u64) -> Option<Uuid> {
        match self.whose.get(&id)? {
            Whose::Person(who) => Some(who.raw_uuid()),
            Whose::Group(_) => None,
        }
    }

    fn name(&self, who: Uuid) -> String {
        (self.known)(who)
            .or_else(|| self.names.get(&who).cloned())
            .unwrap_or_else(|| "someone".to_owned())
    }

    fn reactions(&self, reactions: &[archive::Reaction]) -> Vec<Reaction> {
        let mut reactions: Vec<_> = reactions.iter().collect();
        reactions.sort_by_key(|reaction| reaction.order);
        let made = reactions.into_iter().filter_map(|reaction| {
            let who = self.person(reaction.author)?;
            Some(Reaction {
                who: who.to_string(),
                emoji: reaction.emoji.clone(),
                mine: who == self.me,
            })
        });
        made.collect()
    }

    /// What an item is here: a message, some lines, or nothing.
    fn item(&mut self, item: &Item) -> Vec<Old> {
        let Some(thread) = self.threads.get(&item.chat).cloned() else {
            return Vec::new();
        };
        let made = match &item.update {
            Some(update) => self.lines(&thread, item, update),
            None => self.message(&thread, item).into_iter().collect(),
        };
        let Some(newest) = made.iter().map(|old| old.message.at).max() else {
            return made;
        };
        let Some((_, tally)) = self.tallies.get_mut(&chat_id(&thread)) else {
            return made;
        };
        tally.newest = tally.newest.max(newest);
        match (&item.incoming, &item.outgoing) {
            (Some(incoming), _) if !incoming.read => tally.unread |= newest > tally.read,
            (Some(_), _) | (None, Some(_)) => {
                tally.read = tally.read.max(newest);
                tally.unread = false;
            }
            (None, None) => {}
        }
        if let Some(outgoing) = &item.outgoing {
            let any = |is: fn(&archive::Status) -> bool| outgoing.status.iter().any(is);
            let read = any(|status| status.read.is_some() || status.viewed.is_some());
            if read {
                tally.read_out = tally.read_out.max(newest);
            }
            if read || any(|status| status.delivered.is_some()) {
                tally.delivered = tally.delivered.max(newest);
            }
        }
        if let (Some(pin), Some(old)) = (&item.pin, made.first()) {
            tally.pins.push((pin.at, old.message.id.clone()));
        }
        made
    }

    fn message(&self, thread: &Thread, item: &Item) -> Option<Old> {
        let author = match (&item.outgoing, &item.incoming) {
            (Some(_), _) => self.me,
            (None, Some(_)) => self.person(item.author)?,
            (None, None) => return None,
        };
        let sent = item.before.first().map_or(item.sent, |first| first.sent);
        let mut data = DataMessage {
            timestamp: Some(sent),
            expire_timer: item.timer.map(seconds),
            ..Default::default()
        };
        let reactions = self.fill(&mut data, item)?;
        let known = |who| self.name(who);
        let facts = convert::data_facts(self.me, author, sent, Some(thread.clone()), &data, &known);
        let Some(Fact::Message {
            message,
            mut files,
            card,
            ..
        }) = facts.into_iter().next()
        else {
            return None;
        };
        let mut message = *message;
        let hashes = hashes(item);
        for file in &mut files {
            let Some(AttachmentIdentifier::CdnKey(key)) = &file.pointer.attachment_identifier
            else {
                continue;
            };
            if let Some(hash) = hashes.get(key.as_str()) {
                if !file.sticker.is_object() {
                    file.sticker = json!({});
                }
                file.sticker["open"] = json!(hash);
            }
        }
        if item.to_story.is_some() {
            // Whose: an answer goes to the other one's story.
            let whose = match thread {
                Thread::Contact(who) if author == self.me => who.raw_uuid(),
                _ => self.me,
            };
            message.reply = Some(convert::to_story(0, whose));
        }
        if let (Some(poll), Some(ballot)) = (&item.poll, &mut message.poll) {
            ballot.votes = self.votes(poll);
            ballot.closed = poll.closed;
        }
        message.reactions = self.reactions(reactions);
        message.edited = !item.before.is_empty();
        let mut edits: Vec<u64> = item.before.iter().skip(1).map(|one| one.sent).collect();
        if message.edited {
            edits.push(item.sent);
        }
        Some(Old {
            message,
            files,
            card,
            edits,
            started: item.started.filter(|time| *time > 0).map(at),
        })
    }

    /// Puts what the item says into a message as one is sent; `None` for
    /// what is not shown (a deleted message). Answers its reactions.
    fn fill<'i>(&self, data: &mut DataMessage, item: &'i Item) -> Option<&'i [archive::Reaction]> {
        if let Some(message) = &item.standard {
            if let Some(text) = &message.text {
                data.body = Some(text.body.clone());
                data.body_ranges = ranges(text);
            }
            data.attachments = message.files.iter().filter_map(attached).collect();
            let gone = data.attachments.len() < message.files.len();
            if gone && data.attachments.is_empty() && data.body().is_empty() {
                data.body =
                    Some("A photo, video or file: it is on your phone only by now".to_owned());
            }
            if let Some(mut rest) = message.long.as_ref().and_then(|file| pointer(file, 0)) {
                // The text begins here and is whole in the file.
                rest.content_type = Some("text/plain".to_owned());
                rest.file_name = Some("The whole message.txt".to_owned());
                data.attachments.push(rest);
            }
            data.preview = message.cards.iter().map(card).collect();
            data.quote = message.quote.as_ref().map(|quote| self.quote(quote));
            return Some(&message.reactions);
        }
        if let Some(message) = &item.contact {
            data.contact = message.contact.iter().map(shared).collect();
            return Some(&message.reactions);
        }
        if let Some(message) = &item.sticker {
            let sticker = message.sticker.as_ref()?;
            data.sticker = Some(data_message::Sticker {
                pack_id: Some(sticker.pack.clone()),
                pack_key: Some(sticker.key.clone()),
                sticker_id: Some(sticker.id),
                emoji: sticker.emoji.clone(),
                // Without a file of its own it is taken from its pack.
                data: Some(
                    sticker
                        .file
                        .as_ref()
                        .and_then(|file| pointer(file, 0))
                        .unwrap_or_else(|| AttachmentPointer {
                            content_type: Some("image/webp".to_owned()),
                            ..Default::default()
                        }),
                ),
            });
            return Some(&message.reactions);
        }
        if let Some(message) = &item.once {
            data.is_view_once = Some(true);
            data.attachments = message.file.iter().filter_map(attached).collect();
            return Some(&message.reactions);
        }
        if let Some(message) = &item.to_story {
            let text = message
                .text
                .as_ref()
                .and_then(|answer| answer.text.as_ref());
            if let Some(text) = text {
                data.body = Some(text.body.clone());
                data.body_ranges = ranges(text);
            } else {
                data.body = message.emoji.clone();
            }
            return Some(&message.reactions);
        }
        if let Some(poll) = &item.poll {
            data.poll_create = Some(data_message::PollCreate {
                question: Some(poll.question.clone()),
                allow_multiple: Some(poll.multiple),
                options: poll.options.iter().map(|one| one.text.clone()).collect(),
            });
            return Some(&poll.reactions);
        }
        if item.payment.is_some() || item.gift.is_some() {
            data.gift_badge = Some(data_message::GiftBadge::default());
            return Some(&[]);
        }
        None
    }

    fn quote(&self, quote: &archive::Quote) -> data_message::Quote {
        let author = self.person(quote.author).unwrap_or_default();
        let text = quote.text.clone().unwrap_or_default();
        data_message::Quote {
            id: Some(quote.sent.unwrap_or(0)),
            author_aci: Some(author.to_string()),
            author_aci_binary: Some(author.as_bytes().to_vec()),
            body_ranges: ranges(&text),
            text: Some(text.body),
            attachments: quote
                .files
                .iter()
                .map(|_| QuotedAttachment::default())
                .collect(),
            ..Default::default()
        }
    }

    fn votes(&self, poll: &archive::Poll) -> Vec<Vote> {
        let mut votes: Vec<Vote> = Vec::new();
        for (place, option) in poll.options.iter().enumerate() {
            for voted in &option.votes {
                let Some(who) = self.person(voted.who) else {
                    continue;
                };
                let who = who.to_string();
                match votes.iter_mut().find(|vote| vote.who == who) {
                    Some(vote) => {
                        vote.options.push(place);
                        vote.round = vote.round.max(voted.round);
                    }
                    None => votes.push(Vote {
                        who,
                        round: voted.round.max(1),
                        options: vec![place],
                    }),
                }
            }
        }
        votes
    }

    fn lines(&self, thread: &Thread, item: &Item, update: &archive::Update) -> Vec<Old> {
        let mut events: Vec<(Uuid, ServiceEvent)> = Vec::new();
        if let Some(call) = &update.call {
            let outgoing = call.direction == 2;
            let how = match (call.state, outgoing) {
                (2, false) => calls::How::Declined,
                (2, true) | (3 | 4, _) => calls::How::Missed,
                _ => calls::How::Taken,
            };
            let who = match thread {
                Thread::Contact(who) if !outgoing => who.raw_uuid(),
                _ => self.me,
            };
            events.push((who, calls::event(how, call.kind == 2)));
        }
        let timer = |set: &archive::TimerSet| ServiceEvent::Timer {
            seconds: i32::try_from(seconds(set.after)).unwrap_or(i32::MAX),
        };
        if let Some(set) = &update.timer {
            let who = self.person(item.author).unwrap_or_default();
            events.push((who, timer(set)));
        }
        let person = |bytes: &[u8]| Sender {
            id: uuid(bytes).to_string(),
            name: String::new(),
        };
        for update in update.group.iter().flat_map(|group| &group.updates) {
            if let Some(by) = &update.made {
                let title = String::new();
                events.push((uuid(&by.who), ServiceEvent::Created { title }));
            }
            if let Some(change) = &update.renamed {
                let title = change.name.clone();
                events.push((uuid(&change.who), ServiceEvent::Renamed { title }));
            }
            if let Some(change) = &update.picture {
                let event = if change.removed {
                    ServiceEvent::PhotoRemoved
                } else {
                    ServiceEvent::PhotoChanged
                };
                events.push((uuid(&change.who), event));
            }
            if let Some(by) = &update.left {
                events.push((uuid(&by.who), ServiceEvent::Left));
            }
            if let Some(moved) = &update.removed {
                let who = vec![person(&moved.whom)];
                events.push((uuid(&moved.who), ServiceEvent::Removed { who }));
            }
            for by in update.joined.iter().chain(&update.joined_by_link) {
                events.push((uuid(&by.who), ServiceEvent::Joined));
            }
            if let Some(moved) = &update.added {
                let who = vec![person(&moved.whom)];
                events.push((uuid(&moved.who), ServiceEvent::Added { who }));
            }
            if let Some(set) = &update.timer {
                events.push((uuid(&set.who), timer(set)));
            }
        }
        let chat = chat_id(thread);
        let rows = events
            .into_iter()
            .enumerate()
            .map(|(index, (who, event))| Old {
                message: lines::row(&chat, item.sent, who, index, event, who == self.me),
                ..Old::default()
            });
        rows.collect()
    }
}

fn card(card: &archive::Card) -> Preview {
    // Its picture is only fetched by the hash of the locked file.
    let picture = card.picture.as_ref().and_then(|file| pointer(file, 0));
    Preview {
        url: Some(card.url.clone()),
        title: card.title.clone(),
        description: card.description.clone(),
        image: picture.filter(|picture| picture.digest.is_some()),
        ..Default::default()
    }
}

/// Keeps messages of the archive. One that is here already stays as it is.
fn keep(hub: &Hub, olds: Vec<Old>) -> Result<()> {
    let mut fresh = Vec::with_capacity(olds.len());
    for old in olds {
        let message = &old.message;
        if hub.find_message(&message.chat, &message.id)?.is_none() {
            fresh.push(old);
        }
    }
    let mut timed = Vec::new();
    let mut edits = Vec::new();
    hub.batch(|batch| {
        for old in fresh {
            let mut message = old.message;
            if let Some(preview) = &old.card {
                message.link = convert::card(batch, preview, &message.text)?;
            }
            for time in old.edits {
                edits.push((message.clone(), time));
            }
            for row in with_files(batch, message, &old.files)? {
                if !row.extra.is_null() {
                    timed.push((row.clone(), old.started));
                }
                batch.message(row, None, false)?;
            }
        }
        Ok(())
    })?;
    for (message, started) in timed {
        timer::want_file(hub, &message, false)?;
        if let Some(started) = started {
            timer::start(hub, &message, started)?;
        }
    }
    for (message, time) in edits {
        let author = message.sender.parse().unwrap_or_default();
        convert::note_edit(hub, &message, time, author)?;
    }
    Ok(())
}

/// Where each chat stands, once its messages are here.
fn settle(hub: &Hub, id: &str, tally: Tally) -> Result<()> {
    if tally.newest == 0 {
        return Ok(());
    }
    hub.chat(id, |chat| {
        if matches!(chat.title.as_str(), "" | "Group" | "Signal user") && !tally.title.is_empty() {
            chat.title = tally.title;
        }
        chat.quiet = false;
        chat.date = chat.date.max(tally.newest);
        let read = if tally.unread {
            tally.read
        } else {
            tally.newest
        };
        chat.read_in = chat.read_in.max(read);
        chat.read_out = chat.read_out.max(tally.read_out);
        chat.delivered = chat.delivered.max(tally.delivered);
        if let Some((timer, _)) = tally.timer.filter(|_| chat.timer == 0) {
            chat.timer = i32::try_from(timer).unwrap_or(i32::MAX);
        }
    })?;
    let mut pins = tally.pins;
    pins.sort_unstable();
    for (_, message) in pins {
        hub.set_pinned(id, &message, true)?;
    }
    Ok(())
}

/// Reads to the end, telling after each piece how much there is.
async fn read_on(
    from: &mut (impl futures::AsyncRead + Unpin),
    mut far: impl FnMut(usize),
) -> std::io::Result<Vec<u8>> {
    let mut all = Vec::new();
    let mut piece = vec![0; 64 * 1024];
    loop {
        let more = from.read(&mut piece).await?;
        if more == 0 {
            return Ok(all);
        }
        all.extend_from_slice(&piece[..more]);
        far(all.len());
    }
}

impl Worker {
    /// Waits for the older messages the phone said it would pass on, and
    /// keeps them. Never ends: it is one of the things a connected account
    /// does.
    pub(crate) async fn older(&self) -> std::convert::Infallible {
        match files::read_json::<Offer>(&self.dir, KEPT) {
            Ok(None) => {}
            Ok(Some(offer)) => {
                match self.bring(&offer).await {
                    Ok(count) => tracing::info!("{count} older messages came from the phone"),
                    Err(error) => tracing::warn!("no older messages: {error}"),
                }
                self.forget_offer();
            }
            Err(error) => {
                tracing::warn!("{error}");
                self.forget_offer();
            }
        }
        std::future::pending().await
    }

    fn forget_offer(&self) {
        if let Err(error) = std::fs::remove_file(self.dir.join(KEPT)) {
            tracing::warn!("the key of the older messages was not erased: {error}");
        }
    }

    async fn bring(&self, offer: &Offer) -> Result<usize> {
        let unreadable = || Error::new("what the phone passed on cannot be read");
        let key = BASE64.decode(&offer.key).ok();
        let key: [u8; 32] = key
            .and_then(|key| key.try_into().ok())
            .ok_or_else(unreadable)?;
        let place = loop {
            if now() - offer.since > PATIENCE {
                return Err(Error::new("the phone passed nothing on"));
            }
            match self.ask_for_archive().await {
                Ok(Some(Told::Here(place))) => break place,
                Ok(Some(Told::Never)) => return Ok(0),
                Ok(None) => {}
                Err(error) => {
                    tracing::info!("the older messages are asked for again: {error}");
                    tokio::time::sleep(AGAIN).await;
                }
            }
        };
        let mut tries = 0;
        let sealed = loop {
            match self.fetch(&place, None).await {
                Ok(sealed) => break sealed,
                Err(error) if tries + 1 == TRIES => return Err(error),
                Err(_) => tries += 1,
            }
            tokio::time::sleep(AGAIN).await;
        };
        let me = Aci::from(self.me);
        let packed = tokio::task::spawn_blocking(move || archive::open(key, me, sealed))
            .await
            .map_err(|_| unreadable())?
            .ok_or_else(unreadable)?;
        self.import(&packed).await
    }

    /// `None`: not there yet.
    async fn ask_for_archive(&self) -> Result<Option<Told>> {
        let failed = |error: &dyn std::fmt::Display| Error::new(error.to_string());
        let service = self.service().await?;
        let path = format!("/v1/devices/transfer_archive?timeout={WAIT}");
        let asked = service
            .request(
                http::Method::GET,
                Endpoint::service(path),
                HttpAuthOverride::NoOverride,
            )
            .map_err(|error| failed(&error))?;
        let answer = asked.send().await.map_err(|error| failed(&error))?;
        let answer = answer.error_for_status().map_err(|error| failed(&error))?;
        if answer.status().as_u16() == 204 {
            return Ok(None);
        }
        let bytes = answer.bytes().await.map_err(|error| failed(&error))?;
        told(&bytes)
            .map(Some)
            .ok_or_else(|| Error::new("Signal's answer cannot be read"))
    }

    /// A locked file from Signal's server.
    async fn fetch(&self, pointer: &AttachmentPointer, far: Option<&Far>) -> Result<Vec<u8>> {
        let mut service = self.service().await?;
        let mut file = Box::pin(service.get_attachment(pointer))
            .await
            .map_err(|error| Error::new(format!("Signal: {error}")))?;
        let total = i64::from(pointer.size());
        read_on(&mut file.stream, |done| {
            if let Some(far) = far.filter(|_| total > 0) {
                far(i64::try_from(done).unwrap_or(total).min(total), total);
            }
        })
        .await
        .map_err(|error| Error::new(format!("Signal: {error}")))
    }

    /// A message's file, as presage fetches it but told on the way.
    pub(crate) async fn new_file(
        &self,
        pointer: &AttachmentPointer,
        far: Option<&Far>,
    ) -> Result<Vec<u8>> {
        let broken = || Error::new("The file did not arrive whole");
        let key: [u8; 64] = pointer.key().try_into().map_err(|_| broken())?;
        let digest = pointer.digest.clone().ok_or_else(broken)?;
        let mut file = self.fetch(pointer, far).await?;
        let size = pointer.size.and_then(|size| usize::try_from(size).ok());
        tokio::task::spawn_blocking(move || {
            if Sha256::digest(&file)[..] != digest[..] {
                return None;
            }
            decrypt_in_place(key, &mut file).ok()?;
            // Without what it was filled up with.
            file.truncate(size.unwrap_or(usize::MAX));
            Some(file)
        })
        .await
        .ok()
        .flatten()
        .ok_or_else(broken)
    }

    /// A file of an older message, known by the hash of the open file.
    pub(crate) async fn older_file(
        &self,
        pointer: &AttachmentPointer,
        hash: &str,
        far: Option<&Far>,
    ) -> Result<Vec<u8>> {
        let broken = || Error::new("The file did not arrive whole");
        let key: [u8; 64] = pointer.key().try_into().map_err(|_| broken())?;
        let mut file = self.fetch(pointer, far).await?;
        let size = usize::try_from(pointer.size()).unwrap_or(usize::MAX);
        let hash = hash.to_owned();
        tokio::task::spawn_blocking(move || {
            decrypt_in_place(key, &mut file).ok()?;
            file.truncate(size);
            (hex(&Sha256::digest(&file)) == hash).then_some(file)
        })
        .await
        .ok()
        .flatten()
        .ok_or_else(broken)
    }

    async fn import(&self, packed: &[u8]) -> Result<usize> {
        let broken = |error: std::io::Error| Error::new(format!("the archive is broken: {error}"));
        let known = |who: Uuid| self.hub.known_as(&who.to_string());
        let mut reading = Reading::new(self.me, &known);
        let mut waiting = Vec::new();
        let mut count = 0;
        // What was read before a broken frame is kept.
        let mut end = Ok(());
        for frame in Frames::of(packed).map_err(broken)? {
            let frame = match frame {
                Ok(frame) => frame,
                Err(error) => {
                    end = Err(broken(error));
                    break;
                }
            };
            if let Some(recipient) = &frame.recipient {
                reading.recipient(recipient);
            }
            if let Some(chat) = &frame.chat {
                reading.chat(chat);
            }
            if let Some(item) = &frame.item {
                waiting.extend(reading.item(item));
            }
            if waiting.len() >= TOGETHER {
                count += waiting.len();
                self.keep_old(&reading, std::mem::take(&mut waiting))?;
                // New messages are not held up.
                tokio::task::yield_now().await;
            }
        }
        count += waiting.len();
        self.keep_old(&reading, waiting)?;
        let Reading { tallies, names, .. } = reading;
        for (who, name) in names {
            if self.hub.known_as(&who.to_string()).is_none() {
                self.hub.person(&who.to_string(), &name)?;
            }
        }
        for (id, (thread, tally)) in tallies {
            if let (Some((timer, version)), Thread::Contact(_)) = (tally.timer, &thread) {
                let mut store = self.store.clone();
                if let Err(error) = store.update_expire_timer(&thread, timer, version).await {
                    tracing::info!("a chat's timer was not kept: {error}");
                }
            }
            settle(&self.hub, &id, tally)?;
        }
        end.map(|()| count)
    }

    fn keep_old(&self, reading: &Reading<'_>, olds: Vec<Old>) -> Result<()> {
        for (id, (thread, _)) in &reading.tallies {
            if olds.iter().any(|old| old.message.chat == *id) {
                self.open_chat(thread)?;
            }
        }
        keep(&self.hub, olds)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::archive::{Frame, Nothing};
    use crate::convert::message_id;
    use crm_chat_core::MediaKind;

    #[tokio::test]
    async fn a_file_is_read_whole_and_told_on_the_way() {
        let file: Vec<u8> = (0..150_000u32).map(|n| n.to_le_bytes()[0]).collect();
        let mut told = Vec::new();
        let read = read_on(&mut file.as_slice(), |done| told.push(done)).await;
        assert_eq!(read.expect("read"), file);
        assert_eq!(told, [65_536, 131_072, 150_000]);
    }

    const ME: Uuid = Uuid::from_u128(1);
    const ANN: Uuid = Uuid::from_u128(2);

    fn recipients() -> Vec<archive::Recipient> {
        vec![
            archive::Recipient {
                id: 1,
                own: Some(Nothing {}),
                ..Default::default()
            },
            archive::Recipient {
                id: 2,
                contact: Some(archive::Contact {
                    aci: Some(ANN.as_bytes().to_vec()),
                    given: Some("Ann".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            archive::Recipient {
                id: 3,
                group: Some(archive::Group {
                    key: vec![7; 32],
                    snapshot: Some(archive::Snapshot {
                        title: Some(archive::Title {
                            text: "Walks".into(),
                        }),
                    }),
                }),
                ..Default::default()
            },
        ]
    }

    fn text(sent: u64, body: &str) -> Item {
        Item {
            chat: 1,
            author: 2,
            sent,
            incoming: Some(archive::Incoming { read: true }),
            standard: Some(archive::Standard {
                text: Some(archive::Text {
                    body: body.into(),
                    ranges: Vec::new(),
                }),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    fn mine(sent: u64, body: &str, status: archive::Status) -> Item {
        Item {
            author: 1,
            incoming: None,
            outgoing: Some(archive::Outgoing {
                status: vec![status],
            }),
            ..text(sent, body)
        }
    }

    fn unknown(_: Uuid) -> Option<String> {
        None
    }

    fn reading() -> Reading<'static> {
        let mut reading = Reading::new(ME, &unknown);
        for recipient in recipients() {
            reading.recipient(&recipient);
        }
        for (id, recipient) in [(1, 2), (2, 3)] {
            reading.chat(&archive::Chat {
                id,
                recipient,
                ..Default::default()
            });
        }
        reading
    }

    fn one(item: &Item) -> Old {
        let mut made = reading().item(item);
        assert_eq!(made.len(), 1, "{made:?}");
        made.remove(0)
    }

    #[test]
    fn a_message_is_as_if_it_had_come() {
        let mut item = text(30, "Hi \u{fffc}, look");
        let standard = item.standard.as_mut().expect("a text");
        standard.text.as_mut().expect("a text").ranges = vec![
            archive::Range {
                start: 3,
                length: 1,
                mention: Some(ANN.as_bytes().to_vec()),
                style: None,
            },
            archive::Range {
                start: 0,
                length: 2,
                mention: None,
                style: Some(1),
            },
        ];
        standard.quote = Some(archive::Quote {
            sent: Some(20),
            author: 1,
            text: Some(archive::Text {
                body: "See?".into(),
                ranges: Vec::new(),
            }),
            files: Vec::new(),
        });
        standard.reactions = vec![archive::Reaction {
            emoji: "👍".into(),
            author: 1,
            order: 1,
        }];
        let old = one(&item);
        assert_eq!(old.message.id, message_id(30, ANN));
        assert_eq!(old.message.text, "Hi @Ann, look");
        assert_eq!(old.message.entities.len(), 2);
        assert!(!old.message.outgoing);
        let reply = old.message.reply.expect("a reply");
        assert_eq!(reply.id, message_id(20, ME));
        assert_eq!(reply.text, "See?");
        assert!(old.message.reactions[0].mine);
    }

    #[test]
    fn an_edited_message_keeps_its_first_time() {
        let mut item = text(50, "Now");
        item.before = [30, 40].map(|sent| archive::Before { sent }).to_vec();
        let old = one(&item);
        assert_eq!(old.message.id, message_id(30, ANN));
        assert!(old.message.edited);
        assert_eq!(old.edits, [40, 50]);
    }

    #[test]
    fn files_are_named_or_said_to_be_gone() {
        let file = |cdn_key: Option<&str>| archive::Attachment {
            file: Some(archive::File {
                mime: Some("image/jpeg".into()),
                place: Some(archive::Location {
                    key: vec![1; 64],
                    size: 9,
                    cdn_key: cdn_key.map(str::to_owned),
                    cdn: Some(3),
                    open: Some(vec![0xab; 32]),
                    locked: None,
                }),
                ..Default::default()
            }),
            flag: 0,
        };
        let mut item = text(30, "");
        item.standard.as_mut().expect("a text").files = vec![file(Some("abc")), file(None)];
        let old = one(&item);
        assert_eq!(old.files.len(), 1);
        assert_eq!(old.files[0].kind, MediaKind::Photo);
        assert_eq!(old.files[0].sticker["open"], "ab".repeat(32));
        item.standard.as_mut().expect("a text").files = vec![file(None)];
        let old = one(&item);
        assert!(old.files.is_empty());
        assert!(old.message.text.contains("on your phone only"));
    }

    #[test]
    fn a_poll_has_its_votes() {
        let voted = |who, round| archive::Voted { who, round };
        let item = Item {
            standard: None,
            poll: Some(archive::Poll {
                question: "Tea?".into(),
                multiple: true,
                options: vec![
                    archive::Choice {
                        text: "Yes".into(),
                        votes: vec![voted(1, 2), voted(2, 1)],
                    },
                    archive::Choice {
                        text: "Later".into(),
                        votes: vec![voted(1, 2)],
                    },
                ],
                closed: true,
                reactions: Vec::new(),
            }),
            ..text(30, "")
        };
        let old = one(&item);
        assert_eq!(old.message.text, "Tea?");
        let ballot = old.message.poll.expect("a poll");
        assert!(ballot.closed);
        assert_eq!(ballot.votes.len(), 2);
        assert_eq!(ballot.votes[0].options, [0, 1]);
        assert_eq!(ballot.votes[0].round, 2);
    }

    #[test]
    fn what_happened_is_told_in_lines() {
        let item = Item {
            chat: 2,
            author: 2,
            sent: 30,
            update: Some(archive::Update {
                group: Some(archive::GroupUpdates {
                    updates: vec![archive::GroupUpdate {
                        renamed: Some(archive::Renamed {
                            who: ANN.as_bytes().to_vec(),
                            name: "Hikes".into(),
                        }),
                        added: Some(archive::Moved {
                            who: ANN.as_bytes().to_vec(),
                            whom: ME.as_bytes().to_vec(),
                        }),
                        ..Default::default()
                    }],
                }),
                ..Default::default()
            }),
            ..Default::default()
        };
        let made = reading().item(&item);
        assert_eq!(made.len(), 2);
        assert_ne!(made[0].message.id, made[1].message.id);
        assert!(matches!(
            &made[0].message.service,
            Some(ServiceEvent::Renamed { title }) if title == "Hikes"
        ));
        let call = Item {
            update: Some(archive::Update {
                call: Some(archive::Call {
                    kind: 2,
                    direction: 1,
                    state: 3,
                }),
                ..Default::default()
            }),
            ..text(40, "")
        };
        assert!(matches!(
            one(&call).message.service,
            Some(ServiceEvent::Call {
                missed: true,
                video: true,
                ..
            })
        ));
    }

    #[test]
    fn a_deleted_message_is_nothing() {
        let item = Item {
            standard: None,
            ..text(30, "")
        };
        assert!(reading().item(&item).is_empty());
    }

    #[test]
    fn signals_answers_are_told_apart() {
        let here = told(br#"{"cdn":3,"key":"abc"}"#).expect("read");
        let Told::Here(place) = here else {
            panic!("{here:?}");
        };
        assert_eq!(place.cdn_number(), 3);
        let no = told(br#"{"error":"CONTINUE_WITHOUT_UPLOAD"}"#);
        assert_eq!(no, Some(Told::Never));
        assert_eq!(told(b"{}"), None);
    }

    #[test]
    fn the_code_says_that_older_messages_are_taken() {
        let link = url::Url::parse("sgnl://linkdevice?uuid=a&pub_key=b%2B").expect("a link");
        assert_eq!(
            asking(link).as_str(),
            "sgnl://linkdevice?uuid=a&pub_key=b%2B&capabilities=backup5"
        );
    }

    #[test]
    fn an_archive_is_kept_once_and_leaves_the_chat_as_on_the_phone() {
        let name = format!("signal-history-{}", rand::random::<u64>());
        let dir = std::env::temp_dir().join(name);
        let hub = Hub::for_test("signal", &dir, &ME.to_string()).expect("a hub");
        let read = archive::Status {
            read: Some(Nothing {}),
            ..Default::default()
        };
        let mut pinned = text(10, "First");
        pinned.pin = Some(archive::Pin { at: 99 });
        let mut late = text(30, "Unread");
        late.incoming = Some(archive::Incoming { read: false });
        let items = [pinned, mine(20, "Yes", read), late];
        let mut frames: Vec<Frame> = Vec::new();
        for recipient in recipients() {
            frames.push(Frame {
                recipient: Some(recipient),
                ..Default::default()
            });
        }
        frames.push(Frame {
            chat: Some(archive::Chat {
                id: 1,
                recipient: 2,
                ..Default::default()
            }),
            ..Default::default()
        });
        frames.extend(items.map(|item| Frame {
            item: Some(item),
            ..Default::default()
        }));
        let packed = archive::tests::packed(&frames);
        for _ in 0..2 {
            let mut reading = Reading::new(ME, &unknown);
            let mut olds = Vec::new();
            for frame in Frames::of(&packed).expect("begun") {
                let frame = frame.expect("a frame");
                frame
                    .recipient
                    .iter()
                    .for_each(|one| reading.recipient(one));
                frame.chat.iter().for_each(|one| reading.chat(one));
                olds.extend(frame.item.iter().flat_map(|one| reading.item(one)));
            }
            keep(&hub, olds).expect("kept");
            for (id, (_, tally)) in reading.tallies {
                settle(&hub, &id, tally).expect("settled");
            }
        }
        let chat = hub.find_chat(&ANN.to_string()).expect("read");
        let chat = chat.expect("a chat");
        assert_eq!(chat.title, "Ann");
        assert_eq!((chat.date, chat.read_in, chat.read_out), (30, 20, 20));
        assert_eq!(chat.pins, [message_id(10, ANN)]);
        assert_eq!(hub.newest(&chat.id, 9).expect("read").len(), 3);
        drop(hub);
        let _ = std::fs::remove_dir_all(dir);
    }
}
