//! What the client hands out, in the product's words (`GLOSSARY.md`) and
//! shaped like the page model in `crates/telegram` (`Message`,
//! `ChatPreview`, `Media`, `Reaction`, `Reply`, `LiveEvent`), so mapping
//! into `crates/core` is field to field. Ids are Instagram's, as strings.

use crm_chat_core::ServiceEvent;
use serde::{Deserialize, Serialize};

/// An Instagram thread in our words. Instagram's broadcast channels are
/// not chats of this client yet (`docs/plans/networks.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChatKind {
    /// A one-to-one thread.
    Dialog,
    /// A thread with more than one other person.
    Group,
}

/// A person on Instagram.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct User {
    /// Instagram's user id.
    pub id: String,
    pub username: String,
    /// The profile's name; may be empty.
    pub name: String,
    /// The profile picture, a signed CDN URL.
    pub picture: Option<String>,
    /// The id messages know them by; "" when Instagram did not say.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub interop: String,
}

impl User {
    /// The profile's name, else the user name.
    pub fn shown_name(&self) -> &str {
        if self.name.is_empty() {
            &self.username
        } else {
            &self.name
        }
    }
}

/// A chat-list row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chat {
    /// The thread's id, the one messages and sends use.
    pub id: String,
    pub kind: ChatKind,
    /// The group's name, or the other person's name for a dialog.
    pub title: String,
    /// The title is made of the members' names: the group has none.
    #[serde(default)]
    pub untitled: bool,
    /// A group's own picture, a signed address; a dialog's is the person's.
    #[serde(default)]
    pub picture: Option<String>,
    /// Everyone in it but this account.
    pub members: Vec<User>,
    /// The last message's text as the inbox shows it ("" when none).
    pub text: String,
    /// `text` is the app's own words, not what somebody wrote.
    #[serde(default)]
    pub label: bool,
    /// The newest message is Instagram's own line and nothing anybody wrote.
    #[serde(default)]
    pub service_line: bool,
    /// The newest message is somebody else's, without a word of their own.
    #[serde(default)]
    pub shared: bool,
    /// Unix seconds of the last activity.
    pub date: i64,
    /// Unread, as Instagram marks it (it has no count on the web).
    pub unread: bool,
    pub muted: bool,
    pub pinned: bool,
    /// A message request this account has not accepted.
    pub request: bool,
    /// Unix seconds up to which someone else in it has read (0 when no one
    /// has, or Instagram did not say).
    #[serde(default)]
    pub read_outbox: i64,
    /// Unix milliseconds up to which this account has read (0 when
    /// Instagram did not say): what came after, from others, is unread.
    #[serde(default)]
    pub read_at_ms: i64,
    /// The newest message is this account's: the row shows whether the
    /// others have read it.
    #[serde(default)]
    pub last_outgoing: bool,
    /// Who wrote what `text` shows, as [`crm_chat_core::ChatPreview::by`]
    /// says it ("" when unknown, or when it is a reaction's line).
    #[serde(default)]
    pub last_by: String,
    /// Their user id; "" for this account too.
    #[serde(default)]
    pub last_by_id: String,
    /// How many of its unread messages name this account, of those this
    /// device was told of. Only while it is unread.
    #[serde(default)]
    pub mentions: i32,
    /// A group's admins, by user id; `None` until Instagram says, and
    /// after they changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub admins: Option<Vec<String>>,
    /// The thread's long legacy id (`thread_id`), which pushes name it by;
    /// "" when Instagram did not say.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub legacy_id: String,
}

impl Chat {
    /// What a chat without a name of its own is called.
    pub fn named_by(members: &[User]) -> String {
        let names: Vec<&str> = members.iter().map(User::shown_name).collect();
        names.join(", ")
    }

    /// Changes the row as something of the chat changed.
    pub fn change(&mut self, change: ChatChange) {
        match change {
            ChatChange::Named(name) => {
                self.untitled = name.trim().is_empty();
                self.title = name;
            }
            ChatChange::Picture(picture) => self.picture = picture,
            ChatChange::Came(people) => {
                for person in people {
                    self.members.retain(|member| member.id != person.id);
                    self.members.push(person);
                }
            }
            ChatChange::Left(person) => {
                self.members.retain(|member| member.id != person);
                if let Some(admins) = &mut self.admins {
                    admins.retain(|admin| *admin != person);
                }
            }
            ChatChange::Admins => self.admins = None,
            ChatChange::Muted(muted) => self.muted = muted,
            ChatChange::Pinned(pinned) => self.pinned = pinned,
            // The list shows none; `page::themes` keeps it.
            ChatChange::Themed(_) => {}
        }
        if self.untitled {
            self.title = Self::named_by(&self.members);
        }
    }
}

/// What changed of a chat, by anyone or on another of the account's
/// devices.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChatChange {
    /// "" takes the name away.
    Named(String),
    Picture(Option<String>),
    /// These people are in it now.
    Came(Vec<User>),
    /// This person, by user id, is not in it any more.
    Left(String),
    /// A group's admins are others now; who, its next reading says.
    Admins,
    Muted(bool),
    Pinned(bool),
    /// By the theme's id.
    Themed(Option<String>),
}

/// A page of the chat list; `cursor` fetches the next one.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ChatPage {
    pub chats: Vec<Chat>,
    pub cursor: Option<String>,
    /// Where the live session starts from to continue this list; the first
    /// page names it.
    pub position: Option<crate::resume::Position>,
}

/// What a message carries besides text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MediaKind {
    Photo,
    Video,
    Voice,
    Animation,
    /// A sound file, such as a song; Instagram sends it as a file.
    Audio,
    Sticker,
    Document,
}

/// A message's media: where to fetch it and what it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Media {
    pub kind: MediaKind,
    /// A signed CDN URL; it expires, so fetch it from a fresh history page
    /// when a download fails.
    pub url: String,
    /// A smaller picture to show first, when there is one.
    pub preview: Option<String>,
    pub width: u32,
    pub height: u32,
    /// Seconds, for video and voice.
    pub duration: u32,
    pub name: String,
    pub mime: String,
    pub size: u64,
    /// A voice message's loudness over time, 0–255 per sample.
    pub waveform: Vec<u8>,
    /// Instagram's id of the file, by which it is sent on; "" when it gave
    /// none.
    #[serde(default)]
    pub attachment: String,
}

/// What a message shares: a reel, post, story, profile or web link, shown
/// as a card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Share {
    pub url: String,
    /// Who made it, or the link's title.
    pub title: String,
    pub description: String,
    pub reel: bool,
    /// The card's picture: a signed URL that expires, and its size (0 when
    /// Instagram gives none).
    pub picture: Option<String>,
    pub width: u32,
    pub height: u32,
}

/// The message a reply answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reply {
    pub message_id: String,
    pub sender: String,
    pub text: String,
}

/// One emoji on a message, with who put it there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reaction {
    pub emoji: String,
    pub count: u32,
    /// This account put it there.
    pub chosen: bool,
    /// Who reacted, by user id.
    pub senders: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    pub id: String,
    pub chat_id: String,
    /// Who wrote it, by user id.
    pub sender: String,
    pub outgoing: bool,
    pub text: String,
    /// Unix seconds.
    pub date: i64,
    pub media: Vec<Media>,
    #[serde(default)]
    pub share: Option<Share>,
    pub reply: Option<Reply>,
    pub reactions: Vec<Reaction>,
    pub edited: bool,
    /// The id this client gave it when sending, to match the echo.
    pub client_id: Option<String>,
    /// What the message was, when it carries something this client does
    /// not read: Instagram's own words for it when it gave some.
    #[serde(default)]
    pub unsupported: Option<String>,
    /// Not written by the sender but what happened in the chat ("Ann named
    /// the group"): `text` has the same words.
    #[serde(default)]
    pub service: Option<ServiceEvent>,
    /// Sent on from another chat.
    #[serde(default)]
    pub forwarded: bool,
    /// A card: a post, a reel, a story, a mention or a reaction in one, a
    /// link. Whether there are words besides, `text` says.
    #[serde(default)]
    pub wordless: bool,
    /// The people the text names.
    #[serde(default)]
    pub mentions: Vec<Named>,
}

/// A name in a message's text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Named {
    /// In UTF-16 units, with the "@".
    pub offset: i32,
    pub length: i32,
    /// By user id; "" for everybody in the chat.
    pub user: String,
}

/// A page of a chat's history, newest first; `cursor` fetches older
/// messages.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HistoryPage {
    pub messages: Vec<Message>,
    pub cursor: Option<String>,
    /// The chat's pinned messages, by id, on its newest page; `None` where
    /// Instagram did not say.
    pub pinned: Option<Vec<String>>,
    /// The group's admins, on the same page.
    pub admins: Option<Vec<String>>,
}

/// The connection to Instagram's live updates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Connection {
    Connecting,
    Ready,
    /// Lost; the client reconnects by itself after a pause.
    Waiting,
}

/// One live change, as `crates/telegram`'s `LiveEvent` names them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LiveEvent {
    /// A new message, incoming or sent from any device.
    Message {
        message: Box<Message>,
    },
    Edited {
        chat_id: String,
        message_id: String,
        text: String,
    },
    Deleted {
        chat_id: String,
        message_id: String,
    },
    /// A message's reactions changed; `reactions` is the new full list.
    Reactions {
        chat_id: String,
        message_id: String,
        reactions: Vec<Reaction>,
    },
    /// Someone read the chat up to a time.
    Read {
        chat_id: String,
        user_id: String,
        /// Unix seconds.
        date: i64,
    },
    Chat {
        chat_id: String,
        change: ChatChange,
    },
    /// Messages were pinned in a chat, or their pins taken off.
    Pins {
        chat_id: String,
        pinned: Vec<String>,
        unpinned: Vec<String>,
    },
    /// This account marked the chat as unread on another device.
    MarkedUnread {
        chat_id: String,
    },
    Connection {
        state: Connection,
    },
}
