//! Real-time updates the page applies, and the account's connection,
//! folders and presence they carry.

use serde::{Deserialize, Serialize};

use crate::{ChatPreview, Media, Message, Reach, Reaction};

/// One change the page applies. Chat ids are namespaced like everywhere else
/// (`account:chat`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "_tag", rename_all_fields = "camelCase")]
pub enum LiveEvent {
    /// A new message, incoming or sent from any device.
    Message { chat_id: String, message: Message },
    /// Telegram refused a message this account sent; `message` carries the
    /// failure (and its new id).
    SendFailed {
        chat_id: String,
        old_id: String,
        message: Message,
    },
    /// A message this account sent got its server id.
    Sent {
        chat_id: String,
        old_id: String,
        message: Message,
    },
    Edited {
        chat_id: String,
        message_id: String,
        text: String,
        /// The new text's formatting and custom emoji.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        entities: Vec<crate::Entity>,
        #[serde(skip_serializing_if = "Option::is_none")]
        media: Option<Media>,
        /// A poll's new counts, votes or closing (`polls.rs`).
        #[serde(skip_serializing_if = "Option::is_none")]
        poll: Option<crate::Poll>,
        /// The text's link preview: Telegram often adds it after the message
        /// arrives.
        #[serde(rename = "linkPreview", skip_serializing_if = "Option::is_none")]
        link_preview: Option<crate::LinkPreview>,
    },
    /// A message's extras are now these; none: it has no more of them.
    Extras {
        chat_id: String,
        message_id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        extras: Option<Box<crate::Extras>>,
    },
    /// The keyboard a bot shows in a chat; none takes it away.
    Keyboard {
        chat_id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        keyboard: Option<crate::ChatKeyboard>,
    },
    /// A live location moved, was stopped or got a new end (`places.rs`).
    Location {
        chat_id: String,
        message_id: String,
        location: crate::Location,
    },
    Deleted {
        chat_id: String,
        message_ids: Vec<String>,
        /// Of those, the ones this client keeps a copy of (`history.rs`):
        /// they stay, marked deleted.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        kept: Vec<String>,
        /// Of the kept, the ones whose disappearing timer ran out: marked
        /// expired, nobody deleted them.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        expired: Vec<String>,
    },
    /// A message was edited (its text or caption may follow as `Edited`).
    WasEdited { chat_id: String, message_id: String },
    /// A message's reactions changed, or a channel post's number of
    /// comments (`comments`, when the update has it).
    Reactions {
        chat_id: String,
        message_id: String,
        reactions: Vec<Reaction>,
        #[serde(skip_serializing_if = "Option::is_none")]
        comments: Option<i32>,
    },
    /// A forum topic changed: its name, icon or state (`info`, from
    /// `updateForumTopicInfo`), or whether it is pinned, read or muted
    /// (`state`, from `updateForumTopic`) (`threads.rs`).
    Topic {
        chat_id: String,
        topic_id: i32,
        #[serde(skip_serializing_if = "Option::is_none")]
        info: Option<crate::threads::TopicInfo>,
        #[serde(skip_serializing_if = "Option::is_none")]
        state: Option<crate::threads::TopicState>,
    },
    /// A forum topic is there no more: deleted, or not this account's to see.
    TopicGone { chat_id: String, topic_id: i32 },
    /// The client's connection to Telegram.
    Connection { state: Connection },
    /// The account's Telegram folders, in its order.
    Folders { folders: Vec<Folder> },
    /// A message was pinned or unpinned in its chat.
    Pinned {
        chat_id: String,
        message_id: String,
        pinned: bool,
    },
    /// Secret media was opened (here or on another device): its timer runs.
    Opened { chat_id: String, message_id: String },
    /// What may be written in the chat changed, or how long until the next
    /// message: the page asks again (`WriteRules`).
    Rules { chat_id: String },
    /// How many of a group's members are online now; `members` where that
    /// changed too.
    Headcount {
        chat_id: String,
        online: i32,
        #[serde(skip_serializing_if = "Option::is_none")]
        members: Option<i32>,
    },
    /// How many saw a channel's post.
    Views {
        chat_id: String,
        message_id: String,
        views: i32,
    },
    /// The chat-list row changed (last message, unread, receipt, draft).
    Preview { preview: ChatPreview },
    /// A user's presence; `chat_id` is their private chat.
    Status { chat_id: String, status: Presence },
    /// Someone's activity in a chat: "typing…", "recording a voice
    /// message…", or `Cancel` (`typing.rs`).
    Activity(crate::typing::ChatActivity),
    /// Why the account's chats could not be loaded, as a sentence for the
    /// person; empty once they were. `page`: the network's own page for it,
    /// when it wants the person to do something there
    /// (`Connection::ActionRequired`).
    Trouble {
        text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        page: Option<String>,
    },
    /// The account's own note on someone (`PersonNotes`) is another one than
    /// was read: changed on another device, or the first answer was old.
    PersonNote { user: String, text: String },
    /// Where others find this account is another than was said
    /// (`Account::reach`): learnt from the network, or changed.
    Reach { reach: Reach },
    /// The contacts of the phone the account is on changed (`phoneBook`).
    Contacts,
    /// Who has stories changed: one went up, was taken down, or was seen on
    /// another device. The page asks for them again.
    Stories,
    /// How far a download or upload is: `done` of `total` bytes.
    Progress {
        file_id: i32,
        done: i64,
        total: i64,
        upload: bool,
        complete: bool,
    },
    /// "Go to the first message": `loaded` of a chat's messages are on this
    /// device, of about `total` (0 when Telegram does not say); `wait`
    /// seconds Telegram asked to wait, 0 when not waiting (`backfill.rs`).
    HistoryProgress {
        chat_id: String,
        loaded: u64,
        total: u64,
        wait: u64,
    },
    /// The background download of every chat: `done` of `total` chats,
    /// the one it is on ("" between chats), a flood wait in seconds, and
    /// whether this pass is through every chat.
    Backfill {
        done: u32,
        total: u32,
        current: String,
        wait: u64,
        finished: bool,
    },
}

/// How the client is connected, as Telegram apps say it in their title:
/// "Waiting for network…", "Connecting…", "Updating…", or nothing once
/// `Ready`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Connection {
    WaitingForNetwork,
    ConnectingToProxy,
    Connecting,
    Updating,
    Ready,
    /// The network ended this login: it is not tried again, and the account
    /// has to log in anew. What this device kept stays readable.
    LoggedOut,
    /// Another client with this login took over. Like the three below, it is
    /// not tried again until the app starts anew; the login stands.
    Replaced,
    /// The network banned the account for a while.
    Banned,
    /// The network no longer takes this version of the app.
    Outdated,
    /// The network turned the connection down for some other reason.
    Refused,
    /// The network wants the person to do something on its own site first
    /// (a check, a consent, a verification). The login stands; the account
    /// sends nothing until that is done, and then goes on by itself.
    /// `LiveEvent::Trouble` says what and where.
    ActionRequired,
}

/// One of the account's folders: Telegram's "chat folders", WhatsApp's lists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Folder {
    pub id: i32,
    pub title: String,
    /// Telegram's icon name for it ("Custom", "Unread", "Bots", …), or empty.
    pub icon: String,
}

/// A user's last-seen state, as Telegram shares it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "_tag", rename_all_fields = "camelCase")]
pub enum Presence {
    Online,
    /// Unix seconds.
    Offline {
        was_online: i32,
    },
    Recently,
    LastWeek,
    LastMonth,
    /// Longer ago than the network keeps.
    LongAgo,
    /// Not told: the network or the user does not say.
    Hidden,
    /// The account's own online status is off on the network, which then
    /// tells it of nobody's.
    Off,
    /// Whether online status is on could not be read, so nobody's is known.
    Unread,
}
