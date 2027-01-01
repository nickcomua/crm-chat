//! Old messages out of the backup: what format 1.0 encrypts, and how a
//! message with its edits, reactions and unsending becomes the one the chat
//! shows.
//!
//! What cannot be read is not passed over in silence: it becomes a message
//! that says so ([`Message::unreadable`]). That includes the oldest
//! format, "Echo", which this client does not read yet.

use std::collections::BTreeMap;

use prost::Message as _;

use super::crypto::{kdf, open, Broken};
use super::epochs::Epochs;
use super::minos::Reader;
use super::requests::{Archived, Attachment, Page, Stanza, Stanzas};
use crate::e2ee::payload::{line_of, parse_application, Content};
use crate::types::{ChatId, Media, MediaSource, Message, Reaction, ReplyTo};

/// What either format encrypts. Follows `backup_message.proto` of
/// facebook/messaging_schemas, Copyright (c) Meta Platforms, Inc. and
/// affiliates (BSD-3-Clause, in `crates/messenger/NOTICE.md`).
#[derive(Clone, PartialEq, prost::Message)]
pub struct BackupMessage {
    #[prost(message, optional, tag = "1")]
    pub metadata: Option<Metadata>,
    /// A MessageApplication.
    #[prost(bytes = "vec", optional, tag = "2")]
    pub encrypted_transport_message: Option<Vec<u8>>,
    /// Something that happened in the chat, not a message.
    #[prost(bytes = "vec", optional, tag = "5")]
    pub encrypted_transport_event: Option<Vec<u8>>,
    /// Two more kinds that are no messages; not in Meta's published schema.
    #[prost(bytes = "vec", optional, tag = "6")]
    pub locally_transformed: Option<Vec<u8>>,
    #[prost(bytes = "vec", optional, tag = "7")]
    pub admin_message: Option<Vec<u8>>,
}

#[derive(Clone, PartialEq, prost::Message)]
pub struct Metadata {
    #[prost(string, optional, tag = "1")]
    pub sender_id: Option<String>,
    #[prost(string, optional, tag = "2")]
    pub message_id: Option<String>,
    #[prost(int64, optional, tag = "3")]
    pub timestamp_ms: Option<i64>,
}

/// The tag of entries that only say who may see a message.
const NOT_A_MESSAGE: &str = "EB_VISIBILITY_METADATA";

/// Format 1.0's salt where the thread is not the salt.
const NO_SALT: &[u8] = &[0; 10];

/// The key and the associated data of a message of format 1.0.
///
/// The paper prints version 2's suffix without its first underscore; the
/// working client has it.
fn message_key(
    root_key: &[u8],
    number: &str,
    thread: &str,
    version: &str,
) -> Result<zeroize::Zeroizing<[u8; 32]>, Broken> {
    let epoch = format!("message_key_in_epoch_{number}");
    let (salt, info) = match version {
        "" | "UNKNOWN" => (thread.as_bytes(), epoch),
        "ENCRYPTION_KDF_WITH_VERSION" => (thread.as_bytes(), format!("{epoch}_cipher_version_2")),
        "ENCRYPTION_KDF_WITH_NULL_SALT" => {
            (NO_SALT, format!("{epoch}_cipher_version_3_thread_{thread}"))
        }
        "ENCRYPTION_KDF_WITH_NULL_SALT_DF_CANARY" => {
            (NO_SALT, format!("{epoch}_cipher_version_4_thread_{thread}"))
        }
        _ => return Err(Broken),
    };
    Ok(kdf(root_key, salt, info.as_bytes()))
}

fn associated(thread: &str) -> String {
    format!("message_thread_{thread}")
}

/// Opens a message of format 1.0.
fn open_stanza(epochs: &Epochs, thread: &str, stanza: &Stanza) -> Result<BackupMessage, Broken> {
    let epoch = epochs.get(&stanza.epoch_id).ok_or(Broken)?;
    if epoch.number != stanza.epoch_anon_id {
        return Err(Broken);
    }
    let version = &stanza.encryption_version;
    let key = message_key(&epoch.root_key, &epoch.number, thread, version)?;
    let sealed = &stanza.encrypted_protobuf_stanza;
    let plain = open(key.as_slice(), sealed, associated(thread).as_bytes())?;
    BackupMessage::decode(plain.as_slice()).map_err(|_| Broken)
}

/// Something said about a message: who, when and what.
struct Said {
    sender: String,
    at: i64,
    content: Content,
    reply_to: Option<(String, Option<String>)>,
}

/// What a decrypted entry holds.
enum Entry {
    Said(Box<Said>),
    /// An event of the chat: nothing to show.
    Event,
    /// Opened, but not a message this client knows.
    Unknown,
}

fn entry(message: &BackupMessage) -> Entry {
    let Some(application) = &message.encrypted_transport_message else {
        let event = message.encrypted_transport_event.is_some()
            || message.locally_transformed.is_some()
            || message.admin_message.is_some();
        return if event { Entry::Event } else { Entry::Unknown };
    };
    let metadata = message.metadata.clone().unwrap_or_default();
    let (Some(sender), Some(at)) = (
        metadata.sender_id.filter(|id| !id.is_empty()),
        metadata.timestamp_ms,
    ) else {
        return Entry::Unknown;
    };
    match parse_application(application) {
        Ok(application) => Entry::Said(Box::new(Said {
            sender,
            at,
            content: application.content,
            reply_to: application.reply_to,
        })),
        Err(_) => Entry::Unknown,
    }
}

/// How many entries of a page could not be read, for the log.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Unread {
    pub messages: usize,
    pub additions: usize,
}

/// Reads one chat's pages.
pub struct Archive<'a> {
    pub epochs: &'a Epochs,
    /// This account's user id.
    pub me: &'a str,
    pub chat: &'a ChatId,
    /// The other person's user id, which is the thread's id.
    pub peer: &'a str,
}

/// The time in a Messenger message id: its upper bits are milliseconds.
pub fn time_of(id: &str) -> Option<i64> {
    let at = i64::try_from(id.parse::<u64>().ok()? >> 22).ok()?;
    // Ids of another make have no time in them: 2011 to 2100 is one.
    (1_293_840_000_000..4_102_444_800_000)
        .contains(&at)
        .then_some(at)
}

impl Archive<'_> {
    /// The page's messages. An unsent one comes without its content, marked
    /// deleted.
    pub fn read(&self, page: &Page, asked_before_ms: i64) -> (Vec<Message>, Unread) {
        let keys = &page.minos_decryption_keys;
        let mut minos = Reader::new(self.epochs, keys, self.me, self.peer);
        let mut unread = Unread::default();
        let mut messages: Vec<Message> = Vec::new();
        for archived in &page.encrypted_messages {
            let hidden = archived
                .protobuf_stanzas
                .as_ref()
                .is_some_and(|stanzas| stanzas.message_tags.iter().any(|t| t == NOT_A_MESSAGE));
            if hidden || archived.otid.is_empty() {
                continue;
            }
            // Without a time of its own, beside the one before it.
            let near = messages.last().map_or(asked_before_ms, |m| m.timestamp_ms);
            messages.extend(self.message(archived, &mut minos, near, &mut unread));
        }
        (messages, unread)
    }

    fn message(
        &self,
        archived: &Archived,
        minos: &mut Reader<'_>,
        near: i64,
        unread: &mut Unread,
    ) -> Option<Message> {
        let none = Stanzas::default();
        let stanzas = archived.protobuf_stanzas.as_ref().unwrap_or(&none);
        let id = archived.otid.as_str();
        let opened = self.open_top(stanzas, id, minos);
        let said = match opened.as_ref().map(entry) {
            Ok(Entry::Said(said)) => *said,
            Ok(Entry::Event) => return None,
            Ok(Entry::Unknown) | Err(_) => {
                unread.messages += 1;
                let at = stated_time(stanzas).or_else(|| time_of(id)).unwrap_or(near);
                let sender = stanzas
                    .top_level_protobuf_v2
                    .as_ref()
                    .map(|stanza| stanza.actor_token.as_str())
                    .filter(|sender| self.takes_part(sender));
                return Some(self.unreadable(id, sender, at));
            }
        };
        if !self.takes_part(&said.sender) {
            unread.messages += 1;
            return Some(self.unreadable(id, None, said.at));
        }
        let own_id = opened
            .ok()
            .and_then(|message| message.metadata)
            .and_then(|metadata| metadata.message_id)
            .filter(|id| !id.is_empty())
            .unwrap_or_else(|| id.to_owned());
        let (mut location, mut contacts) = (None, Vec::new());
        let (text, media) = match said.content {
            Content::Text(text) => (text, Vec::new()),
            Content::Location(place) => {
                let line = place.line();
                location = Some(*place);
                (line, Vec::new())
            }
            Content::Contacts(shared) => {
                let line = line_of(&shared);
                contacts = shared;
                (line, Vec::new())
            }
            Content::Media { media, caption } => {
                (caption, vec![with_link(*media, &archived.attachment_data)])
            }
            // About another message, which has it among its own additions.
            Content::Reaction { .. } | Content::Revoke { .. } | Content::Edit { .. } => {
                return None;
            }
            Content::Unsupported(_) => {
                unread.messages += 1;
                return Some(self.unreadable(&own_id, Some(&said.sender), said.at));
            }
        };
        let mut message = Message {
            id: own_id,
            chat_id: self.chat.clone(),
            outgoing: said.sender == self.me,
            sender_id: said.sender,
            timestamp_ms: said.at,
            text,
            media,
            reply_to: said.reply_to.map(|(message_id, author)| ReplyTo {
                message_id,
                sender_id: author.map(|author| user_of(&author).to_owned()),
                text: None,
            }),
            reactions: Vec::new(),
            edited: false,
            deleted: false,
            service: false,
            unreadable: false,
            shared: false,
            location,
            contacts,
        };
        self.add(&mut message, stanzas, minos, unread);
        Some(message)
    }

    fn takes_part(&self, user: &str) -> bool {
        user == self.me || user == self.peer
    }

    fn open_top(
        &self,
        stanzas: &Stanzas,
        id: &str,
        minos: &mut Reader<'_>,
    ) -> Result<BackupMessage, Broken> {
        if let Some(stanza) = &stanzas.top_level_protobuf_v2 {
            minos.open(stanza, id)
        } else if let Some(plain) = &stanzas.top_level_protobuf_unencrypted {
            BackupMessage::decode(plain.unencrypted_protobuf.as_slice()).map_err(|_| Broken)
        } else if let Some(stanza) = &stanzas.top_level_protobuf {
            open_stanza(self.epochs, self.peer, stanza)
        } else {
            Err(Broken)
        }
    }

    /// What was done to the message later: its last edit, each person's
    /// last reaction, or its unsending. Only its sender can edit or unsend
    /// it.
    fn add(
        &self,
        message: &mut Message,
        stanzas: &Stanzas,
        minos: &mut Reader<'_>,
        unread: &mut Unread,
    ) {
        let old = stanzas
            .supplemental_protobufs
            .iter()
            .map(|stanza| open_stanza(self.epochs, self.peer, stanza));
        let mut opened: Vec<_> = old.collect();
        for stanza in &stanzas.supplemental_protobufs_v2 {
            opened.push(minos.open(stanza, &stanza.supplemental_otid));
        }
        let mut edit: Option<(i64, String)> = None;
        let mut reactions: BTreeMap<String, (i64, Option<String>)> = BTreeMap::new();
        for opened in opened {
            let said = match opened.as_ref().map(entry) {
                Ok(Entry::Said(said)) => *said,
                Ok(Entry::Event) => continue,
                Ok(Entry::Unknown) | Err(_) => {
                    unread.additions += 1;
                    continue;
                }
            };
            let about = |target: &str| target.is_empty() || target == message.id;
            let own = said.sender == message.sender_id;
            match said.content {
                Content::Revoke { target } if about(&target) && own => {
                    message.text.clear();
                    message.media.clear();
                    message.reply_to = None;
                    message.deleted = true;
                    return;
                }
                Content::Edit { target, text } if about(&target) && own => {
                    if edit.as_ref().is_none_or(|(at, _)| *at <= said.at) {
                        edit = Some((said.at, text));
                    }
                }
                Content::Reaction { target, emoji }
                    if about(&target) && self.takes_part(&said.sender) =>
                {
                    let emoji = emoji.filter(|emoji| !emoji.is_empty());
                    let last = reactions.entry(said.sender).or_insert((i64::MIN, None));
                    // At one moment, the one taken back is the later.
                    if said.at > last.0 || said.at == last.0 && emoji.is_none() {
                        *last = (said.at, emoji);
                    }
                }
                _ => unread.additions += 1,
            }
        }
        if let Some((_, text)) = edit {
            message.text = text;
            message.edited = true;
        }
        message.reactions = reactions
            .into_iter()
            .filter_map(|(sender_id, (_, emoji))| {
                Some(Reaction {
                    emoji: emoji?,
                    sender_id,
                })
            })
            .collect();
    }

    /// A message that is there and cannot be read. Without a sender, it is
    /// not known whose it is.
    fn unreadable(&self, id: &str, sender: Option<&str>, timestamp_ms: i64) -> Message {
        let text = match sender {
            Some(_) => "This older message cannot be read here yet.",
            None => "An older message, yours or theirs, cannot be read here yet.",
        };
        Message {
            id: id.to_owned(),
            chat_id: self.chat.clone(),
            sender_id: sender.unwrap_or_default().to_owned(),
            outgoing: sender == Some(self.me),
            timestamp_ms,
            text: text.to_owned(),
            media: Vec::new(),
            reply_to: None,
            reactions: Vec::new(),
            edited: false,
            deleted: false,
            service: false,
            unreadable: true,
            shared: false,
            location: None,
            contacts: Vec::new(),
        }
    }
}

/// The user of an address (`<user>@msgr`, `<user>.<agent>:<device>@msgr`).
fn user_of(address: &str) -> &str {
    let end = address.find(['@', ':', '.']).unwrap_or(address.len());
    &address[..end]
}

/// The time the server gives for an entry that does not open.
fn stated_time(stanzas: &Stanzas) -> Option<i64> {
    let one = stanzas.top_level_protobuf.as_ref();
    let plain = stanzas.top_level_protobuf_unencrypted.as_ref();
    let two = stanzas.top_level_protobuf_v2.as_ref();
    two.and_then(|stanza| stanza.protobuf_timestamp)
        .or_else(|| one.and_then(|stanza| stanza.protobuf_timestamp_ms))
        .or_else(|| plain.and_then(|stanza| stanza.protobuf_timestamp_ms))
        .filter(|at| *at > 0)
}

/// The file with the link the backup gives for it: the one in the message
/// has usually run out. Uncertain: that the link's path works on the host
/// files are downloaded from (`e2ee/media.rs`), and how long it lasts; a
/// link that ran out is not renewed yet.
fn with_link(mut media: Media, attachments: &[Attachment]) -> Media {
    if let MediaSource::Encrypted(file) = &mut media.source {
        let path = attachments
            .iter()
            .filter(|attachment| file.object_id.as_ref() == Some(&attachment.attachment_object_id))
            .find_map(|attachment| link_path(&attachment.attachment_cdn_url));
        if let Some(path) = path {
            file.direct_path = path;
        }
    }
    media
}

fn link_path(link: &str) -> Option<String> {
    if link.starts_with('/') && !link.starts_with("//") {
        return Some(link.to_owned());
    }
    let url = url::Url::parse(link).ok()?;
    let meta = url.scheme() == "https" && url.host_str()?.ends_with(".fbcdn.net");
    meta.then(|| url[url::Position::BeforePath..url::Position::AfterQuery].to_owned())
}

/// Format 1.0's other side, for the tests' made-up server.
#[cfg(test)]
pub mod sealing {
    use super::super::crypto::sealing::seal;
    use super::super::epochs::Epoch;
    use super::*;

    pub const VERSIONS: [&str; 5] = [
        "",
        "UNKNOWN",
        "ENCRYPTION_KDF_WITH_VERSION",
        "ENCRYPTION_KDF_WITH_NULL_SALT",
        "ENCRYPTION_KDF_WITH_NULL_SALT_DF_CANARY",
    ];

    pub fn stanza(
        (epoch_id, epoch): &(String, Epoch),
        thread: &str,
        version: &str,
        message: &BackupMessage,
    ) -> Stanza {
        let key = message_key(&epoch.root_key, &epoch.number, thread, version).expect("a version");
        let plain = message.encode_to_vec();
        Stanza {
            encrypted_protobuf_stanza: seal(key.as_slice(), &plain, associated(thread).as_bytes()),
            encryption_version: version.to_owned(),
            epoch_id: epoch_id.clone(),
            epoch_anon_id: epoch.number.clone(),
            protobuf_timestamp_ms: message.metadata.as_ref().and_then(|m| m.timestamp_ms),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::epochs::Epoch;
    use super::super::requests::{MinosStanza, PlainStanza};
    use super::super::tests::{said, What};
    use super::*;
    use crate::e2ee::media::{EncryptedMedia, MediaType};
    use crate::types::MediaKind;

    const ME: &str = "9";
    const PEER: &str = "77";

    fn epoch() -> (String, Epoch) {
        (
            "5".to_owned(),
            Epoch::new(b"12", &[3; 32]).expect("an epoch"),
        )
    }

    fn read(messages: Vec<Archived>) -> (Vec<Message>, Unread) {
        let page = Page {
            encrypted_messages: messages,
            ..Page::default()
        };
        Archive {
            epochs: &Epochs::from([epoch()]),
            me: ME,
            chat: &ChatId::encrypted_dialog(PEER),
            peer: PEER,
        }
        .read(&page, 50)
    }

    fn seal(message: &BackupMessage) -> Stanza {
        sealing::stanza(&epoch(), PEER, sealing::VERSIONS[3], message)
    }

    fn archived(id: &str, top: Stanza, additions: Vec<Stanza>) -> Archived {
        Archived {
            otid: id.to_owned(),
            protobuf_stanzas: Some(Stanzas {
                top_level_protobuf: Some(top),
                supplemental_protobufs: additions,
                ..Stanzas::default()
            }),
            ..Archived::default()
        }
    }

    #[test]
    fn opens_every_version_of_format_1_0() {
        let text = said(PEER, "1", 40, What::Text("old"));
        for version in sealing::VERSIONS {
            let stanza = sealing::stanza(&epoch(), PEER, version, &text);
            let (messages, unread) = read(vec![archived("1", stanza, vec![])]);
            assert_eq!(unread, Unread::default(), "{version}");
            assert_eq!(
                (messages[0].text.as_str(), messages[0].outgoing),
                ("old", false)
            );
            assert_eq!(
                (messages[0].timestamp_ms, messages[0].unreadable),
                (40, false)
            );
        }
        // Each version has its own key, bound to the chat and the epoch.
        let changes: [fn(&mut Stanza); 4] = [
            |s| s.encryption_version = sealing::VERSIONS[4].to_owned(),
            |s| s.encryption_version = "NEW".to_owned(),
            |s| s.epoch_anon_id = "13".to_owned(),
            |s| s.epoch_id = "6".to_owned(),
        ];
        for change in changes {
            let mut stanza = seal(&text);
            change(&mut stanza);
            let (messages, unread) = read(vec![archived("1", stanza, vec![])]);
            assert_eq!(unread.messages, 1);
            assert!(messages[0].unreadable);
        }
        let elsewhere = sealing::stanza(&epoch(), "78", sealing::VERSIONS[3], &text);
        assert!(read(vec![archived("1", elsewhere, vec![])]).0[0].unreadable);
    }

    #[test]
    fn a_message_comes_with_each_persons_last_reaction() {
        let top = || seal(&said(PEER, "1", 40, What::Text("old")));
        let react = |sender: &str, at: i64, target: &str, emoji: Option<&str>| {
            seal(&said(
                sender,
                "2",
                at,
                What::React {
                    target,
                    emoji: emoji.unwrap_or_default(),
                },
            ))
        };
        let (messages, unread) = read(vec![archived(
            "1",
            top(),
            vec![
                react(ME, 60, "1", Some("👍")),
                react(ME, 50, "1", Some("😡")),
                react(PEER, 50, "1", Some("❤")),
                react(PEER, 51, "1", None),
                react(ME, 70, "8", Some("🎉")),
                react("100", 70, "1", Some("🎉")),
            ],
        )]);
        let expected = Reaction {
            emoji: "👍".to_owned(),
            sender_id: ME.to_owned(),
        };
        assert_eq!(messages[0].reactions, [expected]);
        assert_eq!(unread.additions, 2, "of another message, of a stranger");
    }

    #[test]
    fn only_the_sender_edits_and_unsends() {
        let top = || seal(&said(PEER, "1", 40, What::Text("old")));
        let edit = |sender: &str, at: i64, text: &str| {
            seal(&said(sender, "2", at, What::Edit { target: "1", text }))
        };
        let unsend = |sender: &str| seal(&said(sender, "2", 60, What::Unsend { target: "1" }));
        let (messages, _) = read(vec![archived(
            "1",
            top(),
            vec![
                edit(PEER, 60, "last"),
                edit(PEER, 50, "first"),
                edit(ME, 70, "forged"),
            ],
        )]);
        assert_eq!(
            (messages[0].text.as_str(), messages[0].edited),
            ("last", true)
        );
        let (messages, _) = read(vec![archived("1", top(), vec![unsend(ME)])]);
        assert_eq!(
            (messages[0].text.as_str(), messages[0].deleted),
            ("old", false)
        );
        let (messages, _) = read(vec![archived("1", top(), vec![unsend(PEER)])]);
        assert_eq!((messages[0].text.as_str(), messages[0].deleted), ("", true));
    }

    #[test]
    fn what_cannot_be_read_says_so() {
        // 2020-01-01 in an id of Messenger's.
        let id = (1_577_836_800_000_u64 << 22).to_string();
        let echo = Archived {
            otid: id.clone(),
            ..Archived::default()
        };
        let by_peer = Archived {
            otid: "2".to_owned(),
            protobuf_stanzas: Some(Stanzas {
                top_level_protobuf_v2: Some(MinosStanza {
                    actor_token: ME.to_owned(),
                    protobuf_timestamp: Some(45),
                    ..MinosStanza::default()
                }),
                ..Stanzas::default()
            }),
            ..Archived::default()
        };
        let nameless = Archived::default();
        let stranger = archived("3", seal(&said("100", "3", 46, What::Text("x"))), vec![]);
        let (messages, unread) = read(vec![echo, by_peer, nameless, stranger]);
        assert_eq!((messages.len(), unread.messages), (3, 3));
        assert!(messages.iter().all(|m| m.unreadable && !m.text.is_empty()));
        assert_eq!(messages[0].timestamp_ms, 1_577_836_800_000);
        assert_eq!(messages[0].sender_id, "");
        assert_eq!((messages[1].outgoing, messages[1].timestamp_ms), (true, 45));
        assert!(messages.iter().all(|m| !m.text.contains('x')));
    }

    #[test]
    fn events_and_metadata_are_not_messages() {
        let event = BackupMessage {
            encrypted_transport_event: Some(vec![10, 0]),
            ..BackupMessage::default()
        };
        let mut hidden = archived("2", seal(&said(ME, "2", 1, What::Text("x"))), vec![]);
        if let Some(stanzas) = &mut hidden.protobuf_stanzas {
            stanzas.message_tags = vec![NOT_A_MESSAGE.to_owned()];
        }
        let (messages, unread) = read(vec![archived("1", seal(&event), vec![]), hidden]);
        assert!(messages.is_empty());
        assert_eq!(unread, Unread::default());
    }

    #[test]
    fn an_unencrypted_entry_is_read_as_it_is() {
        let plain = said(ME, "1", 40, What::Text("plain")).encode_to_vec();
        let (messages, _) = read(vec![Archived {
            otid: "1".to_owned(),
            protobuf_stanzas: Some(Stanzas {
                top_level_protobuf_unencrypted: Some(PlainStanza {
                    unencrypted_protobuf: plain,
                    protobuf_timestamp_ms: Some(40),
                }),
                ..Stanzas::default()
            }),
            ..Archived::default()
        }]);
        assert_eq!(
            (messages[0].text.as_str(), messages[0].outgoing),
            ("plain", true)
        );
    }

    #[test]
    fn a_file_takes_the_backups_link() {
        let media = |object_id: Option<&str>| Media {
            kind: MediaKind::Photo,
            source: MediaSource::Encrypted(EncryptedMedia {
                direct_path: "/old".to_owned(),
                media_key: vec![],
                file_sha256: vec![],
                file_enc_sha256: vec![],
                media_type: MediaType::Image,
                object_id: object_id.map(str::to_owned),
            }),
            mime: String::new(),
            name: String::new(),
            size: 0,
            width: 0,
            height: 0,
            duration_ms: 0,
            preview_url: None,
        };
        let path = |object_id: Option<&str>, link: &str| {
            let attachment = Attachment {
                attachment_cdn_url: link.to_owned(),
                attachment_object_id: "4".to_owned(),
            };
            match with_link(media(object_id), &[attachment]).source {
                MediaSource::Encrypted(file) => file.direct_path,
                MediaSource::Url { .. } => unreachable!("it is encrypted"),
            }
        };
        let link = "https://video-ams2-1.xx.fbcdn.net/v/t1/a.enc?ccb=1&oh=2#x";
        assert_eq!(path(Some("4"), link), "/v/t1/a.enc?ccb=1&oh=2");
        assert_eq!(path(Some("4"), "/v/b?c=d"), "/v/b?c=d");
        assert_eq!(path(Some("5"), link), "/old");
        assert_eq!(path(None, link), "/old");
        for other in [
            "https://example.org/a",
            "http://a.fbcdn.net/a",
            "//example.org/a",
            "",
        ] {
            assert_eq!(path(Some("4"), other), "/old", "{other}");
        }
    }
}
