//! What this device keeps of a chat and its messages, in the network's own
//! ids. Times are Unix milliseconds. [`crate::Hub`] turns these into the
//! page's model.

use crm_chat_core::{
    Card, Carriage, ChatKind, Closed, Contact, Entity, EntityKind, LinkPreview, Location,
    MediaKind, MessageButton, Sending, ServiceEvent, SimCard,
};
use serde::{Deserialize, Serialize};

/// A chat as kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chat {
    pub id: String,
    pub title: String,
    pub group: bool,
    #[serde(default)]
    pub photo: Option<i32>,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub archived: bool,
    #[serde(default)]
    pub pinned: bool,
    /// The account is no longer in it: not listed.
    #[serde(default)]
    pub left: bool,
    /// A contact nothing was said with yet: only a search finds it.
    #[serde(default)]
    pub quiet: bool,
    /// A stranger's, not accepted yet: with the requests, not in the list.
    #[serde(default)]
    pub request: bool,
    #[serde(default)]
    pub marked_unread: bool,
    /// Deleting it may delete it for the other side too.
    #[serde(default)]
    pub delete_both: bool,
    /// The last activity the network gave, when no message is held yet.
    #[serde(default)]
    pub date: i64,
    /// Up to when this account has read.
    #[serde(default)]
    pub read_in: i64,
    /// Up to when this account has read without telling the network of it:
    /// the network's own count still has those.
    #[serde(default)]
    pub read_here: i64,
    /// The network's own count, for unread messages not held here.
    #[serde(default)]
    pub unread: i32,
    /// Up to when the other side has read this account's messages.
    #[serde(default)]
    pub read_out: i64,
    /// Up to when they reached the other side.
    #[serde(default)]
    pub delivered: i64,
    #[serde(default)]
    pub draft: String,
    /// The way what is written here goes, on a network with more than one.
    #[serde(default)]
    pub carriage: Option<Carriage>,
    /// Why nothing can be written here now.
    #[serde(default)]
    pub closed: Option<Closed>,
    /// The SIM card it goes by, where the phone has more than one.
    #[serde(default)]
    pub sim: Option<SimCard>,
    /// After how many seconds a new message goes for everyone; 0: never.
    #[serde(default)]
    pub timer: i32,
    /// Its pinned messages, the last pinned at the end.
    #[serde(default)]
    pub pins: Vec<String>,
    /// The network says that what is written here now goes end-to-end
    /// encrypted, on one with chats that do not.
    #[serde(default)]
    pub encrypted: bool,
    /// What the protocol keeps with the chat (its participants, …).
    #[serde(default)]
    pub extra: serde_json::Value,
}

impl Chat {
    pub fn new(id: &str) -> Self {
        Self {
            id: id.to_owned(),
            title: String::new(),
            group: false,
            photo: None,
            muted: false,
            archived: false,
            pinned: false,
            left: false,
            quiet: false,
            request: false,
            marked_unread: false,
            delete_both: false,
            date: 0,
            read_in: 0,
            read_here: 0,
            unread: 0,
            read_out: 0,
            delivered: 0,
            draft: String::new(),
            carriage: None,
            closed: None,
            sim: None,
            timer: 0,
            pins: Vec::new(),
            encrypted: false,
            extra: serde_json::Value::Null,
        }
    }

    /// Whether the chat list has it.
    pub fn listed(&self) -> bool {
        !self.left && !self.quiet && !self.request
    }

    pub fn kind(&self) -> ChatKind {
        if self.group {
            ChatKind::Group
        } else {
            ChatKind::Dialog
        }
    }
}

/// A message as kept.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    pub id: String,
    pub chat: String,
    /// When it was sent.
    pub at: i64,
    pub outgoing: bool,
    /// Who wrote it, in the network's id; their name is with the people.
    #[serde(default)]
    pub sender: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub entities: Vec<Entity>,
    #[serde(default)]
    pub media: Option<Media>,
    /// The card of a link in the text.
    #[serde(default)]
    pub link: Option<LinkPreview>,
    /// The contacts it shares.
    #[serde(default)]
    pub contacts: Vec<Contact>,
    /// The place it shares.
    #[serde(default)]
    pub location: Option<Location>,
    /// The poll it is; `text` is the question.
    #[serde(default)]
    pub poll: Option<crate::polls::Ballot>,
    /// The message of several files this row is one of: the id of the first,
    /// which has the text; the others' are [`part_id`]s of it. Together they
    /// count as one message.
    #[serde(default)]
    pub album: Option<String>,
    /// Its media was sent to be seen once. It is kept and shown as any other,
    /// with a mark: what was sent to the person is theirs.
    #[serde(default)]
    pub once: bool,
    /// Its disappearing timer ran out: gone from the network, kept here with
    /// a mark ([`crate::Hub::expired`]).
    #[serde(default)]
    pub expired: bool,
    /// When its disappearing timer ends, once that runs ([`crate::Hub::expires`]).
    #[serde(default)]
    pub expires: Option<i64>,
    #[serde(default)]
    pub reply: Option<Reply>,
    /// Pinned in its chat; [`Chat::pins`] has it too.
    #[serde(default)]
    pub pinned: bool,
    /// It says that it was forwarded; not from where.
    #[serde(default)]
    pub forwarded: bool,
    #[serde(default)]
    pub edited: bool,
    #[serde(default)]
    pub reactions: Vec<Reaction>,
    #[serde(default)]
    pub sending: Option<Sending>,
    /// The way it went, on a network with more than one.
    #[serde(default)]
    pub carriage: Option<Carriage>,
    #[serde(default)]
    pub card: Option<Card>,
    /// The buttons under it, in rows; one that is an answer goes to
    /// [`crate::Client::press`].
    #[serde(default)]
    pub buttons: Vec<Vec<MessageButton>>,
    /// What happened in the chat, for a grey line: `sender` did it. The
    /// people in it need only their id, as `sender` has it; the hub adds
    /// names and words.
    #[serde(default)]
    pub service: Option<ServiceEvent>,
    /// The name of a kind of message the client cannot show ("Story").
    #[serde(default)]
    pub unshown: Option<String>,
    /// What the protocol needs to act on it later (a thread id, …).
    #[serde(default)]
    pub extra: serde_json::Value,
}

/// The message a reply answers. `sender` and `text` are what the reply
/// itself quotes, used while the original is not held.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reply {
    pub id: String,
    #[serde(default)]
    pub sender: String,
    #[serde(default)]
    pub text: String,
}

/// One person's reaction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reaction {
    pub who: String,
    pub emoji: String,
    #[serde(default)]
    pub mine: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Media {
    pub kind: MediaKind,
    /// The file's number, from [`crate::Hub::file`].
    pub file: i32,
    #[serde(default)]
    pub thumb: Option<i32>,
    /// A tiny JPEG, base64.
    #[serde(default)]
    pub mini: Option<String>,
    #[serde(default)]
    pub width: i32,
    #[serde(default)]
    pub height: i32,
    #[serde(default)]
    pub duration: i32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub mime: String,
    #[serde(default)]
    pub size: i64,
    #[serde(default)]
    pub waveform: Vec<u8>,
}

impl Media {
    /// As a link's card shows it.
    pub fn on_card(&self) -> crm_chat_core::Media {
        crate::hub::shown_media(self, "", false)
    }
}

/// What the chat list says for a message with no words.
pub fn media_label(kind: MediaKind) -> &'static str {
    match kind {
        MediaKind::Photo => "Photo",
        MediaKind::Video => "Video",
        MediaKind::Animation => "GIF",
        MediaKind::Sticker => "Sticker",
        MediaKind::Voice => "Voice message",
        MediaKind::VideoNote => "Video message",
        MediaKind::Audio => "Audio",
        MediaKind::Document => "File",
    }
}

/// The id of the row for a message's file `index`, the first being 0.
pub fn part_id(id: &str, index: usize) -> String {
    if index == 0 {
        id.to_owned()
    } else {
        format!("{id}/{}", index + 1)
    }
}

impl Message {
    /// The row for another file of this message.
    pub fn part(&self, index: usize, media: Option<Media>) -> Self {
        Self {
            id: part_id(&self.id, index),
            text: String::new(),
            entities: Vec::new(),
            reply: None,
            link: None,
            contacts: Vec::new(),
            location: None,
            media,
            ..self.clone()
        }
    }

    pub fn mentions(&self, person: &str) -> bool {
        self.entities.iter().any(|entity| {
            matches!(&entity.kind, EntityKind::MentionName { user_id } if user_id == person)
        })
    }

    /// Whether [`Self::summary`] is this app's own words: nobody wrote
    /// anything in it.
    pub fn is_label(&self) -> bool {
        self.text.is_empty() && self.card.is_none()
    }

    /// Its line in the chat list and in a quote.
    pub fn summary(&self) -> String {
        if !self.text.is_empty() {
            return self.text.clone();
        }
        if let Some(contact) = self.contacts.first() {
            return contact.line();
        }
        if let Some(location) = &self.location {
            return location.line();
        }
        if let Some(card) = &self.card {
            let words = if card.title.is_empty() {
                &card.text
            } else {
                &card.title
            };
            return words.clone();
        }
        match &self.media {
            Some(media) if media.kind == MediaKind::Document && !media.name.is_empty() => {
                media.name.clone()
            }
            Some(media) => media_label(media.kind).to_owned(),
            None => match (&self.service, &self.unshown) {
                (Some(service), _) => service.words(None, self.outgoing, ""),
                (None, Some(name)) => name.clone(),
                (None, None) => String::new(),
            },
        }
    }

    pub fn failed(&self) -> bool {
        matches!(self.sending, Some(Sending::Failed { .. }))
    }
}
