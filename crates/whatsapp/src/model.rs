//! What this crate gives its caller: the account, its chats, their messages
//! and media, and the live updates. The shapes follow the page model in
//! `crates/telegram` (`Chat`, `ChatPreview`, `Message`, `Media`, `Reply`,
//! `Reaction`, `AuthStep`, `LiveEvent`) so that mapping them is one step.
//!
//! Ids are WhatsApp's own: a chat id is the chat's JID without a device
//! (`15551234567@s.whatsapp.net`, `1203…@g.us`, `1203…@newsletter`, or
//! `…@lid` for a person known only by their LID), and a message id is the
//! message's WhatsApp id, unique within its chat.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// What the chat with oneself is called. WhatsApp's apps say "Message
/// yourself"; the page's word is Saved Messages.
pub const SAVED_MESSAGES: &str = "Saved Messages";

/// What kind of chat it is, in the glossary's words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChatKind {
    /// A one-to-one chat with another person.
    Dialog,
    /// A group, including a community's groups and its announcement group.
    Group,
    /// A WhatsApp Channel (a newsletter): a broadcast chat.
    Channel,
    /// "Message yourself": the dialog with this account's own number.
    Saved,
}

/// The logged-in account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    /// The account's phone-number JID, without a device.
    pub id: String,
    /// The account's LID, when the server has given one.
    pub lid: Option<String>,
    /// The account's WhatsApp name (its push name), "" until known.
    pub name: String,
    /// The phone number, with a leading `+`.
    pub phone: String,
}

/// One row of the chat list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Chat {
    pub id: String,
    pub title: String,
    pub kind: ChatKind,
    /// The last message's text, or what it carries ("Photo", "Voice
    /// message"); "" when the chat has no message here yet.
    pub text: String,
    /// `text` is the app's own words, not what somebody wrote.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub label: bool,
    /// Who wrote it, in a group ("" for this account, and when unknown).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub last_by: String,
    /// Their id, as [`Sender`]'s.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub last_by_id: String,
    /// It is this account's.
    #[serde(default)]
    pub last_outgoing: bool,
    /// It is somebody else's and has no word of their own: sent on, or a
    /// link alone.
    #[serde(default)]
    pub last_shared: bool,
    /// The last message's time (Unix seconds), or the chat's own time.
    pub date: i64,
    /// Unread incoming messages, as WhatsApp counts them.
    pub unread: u32,
    /// How many of the unread messages name this account.
    #[serde(default)]
    pub mentions: u32,
    /// Marked unread by hand.
    pub marked_unread: bool,
    /// Pinned to the top of the chat list.
    pub pinned: bool,
    /// In WhatsApp's archive rather than the main list.
    pub archived: bool,
    /// Notifications are off.
    pub muted: bool,
    /// A community's group (or its announcement group): the community's id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub community: Option<String>,
    /// In no list: a community itself (the phone shows it as a folder of its
    /// groups; it has no messages of its own), or a channel this account
    /// looked into and does not follow (`channels.rs`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    /// What is typed but not sent, on this device (WhatsApp syncs none).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub draft: String,
    /// The other side has read this account's messages up to this time
    /// (Unix seconds); 0 when none is read.
    #[serde(default)]
    pub read_outbox: i64,
    /// The last message's ticks when this account sent it;
    /// [`Receipt::None`] when it is incoming or there is none.
    #[serde(default = "no_receipt")]
    pub receipt: Receipt,
    /// How long new messages stay (seconds): WhatsApp's disappearing
    /// messages. 0 when off or not known.
    #[serde(default)]
    pub auto_delete: u32,
    /// The file number of its picture; `None` when it has none.
    #[serde(default)]
    pub photo: Option<i64>,
    /// Why this account cannot write there: a group only admins write in,
    /// or one it is no longer in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub closed: Option<crm_chat_core::Closed>,
    /// The account's lists it is in, by their numbers here (`lists.rs`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub folders: Vec<i32>,
}

impl Chat {
    /// Whether it is in the chat list.
    pub fn listed(&self) -> bool {
        !self.hidden
    }
}

fn no_receipt() -> Receipt {
    Receipt::None
}

/// A message's author.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sender {
    /// The author's JID (phone number or LID), without a device.
    pub id: String,
    /// The author's name as this account knows it: the address-book name,
    /// else their WhatsApp name, else their phone number.
    pub name: String,
}

/// The message a reply answers, as WhatsApp quotes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reply {
    pub message_id: String,
    /// The quoted message's author.
    pub sender: String,
    /// The author's JID; "" where the quote does not say.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sender_id: String,
    /// The quoted text, or what the quoted message carries.
    pub text: String,
    /// It is what the message carries: the app's own words.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub label: bool,
}

/// One emoji on a message: how many put it there, and whether this account
/// did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reaction {
    pub emoji: String,
    pub count: u32,
    pub chosen: bool,
}

/// How far an outgoing message got: WhatsApp's ticks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Receipt {
    /// Not sent yet: this client was not connected when it was written, and
    /// sends it once it is.
    Pending,
    /// Incoming, or not known.
    None,
    /// The server has it (one tick).
    Sent,
    /// It reached the other side's phone (two ticks).
    Delivered,
    /// The other side read it (two blue ticks).
    Read,
    /// The other side played the voice or video message.
    Played,
}

impl Receipt {
    pub(crate) fn code(self) -> i64 {
        match self {
            Receipt::Pending => -1,
            Receipt::None => 0,
            Receipt::Sent => 1,
            Receipt::Delivered => 2,
            Receipt::Read => 3,
            Receipt::Played => 4,
        }
    }

    pub(crate) fn from_code(code: i64) -> Receipt {
        match code {
            -1 => Receipt::Pending,
            1 => Receipt::Sent,
            2 => Receipt::Delivered,
            3 => Receipt::Read,
            4 => Receipt::Played,
            _ => Receipt::None,
        }
    }
}

/// The media kinds of the page model (`crates/telegram`'s `MediaKind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MediaKind {
    Photo,
    Video,
    /// A video WhatsApp plays as a looping GIF.
    Animation,
    Sticker,
    /// A voice message (WhatsApp's push-to-talk audio, Opus in OGG).
    Voice,
    /// A round video message (WhatsApp's video note).
    VideoNote,
    Audio,
    Document,
}

/// A message's media. The bytes stay on WhatsApp's CDN, encrypted, until
/// [`crate::WhatsApp::download`] fetches and decrypts them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Media {
    pub kind: MediaKind,
    pub mime: String,
    /// Bytes of the decrypted file.
    pub size: u64,
    pub width: u32,
    pub height: u32,
    /// Seconds, for video, voice and audio.
    pub duration: u32,
    /// A document's file name, "" otherwise.
    pub name: String,
    /// The small JPEG preview WhatsApp sends inside the message, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumbnail: Option<Vec<u8>>,
    /// A voice message's loudness over time as WhatsApp sends it (64
    /// samples, 0–100). Empty when the sender sent none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waveform: Vec<u8>,
    /// Shown once, then gone ("view once").
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub view_once: bool,
    /// The pack a sticker is from (`packs.rs`), once it is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set: Option<String>,
}

/// A link's card in a message (`cards.rs`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    pub url: String,
    pub title: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<CardPicture>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardPicture {
    pub width: u32,
    pub height: u32,
    /// The small JPEG within the message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumbnail: Option<Vec<u8>>,
}

/// One message. `text` is the text or the media's caption, its marks
/// (`*bold*`) taken off and said in `entities`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub id: String,
    pub chat_id: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub entities: Vec<crm_chat_core::Entity>,
    /// A grey line, not a message: what happened, `text` in words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service: Option<crm_chat_core::ServiceEvent>,
    /// On top of the chat.
    #[serde(default)]
    pub pinned: bool,
    /// This account starred it.
    #[serde(default)]
    pub starred: bool,
    pub outgoing: bool,
    /// Unix seconds.
    pub date: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sender: Option<Sender>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media: Option<Media>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply: Option<Reply>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reactions: Vec<Reaction>,
    /// How many saw a channel's post, where the server tells.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub views: Option<u32>,
    /// Messages sent together as an album share this id: the album's first
    /// message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album: Option<String>,
    pub edited: bool,
    /// The text before it was edited (its first), as this client received
    /// it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub earlier: Vec<String>,
    /// Deleted for everyone; this client kept what it had received.
    pub deleted: bool,
    /// Nobody deleted it: its disappearing timer ran out (`timers.rs`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub expired: bool,
    /// When its disappearing timer ends (Unix seconds), when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires: Option<i64>,
    pub forwarded: bool,
    /// An outgoing message's ticks.
    pub receipt: Receipt,
    /// A poll, with the votes this client saw; `text` is its question.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub poll: Option<crm_chat_core::Poll>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<crm_chat_core::Location>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card: Option<Card>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub contacts: Vec<crm_chat_core::Contact>,
    /// An event or an invite to a group, as a card.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<crm_chat_core::Card>,
    /// The buttons under it, in rows (`WhatsApp::press_button`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub buttons: Vec<Vec<crm_chat_core::MessageButton>>,
    /// Something this client does not show yet (a call, a shop…): its
    /// WhatsApp name, so the page can say so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unsupported: Option<String>,
}

/// One step of logging in. A linked device logs in by being linked from the
/// phone: WhatsApp → Settings → Linked devices → Link a device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "_tag", rename_all_fields = "camelCase")]
pub enum LoginStep {
    /// A QR code to scan with the phone. `link` is the text the QR code
    /// holds; `png` is the same code drawn as a PNG file. A new code comes
    /// every 20 seconds (the first lasts 60).
    Qr {
        link: String,
        png: PathBuf,
        expires_in: u64,
    },
    /// The 8-character code to type on the phone after "Link with phone
    /// number instead".
    PairCode { code: String, expires_in: u64 },
    /// No QR code is left and none is coming: call
    /// [`crate::WhatsApp::login_again`] for new ones (WhatsApp Web's "Click
    /// to reload the QR code").
    QrExpired,
    /// The phone linked this device.
    LoggedIn { account: Account },
    /// Linking failed.
    Failed { error: String },
}

/// The connection to WhatsApp.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "_tag", rename_all_fields = "camelCase")]
pub enum Connection {
    /// Connected and logged in.
    Ready,
    /// Lost; the client reconnects by itself.
    Reconnecting,
    /// Logged out: unlinked from the phone, or the phone was away too long.
    /// The account must be linked again.
    LoggedOut { reason: String },
    /// Another client with this session took over.
    Replaced,
    /// WhatsApp banned the account for a while.
    Banned { reason: String },
    /// WhatsApp no longer takes this version of the client: the login stands,
    /// and works again once the app is updated.
    Outdated,
    /// WhatsApp turned the connection down for another reason, and the client
    /// gave up.
    Refused { reason: String },
    /// The client is closed.
    Closed,
}

/// One change for the page. Chat ids are WhatsApp chat ids (see the module
/// docs); the page namespaces them by account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "_tag", rename_all_fields = "camelCase")]
pub enum Update {
    Login(LoginStep),
    Connection(Connection),
    /// What the person has to know about the account now, a sentence; empty
    /// once there is nothing.
    Notice {
        text: String,
    },
    /// A new message: incoming, or sent from another of the account's
    /// devices.
    Message {
        message: Box<Message>,
    },
    /// A message sent from this client reached WhatsApp's server.
    Sent {
        message: Box<Message>,
    },
    /// A message's text or caption changed: `text` without its marks, as
    /// in [`Message`].
    Edited {
        chat_id: String,
        message_id: String,
        text: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        entities: Vec<crm_chat_core::Entity>,
    },
    /// Voice or video messages of others were played by this account.
    Played {
        chat_id: String,
        message_ids: Vec<String>,
    },
    /// A message was pinned in its chat, or its pin taken off.
    Pinned {
        chat_id: String,
        message_id: String,
        pinned: bool,
    },
    /// A message is as before but for its star, its card or its buttons:
    /// this account starred it, or someone answered the event it is.
    Extras {
        message: Box<Message>,
    },
    /// A message is as before but for its media: the pack of the sticker it
    /// is became known.
    Media {
        message: Box<Message>,
    },
    /// Who has statuses up changed.
    Statuses,
    /// The account's lists changed: all of them, in their order.
    Folders {
        folders: Vec<crm_chat_core::Folder>,
    },
    /// A poll's votes changed.
    Poll {
        chat_id: String,
        message_id: String,
        poll: Box<crm_chat_core::Poll>,
    },
    /// Messages were deleted. Someone else's deleted for everyone are
    /// `kept` here, marked deleted; this account's own (here or on another
    /// device) are gone.
    Deleted {
        chat_id: String,
        message_ids: Vec<String>,
        kept: bool,
    },
    /// Messages whose disappearing timer ran out: kept, marked deleted and
    /// expired.
    Expired {
        chat_id: String,
        message_ids: Vec<String>,
    },
    /// A person (their dialog) came online or went offline; `last_seen`
    /// (Unix seconds) when they share it.
    Presence {
        chat_id: String,
        online: bool,
        last_seen: Option<i64>,
    },
    /// Someone is typing or recording in a chat, or stopped.
    Activity {
        chat_id: String,
        /// Who: their person key, as a message's sender is named.
        sender: String,
        /// Their name in a group; empty in a dialog.
        name: String,
        activity: Activity,
    },
    /// A message's reactions changed.
    Reactions {
        chat_id: String,
        message_id: String,
        reactions: Vec<Reaction>,
    },
    /// How many saw a channel's post now.
    Views {
        chat_id: String,
        message_id: String,
        views: u32,
    },
    /// Outgoing messages got further: delivered, read or played.
    Receipt {
        chat_id: String,
        message_ids: Vec<String>,
        receipt: Receipt,
    },
    /// A chat-list row changed or is new.
    Chat {
        chat: Chat,
    },
    /// What this account may write in a chat changed.
    Rules {
        chat_id: String,
    },
    /// A chat left the list (deleted on another device, or merged into the
    /// same person's chat under their phone number).
    ChatRemoved {
        chat_id: String,
    },
    /// How far a message's media has gone up: `done` of `total` bytes, under
    /// the file number its message's media has (`upload`; downloads are
    /// reported by the page, which starts them).
    Progress {
        file_id: i64,
        done: u64,
        total: u64,
        upload: bool,
    },
    /// History arrived from the phone: after linking, or for
    /// [`crate::WhatsApp::load_older`]. `progress` is the phone's percentage
    /// when it says one.
    History {
        chats: u32,
        messages: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        progress: Option<u32>,
    },
}

/// What someone is doing in a chat (WhatsApp's chat states).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Activity {
    Typing,
    /// Recording a voice message.
    Recording,
    /// Stopped.
    Idle,
}
