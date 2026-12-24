//! Signal's messages to the kit's, and back.
//!
//! A message has no id on Signal: it is known by when its author sent it, so
//! its id here is `<milliseconds>-<author's uuid>`. A person's chat is named
//! by their service id; a group's by a hash of its master key, which itself
//! is a secret and stays in the chat's `extra`.

use base64::Engine;
use crm_chat_account_kit::model::{Media, Message, Reply};
use crm_chat_account_kit::{files, Batch, Hub};
use crm_chat_core::{Entity, EntityKind, LinkPreview, MediaKind, ServiceEvent};
use crm_chat_network::Result;
use presage::libsignal_service::content::{AttachmentPointerFlags, Content, ContentBody};
use presage::libsignal_service::prelude::{AttachmentIdentifier, ProtobufMessage, Uuid};
use presage::libsignal_service::proto::{
    addressable_message, body_range, data_message, receipt_message, sync_message, typing_message,
    AddressableMessage, AttachmentPointer, BodyRange, DataMessage, EditMessage, Preview,
    SyncMessage,
};
use presage::libsignal_service::protocol::ServiceId;
use presage::store::Thread;
use serde_json::json;
use sha2::Digest;

use crate::asks::{self, Answered};
use crate::calls::{self, Call};
use crate::contacts;
use crate::erase::{self, Erased};
use crate::lines;
use crate::pins::{self, Pinning};
use crate::polls::{self, Polling};
use crate::stickers;
use crate::stories;

pub const BASE64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn chat_id(thread: &Thread) -> String {
    match thread {
        Thread::Contact(id) => id.service_id_string(),
        Thread::Group(key) => format!("group-{}", hex(&sha2::Sha256::digest(key)[..16])),
    }
}

/// What a chat keeps to be written to.
pub fn chat_extra(thread: &Thread) -> serde_json::Value {
    match thread {
        Thread::Contact(_) => serde_json::Value::Null,
        Thread::Group(key) => json!({ "group": BASE64.encode(key) }),
    }
}

/// The thread a kept chat stands for.
pub fn thread_of(id: &str, extra: &serde_json::Value) -> Option<Thread> {
    match extra.get("group").and_then(|key| key.as_str()) {
        Some(key) => BASE64.decode(key).ok()?.try_into().ok().map(Thread::Group),
        None => ServiceId::parse_from_service_id_string(id).map(Thread::Contact),
    }
}

pub fn message_id(time: u64, author: Uuid) -> String {
    format!("{time}-{author}")
}

/// When and by whom a message was sent.
pub fn parse_id(id: &str) -> Option<(u64, Uuid)> {
    let (time, author) = id.split_once('-')?;
    Some((time.parse().ok()?, author.parse().ok()?))
}

/// What one piece of content says happened.
#[derive(Debug, Clone, PartialEq)]
pub enum Fact {
    Message {
        thread: Thread,
        message: Box<Message>,
        files: Vec<Attached>,
        card: Option<Preview>,
    },
    /// `target` is the message, or an earlier edit of it.
    Edited {
        author: Uuid,
        target: u64,
        time: u64,
        text: String,
        entities: Vec<Entity>,
        card: Option<Preview>,
    },
    /// Everyone's copy of the author's message goes.
    Deleted {
        author: Uuid,
        target: u64,
    },
    /// An admin deleted somebody's message for everyone in the group.
    TakenOut {
        thread: Thread,
        admin: Uuid,
        author: Uuid,
        target: u64,
    },
    Reacted {
        who: Uuid,
        author: Uuid,
        target: u64,
        emoji: Option<String>,
    },
    Pinned(Pinning),
    Polled(Polling),
    /// Another device of this account deleted a chat.
    ChatErased(Erased),
    /// Another device let someone in, turned them down or blocked them.
    Answered(Answered),
    /// `who` did this in the chat.
    Told {
        thread: Thread,
        who: Uuid,
        time: u64,
        events: Vec<ServiceEvent>,
    },
    /// `who` made the group.
    Made {
        thread: Thread,
        who: Uuid,
        time: u64,
    },
    /// `who` says the group has a new version, not what is new in it.
    Regrouped {
        thread: Thread,
        who: Uuid,
        time: u64,
        version: u32,
    },
    Call(Call),
    /// Someone is in the group's call `era`.
    GroupCall {
        thread: Thread,
        who: Uuid,
        time: u64,
        era: String,
    },
    /// This account's messages of these times reached someone, or were read.
    Received {
        times: Vec<u64>,
        read: bool,
    },
    /// Another device of this account read these.
    ReadHere(Vec<(Uuid, u64)>),
    Typing {
        place: Place,
        who: Uuid,
        on: bool,
    },
    /// Names or groups changed: look at the store again.
    People,
    /// What the account's devices share changed.
    Shared,
}

/// Where someone types: a group is named by its public id there.
#[derive(Debug, Clone, PartialEq)]
pub enum Place {
    Chat(Thread),
    Group(Vec<u8>),
}

/// A file in a message.
#[derive(Debug, Clone, PartialEq)]
pub struct Attached {
    pub pointer: AttachmentPointer,
    pub kind: MediaKind,
    /// Which sticker it is ([`stickers::source`]); null when it is none, or
    /// of no pack.
    pub sticker: serde_json::Value,
}

fn millis(value: Option<u64>) -> u64 {
    value.unwrap_or_default()
}

fn at(time: u64) -> i64 {
    i64::try_from(time).unwrap_or(i64::MAX)
}

/// What `content` says, for the account `me`. `name` is a person's name, for
/// mentions.
pub fn read(me: Uuid, content: &Content, name: &dyn Fn(Uuid) -> String) -> Vec<Fact> {
    let sender = content.metadata.sender.raw_uuid();
    let time = u64::try_from(content.metadata.client_timestamp.timestamp_millis()).unwrap_or(0);
    let thread = Thread::try_from(content).ok();
    match &content.body {
        ContentBody::DataMessage(data) => {
            let time = data.timestamp.unwrap_or(time);
            data_facts(me, sender, time, thread, data, name)
        }
        ContentBody::EditMessage(edit) => edit_facts(sender, time, edit, name),
        ContentBody::ReceiptMessage(receipt) => match receipt.r#type() {
            receipt_message::Type::Delivery => vec![Fact::Received {
                times: receipt.timestamp.clone(),
                read: false,
            }],
            receipt_message::Type::Read | receipt_message::Type::Viewed => vec![Fact::Received {
                times: receipt.timestamp.clone(),
                read: true,
            }],
        },
        ContentBody::TypingMessage(typing) => {
            vec![Fact::Typing {
                place: match &typing.group_id {
                    None => Place::Chat(Thread::Contact(content.metadata.sender)),
                    Some(group) => Place::Group(group.clone()),
                },
                who: sender,
                on: typing.action() == typing_message::Action::Started,
            }]
        }
        ContentBody::CallMessage(call) if sender != me => {
            let call = calls::read(sender, time, call);
            call.map(Fact::Call).into_iter().collect()
        }
        // Only another device of this account sends these.
        ContentBody::SynchronizeMessage(sync) if sender == me => sync_facts(me, thread, sync, name),
        _ => Vec::new(),
    }
}

fn sync_facts(
    me: Uuid,
    thread: Option<Thread>,
    sync: &SyncMessage,
    name: &dyn Fn(Uuid) -> String,
) -> Vec<Fact> {
    use sync_message::Content as Sync;
    if !sync.read.is_empty() {
        return vec![Fact::ReadHere(
            sync.read
                .iter()
                .filter_map(|read| Some((Uuid::from(read.parse_sender_aci()?), read.timestamp?)))
                .collect(),
        )];
    }
    match &sync.content {
        Some(Sync::Sent(sent)) => {
            let time = millis(sent.timestamp);
            if let Some(data) = &sent.message {
                return data_facts(me, me, time, thread, data, name);
            }
            if let Some(edit) = &sent.edit_message {
                return edit_facts(me, time, edit, name);
            }
            Vec::new()
        }
        Some(Sync::DeleteForMe(delete)) => delete
            .message_deletes
            .iter()
            .flat_map(|deletes| &deletes.messages)
            .filter_map(|message| {
                Some(Fact::Deleted {
                    author: addressed(message)?,
                    target: message.sent_timestamp?,
                })
            })
            .chain(erase::read(delete).into_iter().map(Fact::ChatErased))
            .collect(),
        Some(Sync::CallEvent(event)) => {
            let call = calls::read_sync(event);
            call.map(Fact::Call).into_iter().collect()
        }
        Some(Sync::MessageRequestResponse(answer)) => {
            let answer = asks::read(answer);
            answer.map(Fact::Answered).into_iter().collect()
        }
        Some(Sync::Contacts(_)) => vec![Fact::People],
        Some(Sync::FetchLatest(_) | Sync::Keys(_)) => vec![Fact::Shared],
        _ => Vec::new(),
    }
}

/// The author an addressable message names.
pub fn addressed(message: &AddressableMessage) -> Option<Uuid> {
    use addressable_message::Author;
    let id = match message.author.as_ref()? {
        Author::AuthorServiceId(id) => ServiceId::parse_from_service_id_string(id)?,
        Author::AuthorServiceIdBinary(id) => ServiceId::parse_from_service_id_binary(id)?,
        Author::AuthorE164(_) => return None,
    };
    Some(id.raw_uuid())
}

fn edit_facts(
    author: Uuid,
    time: u64,
    edit: &EditMessage,
    name: &dyn Fn(Uuid) -> String,
) -> Vec<Fact> {
    let (Some(target), Some(data)) = (edit.target_sent_timestamp, &edit.data_message) else {
        return Vec::new();
    };
    let (text, entities) = styled(data.body(), &data.body_ranges, name);
    vec![Fact::Edited {
        author,
        target,
        time: data.timestamp.unwrap_or(time),
        text,
        entities,
        card: data.preview.first().cloned(),
    }]
}

/// What a message that `author` sent to `thread` says.
pub fn data_facts(
    me: Uuid,
    author: Uuid,
    time: u64,
    thread: Option<Thread>,
    data: &DataMessage,
    name: &dyn Fn(Uuid) -> String,
) -> Vec<Fact> {
    let Some(thread) = thread else {
        return Vec::new();
    };
    // An answer to a group's story is not part of the group's chat.
    if data.has_story_context() && matches!(thread, Thread::Group(_)) {
        return Vec::new();
    }
    if let Some((who, events)) = lines::read(author, data, name) {
        return vec![Fact::Told {
            thread,
            who,
            time,
            events,
        }];
    }
    match lines::only_group(data) {
        Some(0) => {
            return vec![Fact::Made {
                thread,
                who: author,
                time,
            }];
        }
        Some(version) => {
            return vec![Fact::Regrouped {
                thread,
                who: author,
                time,
                version,
            }]
        }
        None => {}
    }
    if let Some(era) = data
        .group_call_update
        .as_ref()
        .and_then(|call| call.era_id.clone())
    {
        return vec![Fact::GroupCall {
            thread,
            who: author,
            time,
            era,
        }];
    }
    if let Some(delete) = &data.delete {
        return vec![Fact::Deleted {
            author,
            target: millis(delete.target_sent_timestamp),
        }];
    }
    if let Some(delete) = &data.admin_delete {
        let written = delete.target_author_aci_binary.as_deref();
        let Some(written) = written.and_then(|id| Uuid::from_slice(id).ok()) else {
            return Vec::new();
        };
        return vec![Fact::TakenOut {
            thread,
            admin: author,
            author: written,
            target: millis(delete.target_sent_timestamp),
        }];
    }
    // One to a story is a message of its own, further down.
    let reaction = data.reaction.as_ref();
    if let Some(reaction) = reaction.filter(|_| !data.has_story_context()) {
        let Some(target_author) = reaction.parse_target_author_aci() else {
            return Vec::new();
        };
        return vec![Fact::Reacted {
            who: author,
            author: target_author.into(),
            target: millis(reaction.target_sent_timestamp),
            emoji: (!reaction.remove()).then(|| reaction.emoji().to_owned()),
        }];
    }
    if data.pin_message.is_some() || data.unpin_message.is_some() {
        let pinning = pins::read(&thread, author, time, data);
        return pinning.map(Fact::Pinned).into_iter().collect();
    }
    if let Some(polling) = polls::read(&thread, author, time, data) {
        return vec![Fact::Polled(polling)];
    }
    let (mut text, entities) = styled(data.body(), &data.body_ranges, name);
    let mut files: Vec<Attached> = Vec::new();
    files.extend(
        data.attachments
            .iter()
            // A long text's rest, which presage has put in the text.
            .filter(|pointer| !pointer.content_type().starts_with("text/x-signal-plain"))
            .map(|pointer| Attached {
                kind: kind(pointer),
                pointer: pointer.clone(),
                sticker: serde_json::Value::Null,
            }),
    );
    let sticker = data.sticker.as_ref();
    if let Some((sticker, pointer)) = sticker.and_then(|s| Some((s, s.data.as_ref()?))) {
        files.push(Attached {
            kind: MediaKind::Sticker,
            pointer: pointer.clone(),
            sticker: stickers::source(sticker).unwrap_or_default(),
        });
    }
    // One sent from the phone comes here without its file.
    if data.is_view_once() && files.is_empty() && text.is_empty() {
        text = "A photo or video to view once: it is on your phone only".to_owned();
    }
    let mut poll = None;
    if let Some((question, ballot)) = polls::asked(data) {
        text = question;
        poll = Some(ballot);
    }
    if let Some(reaction) = &data.reaction {
        if !reaction.remove() {
            text = reaction.emoji().to_owned();
        }
    }
    let shared: Vec<_> = data.contact.iter().map(contacts::read).collect();
    if text.is_empty() && files.is_empty() && shared.is_empty() {
        text = other(data);
    }
    // Profile keys, timers and changes to a group say nothing to show.
    if text.is_empty() && files.is_empty() && shared.is_empty() {
        return Vec::new();
    }
    let reply = data.quote.as_ref().map(|quote| {
        let author = quote.parse_author_aci().map(Uuid::from).unwrap_or_default();
        let (mut text, _) = styled(quote.text(), &quote.body_ranges, name);
        if text.is_empty() && !quote.attachments.is_empty() {
            text = "Attachment".to_owned();
        }
        Reply {
            id: message_id(millis(quote.id), author),
            sender: author.to_string(),
            text,
        }
    });
    let story = stories::answered(data);
    let reply = reply.or_else(|| story.map(|(time, author)| to_story(time, author)));
    let timer = data.expire_timer.filter(|seconds| *seconds > 0);
    vec![Fact::Message {
        message: Box::new(Message {
            id: message_id(time, author),
            chat: chat_id(&thread),
            at: at(time),
            outgoing: author == me,
            sender: author.to_string(),
            text,
            entities,
            reply,
            contacts: shared,
            poll,
            once: data.is_view_once(),
            forwarded: data.flags() & data_message::Flags::Forward as u32 != 0,
            extra: timer.map_or(serde_json::Value::Null, |timer| json!({ "timer": timer })),
            ..Message::default()
        }),
        thread,
        files,
        card: data.preview.first().cloned(),
    }]
}

/// What an answer to a story shows above it.
pub fn to_story(time: u64, author: Uuid) -> Reply {
    Reply {
        id: message_id(time, author),
        sender: author.to_string(),
        text: "Story".to_owned(),
    }
}

/// Words for what this app does not draw; empty when there is nothing to say.
fn other(data: &DataMessage) -> String {
    if data.payment.is_some() || data.gift_badge.is_some() {
        return "This message can only be seen in Signal's own app".to_owned();
    }
    String::new()
}

pub fn kind(pointer: &AttachmentPointer) -> MediaKind {
    let flags = pointer.flags();
    if flags & AttachmentPointerFlags::VoiceMessage as u32 != 0 {
        MediaKind::Voice
    } else if flags & AttachmentPointerFlags::Gif as u32 != 0 {
        MediaKind::Animation
    } else if flags & AttachmentPointerFlags::Borderless as u32 != 0 {
        // One of a keyboard's, or of another network: of no pack.
        MediaKind::Sticker
    } else {
        files::kind_of(pointer.content_type())
    }
}

/// The text with mentions written out, and its formatting. Signal's ranges
/// count UTF-16 units, as the page's do; a mention is one placeholder unit
/// in the text.
pub fn styled(
    text: &str,
    ranges: &[BodyRange],
    name: &dyn Fn(Uuid) -> String,
) -> (String, Vec<Entity>) {
    use body_range::{AssociatedValue, Style};
    let mut units: Vec<u16> = text.encode_utf16().collect();
    let mut entities: Vec<Entity> = Vec::new();
    let mut mentions: Vec<(usize, usize, Uuid)> = Vec::new();
    for range in ranges {
        let start = range.start() as usize;
        let end = start.saturating_add(range.length() as usize);
        if start >= end || end > units.len() {
            continue;
        }
        let mention = match &range.associated_value {
            Some(AssociatedValue::MentionAci(id)) => id.parse().ok(),
            Some(AssociatedValue::MentionAciBinary(id)) => Uuid::from_slice(id).ok(),
            _ => None,
        };
        if let Some(who) = mention {
            mentions.push((start, end, who));
            continue;
        }
        let Some(AssociatedValue::Style(style)) = range.associated_value else {
            continue;
        };
        let kind = match Style::try_from(style) {
            Ok(Style::Bold) => EntityKind::Bold,
            Ok(Style::Italic) => EntityKind::Italic,
            Ok(Style::Spoiler) => EntityKind::Spoiler,
            Ok(Style::Strikethrough) => EntityKind::Strike,
            Ok(Style::Monospace) => EntityKind::Code,
            Ok(Style::None) | Err(_) => continue,
        };
        entities.push(Entity {
            offset: i32::try_from(start).unwrap_or(0),
            length: i32::try_from(end - start).unwrap_or(0),
            kind,
        });
    }
    // From the last to the first, so earlier places stay where they are.
    mentions.sort_by_key(|(start, _, _)| std::cmp::Reverse(*start));
    for (start, end, who) in mentions {
        let shown: Vec<u16> = format!("@{}", name(who)).encode_utf16().collect();
        let grown =
            i32::try_from(shown.len()).unwrap_or(0) - i32::try_from(end - start).unwrap_or(0);
        let (from, to) = (
            i32::try_from(start).unwrap_or(0),
            i32::try_from(end).unwrap_or(0),
        );
        for entity in &mut entities {
            if entity.offset >= to {
                entity.offset += grown;
            } else if entity.offset + entity.length >= to && entity.offset <= from {
                entity.length += grown;
            }
        }
        entities.push(Entity {
            offset: from,
            length: i32::try_from(shown.len()).unwrap_or(0),
            kind: EntityKind::MentionName {
                user_id: who.to_string(),
            },
        });
        units.splice(start..end, shown);
    }
    entities.sort_by_key(|entity| (entity.offset, std::cmp::Reverse(entity.length)));
    (String::from_utf16_lossy(&units), entities)
}

/// [`styled`] backwards: the text and ranges Signal takes for a text and
/// its entities. A mention's name becomes one placeholder.
pub fn ranges(text: &str, entities: &[Entity]) -> (String, Vec<BodyRange>) {
    use body_range::{AssociatedValue, Style};
    let units: Vec<u16> = text.encode_utf16().collect();
    let span = |entity: &Entity| {
        let from = usize::try_from(entity.offset).unwrap_or(0).min(units.len());
        let length = usize::try_from(entity.length).unwrap_or(0);
        (from, from.saturating_add(length).min(units.len()))
    };
    let mut mentions: Vec<(usize, usize, Uuid)> = entities
        .iter()
        .filter_map(|entity| {
            let EntityKind::MentionName { user_id } = &entity.kind else {
                return None;
            };
            let (from, to) = span(entity);
            (from < to).then_some((from, to, user_id.parse().ok()?))
        })
        .collect();
    mentions.sort_by_key(|(from, ..)| *from);
    mentions.dedup_by(|next, before| next.0 < before.1);
    // Where a place of the text is once the names are placeholders.
    let moved = |place: usize| {
        let mut now = place;
        for (from, to, _) in &mentions {
            if place >= *to {
                now -= to - from - 1;
            } else if place > *from {
                now -= place - from - 1;
            }
        }
        now
    };
    let range = |from: usize, to: usize, value| BodyRange {
        start: u32::try_from(from).ok(),
        length: u32::try_from(to - from).ok(),
        associated_value: Some(value),
    };
    let mut made = Vec::new();
    for (from, to, who) in &mentions {
        let id = who.as_bytes().to_vec();
        made.push(range(
            moved(*from),
            moved(*to),
            AssociatedValue::MentionAciBinary(id),
        ));
    }
    for entity in entities {
        let style = match entity.kind {
            EntityKind::Bold => Style::Bold,
            EntityKind::Italic => Style::Italic,
            EntityKind::Strike => Style::Strikethrough,
            EntityKind::Spoiler => Style::Spoiler,
            EntityKind::Code | EntityKind::Pre => Style::Monospace,
            _ => continue,
        };
        let (from, to) = span(entity);
        let (from, to) = (moved(from), moved(to));
        if from < to {
            made.push(range(from, to, AssociatedValue::Style(style.into())));
        }
    }
    let mut body = Vec::with_capacity(units.len());
    let mut from = 0;
    for (start, end, _) in &mentions {
        body.extend_from_slice(&units[from..*start]);
        body.push(0xfffc);
        from = *end;
    }
    body.extend_from_slice(&units[from..]);
    (String::from_utf16_lossy(&body), made)
}

/// The card of a link in `text`. As Signal's apps, it shows none for a link
/// that the text does not have: it could lead elsewhere than it says.
pub fn card(hub: &dyn Files, preview: &Preview, text: &str) -> Result<Option<LinkPreview>> {
    let url = preview.url();
    let Some(address) = url.strip_prefix("https://").filter(|_| text.contains(url)) else {
        return Ok(None);
    };
    let picture = match &preview.image {
        Some(pointer) => {
            let none = serde_json::Value::Null;
            Some(media(hub, pointer, MediaKind::Photo, &none)?)
        }
        None => None,
    };
    let host = address
        .split(['/', '?', '#', ':'])
        .next()
        .unwrap_or_default();
    Ok(Some(LinkPreview {
        url: url.to_owned(),
        display_url: address.trim_end_matches('/').to_owned(),
        site: host.trim_start_matches("www.").to_owned(),
        title: preview.title().to_owned(),
        description: preview.description().to_owned(),
        // A wide picture goes over the words, a small one beside them.
        large: picture
            .as_ref()
            .is_some_and(|picture| picture.width >= 300 && picture.width > picture.height),
        media: picture.iter().map(Media::on_card).collect(),
        ..LinkPreview::default()
    }))
}

/// Keeps a message's file for download. Signal can put several in one
/// message; the page shows one a message, so the others follow as messages
/// of their own (`…/2`, `…/3`).
pub fn with_files(hub: &dyn Files, message: Message, files: &[Attached]) -> Result<Vec<Message>> {
    let Some((first, rest)) = files.split_first() else {
        return Ok(vec![message]);
    };
    let mut message = message;
    message.media = Some(media(hub, &first.pointer, first.kind, &first.sticker)?);
    message.album = (!rest.is_empty()).then(|| message.id.clone());
    let mut messages = vec![message];
    for (index, file) in rest.iter().enumerate() {
        let media = media(hub, &file.pointer, file.kind, &file.sticker)?;
        messages.push(messages[0].part(index + 1, Some(media)));
    }
    Ok(messages)
}

/// Notes an edit of a message: later edits, answers and reactions may name
/// it by the edit's time.
pub fn note_edit(hub: &Hub, message: &Message, time: u64, author: Uuid) -> Result<()> {
    let edit = message_id(time, author);
    hub.keep(&format!("edit/{edit}"), &message.id)?;
    hub.keep(&format!("edited/{}", message.id), &time.to_string())
}

/// The id of the message a part (`…/2`) belongs to.
pub fn whole(id: &str) -> &str {
    id.split_once('/').map_or(id, |(whole, _)| whole)
}

/// What numbers files: the hub, and a [`Batch`] of it.
pub trait Files {
    fn number(&self, key: &str, name: &str, source: &serde_json::Value) -> Result<i32>;
}

impl Files for Hub {
    fn number(&self, key: &str, name: &str, source: &serde_json::Value) -> Result<i32> {
        self.file(key, name, source)
    }
}

impl Files for Batch<'_> {
    fn number(&self, key: &str, name: &str, source: &serde_json::Value) -> Result<i32> {
        self.file(key, name, source)
    }
}

pub fn media(
    hub: &dyn Files,
    pointer: &AttachmentPointer,
    kind: MediaKind,
    sticker: &serde_json::Value,
) -> Result<Media> {
    let mime = pointer
        .content_type
        .clone()
        .unwrap_or_else(|| "application/octet-stream".to_owned());
    let name = match pointer.file_name() {
        "" => format!("signal.{}", files::extension_of(&mime)),
        name => name.to_owned(),
    };
    let key = match &pointer.attachment_identifier {
        Some(AttachmentIdentifier::CdnId(id)) => format!("cdn/{id}"),
        Some(AttachmentIdentifier::CdnKey(key)) => format!("cdn/{key}"),
        // An older message's sticker, which only its pack has.
        None if pointer.digest.is_none() => format!("sticker/{sticker}"),
        None => format!("digest/{}", hex(pointer.digest())),
    };
    let mut source = json!({ "pointer": BASE64.encode(pointer.encode_to_vec()) });
    if let (Some(source), Some(sticker)) = (source.as_object_mut(), sticker.as_object()) {
        source.extend(sticker.clone());
    }
    let number = |value: Option<u32>| i32::try_from(value.unwrap_or(0)).unwrap_or(0);
    Ok(Media {
        kind,
        file: hub.number(&key, &name, &source)?,
        thumb: None,
        mini: pointer
            .thumbnail
            .as_ref()
            .filter(|bytes| bytes.starts_with(&[0xff, 0xd8]))
            .map(|bytes| BASE64.encode(bytes)),
        width: number(pointer.width),
        height: number(pointer.height),
        duration: 0,
        name,
        mime,
        size: pointer.size.unwrap_or(0).into(),
        waveform: Vec::new(),
    })
}

/// The file [`media`] described.
pub fn pointer(source: &serde_json::Value) -> Option<AttachmentPointer> {
    let bytes = BASE64.decode(source.get("pointer")?.as_str()?).ok()?;
    AttachmentPointer::decode(bytes.as_slice()).ok()
}

/// The quote for an answer to `message`.
pub fn quote(message: &Message) -> Option<data_message::Quote> {
    let (time, author) = parse_id(whole(&message.id))?;
    let (text, body_ranges) = ranges(&message.text, &message.entities);
    Some(data_message::Quote {
        id: Some(time),
        author_aci: Some(author.to_string()),
        author_aci_binary: Some(author.as_bytes().to_vec()),
        text: Some(text),
        body_ranges,
        attachments: message
            .media
            .iter()
            .map(|media| data_message::quote::QuotedAttachment {
                content_type: Some(media.mime.clone()),
                file_name: Some(media.name.clone()),
                thumbnail: None,
            })
            .collect(),
        r#type: Some(data_message::quote::Type::Normal.into()),
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use presage::libsignal_service::content::Metadata;
    use presage::libsignal_service::proto::{ReceiptMessage, TypingMessage};
    use presage::libsignal_service::protocol::Aci;
    use presage::libsignal_service::push_service::DEFAULT_DEVICE_ID;

    use super::*;

    const ME: Uuid = Uuid::from_u128(1);
    const ANN: Uuid = Uuid::from_u128(2);
    const GROUP: [u8; 32] = [7; 32];

    pub(crate) fn content(from: Uuid, body: impl Into<ContentBody>) -> Content {
        let time = chrono::DateTime::from_timestamp_millis(1_700_000_000_123).expect("a time");
        Content {
            metadata: Metadata {
                sender: Aci::from(from).into(),
                destination: Aci::from(ME).into(),
                sender_device: *DEFAULT_DEVICE_ID,
                pni_verified: None,
                client_timestamp: time,
                server_timestamp: time,
                needs_receipt: false,
                unidentified_sender: false,
                was_plaintext: false,
                server_guid: None,
            },
            body: body.into(),
        }
    }

    fn facts(content: &Content) -> Vec<Fact> {
        read(ME, content, &|who| {
            if who == ANN { "Ann" } else { "Someone" }.to_owned()
        })
    }

    fn group() -> Option<presage::libsignal_service::proto::GroupContextV2> {
        Some(presage::libsignal_service::proto::GroupContextV2 {
            master_key: Some(GROUP.to_vec()),
            revision: Some(1),
            group_change: None,
        })
    }

    #[test]
    fn an_answer_to_a_story_is_a_message_that_says_so() {
        let context = data_message::StoryContext {
            author_aci_binary: Some(ME.as_bytes().to_vec()),
            sent_timestamp: Some(9),
            ..Default::default()
        };
        let answer = |body: Option<&str>, emoji: Option<&str>| DataMessage {
            body: body.map(str::to_owned),
            reaction: emoji.map(|emoji| data_message::Reaction {
                emoji: Some(emoji.to_owned()),
                target_author_aci: Some(ME.to_string()),
                target_sent_timestamp: Some(9),
                ..Default::default()
            }),
            story_context: Some(context.clone()),
            ..Default::default()
        };
        for (data, text) in [
            (answer(Some("nice"), None), "nice"),
            (answer(None, Some("🔥")), "🔥"),
        ] {
            let Fact::Message { message, .. } = only(facts(&content(ANN, data.clone()))) else {
                panic!("a message");
            };
            let reply = message.reply.expect("to the story");
            assert_eq!((&*message.text, &*reply.text), (text, "Story"));
            assert_eq!(reply.id, message_id(9, ME));
            // In a group it is seen with the story only.
            let data = DataMessage {
                group_v2: group(),
                ..data
            };
            assert_eq!(facts(&content(ANN, data)), vec![]);
        }
    }

    fn only(facts: Vec<Fact>) -> Fact {
        assert_eq!(facts.len(), 1, "{facts:?}");
        facts.into_iter().next().expect("one")
    }

    #[test]
    fn a_text_is_in_its_senders_chat() {
        let fact = only(facts(&content(
            ANN,
            DataMessage {
                body: Some("hello".into()),
                timestamp: Some(1_700_000_000_123),
                ..Default::default()
            },
        )));
        let Fact::Message { message, .. } = fact else {
            panic!("a message")
        };
        assert_eq!(message.chat, ANN.to_string());
        assert_eq!(message.id, format!("1700000000123-{ANN}"));
        assert_eq!(parse_id(&message.id), Some((1_700_000_000_123, ANN)));
        assert!(!message.outgoing);
    }

    #[test]
    fn my_phones_group_message_is_mine_and_the_groups_key_is_not_in_its_id() {
        let fact = only(facts(&content(
            ME,
            SyncMessage {
                content: Some(sync_message::Content::Sent(sync_message::Sent {
                    timestamp: Some(5),
                    message: Some(DataMessage {
                        body: Some("from my phone".into()),
                        group_v2: group(),
                        ..Default::default()
                    }),
                    ..Default::default()
                })),
                ..Default::default()
            },
        )));
        let Fact::Message {
            message, thread, ..
        } = fact
        else {
            panic!("a message")
        };
        assert!(message.outgoing);
        assert_eq!(message.id, format!("5-{ME}"));
        assert!(!message.chat.contains(&hex(&GROUP[..4])));
        assert_eq!(
            thread_of(&message.chat, &chat_extra(&thread)),
            Some(Thread::Group(GROUP))
        );
    }

    #[test]
    fn a_stranger_cannot_speak_for_my_other_devices() {
        let read = SyncMessage {
            read: vec![sync_message::Read {
                sender_aci: Some(ANN.to_string()),
                timestamp: Some(9),
                ..Default::default()
            }],
            ..Default::default()
        };
        assert!(facts(&content(ANN, read.clone())).is_empty());
        assert_eq!(
            only(facts(&content(ME, read))),
            Fact::ReadHere(vec![(ANN, 9)])
        );
    }

    #[test]
    fn reactions_edits_deletes_and_receipts_name_their_message() {
        let reaction = data_message::Reaction {
            emoji: Some("👍".into()),
            remove: Some(false),
            target_author_aci: Some(ME.to_string()),
            target_sent_timestamp: Some(4),
            ..Default::default()
        };
        let reacted = |remove| {
            only(facts(&content(
                ANN,
                DataMessage {
                    reaction: Some(data_message::Reaction {
                        remove: Some(remove),
                        ..reaction.clone()
                    }),
                    ..Default::default()
                },
            )))
        };
        let fact = |emoji: Option<&str>| Fact::Reacted {
            who: ANN,
            author: ME,
            target: 4,
            emoji: emoji.map(str::to_owned),
        };
        assert_eq!(reacted(false), fact(Some("👍")));
        assert_eq!(reacted(true), fact(None));

        // Whoever deletes can only mean their own message.
        let deleted = only(facts(&content(
            ANN,
            DataMessage {
                delete: Some(data_message::Delete {
                    target_sent_timestamp: Some(4),
                }),
                ..Default::default()
            },
        )));
        assert_eq!(
            deleted,
            Fact::Deleted {
                author: ANN,
                target: 4
            }
        );

        let edited = only(facts(&content(
            ANN,
            EditMessage {
                target_sent_timestamp: Some(4),
                data_message: Some(DataMessage {
                    body: Some("better".into()),
                    timestamp: Some(6),
                    ..Default::default()
                }),
            },
        )));
        assert!(
            matches!(edited, Fact::Edited { author: ANN, target: 4, time: 6, ref text, .. } if text == "better")
        );

        let receipt = only(facts(&content(
            ANN,
            ReceiptMessage {
                r#type: Some(receipt_message::Type::Read.into()),
                timestamp: vec![1, 2],
            },
        )));
        assert_eq!(
            receipt,
            Fact::Received {
                times: vec![1, 2],
                read: true
            }
        );
        let typing = only(facts(&content(
            ANN,
            TypingMessage {
                timestamp: Some(1),
                action: Some(typing_message::Action::Started.into()),
                group_id: None,
            },
        )));
        assert!(matches!(
            typing,
            Fact::Typing {
                on: true,
                who: ANN,
                ..
            }
        ));
    }

    #[test]
    fn mentions_are_written_out_and_formatting_follows() {
        let range = |start, length, value| BodyRange {
            start: Some(start),
            length: Some(length),
            associated_value: Some(value),
        };
        let bold = body_range::AssociatedValue::Style(body_range::Style::Bold.into());
        let mention = body_range::AssociatedValue::MentionAci(ANN.to_string());
        let (text, entities) = styled(
            "🙂 \u{fffc} is bold",
            &[range(3, 1, mention), range(8, 4, bold.clone())],
            &|_| "Ann".to_owned(),
        );
        assert_eq!(text, "🙂 @Ann is bold");
        assert_eq!((entities[0].offset, entities[0].length), (3, 4));
        assert_eq!((entities[1].offset, entities[1].length), (11, 4));
        assert_eq!(entities[1].kind, EntityKind::Bold);
        // A range past the end is not followed.
        assert!(styled("hi", &[range(1, 9, bold)], &|_| String::new())
            .1
            .is_empty());
    }

    #[test]
    fn what_is_written_goes_out_as_it_would_come_in() {
        let entity = |offset, length, kind| Entity {
            offset,
            length,
            kind,
        };
        let ann = || EntityKind::MentionName {
            user_id: ANN.to_string(),
        };
        let text = "🙂 @Ann is bold, @Ann";
        let entities = [
            entity(3, 12, EntityKind::Bold),
            entity(3, 4, ann()),
            entity(11, 4, EntityKind::Spoiler),
            entity(17, 4, ann()),
        ];
        let (body, sent) = ranges(text, &entities);
        assert_eq!(body, "🙂 \u{fffc} is bold, \u{fffc}");
        let (back, read) = styled(&body, &sent, &|_| "Ann".to_owned());
        assert_eq!((back.as_str(), read.as_slice()), (text, &entities[..]));
        // What Signal has nothing for goes as plain text.
        let odd = [
            entity(0, 2, EntityKind::Underline),
            entity(
                0,
                2,
                EntityKind::MentionName {
                    user_id: "x".into(),
                },
            ),
            entity(40, 9, EntityKind::Bold),
        ];
        assert_eq!(ranges("hi", &odd), ("hi".to_owned(), Vec::new()));
    }

    #[test]
    fn a_card_is_shown_only_for_a_link_in_the_text() {
        let dir = std::env::temp_dir().join(format!("crm-chat-signal-card-{}", std::process::id()));
        let hub = Hub::for_test("a", &dir, &ME.to_string()).expect("a hub");
        let preview = |url: &str| Preview {
            url: Some(url.to_owned()),
            title: Some("A page".to_owned()),
            image: Some(AttachmentPointer {
                width: Some(800),
                height: Some(400),
                ..Default::default()
            }),
            ..Default::default()
        };
        let text = "see https://www.signal.org/blog/";
        let shown = card(&hub, &preview("https://www.signal.org/blog/"), text);
        let shown = shown.expect("read").expect("a card");
        assert_eq!(
            (
                shown.site.as_str(),
                shown.display_url.as_str(),
                shown.title.as_str()
            ),
            ("signal.org", "www.signal.org/blog", "A page")
        );
        assert!(shown.large && shown.media.len() == 1);
        for other in ["https://evil.org/", "http://www.signal.org/", ""] {
            assert_eq!(card(&hub, &preview(other), text).expect("read"), None);
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn what_changes_only_settings_shows_nothing() {
        let quiet = DataMessage {
            flags: Some(data_message::Flags::ProfileKeyUpdate as u32),
            ..Default::default()
        };
        assert!(facts(&content(ANN, quiet)).is_empty());
    }

    #[test]
    fn what_was_sent_to_view_once_is_kept_and_marked() {
        let once = |attachments: Vec<AttachmentPointer>| {
            let data = DataMessage {
                is_view_once: Some(true),
                attachments,
                ..Default::default()
            };
            let Fact::Message { message, files, .. } = only(facts(&content(ANN, data))) else {
                panic!("a message")
            };
            assert!(message.once);
            (message.text, files.len())
        };
        assert_eq!(once(vec![AttachmentPointer::default()]), (String::new(), 1));
        // Sent from the phone: only that it was.
        let (text, files) = once(Vec::new());
        assert!(files == 0 && text.contains("on your phone only"));
    }

    #[test]
    fn an_answer_quotes_its_message() {
        let quoted = quote(&Message {
            id: format!("4-{ANN}/2"),
            text: "first".into(),
            ..Message::default()
        })
        .expect("a quote");
        let answer = DataMessage {
            body: Some("second".into()),
            quote: Some(quoted),
            ..Default::default()
        };
        let Fact::Message { message, .. } = only(facts(&content(ANN, answer))) else {
            panic!("a message")
        };
        let reply = message.reply.expect("a reply");
        assert_eq!((reply.id, reply.text), (format!("4-{ANN}"), "first".into()));
    }
}
