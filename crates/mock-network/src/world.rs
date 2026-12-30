//! The mock's world: every chat, message and mark of A, B, "A elsewhere"
//! and the third account C, in one place, kept as JSON under the mock's
//! root so a restarted shell finds it as it was.
//!
//! Users are `a`, `b` and `c` ([`A`], [`B`], [`C`]). Account A on the
//! shell's side is a *session* of user `a` (one per logged-in account id);
//! "A elsewhere" is user `a` without a session (another device): it sees
//! A's network state (read marks, pins, drafts) but none of the device's
//! own (ghost-mode reads, kept copies of deleted messages).
//!
//! Chats are keyed by a short name (`b`, `g`, `ch`, …); A's chat ids are
//! `<account>:<key>`, with `~t<topic>` for a forum topic and `~c<post>` for
//! a channel post's comments. Message ids are numbers, per chat, in the
//! order the network took them.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crm_chat_core::{
    Account, Activity, Article, AuthStep, BigEmoji, BotMenu, ButtonAnswer, Chat, ChatActivity,
    ChatKeyboard, ChatKind, ChatPreview, Connection, Contact, Entity, Extras, Forward,
    ForwardOrigin, LinkCard, LinkMedia, LinkPreview, LiveEvent, Location, Media, MediaKind,
    Message, Notice, NoticeGroup, One, Poll, PollOption, Presence, PushAddress, Reach, Reaction,
    Receipt, Reply, Schedule, Sender, Sending,
};
use crm_chat_network::{notices, renewal, Error, Result};
use serde::{Deserialize, Serialize};

use crate::format;
use crate::manners::{self, Sends};
use crate::samples;

/// User A, the account under test (its sessions are the shell's accounts).
pub const A: &str = "a";
/// User B, the other person.
pub const B: &str = "b";
/// User C, the third account: a stranger to A until it writes.
pub const C: &str = "c";

/// A user's display name.
/// What the id of an account that is not A's begins with; the user follows.
const OWN_TOO: &str = "as-";

pub fn name_of(user: &str) -> &'static str {
    match user {
        A => "A",
        B => "B",
        C => "C",
        _ => crate::people::made_up_name(user).unwrap_or("Someone"),
    }
}

/// The chat keys the mock seeds.
pub mod keys {
    /// The plain direct chat of A and B.
    pub const DIRECT: &str = "b";
    /// The end-to-end encrypted direct chat of A and B.
    pub const ENCRYPTED: &str = "b-e2e";
    /// The direct chat of A and C (made when C first writes).
    pub const STRANGER: &str = "c";
    /// The direct chat of B and C (made when C first writes): with
    /// `Setup::b_is_mine` the same stranger wrote to two own accounts.
    pub const STRANGER_TO_B: &str = "c-b";
    /// "Test group": A and B.
    pub const GROUP: &str = "g";
    /// "Test channel": B owns it, A follows it.
    pub const CHANNEL: &str = "ch";
    /// "Test forum": A and B, topics "General" (1) and "Test topic" (2).
    pub const FORUM: &str = "f";
}

/// The notes chat of a user.
pub fn notes_key(user: &str) -> String {
    format!("notes-{user}")
}

// ---------------------------------------------------------------------
// What is kept on disk.

/// How the world behaves; set over the control port.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// How long `updates` waits for something, in ms (25 s, as a network's
    /// long poll).
    pub poll_ms: u64,
    /// How long a (re)connecting account says `Connecting` before `Ready`.
    pub connect_ms: u64,
    /// How long a piece of a file takes to come (`Streaming::file_piece`).
    pub piece_ms: u64,
    /// How long a QR code lives before `poll` shows a new one, in seconds.
    pub qr_seconds: i64,
    /// Messages per history page.
    pub page: usize,
    /// The code a phone login takes.
    pub code: String,
    /// A's two-step password; `None`: no password step.
    pub password: Option<String>,
    /// A phone login asks for an e-mail address first, and sends the code
    /// there.
    pub email: bool,
    /// Whether a chat was ever answered can be found out (`crate::shown`).
    pub talk: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            poll_ms: 25_000,
            connect_ms: 300,
            piece_ms: 0,
            qr_seconds: 10,
            page: 30,
            code: "12345".into(),
            password: None,
            email: false,
            talk: false,
        }
    }
}

/// How the world starts (`reset`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Setup {
    /// Start with A logged out (no session).
    pub logged_out: bool,
    /// A's account id when logged in; `a` by default.
    pub account: Option<String>,
    /// A is logged in twice, as apps before `renewal` allowed: a second,
    /// older account `<account>-twice` of the same user.
    pub twice: bool,
    /// The direct chats with B to seed: `plain`, `encrypted`; `[plain]` by
    /// default.
    pub dialogs: Vec<String>,
    /// A's two-step password.
    pub password: Option<String>,
    /// See [`Settings::email`].
    pub email: bool,
    /// B's account is the person's own as well, in the app beside A's.
    pub b_is_mine: bool,
    /// A starts outside "Test channel".
    pub not_in_channel: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Member {
    /// The newest message this user read (told to the network).
    pub read: u64,
    /// The newest message this user read of each topic, where a topic is read
    /// by itself (`State::reads_topics`).
    #[serde(default)]
    pub topic_reads: BTreeMap<String, u64>,
    /// The newest message that reached this user's device.
    pub delivered: u64,
    pub pinned: bool,
    pub pin_seq: u64,
    pub archived: bool,
    pub muted: bool,
    /// When `muted` ends by itself; 0 never.
    #[serde(default)]
    pub muted_until: i32,
    #[serde(default)]
    pub notices: crm_chat_core::NoticeLevel,
    pub marked_unread: bool,
    /// The network counts this user's unread messages no further than this,
    /// and says of more only that there are more.
    #[serde(default)]
    pub counts_to: Option<i32>,
    /// This user's chat list says that there is a newest message, and in
    /// which topic, and not what it is, as Discord's does.
    #[serde(default)]
    pub wordless: bool,
    pub draft: String,
    /// What the user is doing in the chat, as the others see it.
    pub activity: Option<Activity>,
    /// How many activity reports (including stops) the user sent here.
    pub activity_reports: u32,
    /// Up to which message the user had read at which time, in order
    /// (`crate::extras`).
    #[serde(default)]
    pub reads: Vec<(u64, i32)>,
    /// Out of the user's list until the chat's next message: a private
    /// chat it deleted, or one the other side opened and has not written
    /// in yet.
    #[serde(default)]
    pub hidden: bool,
    /// Held apart as spam (`crate::spam`).
    #[serde(default)]
    pub spam: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PollData {
    pub question: String,
    pub options: Vec<String>,
    pub anonymous: bool,
    pub multiple: bool,
    pub quiz: bool,
    pub correct: Option<i32>,
    pub explanation: String,
    pub closed: bool,
    /// Closes by itself at this time; 0 never.
    #[serde(default)]
    pub close_date: i32,
    /// More about it, and its pictures (`crate::extras`).
    #[serde(default)]
    pub about: String,
    #[serde(default)]
    pub photo: Option<Media>,
    #[serde(default)]
    pub option_photos: Vec<Option<Media>>,
    /// Others may add options; who added which, by its place.
    #[serde(default)]
    pub open: bool,
    #[serde(default)]
    pub added: BTreeMap<i32, String>,
    #[serde(default)]
    pub voted_at: BTreeMap<String, i32>,
    /// Each voter's chosen options.
    pub votes: BTreeMap<String, Vec<i32>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Msg {
    pub id: u64,
    pub from: String,
    pub text: String,
    pub entities: Vec<Entity>,
    pub date: i32,
    pub media: Option<Media>,
    pub reply_to: Option<u64>,
    pub forward: Option<Forward>,
    pub album: Option<String>,
    pub edited: bool,
    pub earlier: Vec<String>,
    pub deleted: bool,
    /// Who deleted it for everyone; "" for the network (a timer).
    pub deleted_by: Option<String>,
    pub hidden_for: BTreeSet<String>,
    /// Each user's reactions.
    pub reactions: BTreeMap<String, BTreeSet<String>>,
    pub poll: Option<PollData>,
    #[serde(default)]
    pub location: Option<Location>,
    #[serde(default)]
    pub contacts: Vec<Contact>,
    pub scheduled: Option<Schedule>,
    pub silent: bool,
    /// Who played it (voice, round video).
    pub listened: BTreeSet<String>,
    /// Who opened it (view-once media).
    pub opened: BTreeSet<String>,
    /// Destroyed at this time once opened (view-once media).
    pub destroy_at: Option<i32>,
    pub thread: Option<String>,
    /// Sent and not with the network yet: only A's device has it, marked
    /// sending, under an id of its own (`manners::waiting_id`).
    pub pending: bool,
    /// Pending until its upload ends or the network answers, and not only
    /// because A's network is lost.
    #[serde(default)]
    pub uploading: bool,
    /// Why the network refused it: it stays pending, marked failed.
    #[serde(default)]
    pub failed: Option<String>,
    /// The way it went (`crate::carriage`).
    #[serde(default)]
    pub carriage: Option<crm_chat_core::Carriage>,
    /// What happened, for a grey line (`crate::service`).
    #[serde(default)]
    pub service: Option<crm_chat_core::ServiceEvent>,
    /// A kind the client cannot show, by name.
    #[serde(default)]
    pub unshown: Option<String>,
    /// For a copy in someone's notes: the chat it was forwarded from.
    pub saved_from: Option<String>,
    pub pinned: bool,
    /// A's star.
    #[serde(default)]
    pub starred: bool,
    pub link_media: Option<LinkMedia>,
    /// The link's card, and what was asked for it (`crate::extras`).
    #[serde(default)]
    pub link_preview: Option<LinkPreview>,
    #[serde(default)]
    pub link_card: Option<LinkCard>,
    #[serde(default)]
    pub extras: Extras,
    /// All of an article that came cut short.
    #[serde(default)]
    pub whole: Option<Article>,
    /// What the bot answers to its buttons, and those A pressed.
    #[serde(default)]
    pub answers: BTreeMap<String, ButtonAnswer>,
    #[serde(default)]
    pub pressed: Vec<String>,
    /// Its pin told the members.
    #[serde(default)]
    pub pin_notice: bool,
    /// Deleted by the chat's auto-delete timer at this time.
    pub expires: Option<i32>,
    /// `crate::chat_view`.
    #[serde(default)]
    pub extra: crate::chat_view::Extra,
}

/// The gap between one message id of a chat and the next, as TDLib's: a
/// message the server has is a multiple of 2^20, and the ids between are
/// for sends under way (`manners::waiting_id`). Other networks' ids are made
/// from these (`manners::shown_id`).
pub const ID_STEP: u64 = 1 << 20;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatData {
    pub key: String,
    pub kind: ChatKind,
    /// Groups and channels; a dialog is titled by the other member's name.
    pub title: String,
    pub username: String,
    pub description: String,
    pub dialog: Option<String>,
    pub members: Vec<String>,
    pub owner: String,
    pub messages: Vec<Msg>,
    pub next_id: u64,
    pub users: BTreeMap<String, Member>,
    pub auto_delete: i32,
    pub forum: bool,
    pub topics: BTreeMap<i32, String>,
    pub discussion: Option<String>,
    /// The user for whom the chat is a message request, until accepted.
    pub request_for: Option<String>,
    /// The chat keeps its content from being forwarded.
    #[serde(default)]
    pub protected: bool,
    /// The way its messages go, once set, and whether its sender takes no
    /// answers (`crate::carriage`).
    #[serde(default)]
    pub carriage: Option<crm_chat_core::Carriage>,
    #[serde(default)]
    pub one_way: bool,
    #[serde(default)]
    pub encrypted: bool,
    /// The SIM card taken for it (`crate::sims`).
    #[serde(default)]
    pub sim: Option<String>,
    /// Who may do what in it (`crate::groups`).
    #[serde(default)]
    pub rights: crate::groups::Rights,
    /// Its links, tags, topics' states and the like (`crate::rooms`).
    #[serde(default)]
    pub room: crate::rooms::Room,
    /// The other side is a bot: what it offers, the word A started it with,
    /// and the keyboard it shows (`crate::extras`).
    #[serde(default)]
    pub bot: Option<BotMenu>,
    #[serde(default)]
    pub started: Option<String>,
    #[serde(default)]
    pub keyboard: Option<ChatKeyboard>,
    pub last_seq: u64,
    /// The one of A's accounts whose chat it is; all of them otherwise
    /// (`crate::heavy`).
    #[serde(default)]
    pub account: Option<String>,
    /// Its photo's file, and the tiny picture shown until that is here.
    #[serde(default)]
    pub photo: Option<i32>,
    #[serde(default)]
    pub mini: Option<String>,
    /// The folders it is in (`SessionData::folders`).
    #[serde(default)]
    pub folders: Vec<i32>,
}

impl ChatData {
    pub(crate) fn new(
        key: &str,
        kind: ChatKind,
        title: &str,
        members: &[&str],
        owner: &str,
    ) -> Self {
        Self {
            key: key.into(),
            kind,
            title: title.into(),
            username: String::new(),
            description: String::new(),
            dialog: None,
            members: members.iter().map(|m| (*m).to_owned()).collect(),
            owner: owner.into(),
            messages: Vec::new(),
            next_id: ID_STEP,
            users: members
                .iter()
                .map(|m| ((*m).to_owned(), Member::default()))
                .collect(),
            auto_delete: 0,
            forum: false,
            topics: BTreeMap::new(),
            discussion: None,
            request_for: None,
            protected: false,
            carriage: None,
            one_way: false,
            encrypted: false,
            sim: None,
            rights: Default::default(),
            room: crate::rooms::Room::default(),
            bot: None,
            started: None,
            keyboard: None,
            last_seq: 0,
            account: None,
            photo: None,
            mini: None,
            folders: Vec::new(),
        }
    }

    pub fn msg(&self, id: u64) -> Option<&Msg> {
        self.messages.iter().find(|m| m.id == id)
    }

    pub(crate) fn msg_mut(&mut self, id: u64) -> Result<&mut Msg> {
        self.messages
            .iter_mut()
            .find(|m| m.id == id)
            .ok_or_else(|| Error::new(format!("No message {id}")))
    }

    fn member(&mut self, user: &str) -> &mut Member {
        self.users.entry(user.to_owned()).or_default()
    }

    /// The other members.
    pub(crate) fn others<'a>(&'a self, user: &'a str) -> impl Iterator<Item = &'a String> + 'a {
        self.members.iter().filter(move |m| m.as_str() != user)
    }

    /// Whether `who` can have it: any user, and of A's accounts its own.
    pub fn is_of(&self, who: Who) -> bool {
        match (&self.account, who.account) {
            (Some(of), Some(account)) => of == account,
            _ => true,
        }
    }

    pub fn title_for(&self, user: &str) -> String {
        match self.kind {
            ChatKind::Dialog if !self.title.is_empty() => self.title.clone(),
            ChatKind::Dialog => self
                .others(user)
                .next()
                .map_or("Deleted account", |u| name_of(u))
                .into(),
            ChatKind::Saved => "Saved Messages".into(),
            _ => self.title.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileData {
    pub name: String,
    pub mime: String,
    pub size: u64,
    /// Under `<root>/files`.
    pub path: String,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackData {
    pub id: String,
    pub name: String,
    pub title: String,
    /// File id and emoji of each sticker.
    pub stickers: Vec<(i32, String)>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SessionData {
    pub account: String,
    pub ghost: bool,
    /// The app has the account stay hidden (`Network::stay_hidden`): it
    /// does not show online. What the app asks for is told all the same.
    #[serde(default)]
    pub hidden: bool,
    pub push: Option<PushAddress>,
    /// Reads this device made without telling the network (ghost mode).
    pub local_read: BTreeMap<String, u64>,
    /// Kept deleted messages this device forgot (`<key>/<id>`).
    pub cleared: BTreeSet<String>,
    /// The session was ended on the network (logged out elsewhere).
    pub logged_out: bool,
    /// Chats (and threads) whose whole history this device fetched: Go to
    /// first message finds it there at once, as TDLib's database does.
    #[serde(default)]
    pub fetched: BTreeSet<String>,
    /// Big files this device has downloaded whole: asked for again, they
    /// are there at once, as in TDLib's files.
    #[serde(default)]
    pub downloaded: BTreeSet<i32>,
    /// When it was added here (`Account::added`).
    #[serde(default)]
    pub added: i64,
    /// Its user and title, where it is not plain A, and its folders'
    /// titles, whose ids count from 1 (`crate::heavy`).
    #[serde(default)]
    pub user: String,
    #[serde(default)]
    pub title: String,
    /// Its username and number, where it is not plain A.
    #[serde(default)]
    pub reach: Reach,
    #[serde(default)]
    pub folders: Vec<String>,
    /// What the folders made here hold, and the order of all of them
    /// (`crate::rooms`).
    #[serde(default)]
    pub folder_rules: BTreeMap<i32, crm_chat_core::FolderRules>,
    #[serde(default)]
    pub folder_order: Vec<i32>,
    /// Words kept for its answers (`crate::quick`).
    #[serde(default)]
    pub quick_replies: Vec<crm_chat_core::QuickReply>,
}

/// What [`State::own_account`] makes.
#[derive(Debug, Clone, Deserialize)]
pub struct OwnAccount {
    pub id: String,
    pub title: String,
    #[serde(flatten)]
    pub reach: Reach,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LoginData {
    /// The number it began with, as the app sent it.
    #[serde(default)]
    pub phone: String,
    /// `qr`, `code`, `email`, `emailCode`, `password`, `window`, `emoji` (to pick on the phone,
    /// after the window), `pair` (`link` is the code to type on the phone),
    /// `failed`.
    pub step: String,
    pub link: String,
    pub link_at: i64,
    pub links: u32,
    pub approved: bool,
    /// The address of the step `emailCode`, as it shows.
    #[serde(default)]
    pub address: String,
    /// The emoji of the step `emoji`; "" while the phone has not answered.
    #[serde(default)]
    pub emoji: String,
}

/// As Google Messages says it (crates/gmessages).
const OTHER_EMOJI: &str =
    "Another emoji was tapped on the phone. Log in again, and tap the one shown here";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct World {
    pub settings: Settings,
    pub clock_offset: i64,
    pub seq: u64,
    pub next_file: i32,
    pub chats: BTreeMap<String, ChatData>,
    pub sessions: BTreeMap<String, SessionData>,
    /// Whether B and C are online (A's is its sessions').
    pub online: BTreeMap<String, bool>,
    /// When A was last online.
    /// Who never sees A online (`OnlineStatus::hide_online`).
    #[serde(default)]
    pub a_hidden_from: BTreeSet<String>,
    pub a_seen: i32,
    #[serde(default)]
    pub own_status: crm_chat_core::OwnStatus,
    pub files: BTreeMap<i32, FileData>,
    pub packs: Vec<PackData>,
    /// A's installed packs.
    pub installed: BTreeSet<String>,
    pub recent_stickers: Vec<i32>,
    pub logins: BTreeMap<String, LoginData>,
    /// Accounts whose session was made anew from their own (`cloneLogin`).
    pub cloned: BTreeSet<String>,
    pub background: bool,
    pub backfill_done: u32,
    /// Upload parts: name to (path under `<root>/uploads`, bytes so far).
    pub uploads: BTreeMap<String, u64>,
    pub next_upload: u64,
    pub next_chat: u64,
    /// The animation one-emoji messages of `samples::ANIMATED_EMOJI` come
    /// with (0 before it is stored).
    #[serde(default)]
    pub emoji_animation: i32,
    /// Who is whose friend, who asked, follows or blocked whom
    /// (`crate::people`).
    #[serde(default)]
    pub relations: crate::people::Relations,
    /// Profile photos, stories and posts (`crate::stories`).
    #[serde(default)]
    pub social: crate::stories::Social,
    /// A's accounts that may send SMS and MMS (`crate::carriage`).
    #[serde(default)]
    pub carrier_texts: BTreeSet<String>,
    /// The contacts of A's phone (`crate::phone_book`).
    #[serde(default)]
    pub phone_book: Vec<crm_chat_core::Contact>,
    /// Saved GIFs and the quick reaction (`crate::chat_view`).
    #[serde(default)]
    pub kept: crate::chat_view::Kept,
    /// Mentions, kept messages, notes and plans (`crate::inbox`).
    #[serde(default)]
    pub found: crate::inbox::Found,
    /// Groups kept together (`crate::communities`).
    #[serde(default)]
    pub communities: Vec<crate::communities::Roof>,
    /// The phone has no RCS now (`crate::carriage`).
    #[serde(default)]
    pub rcs_off: bool,
    /// The phone's SIM cards (`crate::sims`).
    #[serde(default)]
    pub sims: Vec<crm_chat_core::SimCard>,
    /// Devices, privacy, password, proxies and the like (`crate::settings`).
    #[serde(default)]
    pub account_settings: crate::settings::AccountSettings,
    /// The network's own speech recogniser (`crate::speech`).
    #[serde(default)]
    pub speech: crate::speech::Speech,
    /// Made by `crate::heavy`: written to disk only when asked.
    #[serde(default)]
    pub heavy: bool,
}

// ---------------------------------------------------------------------
// What lives only while the process does.

/// A session's connection and its queue of live events.
#[derive(Debug)]
pub struct SessionRt {
    pub open: bool,
    pub opened_at: Instant,
    pub dropped: bool,
    pub queue: VecDeque<LiveEvent>,
    pub last_conn: Option<Connection>,
    /// What the network wants the person to do on its own site first.
    pub action: Option<RequiredAction>,
    /// The page has not heard of `action` (or its end) yet.
    pub action_news: bool,
    /// `OnlineStatus::set_online`; `None` until asked.
    pub online: Option<bool>,
}

impl Default for SessionRt {
    fn default() -> Self {
        Self {
            open: false,
            opened_at: Instant::now(),
            dropped: false,
            queue: VecDeque::new(),
            last_conn: None,
            action: None,
            action_news: false,
            online: None,
        }
    }
}

impl SessionRt {
    /// Nothing goes in or out: the network is lost, or waits for the person.
    pub fn cut(&self) -> bool {
        self.dropped || self.action.is_some()
    }
}

/// The network wants the person to do something on its own site before it
/// serves the account again.
#[derive(Debug, Clone)]
pub struct RequiredAction {
    pub text: String,
    pub page: String,
    /// The person did it; the app finds out when it looks.
    pub done: bool,
}

/// A push the mock made: for its account, to its address.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PushRecord {
    pub seq: u64,
    pub account: String,
    pub endpoint: Option<String>,
    pub payload: String,
    pub date: i32,
}

/// What a push carries (the payload, as JSON text). `kind`: `message` (a
/// new message), `update` (read, edited or deleted elsewhere: the chat's
/// group as it stands, maybe with no notices: take it down) or `wake`
/// (nothing: connect and ask `notices`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PushPayload {
    pub mock: u32,
    pub kind: String,
    pub account: String,
    #[serde(default)]
    pub chat_id: Option<String>,
    #[serde(default)]
    pub groups: Vec<PushGroup>,
}

/// A `NoticeGroup` that also decodes.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PushGroup {
    pub account: String,
    pub group: i32,
    pub chat_id: String,
    pub title: String,
    pub is_group: bool,
    #[serde(default)]
    pub one: Option<One>,
    pub notices: Vec<PushNotice>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PushNotice {
    pub id: i32,
    pub date: i32,
    pub sender: String,
    #[serde(default)]
    pub thread: Option<String>,
    pub text: String,
    #[serde(default)]
    pub label: bool,
    pub silent: bool,
}

impl From<NoticeGroup> for PushGroup {
    fn from(group: NoticeGroup) -> Self {
        Self {
            account: group.account,
            group: group.group,
            chat_id: group.chat_id,
            title: group.title,
            is_group: group.is_group,
            one: group.one,
            notices: group
                .notices
                .into_iter()
                .map(|n| PushNotice {
                    id: n.id,
                    date: n.date,
                    sender: n.sender,
                    thread: n.thread,
                    text: n.text,
                    label: n.label,
                    silent: n.silent,
                })
                .collect(),
        }
    }
}

impl From<PushGroup> for NoticeGroup {
    fn from(group: PushGroup) -> Self {
        Self {
            account: group.account,
            group: group.group,
            chat_id: group.chat_id,
            title: group.title,
            is_group: group.is_group,
            one: group.one,
            notices: group
                .notices
                .into_iter()
                .map(|n| Notice {
                    id: n.id,
                    date: n.date,
                    sender: n.sender,
                    sender_id: String::new(),
                    thread: n.thread,
                    text: n.text,
                    label: n.label,
                    silent: n.silent,
                })
                .collect(),
        }
    }
}

#[derive(Debug, Default)]
pub struct Runtime {
    pub sessions: HashMap<String, SessionRt>,
    pub pushes: Vec<PushRecord>,
    pub push_seq: u64,
    /// Pushes to hand to a local HTTP endpoint, after the lock is let go.
    pub deliveries: Vec<(String, String)>,
    /// Sends the network answers a moment later: account, chat, message.
    pub going: Vec<(String, String, u64)>,
    /// The next sends from A's device the network refuses, and why.
    pub refusals: VecDeque<String>,
    /// It says so at once, whichever network it is: an error of the send.
    pub refuses_at_once: bool,
    /// How long the next sends from A's device take to reach the network: an
    /// app that closes meanwhile never sent them.
    pub slow_sends: VecDeque<std::time::Duration>,
    /// What else of A's device the network refuses next (`edit`, `delete`,
    /// `pin`, `react`, `bio`), and why.
    pub refused: VecDeque<(String, String)>,
    /// How much `crate::heavy`'s traffic came so far.
    pub traffic: usize,
    /// What goes wrong with the files A's device asks for.
    pub file_fault: Option<FileFault>,
}

/// Each file's first requests go wrong: the network answers an error, or
/// bytes that are no file at all.
#[derive(Debug)]
pub struct FileFault {
    /// How many requests of each file.
    pub times: usize,
    /// The error the network answers; none: it answers broken bytes.
    pub error: Option<String>,
    /// The requests so far, by file.
    pub asked: HashMap<i32, usize>,
}

impl FileFault {
    /// Whether this request of `file_id` goes wrong too.
    pub fn strikes(&mut self, file_id: i32) -> bool {
        let asked = self.asked.entry(file_id).or_default();
        *asked += 1;
        *asked <= self.times
    }
}

/// Who looks: a user, and for A the session (this device) if any.
#[derive(Debug, Clone, Copy)]
pub struct Who<'a> {
    pub user: &'a str,
    pub account: Option<&'a str>,
}

impl<'a> Who<'a> {
    /// The account `as-b` is B's own, for a person who has B's account beside
    /// A's (`Setup::b_is_mine`); every other one is A's.
    pub fn device(account: &'a str) -> Self {
        Self {
            user: account.strip_prefix(OWN_TOO).unwrap_or(A),
            account: Some(account),
        }
    }

    pub fn user(user: &'a str) -> Self {
        Self {
            user,
            account: None,
        }
    }
}

/// What a new message carries.
#[derive(Debug, Clone, Default)]
pub struct Content {
    pub text: String,
    pub entities: Vec<Entity>,
    pub media: Option<Media>,
    pub reply_to: Option<u64>,
    pub forward: Option<Forward>,
    pub album: Option<String>,
    pub poll: Option<PollData>,
    pub location: Option<Location>,
    pub contacts: Vec<Contact>,
    pub schedule: Option<Schedule>,
    pub silent: bool,
    pub service: Option<crm_chat_core::ServiceEvent>,
    pub unshown: Option<String>,
    pub saved_from: Option<String>,
    pub link_preview: Option<LinkPreview>,
    pub link_card: Option<LinkCard>,
    pub extras: Extras,
    pub whole: Option<Article>,
    pub answers: BTreeMap<String, ButtonAnswer>,
    /// A big file whose upload takes a while: the message stays pending
    /// (only A has it, marked sending) until `State::finish_upload`.
    pub uploading: bool,
    pub extra: crate::chat_view::Extra,
}

impl Content {
    /// Text with its markdown made entities.
    pub fn text(source: &str) -> Self {
        Self::parsed(format::parse(source))
    }

    /// Text a person writes on `network`, with its marks made entities.
    pub fn written(network: crm_chat_core::Network, source: &str) -> Self {
        Self::parsed(format::parse_on(network, source))
    }

    fn parsed((text, entities): (String, Vec<Entity>)) -> Self {
        Self {
            text,
            entities,
            ..Self::default()
        }
    }
}

/// The world and the process's own state, behind one lock.
pub struct State {
    /// The network the mock poses as.
    pub pose: crm_chat_core::Network,
    pub root: PathBuf,
    pub world: World,
    pub rt: Runtime,
}

fn system_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

fn bad(text: impl Into<String>) -> Error {
    Error::new(text)
}

/// A message id from the page.
pub fn mid(id: &str) -> Result<u64> {
    // A story is never marked read, played or opened: that would tell its
    // author this account saw it (docs/plans/people.md). Fail loudly.
    if id.starts_with("story:") {
        let text = format!(
            "Story {id} was handed to a message call: stories are seen unseen, nothing may mark one"
        );
        eprintln!("mock-network: {text}");
        return Err(bad(text));
    }
    manners::known_id(id)
}

impl State {
    /// The world kept under `root`, or a new one.
    pub fn load(root: &Path, pose: crm_chat_core::Network) -> Self {
        let path = root.join("world.json");
        let world = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<World>(&bytes).ok());
        let mut state = Self {
            pose,
            root: root.to_owned(),
            world: World::default(),
            rt: Runtime::default(),
        };
        match world {
            Some(world) => state.world = world,
            None => state.reset(&Setup::default()),
        }
        state
    }

    /// Writes the world to `<root>/world.json` (a new file, then renamed).
    pub fn save(&self) {
        let _ = std::fs::create_dir_all(&self.root);
        let path = self.root.join("world.json");
        let temp = self.root.join("world.json.tmp");
        if let Ok(bytes) = serde_json::to_vec(&self.world) {
            if std::fs::write(&temp, bytes).is_ok() {
                let _ = std::fs::rename(&temp, &path);
            }
        }
    }

    pub fn now(&self) -> i32 {
        (system_now() + self.world.clock_offset) as i32
    }

    // -----------------------------------------------------------------
    // Setup.

    /// A new world: the seeded chats, A logged in (unless `logged_out`).
    pub fn reset(&mut self, setup: &Setup) {
        let settings = Settings {
            password: setup.password.clone(),
            email: setup.email,
            ..Settings::default()
        };
        self.world = World {
            settings,
            next_file: 1,
            ..World::default()
        };
        self.rt = Runtime::default();
        let _ = std::fs::remove_dir_all(self.root.join("files"));
        let _ = std::fs::remove_dir_all(self.root.join("uploads"));
        self.world.online.insert(B.into(), true);
        self.world.online.insert(C.into(), true);
        self.world.a_seen = self.now();

        let dialogs = if setup.dialogs.is_empty() {
            vec!["plain".to_owned()]
        } else {
            setup.dialogs.clone()
        };
        for dialog in dialogs {
            let key = if dialog == "encrypted" {
                keys::ENCRYPTED
            } else {
                keys::DIRECT
            };
            let mut chat = ChatData::new(key, ChatKind::Dialog, "", &[A, B], A);
            chat.dialog = Some(dialog);
            chat.username = "b_mock".into();
            self.world.chats.insert(key.into(), chat);
        }
        // Somebody who is neither of the person's own accounts writes there.
        let in_group: &[&str] = if setup.b_is_mine { &[A, B, C] } else { &[A, B] };
        let mut group = ChatData::new(keys::GROUP, ChatKind::Group, "Test group", in_group, B);
        group.username = "test_group".into();
        self.world.chats.insert(keys::GROUP.into(), group);
        let channel_members: &[&str] = if setup.not_in_channel { &[B] } else { &[B, A] };
        let mut channel = ChatData::new(
            keys::CHANNEL,
            ChatKind::Channel,
            "Test channel",
            channel_members,
            B,
        );
        channel.username = "test_channel".into();
        channel.description = "The mock network's test channel".into();
        channel.discussion = Some(keys::CHANNEL.into());
        self.world.chats.insert(keys::CHANNEL.into(), channel);
        let mut forum = ChatData::new(keys::FORUM, ChatKind::Group, "Test forum", &[A, B], B);
        forum.username = "test_forum".into();
        forum.forum = true;
        forum.topics.insert(1, "General".into());
        forum.topics.insert(2, "Test topic".into());
        self.world.chats.insert(keys::FORUM.into(), forum);
        for user in [A, B, C] {
            let key = notes_key(user);
            let chat = ChatData::new(&key, ChatKind::Saved, "Saved Messages", &[user], user);
            self.world.chats.insert(key, chat);
        }
        // The channel has a post, read by A.
        let _ = self.post(
            Who::user(B),
            keys::CHANNEL,
            None,
            Content::text("Welcome to the test channel"),
        );
        let last = self.world.chats[keys::CHANNEL].next_id - ID_STEP;
        if let Some(channel) = self.world.chats.get_mut(keys::CHANNEL) {
            channel.member(A).read = last;
        }
        self.seed_packs();
        self.world.relations = crate::people::Relations::seeded();
        self.seed_social();
        if !setup.logged_out {
            let account = setup.account.clone().unwrap_or_else(|| A.into());
            let twice = setup.twice.then(|| (format!("{account}-twice"), 1));
            let too = setup.b_is_mine.then(|| (format!("{OWN_TOO}{B}"), 3));
            for (account, added) in [(account, 2)].into_iter().chain(twice).chain(too) {
                self.world.sessions.insert(
                    account.clone(),
                    SessionData {
                        account,
                        added,
                        ..SessionData::default()
                    },
                );
            }
        }
        self.rt.pushes.clear();
    }

    fn seed_packs(&mut self) {
        let mut stickers = Vec::new();
        for (index, emoji) in ["😺", "🐶", "🦊"].into_iter().enumerate() {
            let bytes = samples::png(128, 128, index as u8 + 3);
            let id = self.store_bytes(&format!("sticker{index}.png"), "image/png", &bytes);
            stickers.push((id, emoji.to_owned()));
        }
        self.world.packs.push(PackData {
            id: format::CUSTOM_EMOJI.2.into(),
            name: "test_pack".into(),
            title: "Test pack".into(),
            stickers,
        });
        let bytes = samples::png(128, 128, 9);
        let id = self.store_bytes("other.png", "image/png", &bytes);
        self.world.packs.push(PackData {
            id: "other_pack".into(),
            name: "other_pack".into(),
            title: "Other pack".into(),
            stickers: vec![(id, "🌵".into())],
        });
        self.world.emoji_animation =
            self.store_bytes("emoji.tgs", "application/x-tgsticker", &samples::tgs());
    }

    /// Adds `count` older-looking messages, alternately from B and A, all
    /// read and delivered, to the chat (for paging).
    pub fn seed_history(&mut self, key: &str, count: usize) -> Result<()> {
        let now = self.now();
        let chat = self.chat_mut(key)?;
        let members = chat.members.clone();
        for n in 0..count {
            let from = if n % 2 == 0 {
                members.iter().find(|m| m.as_str() != A).cloned()
            } else {
                Some(A.to_owned())
            }
            .unwrap_or_else(|| A.to_owned());
            let id = chat.next_id;
            chat.next_id += ID_STEP;
            chat.messages.push(Msg {
                id,
                from,
                text: format!("history {}", n + 1),
                date: now - (count - n) as i32,
                ..Msg::default()
            });
        }
        let last = chat.next_id - ID_STEP;
        for member in members {
            let m = chat.member(&member);
            m.read = last;
            m.delivered = last;
        }
        self.world.seq += 1;
        let seq = self.world.seq;
        self.chat_mut(key)?.last_seq = seq;
        self.refresh(key);
        Ok(())
    }

    // -----------------------------------------------------------------
    // Lookups.

    pub fn chat(&self, key: &str) -> Result<&ChatData> {
        self.world
            .chats
            .get(key)
            .ok_or_else(|| bad(format!("No chat {key}")))
    }

    pub fn chat_mut(&mut self, key: &str) -> Result<&mut ChatData> {
        self.world
            .chats
            .get_mut(key)
            .ok_or_else(|| bad(format!("No chat {key}")))
    }

    /// A session of A, logged in.
    pub fn session(&self, account: &str) -> Result<&SessionData> {
        self.world
            .sessions
            .get(account)
            .ok_or_else(|| bad(format!("No account {account}")))
    }

    pub(crate) fn session_mut(&mut self, account: &str) -> Result<&mut SessionData> {
        self.world
            .sessions
            .get_mut(account)
            .ok_or_else(|| bad(format!("No account {account}")))
    }

    /// The chat key and thread an A chat id names.
    pub fn parse_chat(&self, account: &str, chat_id: &str) -> Result<(String, Option<String>)> {
        let rest = chat_id
            .strip_prefix(account)
            .and_then(|r| r.strip_prefix(':'))
            .ok_or_else(|| bad(format!("Not a chat of {account}: {chat_id}")))?;
        let (key, thread) = match rest.split_once('~') {
            Some((key, thread)) => (key, Some(thread.to_owned())),
            None => (rest, None),
        };
        self.chat(key)?;
        Ok((key.to_owned(), thread))
    }

    /// The id `who` knows the chat by.
    pub fn chat_id(who: Who, key: &str, thread: Option<&str>) -> String {
        let base = match who.account {
            Some(account) => format!("{account}:{key}"),
            None => key.to_owned(),
        };
        match thread {
            Some(thread) => format!("{base}~{thread}"),
            None => base,
        }
    }

    pub fn online(&self, user: &str) -> bool {
        if user == A {
            return self.a_online();
        }
        self.world.online.get(user).copied().unwrap_or(false)
    }

    /// Whether A's client is connected anywhere (and shows online).
    pub fn a_connected(&self) -> bool {
        self.rt
            .sessions
            .iter()
            .any(|(account, rt)| rt.open && !rt.cut() && self.logged_in(account))
    }

    fn a_online(&self) -> bool {
        self.rt.sessions.iter().any(|(account, rt)| {
            rt.open
                && !rt.cut()
                && rt.online != Some(false)
                && self
                    .world
                    .sessions
                    .get(account)
                    .is_some_and(|s| !s.ghost && !s.hidden && !s.logged_out)
        })
    }

    pub fn logged_in(&self, account: &str) -> bool {
        self.world
            .sessions
            .get(account)
            .is_some_and(|s| !s.logged_out)
    }

    /// A user's presence as others see it.
    pub fn presence(&self, user: &str) -> Presence {
        if user == A && !self.a_shows_activity() {
            Presence::Hidden
        } else if self.online(user) {
            Presence::Online
        } else if user == A {
            Presence::Offline {
                was_online: self.world.a_seen,
            }
        } else {
            Presence::Offline {
                was_online: self.now() - 60,
            }
        }
    }

    pub(crate) fn read_mark(&self, chat: &ChatData, who: Who) -> u64 {
        let network = chat.users.get(who.user).map_or(0, |m| m.read);
        let local = who
            .account
            .and_then(|a| self.world.sessions.get(a))
            .and_then(|s| s.local_read.get(&chat.key).copied())
            .unwrap_or(0);
        network.max(local)
    }

    /// Whether each topic of the forum has a read mark of its own, apart from
    /// the forum's: on Telegram reading one says nothing of the other
    /// (measured with `integration/networks/examples/forum_read.rs`).
    pub(crate) fn reads_topics(&self, chat: &ChatData) -> bool {
        chat.forum && self.pose == crm_chat_core::Network::Telegram
    }

    /// The mark that message `m` is read by: its topic's or the chat's.
    fn mark_for(&self, chat: &ChatData, who: Who, m: &Msg) -> u64 {
        self.topic_mark(chat, who, m.thread.as_deref().unwrap_or("t1"))
    }

    /// How far `who` has read the topic `thread` of a forum.
    pub(crate) fn topic_mark(&self, chat: &ChatData, who: Who, thread: &str) -> u64 {
        if !self.reads_topics(chat) {
            return self.read_mark(chat, who);
        }
        let member = chat.users.get(who.user);
        let network = member.and_then(|m| m.topic_reads.get(thread).copied());
        let local = who
            .account
            .and_then(|a| self.world.sessions.get(a))
            .and_then(|s| s.local_read.get(&format!("{}~{thread}", chat.key)).copied());
        network.max(local).unwrap_or(0)
    }

    /// Whether its chat's auto-delete timer took the message.
    fn expired(&self, m: &Msg) -> bool {
        m.deleted
            && m.deleted_by.as_deref() == Some("")
            && m.expires.is_some_and(|expires| expires <= self.now())
    }

    fn kept_for(&self, chat: &ChatData, m: &Msg, who: Who) -> bool {
        let Some(account) = who.account else {
            return false;
        };
        crate::poses::has(self.pose, crm_chat_network::vocabulary::KEPT)
            && (m.from != who.user || self.expired(m))
            && m.deleted_by.as_deref() != Some(who.user)
            && !self
                .world
                .sessions
                .get(account)
                .is_some_and(|s| s.cleared.contains(&format!("{}/{}", chat.key, m.id)))
    }

    /// Whether `who` sees the message in the chat, or in `thread`.
    pub fn visible(&self, chat: &ChatData, m: &Msg, who: Who, thread: Option<&str>) -> bool {
        // On its way from A's device: nobody else has it, A elsewhere neither.
        if m.scheduled.is_some() || (m.pending && (m.from != who.user || who.account.is_none())) {
            return false;
        }
        if m.hidden_for.contains(who.user) {
            return false;
        }
        match thread {
            Some(thread) => {
                if m.thread.as_deref() != Some(thread) {
                    return false;
                }
            }
            None => {
                if m.thread.as_deref().is_some_and(|t| t.starts_with('c')) {
                    return false;
                }
            }
        }
        !m.deleted || self.kept_for(chat, m, who)
    }

    pub(crate) fn unread(&self, chat: &ChatData, who: Who, thread: Option<&str>) -> i32 {
        self.unread_messages(chat, who, thread).count() as i32
    }

    /// An unread count as `who` is told it, and whether there may be more
    /// (`Member::counts_to`).
    pub(crate) fn told_unread(chat: &ChatData, who: Who, unread: i32) -> (i32, bool) {
        match chat.users.get(who.user).and_then(|m| m.counts_to) {
            Some(most) if unread > most => (most.max(1), true),
            _ => (unread, false),
        }
    }

    pub(crate) fn unread_messages<'a>(
        &'a self,
        chat: &'a ChatData,
        who: Who<'a>,
        thread: Option<&'a str>,
    ) -> impl Iterator<Item = &'a Msg> {
        chat.messages.iter().filter(move |m| {
            let mark = self.mark_for(chat, who, m);
            m.id > mark && m.from != who.user && !m.deleted && self.visible(chat, m, who, thread)
        })
    }

    fn receipt_of(&self, chat: &ChatData, m: &Msg) -> Receipt {
        // Not with the network: no tick (the page shows its own clock).
        if m.pending {
            return Receipt::None;
        }
        let mut others = chat.others(&m.from).peekable();
        if others.peek().is_none() {
            return Receipt::Read;
        }
        let (mut read, mut delivered) = (false, false);
        for other in others {
            let member = chat.users.get(other).cloned().unwrap_or_default();
            read |= self.mark_for(chat, Who::user(other), m) >= m.id;
            delivered |= member.delivered >= m.id;
        }
        if read {
            Receipt::Read
        } else if delivered {
            Receipt::Delivered
        } else {
            Receipt::Sent
        }
    }

    /// Whether [`Self::line_of`] is the app's own words.
    fn is_label(m: &Msg) -> bool {
        m.service.is_some() || m.text.is_empty() || m.unshown.as_ref() == Some(&m.text)
    }

    /// The text a chat list shows for a message.
    fn line_of(m: &Msg) -> String {
        if let Some(service) = &m.service {
            return crate::service::words(m, service);
        }
        if !m.text.is_empty() {
            return m.text.clone();
        }
        if let Some(poll) = &m.poll {
            return format!("📊 {}", poll.question);
        }
        if let Some(location) = &m.location {
            return location.line();
        }
        if let Some(contact) = m.contacts.first() {
            return contact.line();
        }
        match m.media.as_ref().map(|media| media.kind) {
            Some(MediaKind::Photo) => "Photo",
            Some(MediaKind::Video) => "Video",
            Some(MediaKind::Animation) => "GIF",
            Some(MediaKind::Sticker) => "Sticker",
            Some(MediaKind::Voice) => "Voice message",
            Some(MediaKind::VideoNote) => "Video message",
            Some(MediaKind::Audio) => "Music",
            Some(MediaKind::Document) => "File",
            None => "",
        }
        .into()
    }

    /// "Read up to this message" as the posed network says it: Telegram's
    /// ids are in order; the others say up to when
    /// (`crm_chat_core::ReadMark`).
    pub(crate) fn mark_of(&self, chat: &ChatData, read: u64) -> String {
        if read == 0 {
            String::new()
        } else if self.pose == crm_chat_core::Network::Telegram {
            read.to_string()
        } else {
            let read = chat.messages.iter().rev().find(|m| m.id <= read);
            read.map_or_else(String::new, |m| format!("@{}", m.date))
        }
    }

    /// How far this account has read, for `read_inbox`: Discord says it by a
    /// message id, as its ids are in order too.
    pub(crate) fn inbox_mark(&self, chat: &ChatData, read: u64) -> String {
        if read != 0 && self.pose == crm_chat_core::Network::Discord {
            manners::shown_id(self.pose, read)
        } else {
            self.mark_of(chat, read)
        }
    }

    /// What the chat is for every member, unless the posed network has no
    /// such id.
    pub(crate) fn one_of(&self, chat: &ChatData, user: &str) -> Option<One> {
        if self.pose == crm_chat_core::Network::GoogleMessages {
            return None;
        }
        match chat.kind {
            ChatKind::Saved => None,
            // The encrypted chat stands beside the plain one.
            ChatKind::Dialog => One::with_by(
                chat.others(user).next()?.clone(),
                if chat.key.ends_with("-e2e") { "e" } else { "" },
            ),
            ChatKind::Group | ChatKind::Channel => One::group(&chat.key),
        }
    }

    /// The chat's row as `who` sees it.
    pub fn preview(&self, chat: &ChatData, who: Who) -> ChatPreview {
        let last = chat
            .messages
            .iter()
            .rev()
            .find(|m| !m.deleted && self.visible(chat, m, who, None));
        let member = chat.users.get(who.user).cloned().unwrap_or_default();
        let read_outbox = chat
            .others(who.user)
            .filter_map(|o| chat.users.get(o).map(|m| m.read))
            .max()
            .unwrap_or(0);
        // In none of `who`'s lists (not a member, say): no place, as
        // TDLib's chat with no positions.
        let order = if !self.listed(chat, who.user) {
            0
        } else if member.pinned {
            // Above any date's.
            (i64::MAX as u64 / 10) * 9 + member.pin_seq
        } else {
            // As Telegram's: the last message's date in the upper half, so
            // that its chats sort among another network's. Never 0 while
            // listed, so an empty chat keeps its row.
            let date = last.map_or(0, |m| m.date.max(0) as u64);
            (date << 32) + chat.last_seq.max(1)
        };
        let (unread, unread_at_least) = Self::told_unread(chat, who, self.unread(chat, who, None));
        let date = last.map_or(0, |m| m.date);
        let newest = last;
        let last = last.filter(|_| !member.wordless);
        ChatPreview {
            id: Self::chat_id(who, &chat.key, None),
            text: last.map(Self::line_of).unwrap_or_default(),
            label: last.is_some_and(Self::is_label),
            by: match last {
                Some(m) if m.service.is_none() => {
                    ChatPreview::by(&chat.kind, m.from == who.user, || {
                        name_of(&m.from).to_owned()
                    })
                }
                _ => None,
            },
            by_id: match last {
                Some(m) if m.service.is_none() => {
                    ChatPreview::by_id(&chat.kind, m.from == who.user, || {
                        format!("user:{}", m.from)
                    })
                }
                _ => String::new(),
            },
            date,
            unread,
            unread_at_least,
            receipt: match last {
                Some(m) if m.from == who.user => self.receipt_of(chat, m),
                _ => Receipt::None,
            },
            draft: member.draft.clone(),
            photo: chat.photo.or_else(|| self.photo_on_row(chat, who)),
            mini: chat.mini.clone(),
            title: chat.title_for(who.user),
            kind: chat.kind,
            pinned: member.pinned,
            archived: member.archived,
            order: order.to_string(),
            muted: member.muted && !(1..=self.now()).contains(&member.muted_until),
            folders: chat.folders.clone(),
            marked_unread: member.marked_unread,
            read_outbox: self.mark_of(chat, read_outbox),
            auto_delete: chat.auto_delete,
            can_delete_for_all: chat.kind == ChatKind::Dialog || chat.owner == who.user,
            forum: chat.forum,
            thread: newest.and_then(|m| m.thread.clone()),
            thread_name: newest
                .and_then(|m| m.thread.as_deref()?.strip_prefix('t')?.parse().ok())
                .and_then(|topic: i32| chat.topics.get(&topic).cloned()),
            scheduled: chat
                .messages
                .iter()
                .any(|m| m.scheduled.is_some() && m.from == who.user),
            carriage: self.carriage_of(chat),
            closed: self.closed_for(chat, who),
            sim: self.sim_of(chat).cloned(),
            encrypted: chat.encrypted
                && self.carriage_of(chat) == Some(crm_chat_core::Carriage::Rcs),
            // "@a" is A's; no other mention is made here.
            mentions: if who.user == A
                && crate::poses::has(self.pose, crm_chat_network::vocabulary::MENTIONS)
            {
                self.unread_messages(chat, who, None)
                    .filter(|m| format::mentions_a(&m.entities))
                    .count() as i32
            } else {
                0
            },
            read_inbox: self.inbox_mark(chat, self.read_mark(chat, who)),
            reactions: self.unseen_reactions(chat, who),
            badge: chat.room.badge,
            bot: self.says_bot(chat),
            mute_for_good: self.mutes_for_good(chat),
            service_line: newest.is_some_and(crate::shown::is_line),
            shared: newest
                .is_some_and(|m| m.from != who.user && self.view_message(chat, m, who).is_shared()),
            one: self.one_of(chat, who.user),
        }
    }

    /// Whether the posed network says that the other side is a bot: the
    /// others' clients are not told.
    pub(crate) fn says_bot(&self, chat: &ChatData) -> bool {
        use crm_chat_core::Network::{Discord, Telegram};
        chat.bot.is_some() && matches!(self.pose, Telegram | Discord)
    }

    /// Whether the chat is in `user`'s list.
    pub fn listed(&self, chat: &ChatData, user: &str) -> bool {
        chat.members.iter().any(|m| m == user)
            && chat.request_for.as_deref() != Some(user)
            && !chat.users.get(user).is_some_and(|m| m.hidden || m.spam)
            && (chat.kind != ChatKind::Saved || !chat.messages.is_empty())
    }

    /// `who`'s chat list, first first.
    pub fn previews(&self, who: Who) -> Vec<ChatPreview> {
        let mut rows: Vec<_> = self
            .world
            .chats
            .values()
            .filter(|chat| chat.is_of(who) && self.listed(chat, who.user))
            .map(|chat| self.preview(chat, who))
            .collect();
        rows.sort_by(|x, y| {
            let key = |p: &ChatPreview| p.order.parse::<u64>().unwrap_or(0);
            key(y).cmp(&key(x))
        });
        rows
    }

    fn view_poll(poll: &PollData, user: &str, now: i32) -> Poll {
        let closed = poll.closed || (poll.close_date > 0 && poll.close_date <= now);
        let total = poll.votes.len() as i32;
        let voted = poll.votes.contains_key(user);
        let mine = poll.votes.get(user).cloned().unwrap_or_default();
        let options = poll
            .options
            .iter()
            .enumerate()
            .map(|(index, text)| {
                let index = index as i32;
                let voters = poll.votes.values().filter(|v| v.contains(&index)).count() as i32;
                PollOption {
                    id: index,
                    text: text.clone(),
                    entities: Vec::new(),
                    voters,
                    percent: if total == 0 { 0 } else { voters * 100 / total },
                    chosen: mine.contains(&index),
                    pending: false,
                    media: poll.option_photos.get(index as usize).cloned().flatten(),
                    by: poll.added.get(&index).map(|user| Sender {
                        id: format!("user:{user}"),
                        name: name_of(user).into(),
                    }),
                }
            })
            .collect();
        let shown = poll.quiz && (voted || closed);
        Poll {
            id: String::new(),
            question: poll.question.clone(),
            question_entities: Vec::new(),
            options,
            total,
            anonymous: poll.anonymous,
            multiple: poll.multiple,
            quiz: poll.quiz,
            correct: if shown {
                poll.correct.into_iter().collect()
            } else {
                Vec::new()
            },
            explanation: if shown {
                poll.explanation.clone()
            } else {
                String::new()
            },
            explanation_entities: Vec::new(),
            closed,
            // As TDLib: only a vote that was cast, while the poll is open.
            revocable: voted && !poll.quiz && !closed,
            hidden_results: false,
            restricted: String::new(),
            close_date: poll.close_date,
            about: poll.about.clone(),
            media: poll.photo.clone(),
            can_add: crate::extras::takes_options(poll, closed),
        }
    }

    fn reactions_of(m: &Msg, user: &str) -> Vec<Reaction> {
        let mut counts: BTreeMap<&str, (i32, bool)> = BTreeMap::new();
        for (reactor, emojis) in &m.reactions {
            for emoji in emojis {
                let entry = counts.entry(emoji.as_str()).or_default();
                entry.0 += 1;
                entry.1 |= reactor == user;
            }
        }
        counts
            .into_iter()
            .map(|(emoji, (count, chosen))| Reaction {
                emoji: emoji.into(),
                count,
                chosen,
                custom: None,
            })
            .collect()
    }

    /// The message as `who` sees it.
    pub fn view_message(&self, chat: &ChatData, m: &Msg, who: Who) -> Message {
        let outgoing = m.from == who.user;
        // The other side's ids are the world's own.
        let shown = |id: u64| match who.account {
            Some(_) => manners::shown_id(self.pose, id),
            None => id.to_string(),
        };
        let media = m.media.clone().map(|mut media| {
            media.listened = if outgoing {
                m.listened.iter().any(|u| u != &m.from) || m.opened.iter().any(|u| u != &m.from)
            } else {
                m.listened.contains(who.user)
            };
            if m.deleted && media.secret {
                media.destroyed = true;
            }
            if m.deleted {
                media.kept = true;
            }
            media
        });
        let reply = self.answered(chat, m).map(|(original, elsewhere)| Reply {
            message_id: shown(original.id),
            chat_id: elsewhere.map_or_else(String::new, |key| Self::chat_id(who, key, None)),
            sender: name_of(&original.from).into(),
            sender_id: format!("user:{}", original.from),
            text: match &m.extra.quote {
                Some(quote) => quote.text.clone(),
                None if original.deleted => String::new(),
                None => Self::line_of(original),
            },
            label: m.extra.quote.is_none() && Self::is_label(original),
            quoted: m.extra.quote.is_some(),
        });
        let comments = (chat.kind == ChatKind::Channel && m.thread.is_none()).then(|| {
            let thread = format!("c{}", m.id);
            chat.messages
                .iter()
                .filter(|c| c.thread.as_deref() == Some(&thread) && !c.deleted)
                .count() as i32
        });
        let mut message = Message {
            id: if m.failed.is_some() {
                manners::failed_id(self.pose, m.id)
            } else if m.pending && !(m.uploading && self.told_id(m)) {
                manners::waiting_id(self.pose, m.id)
            } else {
                shown(m.id)
            },
            text: m.text.clone(),
            label: m.service.is_some() || m.unshown.as_ref() == Some(&m.text),
            typed: None,
            entities: format::shown_on(self.pose, &m.entities),
            big_emoji: (self.world.emoji_animation != 0
                && m.media.is_none()
                && m.entities.is_empty()
                && samples::ANIMATED_EMOJI.contains(&m.text.trim()))
            .then(|| BigEmoji {
                file_id: self.world.emoji_animation,
                mime: "application/x-tgsticker".into(),
                width: 512,
                height: 512,
            }),
            outgoing,
            date: m.date,
            media,
            sending: match &m.failed {
                Some(error) => Some(Sending::Failed {
                    error: error.clone(),
                    retry: Sends::of(self.pose).resends(),
                }),
                None => m.pending.then_some(Sending::Pending),
            },
            sender: Some(Sender {
                id: format!("user:{}", m.from),
                name: name_of(&m.from).into(),
            }),
            reply,
            forward: m.forward.clone().map(|mut forward| {
                if !manners::names_origin(self.pose) {
                    return Forward::default();
                }
                if let Ok(id) = forward.message_id.parse() {
                    forward.message_id = shown(id);
                }
                forward
            }),
            album: m.album.clone(),
            silent: m.silent,
            edited: m.edited,
            reactions: Self::reactions_of(m, who.user),
            earlier: if who.account.is_some() && !outgoing {
                m.earlier.clone()
            } else {
                Vec::new()
            },
            deleted: m.deleted,
            expired: self.expired(m),
            expires: m.expires,
            pinned: m.pinned,
            thread: m.thread.clone(),
            comments,
            poll: m
                .poll
                .as_ref()
                .map(|p| Self::view_poll(p, who.user, self.now())),
            location: m.location.clone(),
            contacts: m.contacts.clone(),
            scheduled: m.scheduled,
            link_preview: m.link_preview.clone(),
            link_media: m.link_media.clone(),
            carriage: m.carriage,
            extras: self.extras_of(chat, m, who),
            service: m.service.clone(),
            unshown: m.unshown.clone(),
            shared: crate::shown::passes_on(m),
            views: chat.room.views.get(&m.id).copied(),
            author: chat.room.signs.then(|| name_of(&m.from).to_owned()),
        };
        message.tell(&format!("user:{}", who.user));
        message
    }

    /// The messages `who` sees in the chat (or thread), oldest first.
    pub fn visible_messages(
        &self,
        key: &str,
        thread: Option<&str>,
        who: Who,
    ) -> Result<Vec<Message>> {
        let chat = self.chat(key)?;
        Ok(chat
            .messages
            .iter()
            .filter(|m| self.visible(chat, m, who, thread))
            .map(|m| self.view_message(chat, m, who))
            .collect())
    }

    /// A page of history: the newest, or the one before `before`.
    pub fn page(
        &self,
        key: &str,
        thread: Option<&str>,
        who: Who,
        before: Option<u64>,
    ) -> Result<Vec<Message>> {
        let chat = self.chat(key)?;
        // Only the page is made for `who`, however long the chat is.
        let mut page: Vec<Message> = chat
            .messages
            .iter()
            .rev()
            .filter(|m| self.visible(chat, m, who, thread))
            .skip_while(|m| before.is_some_and(|before| m.id >= before))
            .take(self.world.settings.page)
            .map(|m| self.view_message(chat, m, who))
            .collect();
        page.reverse();
        Ok(page)
    }

    /// The newest message `who` sees with this text (or matching `test`).
    pub fn find(&self, key: &str, who: Who, test: impl Fn(&Msg) -> bool) -> Option<u64> {
        let chat = self.chat(key).ok()?;
        chat.messages
            .iter()
            .rev()
            .find(|m| !m.deleted && test(m) && self.visible_any_thread(chat, m, who))
            .map(|m| m.id)
    }

    fn visible_any_thread(&self, chat: &ChatData, m: &Msg, who: Who) -> bool {
        self.visible(chat, m, who, m.thread.as_deref())
    }

    // -----------------------------------------------------------------
    // Live events and pushes.

    /// Hands every open session of A an event made for its account.
    /// One that is another user's (`as-b`) hears of that user's chats only.
    pub fn tell_a(&mut self, make: impl Fn(&State, &str) -> Option<LiveEvent>) {
        let accounts: Vec<String> = self
            .rt
            .sessions
            .iter()
            .filter(|(account, rt)| rt.open && self.logged_in(account))
            .map(|(account, _)| account.clone())
            .collect();
        for account in accounts {
            if let Some(event) = make(self, &account).filter(|event| self.concerns(&account, event))
            {
                let event = manners::dressed(self.pose, event);
                if let Some(rt) = self.rt.sessions.get_mut(&account) {
                    rt.queue.push_back(event);
                }
            }
        }
    }

    /// Whether an event is of a chat the account's user is in.
    fn concerns(&self, account: &str, event: &LiveEvent) -> bool {
        let user = Who::device(account).user;
        if user == A {
            return true;
        }
        let told = serde_json::to_value(event).unwrap_or_default();
        let id = ["/chatId", "/preview/id"]
            .iter()
            .find_map(|at| told.pointer(at)?.as_str());
        id.and_then(|id| self.parse_chat(account, id).ok())
            .and_then(|(key, _)| self.world.chats.get(&key))
            .is_none_or(|chat| chat.members.iter().any(|m| m == user))
    }

    /// A is no longer in the chat: its row goes from each of A's sessions'
    /// lists (a preview with no place in any list, as Telegram's `order` 0).
    pub fn unlist_for_a(&mut self, key: &str) {
        self.tell_a(|state, account| {
            let chat = state.world.chats.get(key)?;
            Some(LiveEvent::Preview {
                preview: state.preview(chat, Who::device(account)),
            })
        });
    }

    /// Tells the page of every chat anew.
    pub(crate) fn refresh_all(&mut self) {
        let keys: Vec<String> = self.world.chats.keys().cloned().collect();
        for key in keys {
            self.refresh(&key);
        }
    }

    /// A's chat-list row of the chat changed: tell A's open sessions.
    pub fn refresh(&mut self, key: &str) {
        self.tell_a(|state, account| {
            let chat = state.world.chats.get(key)?;
            let who = Who::device(account);
            if !chat.is_of(who) || !state.listed(chat, who.user) {
                return None;
            }
            Some(LiveEvent::Preview {
                preview: state.preview(chat, Who::device(account)),
            })
        });
    }

    /// The notification group of a chat for an account, as `notices` would
    /// make it now (no notices: take it down).
    pub fn group_now(&self, account: &str, key: &str) -> Option<NoticeGroup> {
        let chat = self.world.chats.get(key)?;
        let who = Who::device(account);
        let preview = self.preview(chat, who);
        if preview.unread > 0
            && !preview.muted
            && chat.kind != ChatKind::Saved
            && self.tells(chat, who)
        {
            let messages = self.page(key, None, who, None).unwrap_or_default();
            Some(notices::group(account, &preview, &messages))
        } else {
            Some(NoticeGroup {
                account: account.into(),
                group: notices::group_of(&preview.id),
                chat_id: preview.id,
                title: preview.title,
                is_group: chat.kind != ChatKind::Dialog,
                one: preview.one,
                notices: Vec::new(),
            })
        }
    }

    /// Records a push for each logged-in session of A that is closed and has
    /// an address: `message` for a new message (not in muted chats),
    /// `update` for a change elsewhere, `wake` for none.
    pub fn push(&mut self, key: Option<&str>, kind: &str) {
        if let Some(key) = key {
            let ours = self
                .world
                .chats
                .get(key)
                .is_some_and(|c| c.members.iter().any(|m| m == A));
            if !ours {
                return;
            }
        }
        let accounts: Vec<String> = self
            .world
            .sessions
            .values()
            .filter(|s| !s.logged_out && s.push.is_some())
            .filter(|s| !self.rt.sessions.get(&s.account).is_some_and(|rt| rt.open))
            .map(|s| s.account.clone())
            .collect();
        for account in accounts {
            let group = key.and_then(|key| self.group_now(&account, key));
            if kind == "message" && group.as_ref().is_some_and(|g| g.notices.is_empty()) {
                continue;
            }
            self.push_to(&account, kind, key, group);
        }
    }

    /// Records one push for `account`.
    pub fn push_to(
        &mut self,
        account: &str,
        kind: &str,
        key: Option<&str>,
        group: Option<NoticeGroup>,
    ) {
        let endpoint = self
            .world
            .sessions
            .get(account)
            .and_then(|s| s.push.as_ref())
            // An FCM token is recorded as `fcm:<token>`; only a Web Push
            // endpoint on this machine is delivered to.
            .map(|address| match address {
                PushAddress::WebPush(address) => address.endpoint.clone(),
                PushAddress::Fcm { fcm } => format!("fcm:{}", fcm.token),
            });
        let payload = PushPayload {
            mock: 1,
            kind: kind.into(),
            account: account.into(),
            chat_id: key.map(|key| Self::chat_id(Who::device(account), key, None)),
            groups: group.into_iter().map(PushGroup::from).collect(),
        };
        let payload = serde_json::to_string(&payload).unwrap_or_default();
        self.rt.push_seq += 1;
        let record = PushRecord {
            seq: self.rt.push_seq,
            account: account.into(),
            endpoint: endpoint.clone(),
            payload: payload.clone(),
            date: self.now(),
        };
        self.rt.pushes.push(record);
        if let Some(endpoint) = endpoint {
            if endpoint.starts_with("http://127.0.0.1") || endpoint.starts_with("http://localhost")
            {
                self.rt.deliveries.push((endpoint, payload));
            }
        }
    }

    // -----------------------------------------------------------------
    // Time passing.

    /// Sends what is due: scheduled messages, auto-deletes, view-once
    /// media whose timer ran out. Answers whether anything changed.
    pub fn tick(&mut self) -> bool {
        let now = self.now();
        let mut due: Vec<(String, u64)> = Vec::new();
        let mut expired: Vec<(String, u64)> = Vec::new();
        for chat in self.world.chats.values() {
            for m in &chat.messages {
                match m.scheduled {
                    Some(Schedule::At { date }) if date <= now => {
                        due.push((chat.key.clone(), m.id));
                    }
                    Some(Schedule::WhenOnline)
                        if chat.kind == ChatKind::Dialog
                            && chat.others(&m.from).any(|o| self.online(o)) =>
                    {
                        due.push((chat.key.clone(), m.id));
                    }
                    _ => {}
                }
                if !m.deleted
                    && (m.expires.is_some_and(|e| e <= now)
                        || m.destroy_at.is_some_and(|d| d <= now))
                {
                    expired.push((chat.key.clone(), m.id));
                }
            }
        }
        let changed = !due.is_empty() || !expired.is_empty();
        for (key, id) in due {
            let _ = self.send_scheduled_now(&key, id);
        }
        for (key, id) in expired {
            if let Some(chat) = self.world.chats.get_mut(&key) {
                if let Ok(m) = chat.msg_mut(id) {
                    m.deleted = true;
                    m.deleted_by = Some(String::new());
                }
            }
            self.tell_a(|state, account| {
                let chat = state.world.chats.get(&key)?;
                let timer = state.expired(chat.msg(id)?);
                Some(LiveEvent::Deleted {
                    chat_id: Self::chat_id(Who::device(account), &key, None),
                    message_ids: vec![id.to_string()],
                    kept: vec![id.to_string()],
                    expired: timer.then(|| id.to_string()).into_iter().collect(),
                })
            });
            self.refresh(&key);
        }
        changed
    }

    // -----------------------------------------------------------------
    // Messages.

    /// Takes a new message from `who` into the chat; answers its id.
    pub fn post(
        &mut self,
        who: Who,
        key: &str,
        thread: Option<String>,
        mut content: Content,
    ) -> Result<u64> {
        let user = who.user.to_owned();
        let told = content.service.is_some();
        // The others' links have their cards too; A's are dressed as A chose.
        if who.account.is_none() && content.link_preview.is_none() {
            content.link_preview = self.card(&content.text, None);
        }
        if self.world.chats.contains_key(key) && !told {
            self.open_for(key, who)?;
        }
        let written_to = match key {
            keys::STRANGER => Some(A),
            keys::STRANGER_TO_B => Some(B),
            _ => None,
        };
        if let Some(to) = written_to.filter(|_| user == C && !self.world.chats.contains_key(key)) {
            let mut chat = ChatData::new(key, ChatKind::Dialog, "", &[to, C], C);
            chat.dialog = Some("plain".into());
            // Written to two own accounts, it is in both lists at once.
            let twice = self.world.sessions.contains_key(&format!("{OWN_TOO}{B}"));
            chat.request_for = (!twice).then(|| to.into());
            self.world.chats.insert(key.into(), chat);
        }
        let now = self.now();
        let sends = who.account.map(|_| Sends::of(self.pose));
        let cut = who
            .account
            .is_some_and(|account| self.rt.sessions.get(account).is_some_and(|rt| rt.cut()));
        // The network has yet to answer: an upload of its own ends itself.
        let later = !cut
            && !content.uploading
            && content.schedule.is_none()
            && (sends.is_some_and(Sends::later) || !self.rt.refusals.is_empty() && sends.is_some());
        let uploading = content.uploading || later;
        let pending = uploading || cut;
        let chat = self.chat_mut(key)?;
        if !chat.members.contains(&user) {
            return Err(bad(format!("{} is not in this chat", name_of(&user))));
        }
        let comment = thread.as_deref().is_some_and(|t| t.starts_with('c'));
        let posts = chat.may(&user, crm_chat_core::AdminRight::Post);
        if chat.kind == ChatKind::Channel && !posts && !comment && !told {
            return Err(bad("You cannot write in this channel"));
        }
        if !comment && !told {
            self.takes(key, who, &content)?;
        }
        // A big file too: its client answers for the whole send, upload and all.
        let at_once = self.rt.refuses_at_once || sends.is_some_and(Sends::refuses_at_once);
        let sending = !cut && content.schedule.is_none() && sends.is_some();
        if sending && at_once && !self.rt.refusals.is_empty() {
            let reason = self.rt.refusals.pop_front().unwrap_or_default();
            return Err(bad(reason));
        }
        let chat = self.chat_mut(key)?;
        if chat.request_for.as_deref() == Some(user.as_str()) {
            chat.request_for = None;
        }
        // A deleted chat, or one opened and not yet written in, is back.
        for (member_user, member) in chat.users.iter_mut() {
            if !pending || *member_user == user {
                member.hidden = false;
            }
        }
        let carriage = self.way_of(self.chat(key)?, content.media.is_some());
        let chat = self.chat_mut(key)?;
        let id = chat.next_id;
        chat.next_id += ID_STEP;
        // A grey line tells what happened to the chat; its timer is for messages.
        let expires =
            (chat.auto_delete > 0 && content.service.is_none()).then(|| now + chat.auto_delete);
        chat.messages.push(Msg {
            id,
            from: user.clone(),
            text: content.text,
            service: content.service,
            unshown: content.unshown,
            entities: content.entities,
            date: now,
            media: content.media,
            reply_to: content.reply_to,
            forward: content.forward,
            album: content.album,
            poll: content.poll.map(|mut poll| {
                // Until it is posted, how long it runs.
                if poll.close_date > 0 {
                    poll.close_date = poll.close_date.saturating_add(now);
                }
                poll
            }),
            location: content.location,
            contacts: content.contacts,
            scheduled: content.schedule,
            silent: content.silent,
            thread,
            pending,
            uploading,
            saved_from: content.saved_from,
            link_preview: content.link_preview,
            link_card: content.link_card,
            extras: content.extras,
            whole: content.whole,
            answers: content.answers,
            expires,
            carriage,
            extra: content.extra,
            ..Msg::default()
        });
        if let Some(schedule) = content.schedule {
            let due = match schedule {
                Schedule::At { date } => date <= now,
                Schedule::WhenOnline => {
                    let chat = self.chat(key)?;
                    chat.kind == ChatKind::Dialog && chat.others(&user).any(|o| self.online(o))
                }
            };
            if due {
                self.send_scheduled_now(key, id)?;
            } else {
                self.refresh(key);
            }
            return Ok(id);
        }
        let account = who.account.unwrap_or_default().to_owned();
        if !pending {
            // The answer says that it is sent: no `Sent` follows (the
            // contract of `Network::send_message`; Messenger does so).
            self.deliver(who, key, id);
            self.tell_first(&account, key, id, sends);
        } else if later && sends == Some(Sends::Told) {
            // Refused: said before the answer, which is the failed message.
            self.refresh(key);
            self.finish_upload(&account, key, id);
        } else {
            self.refresh(key);
            if later {
                self.tell_first(&account, key, id, sends);
                self.rt.going.push((account, key.to_owned(), id));
            }
        }
        Ok(id)
    }

    /// Whether message `m`, on its way, has the network's id already
    /// (`Sends::ToldThenLater`: the phone has it).
    fn told_id(&self, m: &Msg) -> bool {
        Sends::of(self.pose) == Sends::ToldThenLater && m.failed.is_none()
    }

    /// What the page hears of a send before its answer (`Sends`).
    fn tell_first(&mut self, account: &str, key: &str, id: u64, sends: Option<Sends>) {
        match sends {
            Some(Sends::Told | Sends::ToldThenLater) => {
                let old = manners::waiting_id(self.pose, id);
                self.tell_sent(account, key, id, old);
            }
            Some(Sends::EchoedAsSent) => {
                let same = manners::shown_id(self.pose, id);
                self.tell_sent(account, key, id, same);
            }
            Some(Sends::EchoedAsNew) => self.tell_a(|state, acc| {
                if acc != account {
                    return None;
                }
                let chat = state.world.chats.get(key)?;
                let m = chat.msg(id)?;
                let viewer = Who::device(acc);
                let thread = m.thread.as_deref().filter(|t| t.starts_with('c'));
                Some(LiveEvent::Message {
                    chat_id: Self::chat_id(viewer, key, thread),
                    message: state.view_message(chat, m, viewer),
                })
            }),
            _ => {}
        }
    }

    /// The network's no to the next `what` from A's device, if it was told
    /// to say it (`/world/refuse`).
    pub fn refuse(&mut self, what: &str) -> Result<()> {
        let at = self.rt.refused.iter().position(|(name, _)| name == what);
        match at.and_then(|at| self.rt.refused.remove(at)) {
            Some((_, reason)) => Err(bad(reason)),
            None => Ok(()),
        }
    }

    /// The message of A's own that waits, or failed, under the page's
    /// `id`; any other id is what it is.
    pub fn waiting(&self, key: &str, id: u64) -> u64 {
        let own = id - id % ID_STEP;
        let waits = |m: &Msg| m.pending && m.from == A;
        match self.chat(key).ok().and_then(|chat| chat.msg(own)) {
            Some(m) if id != own && waits(m) => own,
            _ => id,
        }
    }

    /// A message this device sent that the network refused is sent again;
    /// `false` when it is none.
    pub fn resend(&mut self, account: &str, key: &str, id: u64) -> Result<bool> {
        self.open_for(key, Who::device(account))?;
        let id = self.waiting(key, id);
        let pose = self.pose;
        let chat = self.chat_mut(key)?;
        let next = chat.next_id;
        let Some(m) = chat.messages.iter_mut().find(|m| m.id == id) else {
            return Err(bad(format!("No message {id}")));
        };
        if m.failed.take().is_none() {
            return Ok(false);
        }
        m.uploading = true;
        if pose != crm_chat_core::Network::Telegram {
            // Goes under the id it has, which `Sent` replaces.
            self.rt.going.push((account.into(), key.into(), id));
            return Ok(true);
        }
        // TDLib makes a new message of it and deletes the failed one.
        let mut again = m.clone();
        again.id = next;
        chat.messages.retain(|m| m.id != id);
        chat.messages.push(again);
        chat.next_id += ID_STEP;
        self.tell_a(|state, acc| {
            let chat = state.world.chats.get(key)?;
            let viewer = Who::device(acc);
            let message = state.view_message(chat, chat.msg(next)?, viewer);
            (acc == account).then(|| LiveEvent::Message {
                chat_id: Self::chat_id(viewer, key, None),
                message,
            })
        });
        self.tell_a(|_, acc| {
            (acc == account).then(|| LiveEvent::Deleted {
                chat_id: Self::chat_id(Who::device(acc), key, None),
                message_ids: vec![manners::failed_id(pose, id)],
                kept: Vec::new(),
                expired: Vec::new(),
            })
        });
        self.rt.going.push((account.into(), key.into(), next));
        Ok(true)
    }

    /// A message the network took: delivery, events, pushes.
    fn deliver(&mut self, who: Who, key: &str, id: u64) {
        self.world.seq += 1;
        let seq = self.world.seq;
        let online: Vec<(String, bool)> = self
            .chat(key)
            .map(|c| c.members.clone())
            .unwrap_or_default()
            .into_iter()
            .map(|m| {
                let on = if m == A {
                    self.a_connected()
                } else {
                    self.online(&m)
                };
                (m, on)
            })
            .collect();
        let user = who.user.to_owned();
        let mut stopped = false;
        if let Ok(chat) = self.chat_mut(key) {
            chat.last_seq = seq;
            for (member, on) in &online {
                if member != &user && *on {
                    chat.member(member).delivered = id;
                }
            }
            let sender = chat.member(&user);
            if sender.activity.take().is_some() && user != A {
                stopped = true;
            }
            if who.account.is_some() {
                sender.draft.clear();
            }
        }
        let thread = self
            .chat(key)
            .ok()
            .and_then(|c| c.msg(id))
            .and_then(|m| m.thread.clone());
        if stopped {
            let name = self.sender_name_in(key, &user);
            self.tell_a(|_, account| {
                Some(LiveEvent::Activity(ChatActivity {
                    chat_id: Self::chat_id(Who::device(account), key, None),
                    sender_id: format!("user:{user}"),
                    name: name.clone(),
                    action: Activity::Cancel,
                }))
            });
        }
        let from_device = who.account.map(str::to_owned);
        self.tell_a(|state, account| {
            if from_device.as_deref() == Some(account) {
                return None;
            }
            let chat = state.world.chats.get(key)?;
            let viewer = Who::device(account);
            if chat.request_for.as_deref() == Some(viewer.user)
                || !chat.members.iter().any(|m| m == viewer.user)
                || !chat.is_of(viewer)
            {
                return None;
            }
            let m = chat.msg(id)?;
            let event_thread = thread.as_deref().filter(|t| t.starts_with('c'));
            Some(LiveEvent::Message {
                chat_id: Self::chat_id(viewer, key, event_thread),
                message: state.view_message(chat, m, viewer),
            })
        });
        self.refresh(key);
        // A's own message is news to another own account (`b_is_mine`).
        if user != A
            || self
                .world
                .sessions
                .keys()
                .any(|id| Who::device(id).user != A)
        {
            self.push(Some(key), "message");
        }
    }

    fn sender_name_in(&self, key: &str, user: &str) -> String {
        match self.chat(key).map(|c| c.kind) {
            Ok(ChatKind::Dialog) => String::new(),
            _ => name_of(user).into(),
        }
    }

    fn send_scheduled_now(&mut self, key: &str, id: u64) -> Result<()> {
        let now = self.now();
        let from = {
            let chat = self.chat_mut(key)?;
            let m = chat.msg_mut(id)?;
            if m.scheduled.is_none() {
                return Ok(());
            }
            m.scheduled = None;
            m.date = now;
            m.from.clone()
        };
        // Sent by the network on A's behalf: every session hears of it.
        self.deliver(Who::user(&from), key, id);
        Ok(())
    }

    /// The pending messages of a session go out (its network is back).
    pub fn flush_pending(&mut self, account: &str) {
        if self.rt.sessions.get(account).is_some_and(|rt| rt.cut()) {
            return;
        }
        let user = Who::device(account).user;
        let mut sent = Vec::new();
        for chat in self.world.chats.values_mut() {
            for m in chat.messages.iter_mut() {
                if m.pending && !m.uploading && m.failed.is_none() && m.from == user {
                    m.pending = false;
                    sent.push((chat.key.clone(), m.id));
                }
            }
        }
        for (key, id) in sent {
            let old = manners::waiting_id(self.pose, id);
            self.tell_sent(account, &key, id, old);
            self.deliver(Who::device(account), &key, id);
        }
    }

    /// A big file's upload ended: the message goes out, as a send does
    /// (`LiveEvent::Sent`, then delivery), unless A's network is lost
    /// meanwhile; then it goes with the other pending sends when it is back.
    pub fn finish_upload(&mut self, account: &str, key: &str, id: u64) {
        let dropped = self.rt.sessions.get(account).is_some_and(|rt| rt.cut());
        let Some(m) = self
            .world
            .chats
            .get_mut(key)
            .and_then(|chat| chat.messages.iter_mut().find(|m| m.id == id))
        else {
            return;
        };
        if !m.uploading {
            return;
        }
        m.uploading = false;
        if dropped {
            return;
        }
        if let Some(reason) = self.rt.refusals.pop_front() {
            m.failed = Some(reason);
            if Sends::of(self.pose) == Sends::ToldThenLater {
                // The same message anew, now failed (`account-kit`'s hub).
                let same = manners::shown_id(self.pose, id);
                self.tell_sent(account, key, id, same);
            } else {
                self.tell_failed(account, key, id);
            }
            self.refresh(key);
            return;
        }
        m.pending = false;
        let old = if self.pose == crm_chat_core::Network::GoogleMessages {
            manners::shown_id(self.pose, id)
        } else {
            manners::waiting_id(self.pose, id)
        };
        self.tell_sent(account, key, id, old);
        self.deliver(Who::device(account), key, id);
    }

    /// Uploads cut off by the app closing go on once it is back, as
    /// TDLib's do: they end now.
    pub fn finish_uploads(&mut self, account: &str) {
        let cut: Vec<(String, u64)> = self
            .world
            .chats
            .values()
            .flat_map(|chat| {
                chat.messages
                    .iter()
                    .filter(|m| m.uploading && m.from == Who::device(account).user)
                    .map(|m| (chat.key.clone(), m.id))
            })
            .collect();
        for (key, id) in cut {
            self.finish_upload(account, &key, id);
        }
    }

    /// Tells the session that sent message `id` that the network has it
    /// (`LiveEvent::Sent`), as follows a send answered `Sending::Pending`
    /// under `old`, or precedes the answer (`Sends`).
    fn tell_sent(&mut self, account: &str, key: &str, id: u64, old: String) {
        self.tell_a(|state, acc| {
            if acc != account {
                return None;
            }
            let chat = state.world.chats.get(key)?;
            let m = chat.msg(id)?;
            let viewer = Who::device(acc);
            let thread = m.thread.as_deref().filter(|t| t.starts_with('c'));
            Some(LiveEvent::Sent {
                chat_id: Self::chat_id(viewer, key, thread),
                old_id: old.clone(),
                message: state.view_message(chat, m, viewer),
            })
        });
    }

    /// Tells the session that the network refused message `id`
    /// (`LiveEvent::SendFailed`).
    fn tell_failed(&mut self, account: &str, key: &str, id: u64) {
        self.tell_a(|state, acc| {
            if acc != account {
                return None;
            }
            let chat = state.world.chats.get(key)?;
            let m = chat.msg(id)?;
            let viewer = Who::device(acc);
            let thread = m.thread.as_deref().filter(|t| t.starts_with('c'));
            Some(LiveEvent::SendFailed {
                chat_id: Self::chat_id(viewer, key, thread),
                old_id: manners::waiting_id(state.pose, id),
                message: state.view_message(chat, m, viewer),
            })
        });
    }

    /// Reads up to `upto` in the chat (for `who`; a device in ghost mode
    /// only here).
    pub fn read(&mut self, who: Who, key: &str, upto: u64) -> Result<()> {
        let ghost = who
            .account
            .and_then(|a| self.world.sessions.get(a))
            .is_some_and(|s| s.ghost);
        let user = who.user.to_owned();
        let now = self.now();
        if ghost {
            return self.read_here(who.account.unwrap_or_default(), key, upto);
        }
        let chat = self.chat_mut(key)?;
        let member = chat.member(&user);
        if upto > member.read {
            member.reads.push((upto, now));
        }
        member.read = member.read.max(upto);
        member.delivered = member.delivered.max(upto);
        member.marked_unread = false;
        self.read_topics(who, key, upto)?;
        self.refresh(key);
        if user == A && who.account.is_none() {
            self.push(Some(key), "update");
        }
        Ok(())
    }

    /// Reads up to `upto` in `thread` of the chat: where a topic is read by
    /// itself the chat's own mark stays.
    pub fn read_in(&mut self, who: Who, key: &str, thread: Option<&str>, upto: u64) -> Result<()> {
        let topic = thread.and_then(|t| t.strip_prefix('t')?.parse::<i32>().ok());
        let (Some(topic), true) = (topic, self.reads_topics(self.chat(key)?)) else {
            return self.read(who, key, upto);
        };
        let session = who.account.and_then(|a| self.world.sessions.get_mut(a));
        let mark = match session.filter(|session| session.ghost) {
            Some(session) => session
                .local_read
                .entry(format!("{key}~t{topic}"))
                .or_default(),
            None => self
                .chat_mut(key)?
                .member(who.user)
                .topic_reads
                .entry(format!("t{topic}"))
                .or_default(),
        };
        *mark = (*mark).max(upto);
        self.topic_changed(key, topic, |_| ())?;
        self.refresh(key);
        Ok(())
    }

    /// The forum was read: this app's client for Telegram then reads its
    /// topics too, which Telegram leaves unread (`crates/telegram`,
    /// `forums.rs`).
    fn read_topics(&mut self, who: Who, key: &str, upto: u64) -> Result<()> {
        let chat = self.chat(key)?;
        if !self.reads_topics(chat) {
            return Ok(());
        }
        let mut topics: Vec<i32> = chat.topics.keys().copied().collect();
        topics.retain(|topic| self.topic_mark(chat, who, &format!("t{topic}")) < upto);
        for topic in topics {
            self.read_in(who, key, Some(&format!("t{topic}")), upto)?;
        }
        Ok(())
    }

    /// Reads up to `upto` in the chat for device `account` alone: nobody else
    /// sees it.
    pub fn read_here(&mut self, account: &str, key: &str, upto: u64) -> Result<()> {
        let session = self.session_mut(account)?;
        let local = session.local_read.entry(key.to_owned()).or_default();
        *local = (*local).max(upto);
        let user = Who::device(account).user;
        self.chat_mut(key)?.member(user).marked_unread = false;
        self.read_topics(Who::device(account), key, upto)?;
        self.refresh(key);
        Ok(())
    }

    /// The newest message of a chat; 0 when it has none.
    pub fn newest(&self, key: &str) -> Result<u64> {
        let last = self
            .chat(key)?
            .messages
            .iter()
            .filter(|m| m.scheduled.is_none() && !m.pending)
            .map(|m| m.id)
            .max();
        Ok(last.unwrap_or(0))
    }

    /// Reads the whole chat.
    pub fn read_all(&mut self, who: Who, key: &str) -> Result<()> {
        let last = self.newest(key)?;
        self.read(who, key, last)
    }

    pub fn edit(&mut self, who: Who, key: &str, id: u64, source: &str) -> Result<Message> {
        let (text, entities) = format::parse_on(self.pose, source);
        {
            let chat = self.chat_mut(key)?;
            let m = chat.msg_mut(id)?;
            if m.from != who.user {
                return Err(bad("Only your own messages can be edited"));
            }
            let old = std::mem::replace(&mut m.text, text.clone());
            if old != text {
                m.earlier.push(old);
            }
            m.entities = entities.clone();
            m.edited = true;
            if let Some(media) = m.media.as_mut() {
                media.caption = text.clone();
            }
        }
        self.message_changed(who, key, id);
        let chat = self.chat(key)?;
        let m = chat.msg(id).ok_or_else(|| bad("gone"))?;
        Ok(self.view_message(chat, m, who))
    }

    /// Tells A's sessions (but the one that made it) that a message changed.
    pub(crate) fn message_changed(&mut self, who: Who, key: &str, id: u64) {
        let from_device = who.account.map(str::to_owned);
        self.tell_a(|state, account| {
            if from_device.as_deref() == Some(account) {
                return None;
            }
            let chat = state.world.chats.get(key)?;
            let m = chat.msg(id)?;
            let viewer = Who::device(account);
            let message = state.view_message(chat, m, viewer);
            Some(LiveEvent::Edited {
                chat_id: Self::chat_id(viewer, key, None),
                message_id: id.to_string(),
                text: message.text,
                entities: message.entities,
                media: message.media,
                poll: message.poll,
                link_preview: message.link_preview,
            })
        });
        self.refresh(key);
        if who.user != A || who.account.is_none() {
            self.push(Some(key), "update");
        }
    }

    pub fn delete(&mut self, who: Who, key: &str, ids: &[u64], revoke: bool) -> Result<()> {
        let mut gone = Vec::new();
        let mut kept = Vec::new();
        let ids: Vec<u64> = ids.iter().map(|id| self.waiting(key, *id)).collect();
        let pose = self.pose;
        {
            let user = who.user.to_owned();
            let chat = self.chat_mut(key)?;
            for id in &ids {
                let index = chat
                    .messages
                    .iter()
                    .position(|m| m.id == *id)
                    .ok_or_else(|| bad(format!("No message {id}")))?;
                let m = &mut chat.messages[index];
                if m.scheduled.is_some() || m.pending {
                    gone.push(if m.failed.is_some() {
                        manners::failed_id(pose, *id)
                    } else if m.pending {
                        manners::waiting_id(pose, *id)
                    } else {
                        id.to_string()
                    });
                    chat.messages.remove(index);
                    continue;
                }
                if revoke {
                    m.deleted = true;
                    m.deleted_by = Some(user.clone());
                    if m.from != A && user != A {
                        kept.push(id.to_string());
                    }
                } else {
                    m.hidden_for.insert(user.clone());
                }
                gone.push(id.to_string());
            }
        }
        let from_device = who.account.map(str::to_owned);
        if revoke || who.user == A {
            self.tell_a(|_, account| {
                if from_device.as_deref() == Some(account) {
                    return None;
                }
                Some(LiveEvent::Deleted {
                    chat_id: Self::chat_id(Who::device(account), key, None),
                    message_ids: gone.clone(),
                    kept: kept.clone(),
                    expired: Vec::new(),
                })
            });
        }
        self.refresh(key);
        if revoke && (who.user != A || who.account.is_none()) {
            self.push(Some(key), "update");
        }
        Ok(())
    }

    pub fn react(&mut self, who: Who, key: &str, id: u64, emoji: &str, add: bool) -> Result<()> {
        // Through the carrier a reaction is a text of its own.
        self.open_for(key, who)?;
        {
            let chat = self.chat_mut(key)?;
            let m = chat.msg_mut(id)?;
            let mine = m.reactions.entry(who.user.to_owned()).or_default();
            if add {
                mine.insert(emoji.to_owned());
            } else {
                mine.remove(emoji);
            }
            if mine.is_empty() {
                m.reactions.remove(who.user);
            }
        }
        let from_device = who.account.map(str::to_owned);
        self.tell_a(|state, account| {
            if from_device.as_deref() == Some(account) {
                return None;
            }
            let chat = state.world.chats.get(key)?;
            let m = chat.msg(id)?;
            Some(LiveEvent::Reactions {
                chat_id: Self::chat_id(Who::device(account), key, None),
                message_id: id.to_string(),
                reactions: Self::reactions_of(m, A),
                comments: None,
            })
        });
        self.reaction_seen(key, id, who.user, add)
    }

    pub fn pin_message(&mut self, who: Who, key: &str, id: u64, pinned: bool) -> Result<()> {
        self.chat_mut(key)?.msg_mut(id)?.pinned = pinned;
        if pinned {
            let message_id = manners::shown_id(self.pose, id);
            self.tell_line(who, key, crm_chat_core::ServiceEvent::Pinned { message_id })?;
        }
        let from_device = who.account.map(str::to_owned);
        self.tell_a(|_, account| {
            if from_device.as_deref() == Some(account) {
                return None;
            }
            Some(LiveEvent::Pinned {
                chat_id: Self::chat_id(Who::device(account), key, None),
                message_id: id.to_string(),
                pinned,
            })
        });
        Ok(())
    }

    /// The newest pinned message `who` sees.
    pub fn pinned_message(&self, key: &str, who: Who) -> Result<Option<Message>> {
        let chat = self.chat(key)?;
        Ok(chat
            .messages
            .iter()
            .rev()
            .find(|m| m.pinned && !m.deleted && self.visible(chat, m, who, None))
            .map(|m| self.view_message(chat, m, who)))
    }

    /// Someone's activity in a chat. A's goes nowhere in ghost mode.
    pub fn activity(&mut self, who: Who, key: &str, action: Activity) -> Result<()> {
        if who.user == A {
            let ghost = who
                .account
                .and_then(|a| self.world.sessions.get(a))
                .is_some_and(|s| s.ghost);
            if ghost {
                return Ok(());
            }
        }
        let user = who.user.to_owned();
        {
            let member = self.chat_mut(key)?.member(&user);
            member.activity_reports += 1;
            member.activity = (action != Activity::Cancel).then_some(action);
        }
        if user != A {
            let name = self.sender_name_in(key, &user);
            self.tell_a(|_, account| {
                Some(LiveEvent::Activity(ChatActivity {
                    chat_id: Self::chat_id(Who::device(account), key, None),
                    sender_id: format!("user:{user}"),
                    name: name.clone(),
                    action,
                }))
            });
        }
        Ok(())
    }

    /// B or C goes online or offline: delivery, presence, sends waiting
    /// for them.
    pub fn set_online(&mut self, user: &str, online: bool) {
        self.world.online.insert(user.to_owned(), online);
        let mut touched = Vec::new();
        if online {
            for chat in self.world.chats.values_mut() {
                if chat.members.iter().any(|m| m == user) {
                    let last = chat
                        .messages
                        .iter()
                        .filter(|m| m.scheduled.is_none() && !m.pending)
                        .map(|m| m.id)
                        .max()
                        .unwrap_or(0);
                    let member = chat.member(user);
                    if member.delivered < last {
                        member.delivered = last;
                        touched.push(chat.key.clone());
                    }
                }
            }
        }
        for key in &touched {
            self.refresh(key);
        }
        self.tell_statuses(Some(user));
        self.tick();
    }

    /// A user's presence as A sees it: nobody's while A's own is off.
    pub fn presence_for_a(&self, user: &str) -> Presence {
        if self.a_shows_activity() {
            self.presence(user)
        } else {
            Presence::Off
        }
    }

    /// Tells A's devices the presence of `user`, or of all A has chats with.
    pub fn tell_statuses(&mut self, user: Option<&str>) {
        let dialogs: Vec<(String, Presence)> = self
            .world
            .chats
            .values()
            .filter(|c| c.kind == ChatKind::Dialog && c.members.iter().any(|m| m == A))
            .filter_map(|c| {
                let other = c.members.iter().find(|m| m.as_str() != A)?;
                user.is_none_or(|user| user == other)
                    .then(|| (c.key.clone(), self.presence_for_a(other)))
            })
            .collect();
        for (key, status) in dialogs {
            self.tell_a(|_, account| {
                Some(LiveEvent::Status {
                    chat_id: Self::chat_id(Who::device(account), &key, None),
                    status: status.clone(),
                })
            });
        }
    }

    /// Plays (voice, round video) a message; nothing in ghost mode.
    pub fn listen(&mut self, who: Who, key: &str, id: u64) -> Result<()> {
        if self.ghost(who) {
            return Ok(());
        }
        self.chat_mut(key)?
            .msg_mut(id)?
            .listened
            .insert(who.user.to_owned());
        self.message_changed(who, key, id);
        Ok(())
    }

    /// Opens view-once media; the network destroys it after its timer.
    /// In ghost mode the sender is not told (and the timer does not run).
    pub fn open_secret(&mut self, who: Who, key: &str, id: u64) -> Result<Message> {
        let ghost = self.ghost(who);
        let now = self.now();
        {
            let m = self.chat_mut(key)?.msg_mut(id)?;
            let after = m
                .media
                .as_ref()
                .and_then(|media| media.destruct.as_ref())
                .map_or(0, |d| d.after);
            if !ghost {
                m.opened.insert(who.user.to_owned());
                m.destroy_at.get_or_insert(now + after.max(1));
            }
        }
        if !ghost {
            let from_device = who.account.map(str::to_owned);
            self.tell_a(|_, account| {
                if from_device.as_deref() == Some(account) {
                    return None;
                }
                Some(LiveEvent::Opened {
                    chat_id: Self::chat_id(Who::device(account), key, None),
                    message_id: id.to_string(),
                })
            });
        }
        let chat = self.chat(key)?;
        let m = chat.msg(id).ok_or_else(|| bad("gone"))?;
        let mut message = self.view_message(chat, m, who);
        if let Some(media) = message.media.as_mut() {
            media.kept = true;
        }
        Ok(message)
    }

    pub fn ghost(&self, who: Who) -> bool {
        who.account
            .and_then(|a| self.world.sessions.get(a))
            .is_some_and(|s| s.ghost)
    }

    /// Changes `user`'s own marks on a chat (pin, archive, mute, unread,
    /// draft); A's open sessions hear of it.
    pub fn set_member(
        &mut self,
        user: &str,
        key: &str,
        change: impl FnOnce(&mut Member, u64),
    ) -> Result<()> {
        self.world.seq += 1;
        let seq = self.world.seq;
        change(self.chat_mut(key)?.member(user), seq);
        self.refresh(key);
        Ok(())
    }

    // -----------------------------------------------------------------
    // Files.

    /// Keeps bytes as a file; answers its id.
    pub fn store_bytes(&mut self, name: &str, mime: &str, bytes: &[u8]) -> i32 {
        let id = self.world.next_file.max(1);
        self.world.next_file = id + 1;
        let dir = self.root.join("files");
        let _ = std::fs::create_dir_all(&dir);
        let path = format!("{id}");
        let _ = std::fs::write(dir.join(&path), bytes);
        self.world.files.insert(
            id,
            FileData {
                name: name.into(),
                mime: mime.into(),
                size: bytes.len() as u64,
                path,
                sha256: samples::sha256(bytes),
            },
        );
        id
    }

    /// Generates a file of `size` bytes; answers its id.
    pub fn store_generated(
        &mut self,
        name: &str,
        mime: &str,
        size: u64,
        head: &[u8],
    ) -> Result<i32> {
        let id = self.world.next_file.max(1);
        self.world.next_file = id + 1;
        let dir = self.root.join("files");
        std::fs::create_dir_all(&dir).map_err(|e| bad(e.to_string()))?;
        let path = format!("{id}");
        let sha256 = samples::write_generated(&dir.join(&path), size, id as u64 * 7919, head)
            .map_err(|e| bad(e.to_string()))?;
        self.world.files.insert(
            id,
            FileData {
                name: name.into(),
                mime: mime.into(),
                size,
                path,
                sha256,
            },
        );
        Ok(id)
    }

    /// Takes an upload part's file as a file of its own.
    pub fn store_part(&mut self, part: &str, name: &str, mime: &str) -> Result<i32> {
        let size = *self
            .world
            .uploads
            .get(part)
            .ok_or_else(|| bad(format!("No upload part {part}")))?;
        let source = self.root.join("uploads").join(part);
        let id = self.world.next_file.max(1);
        self.world.next_file = id + 1;
        let dir = self.root.join("files");
        std::fs::create_dir_all(&dir).map_err(|e| bad(e.to_string()))?;
        let path = format!("{id}");
        std::fs::rename(&source, dir.join(&path)).map_err(|e| bad(e.to_string()))?;
        self.world.uploads.remove(part);
        let sha256 = samples::sha256_file(&dir.join(&path)).map_err(|e| bad(e.to_string()))?;
        self.world.files.insert(
            id,
            FileData {
                name: name.into(),
                mime: mime.into(),
                size,
                path,
                sha256,
            },
        );
        Ok(id)
    }

    pub fn file_path(&self, file_id: i32) -> Result<PathBuf> {
        let file = self
            .world
            .files
            .get(&file_id)
            .ok_or_else(|| bad(format!("No file {file_id}")))?;
        Ok(self.root.join("files").join(&file.path))
    }

    /// A media record for a stored file.
    pub fn media_for(&self, kind: MediaKind, file_id: i32) -> Media {
        let file = self.world.files.get(&file_id).cloned();
        let (name, mime, size) = file.map_or((String::new(), String::new(), 0), |f| {
            (f.name, f.mime, f.size as i64)
        });
        Media {
            kind,
            file_id,
            thumb_file_id: None,
            mini: None,
            width: 0,
            height: 0,
            duration: 0,
            name,
            mime,
            size,
            caption: String::new(),
            secret: false,
            spoiler: false,
            destruct: None,
            kept: false,
            waveform: Vec::new(),
            destroyed: false,
            set_id: None,
            listened: false,
        }
    }

    // -----------------------------------------------------------------
    // Sessions and login.

    pub fn account(&self, account: &str) -> Account {
        let who = Who::device(account);
        // The mock's phone number for A, unless the session is another's.
        let reach = match self.world.sessions.get(account) {
            Some(session) if session.reach != Reach::default() => session.reach.clone(),
            _ if who.user == A => Reach::default().with_number("+15550100"),
            _ => Reach::by_username(&format!("{}_mock", who.user)),
        };
        Account {
            id: account.into(),
            title: match self.world.sessions.get(account) {
                Some(session) if !session.title.is_empty() => session.title.clone(),
                _ => name_of(who.user).into(),
            },
            network: crm_chat_core::Network::Telegram,
            chats: self
                .previews(who)
                .into_iter()
                .map(|p| Chat {
                    id: p.id,
                    title: p.title,
                    kind: p.kind,
                })
                .collect(),
            user: match self.world.sessions.get(account) {
                Some(session) if !session.user.is_empty() => session.user.clone(),
                _ => who.user.into(),
            },
            handle: reach.handle(),
            reach,
            added: self.world.sessions.get(account).map_or(0, |s| s.added),
        }
    }

    /// One more account of A's own, or what an account of A's is called and
    /// found by. Before the shell starts: nothing is told.
    pub fn own_account(&mut self, own: OwnAccount) {
        let OwnAccount { id, title, reach } = own;
        let added = i64::try_from(self.world.sessions.len()).unwrap_or_default() + 1;
        let session = self
            .world
            .sessions
            .entry(id.clone())
            .or_insert_with(|| SessionData {
                account: id.clone(),
                added,
                user: format!("own-{id}"),
                ..SessionData::default()
            });
        session.title = title;
        session.reach = reach;
    }

    /// Opens a session (restore, or a finished login): connecting, then
    /// ready; what reached A meanwhile is delivered.
    pub fn open_session(&mut self, account: &str) {
        let cut = self.behind_dead_proxy();
        let rt = self.rt.sessions.entry(account.to_owned()).or_default();
        rt.open = true;
        rt.opened_at = Instant::now();
        rt.dropped = cut;
        rt.queue.clear();
        rt.last_conn = None;
        let user = Who::device(account).user;
        for chat in self.world.chats.values_mut() {
            if chat.members.iter().any(|m| m == user) {
                let last = chat
                    .messages
                    .iter()
                    .filter(|m| m.scheduled.is_none() && !m.pending)
                    .map(|m| m.id)
                    .max()
                    .unwrap_or(0);
                let member = chat.member(user);
                member.delivered = member.delivered.max(last);
            }
        }
    }

    /// Closes every session (the app closed).
    pub fn close_sessions(&mut self) {
        for rt in self.rt.sessions.values_mut() {
            rt.open = false;
            rt.queue.clear();
            rt.last_conn = None;
        }
        self.world.a_seen = self.now();
    }

    pub fn connection(&self, account: &str, connect: Duration) -> Result<Connection> {
        let session = self.session(account)?;
        if session.logged_out {
            return Ok(Connection::LoggedOut);
        }
        let Some(rt) = self.rt.sessions.get(account) else {
            return Ok(Connection::Connecting);
        };
        Ok(if !rt.open {
            Connection::Connecting
        } else if rt.action.is_some() {
            Connection::ActionRequired
        } else if rt.dropped && self.behind_dead_proxy() {
            Connection::ConnectingToProxy
        } else if rt.dropped {
            Connection::WaitingForNetwork
        } else if rt.opened_at.elapsed() < connect {
            Connection::Connecting
        } else {
            Connection::Ready
        })
    }

    fn qr_link(&mut self, id: &str) -> String {
        let now = system_now();
        let login = self.world.logins.entry(id.to_owned()).or_default();
        login.links += 1;
        login.link_at = now;
        login.link = format!("tg://login?token=mock-{id}-{}", login.links);
        login.link.clone()
    }

    /// The code of a login by phone number, eight characters of WhatsApp's.
    fn pair_code(&mut self, id: &str) -> String {
        let nth = self.world.logins.len();
        let login = self.world.logins.entry(id.to_owned()).or_default();
        login.link = format!("MCKA{nth:04}");
        login.link.clone()
    }

    pub fn begin_login(&mut self, id: &str, step: &str) -> AuthStep {
        self.world.logins.insert(
            id.to_owned(),
            LoginData {
                step: step.into(),
                ..LoginData::default()
            },
        );
        match step {
            "qr" => AuthStep::Qr {
                id: id.into(),
                link: self.qr_link(id),
            },
            "pair" => AuthStep::PairCode {
                id: id.into(),
                code: self.pair_code(id),
            },
            "code" => AuthStep::Code { id: id.into() },
            "email" => AuthStep::Email { id: id.into() },
            _ => AuthStep::Window { id: id.into() },
        }
    }

    /// The login is done: a session for `id`, open. A already logged in
    /// here has that account renewed instead, as the networks do
    /// (`crm_chat_network::renewal`).
    pub fn finish_login(&mut self, id: &str) -> AuthStep {
        self.world.logins.remove(id);
        let kept = self.world.sessions.values().map(|session| renewal::Kept {
            id: session.account.clone(),
            user: A.into(),
            works: !session.logged_out,
            added: session.added,
        });
        let renewed = renewal::renews(kept, id, A);
        let id = renewed.as_deref().unwrap_or(id);
        let added = system_now();
        let session = self
            .world
            .sessions
            .entry(id.to_owned())
            .or_insert_with(|| SessionData {
                account: id.into(),
                added,
                ..SessionData::default()
            });
        session.logged_out = false;
        self.open_session(id);
        AuthStep::Authorized {
            account: self.account(id),
        }
    }

    /// The new session `new` takes `id`'s place: the account keeps its id
    /// and its chats.
    pub fn finish_clone(&mut self, id: &str, new: &str, pose: crm_chat_core::Network) -> AuthStep {
        self.world.logins.remove(new);
        self.world.cloned.insert(id.to_owned());
        let mut account = self.account(id);
        account.network = pose;
        AuthStep::Authorized { account }
    }

    pub fn poll_login(&mut self, id: &str) -> Result<AuthStep> {
        if self.logged_in(id) {
            return Ok(AuthStep::Authorized {
                account: self.account(id),
            });
        }
        let login = self
            .world
            .logins
            .get(id)
            .cloned()
            .ok_or_else(|| bad(format!("No login under way for {id}")))?;
        if login.approved {
            return Ok(self.finish_login(id));
        }
        Ok(match login.step.as_str() {
            "qr" => {
                let link = if system_now() - login.link_at >= self.world.settings.qr_seconds {
                    self.qr_link(id)
                } else {
                    login.link
                };
                AuthStep::Qr {
                    id: id.into(),
                    link,
                }
            }
            "pair" => AuthStep::PairCode {
                id: id.into(),
                code: login.link,
            },
            "code" => AuthStep::Code { id: id.into() },
            "email" => AuthStep::Email { id: id.into() },
            "emailCode" => AuthStep::EmailCode {
                id: id.into(),
                address: login.address,
            },
            "password" => AuthStep::Password {
                id: id.into(),
                hint: String::new(),
            },
            "emoji" => AuthStep::Emoji {
                id: id.into(),
                emoji: login.emoji,
            },
            "failed" => return Err(bad(OTHER_EMOJI)),
            _ => AuthStep::Window { id: id.into() },
        })
    }

    /// The person is through the login page of every login that shows one:
    /// each is in, or goes on with `emoji` to pick on the phone.
    pub fn login_page_done(&mut self, emoji: Option<&str>) -> Result<()> {
        self.move_logins(&["window", "emoji"], |login| match emoji {
            Some(emoji) => {
                login.step = "emoji".into();
                login.emoji = emoji.to_owned();
            }
            None => login.approved = true,
        })
    }

    /// The person taps an emoji on the phone: the right one, or another.
    pub fn tap_emoji(&mut self, right: bool) -> Result<()> {
        self.move_logins(&["emoji"], |login| {
            if right {
                login.approved = true;
            } else {
                login.step = "failed".into();
            }
        })
    }

    fn move_logins(&mut self, at: &[&str], change: impl Fn(&mut LoginData)) -> Result<()> {
        let mut any = false;
        for login in self.world.logins.values_mut() {
            if at.contains(&login.step.as_str()) {
                change(login);
                any = true;
            }
        }
        any.then_some(())
            .ok_or_else(|| bad(format!("No login is at {}", at.join(" or "))))
    }

    /// Approves a login by a code scanned or typed on the phone: the one
    /// showing `link`, or any.
    pub fn approve_qr(&mut self, link: Option<&str>) -> Result<()> {
        let login = self
            .world
            .logins
            .values_mut()
            .find(|l| {
                ["qr", "pair"].contains(&l.step.as_str()) && link.is_none_or(|link| l.link == link)
            })
            .ok_or_else(|| bad("No login shows that code"))?;
        // An account with a password asks for it next, as Telegram does
        // (authorizationStateWaitPassword after the code is accepted).
        if self.world.settings.password.is_some() {
            login.step = "password".into();
        } else {
            login.approved = true;
        }
        Ok(())
    }

    // -----------------------------------------------------------------
    // What the control port shows of a chat to a peer.

    /// Per message: who read, played, opened it, its reactions and votes by
    /// user, whether it was sent silently.
    pub fn marks(&self, key: &str, who: Who, thread: Option<&str>) -> Result<serde_json::Value> {
        let chat = self.chat(key)?;
        let marks: Vec<serde_json::Value> = chat
            .messages
            .iter()
            .filter(|m| self.visible(chat, m, who, thread))
            .map(|m| {
                let read_by: Vec<&String> = chat
                    .others(&m.from)
                    .filter(|o| self.mark_for(chat, Who::user(o), m) >= m.id)
                    .collect();
                let delivered_to: Vec<&String> = chat
                    .others(&m.from)
                    .filter(|o| chat.users.get(*o).is_some_and(|u| u.delivered >= m.id))
                    .collect();
                serde_json::json!({
                    "id": m.id.to_string(),
                    // The id A's page knows it by, as the posed network's.
                    "pageId": manners::shown_id(self.pose, m.id),
                    "from": m.from,
                    "text": m.text,
                    "readBy": read_by,
                    "deliveredTo": delivered_to,
                    "playedBy": m.listened,
                    "openedBy": m.opened,
                    "reactions": m.reactions,
                    "votes": m.poll.as_ref().map(|p| p.votes.clone()),
                    "pollClosed": m.poll.as_ref().map(|p| p.closed),
                    "location": m.location,
                    "contacts": m.contacts,
                    "silent": m.silent,
                    "forwarded": m.forward.is_some(),
                    "replyTo": m.reply_to.map(|r| r.to_string()),
                    "quote": m.extra.quote.as_ref().map(|quote| quote.text.clone()),
                    "replyFrom": m.extra.reply_from.as_ref().map(|(key, _)| key.clone()),
                    "thread": m.thread,
                    "pinned": m.pinned,
                    "kind": m.media.as_ref().map(|media| media.kind),
                    "fileId": m.media.as_ref().map(|media| media.file_id),
                    "duration": m.media.as_ref().map(|media| media.duration),
                    "setId": m.media.as_ref().and_then(|media| media.set_id.clone()),
                    "sha256": m.media.as_ref().and_then(|media| self.world.files.get(&media.file_id)).map(|f| f.sha256.clone()),
                })
            })
            .collect();
        Ok(serde_json::Value::Array(marks))
    }

    /// A's devices' and the network's notification-relevant state, for
    /// tests: the groups `notices` would answer now for `account`.
    pub fn notice_groups(&self, account: &str) -> Vec<NoticeGroup> {
        if !self.logged_in(account) {
            return Vec::new();
        }
        let who = Who::device(account);
        let mut groups = Vec::new();
        for chat in self.world.chats.values() {
            if !self.listed(chat, who.user) {
                continue;
            }
            let preview = self.preview(chat, who);
            if notices::unread(std::slice::from_ref(&preview)).is_empty() {
                continue;
            }
            let messages = self.page(&chat.key, None, who, None).unwrap_or_default();
            groups.push(notices::group(account, &preview, &messages));
        }
        groups
    }

    /// The forward record for a copy of `m` from `key`.
    pub fn forward_of(&self, key: &str, m: &Msg) -> Forward {
        if let Some(existing) = &m.forward {
            return existing.clone();
        }
        let channel = self.chat(key).is_ok_and(|c| c.kind == ChatKind::Channel);
        Forward {
            from: if channel {
                self.chat(key).map(|c| c.title.clone()).unwrap_or_default()
            } else {
                name_of(&m.from).into()
            },
            source: if channel {
                format!("chat:{key}")
            } else {
                format!("user:{}", m.from)
            },
            origin: if channel {
                ForwardOrigin::Channel
            } else {
                ForwardOrigin::User
            },
            chat_id: key.into(),
            message_id: m.id.to_string(),
            saved_chat_id: String::new(),
            saved_message_id: String::new(),
        }
    }
}
