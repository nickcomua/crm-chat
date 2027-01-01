//! Instagram accounts as the app's page sees them: the commands of
//! `desktop/src/instagram.rs`, answering with `crm_chat_core`'s page model
//! (the contract is in `desktop/src/networks.rs`).
//!
//! Each account lives in `<root>/<account id>/`: `session.json` from the
//! login (the cookies of Instagram's own login page, kept by the shell's
//! login window; `crates/linkmedia` reads it too), `overview.json` (who the
//! account is, and its chat list as it last stood, so the account shows
//! before Instagram is reached), and `files/`, the media the page opened,
//! each named by the message it came with.
//!
//! An account connects behind the list and keeps trying while the network
//! is away. Only Instagram turning the session down logs it out
//! (`Connection::LoggedOut`, and a `logged-out` mark so later starts do not
//! try it again).
//!
//! A connection continues from the last one (`keep`): the live session
//! starts at the position kept with the chat list, and Instagram sends what
//! changed since. The list itself is read (`list`) when there is no
//! position, or Instagram cannot continue from it; the chats before its
//! newest pages are read once, slowly.

mod chats;
mod groups;
mod keep;
mod list;
mod mentions;
mod notes;
mod people;
mod presence;
mod stickers;
mod themes;
mod typing;

#[cfg(test)]
mod against_server;
#[cfg(test)]
mod chats_against_server;

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock, Weak};
use std::time::Duration;

use base64::Engine;
use crm_chat_core as core;
use crm_chat_network::renewal;
use crm_chat_network::{news::News, Ghosts};
use serde::{Deserialize, Serialize};
use tokio::sync::Notify;
use tokio::time::Instant;

use crm_chat_network::kept_texts::KeptTexts;
use crm_chat_network::outbox::{Attempt, Outbox};
use crm_chat_network::pace::{self, Clock, Pacer};

use crate::client::offline_threading_id;
use crate::model::{self, Chat, ChatKind, Media, MediaKind, Message, Reaction, Share};
use crate::resume::{Older, Position};
use crate::store::{write_newest, write_private};
use crate::{BrowserIdentity, Client, Cookie, CookieJar, Error, Session, Upload, Viewer};

const POLL_WAIT: Duration = Duration::from_secs(25);
/// How long a failed or dropped connection waits before it is opened
/// again: doubled each time, up to the last, until one has held for
/// `STABLE`.
const RETRY_FIRST: Duration = Duration::from_secs(5);
const RETRY_LAST: Duration = Duration::from_secs(300);
const STABLE: Duration = Duration::from_secs(60);
/// The chat list is read in pages of `CHAT_PAGE`, as Instagram's web inbox
/// loads it, and at most `CHAT_PAGES` of them before the live session
/// starts (`list`).
const CHAT_PAGE: u32 = 50;
const CHAT_PAGES: usize = 10;
const HISTORY_LIMIT: u32 = 40;
/// How many pages of a chat are read for a file's new address.
const RENEW_PAGES: usize = 5;
/// How long a chat that did not have the file's message so far back is not
/// read for it again, however many of its files are asked for.
const RENEW_REST: Duration = Duration::from_secs(600);
const OLDER_PAGE: u32 = 60;
/// The pages of a chat read to find out whether it was ever answered.
const TALK_PAGES: usize = 3;

fn said_in(message: &Message) -> core::Said {
    if message.service.is_some() {
        core::Said::Service
    } else if message.outgoing || message.reactions.iter().any(|one| one.chosen) {
        core::Said::Ours
    } else if message.wordless {
        core::Said::Shared
    } else {
        core::Said::Theirs
    }
}

/// How many message requests are listed, as the web client's requests
/// folder loads them.
const REQUEST_PAGE: u32 = 15;
/// At most this many unread chats have their messages counted at a
/// connect (`Live::count_unread`); the others show one.
const COUNTED: usize = 20;
/// The pause before each further page of the chat list at a connect
/// ([`paced`]): Instagram's inbox loads its next page when the person
/// scrolls, never all of them in one burst.
const PAGE_SPACING: Duration = Duration::from_millis(1_200);
/// The pause before each chat read at a connect to count its unread
/// messages or to catch it up ([`paced`]), as a person opening a few
/// chats would.
const READ_SPACING: Duration = Duration::from_millis(700);
/// How long a chat that was not on Instagram's list is not looked for
/// again.
const UNLISTED: Duration = Duration::from_secs(600);
/// How often a changed chat list is written while the account runs.
const SAVE_EVERY: Duration = Duration::from_secs(30);
const MAX_FILE_BYTES: usize = 64 * 1024 * 1024;
pub(crate) const MAX_UPLOAD_BYTES: u64 = 100 * 1024 * 1024;
const MAX_PIECE_BYTES: usize = 8 * 1024 * 1024;
/// Samples of a voice message's waveform the page draws.
const WAVEFORM_SAMPLES: usize = 100;
/// Beside a session Instagram has turned down: it is not tried again.
const LOGGED_OUT: &str = "logged-out";
const OVERVIEW: &str = "overview.json";
const FILES: &str = "files";
const PARTS: &str = "crm-chat-parts";

/// Every Instagram account of this device.
pub struct Accounts {
    root: PathBuf,
    open: tokio::sync::Mutex<HashMap<String, Arc<Live>>>,
    opener: Opener,
    /// Logins are taken in one at a time (`finish_login`).
    adopting: tokio::sync::Mutex<()>,
    /// How many times faster than real time the pauses are: 1, but in tests
    /// against a stand-in server.
    haste: u32,
    clock: Clock,
    /// Where ghost mode is on (`Network::ghosts`).
    pub(crate) ghosts: Ghosts,
    /// Counts what happened in any account (`Network::news`).
    pub(crate) news: Arc<News>,
}

type Connected = (Arc<Client>, Viewer);
type Opening = Pin<Box<dyn Future<Output = Result<Option<Connected>, Error>> + Send>>;
/// How the account in a directory is connected: `connect`, or a test's own.
type Opener = Arc<dyn Fn(PathBuf, Start) -> Opening + Send + Sync>;

/// Where a connection starts from, at this time in Unix seconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Start {
    /// The page an earlier run loaded: asks nobody, and finds none
    /// (`None`) when there is no usable one.
    Kept(i64),
    /// Instagram's inbox page, loaded now: the full reload `keep` counts.
    Load(i64),
}

/// Opens the saved session with Instagram's inbox page.
fn connect(dir: PathBuf, start: Start) -> Opening {
    Box::pin(async move { begin(Client::open(&dir)?, start).await })
}

async fn begin(client: Client, start: Start) -> Result<Option<Connected>, Error> {
    let viewer = match start {
        Start::Kept(now) => client.resume(now),
        Start::Load(now) => Some(client.load(now).await?),
    };
    Ok(viewer.map(|viewer| (Arc::new(client), viewer)))
}

/// The account as Instagram last showed it, kept on this device.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Overview {
    user_id: String,
    #[serde(default)]
    username: String,
    #[serde(default)]
    name: String,
    /// Newest first.
    #[serde(default)]
    chats: Vec<Chat>,
    /// Messages come in since each chat was last read, by chat id.
    /// Instagram's web inbox says only whether a chat is unread.
    #[serde(default)]
    unread: HashMap<String, i32>,
    /// The point in Instagram's changes this list stands at; none until it
    /// was read.
    #[serde(default)]
    position: Option<Position>,
    /// How far back the list was read.
    #[serde(default)]
    older: Older,
    /// The id messages know the account by, and its mailbox's.
    #[serde(default)]
    me: String,
    #[serde(default)]
    mailbox: String,
    /// The emoji this account gave stories, by story: Instagram's answers do
    /// not say.
    #[serde(default)]
    story_reactions: HashMap<String, StoryReaction>,
}

/// An emoji this account gave a story, kept while the story can be up.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct StoryReaction {
    emoji: String,
    /// Unix seconds.
    at: i64,
}

/// How long a story is up, at most.
const STORY_LIFE: i64 = 24 * 60 * 60;

impl Overview {
    fn note_story_reaction(&mut self, story: &str, emoji: &str, now: i64) {
        self.story_reactions
            .retain(|_, given| given.at + STORY_LIFE > now);
        self.story_reactions.insert(
            story.to_owned(),
            StoryReaction {
                emoji: emoji.to_owned(),
                at: now,
            },
        );
    }

    /// `user_id`'s overview in `dir`; an empty one when there is none.
    fn load(dir: &Path, user_id: &str) -> Self {
        std::fs::read(dir.join(OVERVIEW))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Self>(&bytes).ok())
            .filter(|overview| overview.user_id == user_id)
            .unwrap_or_else(|| Self {
                user_id: user_id.to_owned(),
                ..Self::default()
            })
    }

    fn bytes(&self) -> Vec<u8> {
        serde_json::to_vec(self).expect("an overview serializes")
    }

    #[cfg(test)]
    fn save(&self, dir: &Path) -> Result<(), Error> {
        write_private(&dir.join(OVERVIEW), &self.bytes())
    }

    /// The account's name in the account list.
    fn title(&self) -> String {
        [&self.name, &self.username]
            .into_iter()
            .find(|name| !name.is_empty())
            .cloned()
            .unwrap_or_else(|| "Instagram".to_owned())
    }

    /// A person's name, from the chats they are in.
    fn name_of(&self, user: &str) -> String {
        if user == self.user_id {
            return self.title();
        }
        self.chats
            .iter()
            .flat_map(|chat| &chat.members)
            .find(|member| member.id == user)
            .map(|member| {
                if member.name.is_empty() {
                    member.username.clone()
                } else {
                    member.name.clone()
                }
            })
            .unwrap_or_default()
    }

    /// Each chat's date, by chat id.
    fn dates(&self) -> HashMap<String, i64> {
        self.chats
            .iter()
            .map(|chat| (chat.id.clone(), chat.date))
            .collect()
    }

    fn chat_mut(&mut self, chat_id: &str) -> Option<&mut Chat> {
        self.chats.iter_mut().find(|chat| chat.id == chat_id)
    }

    /// Takes a fresh chat list: Instagram's rows, with the counts of unread
    /// messages this device has seen.
    fn replace_chats(&mut self, mut chats: Vec<Chat>) {
        for chat in &mut chats {
            chat.mentions = self.mentions_of(&chat.id);
        }
        let unread = chats
            .iter()
            .map(|chat| {
                let seen = self.unread.get(&chat.id).copied().unwrap_or(0);
                (chat.id.clone(), if chat.unread { seen.max(1) } else { 0 })
            })
            .collect();
        self.unread = unread;
        self.chats = chats;
    }

    /// How often a kept chat's messages named this account.
    fn mentions_of(&self, chat_id: &str) -> i32 {
        let kept = self.chats.iter().find(|chat| chat.id == chat_id);
        kept.map_or(0, |chat| chat.mentions)
    }

    /// Whether a chat older than `date` is kept as unread.
    fn unread_before(&self, date: Option<i64>) -> bool {
        date.is_some_and(|date| {
            self.chats
                .iter()
                .any(|chat| chat.unread && !chat.pinned && chat.date < date)
        })
    }

    /// Puts chats Instagram listed again in place of what was kept, newest
    /// first, keeping the others.
    fn merge_chats(&mut self, chats: Vec<Chat>) {
        for mut chat in chats {
            chat.mentions = self.mentions_of(&chat.id);
            let seen = self.unread.get(&chat.id).copied().unwrap_or(0);
            self.unread
                .insert(chat.id.clone(), if chat.unread { seen.max(1) } else { 0 });
            self.chats.retain(|kept| kept.id != chat.id);
            self.chats.push(chat);
        }
        self.chats.sort_by_key(|chat| std::cmp::Reverse(chat.date));
    }

    /// A message came in or went out: the chat moves to the top with it.
    fn message(&mut self, message: &Message, text: String) -> bool {
        let Some(at) = self
            .chats
            .iter()
            .position(|chat| chat.id == message.chat_id)
        else {
            return false;
        };
        let mut chat = self.chats.remove(at);
        chat.text = text;
        chat.label = message.service.is_some() || message.text.is_empty();
        chat.service_line = message.service.is_some();
        chat.shared = message.wordless && !message.outgoing;
        chat.date = chat.date.max(message.date);
        let count = self.unread.entry(chat.id.clone()).or_default();
        chat.last_outgoing = message.outgoing;
        let writer = chat
            .members
            .iter()
            .find(|member| member.id == message.sender);
        chat.last_by = match writer {
            // The line names who did it itself.
            _ if message.service.is_some() => String::new(),
            _ if message.outgoing => core::ChatPreview::ME.to_owned(),
            Some(writer) => writer.shown_name().to_owned(),
            None => String::new(),
        };
        chat.last_by_id = if message.service.is_some() || message.outgoing {
            String::new()
        } else {
            message.sender.clone()
        };
        if message.outgoing || !chat.unread {
            chat.mentions = 0;
        }
        if message.outgoing {
            *count = 0;
            chat.unread = false;
        } else {
            *count = count.saturating_add(1);
            chat.unread = true;
            let me = &self.user_id;
            let mut named = message.mentions.iter();
            if named.any(|named| named.user.is_empty() || named.user == *me) {
                chat.mentions = chat.mentions.saturating_add(1);
            }
        }
        self.chats.insert(0, chat);
        true
    }
}

/// A file the page can ask for by its id: a message's media, or a
/// profile picture.
#[derive(Debug, Clone, PartialEq, Eq)]
struct File {
    /// What names it on disk, the same at every start: the message and the
    /// media's place in it, or the picture's address without its signature.
    key: String,
    url: String,
    /// Where to read a fresh URL when this one has expired.
    from: Option<MediaAt>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct MediaAt {
    chat_id: String,
    message_id: String,
    index: usize,
    preview: bool,
    /// The picture of the message's card, not its own media.
    share: bool,
}

/// The files the page has been given, by file id (the place here). The ids
/// start over with the app; the files on disk are named by `File::key`.
#[derive(Debug, Default)]
struct Files {
    list: Vec<File>,
    ids: HashMap<String, usize>,
}

impl Files {
    /// The id of a file, numbering it on first sight. A newer URL replaces
    /// the one kept.
    fn id(&mut self, file: File) -> Result<i32, String> {
        let at = match self.ids.get(&file.key) {
            Some(&at) => {
                self.list[at] = file;
                at
            }
            None => {
                self.ids.insert(file.key.clone(), self.list.len());
                self.list.push(file);
                self.list.len() - 1
            }
        };
        i32::try_from(at).map_err(|_| "too many files".to_owned())
    }

    /// The files of these messages have the addresses that came with them.
    fn renew(&mut self, messages: &[Message]) {
        let messages: HashMap<&str, &Message> =
            messages.iter().map(|m| (m.id.as_str(), m)).collect();
        for file in &mut self.list {
            let from = file.from.as_ref();
            let url = from.and_then(|at| url_at(messages.get(at.message_id.as_str())?, at));
            if let Some(url) = url {
                file.url = url;
            }
        }
    }

    fn get(&self, file_id: i32) -> Option<File> {
        usize::try_from(file_id)
            .ok()
            .and_then(|at| self.list.get(at).cloned())
    }
}

/// One account: what the page is shown of it, the client once Instagram
/// has been reached, and what the page has not fetched yet.
struct Live {
    id: String,
    /// [`Accounts::news`], once the account is one of them.
    news: OnceLock<Arc<News>>,
    dir: PathBuf,
    /// Replaced by each new connection; none until the first.
    client: RwLock<Option<Arc<Client>>>,
    /// The client whose cookies are the saved login's. A command may still
    /// use it after the connection is gone.
    writer: Mutex<Weak<Client>>,
    overview: Mutex<Overview>,
    /// When the overview was last written, and whether it changed since.
    saved: Mutex<(Instant, bool)>,
    /// Changes are being applied to the overview and its position is not
    /// theirs yet: it is not written meanwhile.
    applying: AtomicBool,
    events: Mutex<Vec<core::LiveEvent>>,
    notify: Notify,
    connection: Mutex<core::Connection>,
    /// Why the last connect failed, for the commands that need Instagram.
    problem: Mutex<Option<String>>,
    /// The same as the person is told it, empty while there is none, and
    /// the page where Instagram wants them to do something.
    trouble: Mutex<(String, Option<String>)>,
    /// How often Instagram's page may be loaded.
    pacer: Pacer,
    pump: Mutex<Option<tokio::task::JoinHandle<()>>>,
    files: Mutex<Files>,
    /// Held while the files' new addresses are read.
    /// The chats read in vain for one, and when.
    renewing: tokio::sync::Mutex<HashMap<String, Instant>>,
    /// Each message's reactions, as last seen, by message id.
    reactions: Mutex<HashMap<String, Vec<Reaction>>>,
    /// When each message the page has seen was sent (Unix seconds).
    times: Mutex<HashMap<String, i64>>,
    /// The ones among them this account sent, and whether each is a text.
    mine: Mutex<HashMap<String, bool>>,
    /// How many page messages each Instagram message became (an album).
    parts: Mutex<HashMap<String, usize>>,
    /// The lines among them that tell what happened in the chat.
    lines: Mutex<HashSet<String>>,
    /// What each of them is sent on as.
    bodies: Mutex<HashMap<String, chats::Body>>,
    /// Each chat's pinned messages, once the chat was read.
    pins: Mutex<HashMap<String, Vec<chats::Pin>>>,
    /// Who types now.
    typists: Mutex<typing::Typists>,
    /// Who is active now, and whether this account shows as it.
    activity: Arc<presence::Activity>,
    looks: themes::Looks,
    /// Everybody's notes, under "".
    notes: crm_chat_network::Recent<Vec<crate::notes::Note>>,
    /// Held while a chat's newest messages are read, so that its pins,
    /// asked for at the same time, come with them.
    reading: tokio::sync::Mutex<()>,
    /// The page messages that share a link, by message id: a link's
    /// downloaded media is answered with its message.
    shares: Mutex<HashMap<String, core::Message>>,
    /// Usernames of the people this run has seen, by their user id: a
    /// profile's posts are asked for by username.
    usernames: Mutex<HashMap<String, String>>,
    /// Bios as asked for lately: each costs a request of its own.
    bios: crm_chat_network::Recent<String>,
    /// The sticker panel, under "".
    trays: crm_chat_network::Recent<Vec<crate::api::stickers::Section>>,
    /// The cursor of the page older than a chat's message, by `chat\nmessage`:
    /// the page names an older page by its oldest message alone.
    cursors: Mutex<HashMap<String, String>>,
    /// The chats the page has opened (`messages`): a new connection brings
    /// them the messages that came while there was none.
    opened: Mutex<HashSet<String>>,
    /// How soon the person wants older chats, and that they just asked.
    wanted: Mutex<list::Wanted>,
    more: Arc<Notify>,
    /// Chats Instagram's list did not have when a message came in them, and
    /// when that was looked up.
    unlisted: Mutex<HashMap<String, Instant>>,
    /// `Accounts::haste`.
    haste: u32,
    /// Ends the live session, for the next to start at once (`network_changed`).
    restart: Arc<Notify>,
    /// Cuts the live session without a word, as a lost network does (the
    /// network half's `drop_connections`): it ends as dropped, and the
    /// account connects again after the usual wait.
    cut: Arc<Notify>,
    /// Texts written while Instagram cannot be reached.
    outbox: Arc<Outbox>,
    /// The texts of the messages Instagram gave this device, for search.
    texts: KeptTexts,
    /// The client whose network the network half took away.
    #[cfg(any(test, feature = "testing"))]
    lost: Mutex<Option<Arc<Client>>>,
}

/// `base`, give or take: the pause between requests the person did not
/// ask for one by one, never the same twice, so they do not come at a
/// machine's even beat. Between 0.8 and 1.6 times `base`, as Discord's
/// `paced`.
fn paced(base: Duration) -> Duration {
    let random = getrandom::u32().expect("the system random source failed");
    base.mul_f64(0.8 + 0.8 * f64::from(random) / f64::from(u32::MAX))
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poison| poison.into_inner())
}

/// Whether Instagram has turned down the session in an account's directory.
pub fn logged_out(dir: &Path) -> bool {
    dir.join(LOGGED_OUT).is_file()
}

/// An account id as the page makes them (a UUID): letters, digits, `-` and
/// `_`, so it names one directory and nothing else.
pub fn valid_id(id: &str) -> Result<(), String> {
    let ok = !id.is_empty()
        && id.len() <= 80
        && id.chars().all(|character| {
            character.is_ascii_alphanumeric() || character == '-' || character == '_'
        });
    if ok {
        Ok(())
    } else {
        Err("account id is not a local identifier".into())
    }
}

pub(crate) fn namespaced(account: &str, chat: &str) -> String {
    format!("{account}:{chat}")
}

/// A page chat id's Instagram thread id, when it is this account's.
fn local<'a>(account: &str, chat_id: &'a str) -> Result<&'a str, String> {
    chat_id
        .strip_prefix(account)
        .and_then(|rest| rest.strip_prefix(':'))
        .filter(|rest| !rest.is_empty() && rest.bytes().all(|byte| byte.is_ascii_digit()))
        .ok_or_else(|| "chat is not this account's".to_owned())
}

/// The Instagram message a page message is part of: an album's photos
/// after the first are `<message id>#<n>`.
fn base_id(message_id: &str) -> &str {
    message_id
        .split_once('#')
        .map_or(message_id, |(base, _)| base)
}

/// The message to mark a chat read up to, of the ids the page sends: its
/// lines' ids in the thread's order, oldest first. A message this run has
/// seen has its time in `times`; the lines the page kept from an earlier
/// run have none. The page's last line is then the newest: ranking it
/// below an older message whose time is known (a page of older history
/// loaded since the restart) would mark that one read, and Instagram would
/// keep the chat unread.
fn newest_read<'a>(times: &HashMap<String, i64>, message_ids: &'a [String]) -> Option<&'a str> {
    let last = base_id(message_ids.last()?);
    if !times.contains_key(last) {
        return Some(last);
    }
    message_ids
        .iter()
        .map(|message| base_id(message))
        .filter_map(|message| times.get(message).map(|at| (*at, message)))
        .max_by_key(|(at, _)| *at)
        .map(|(_, message)| message)
}

fn part_id(message_id: &str, index: usize) -> String {
    if index == 0 {
        message_id.to_owned()
    } else {
        format!("{message_id}#{index}")
    }
}

fn base64_encode(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn base64_decode(text: &str) -> Option<Vec<u8>> {
    base64::engine::general_purpose::STANDARD.decode(text).ok()
}

fn clamp(seconds: i64) -> i32 {
    i32::try_from(seconds.clamp(0, i64::from(i32::MAX))).unwrap_or_default()
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or_default()
}

fn chat_kind(kind: ChatKind) -> core::ChatKind {
    match kind {
        ChatKind::Dialog => core::ChatKind::Dialog,
        ChatKind::Group => core::ChatKind::Group,
    }
}

fn media_kind(kind: MediaKind) -> core::MediaKind {
    match kind {
        MediaKind::Photo => core::MediaKind::Photo,
        MediaKind::Video => core::MediaKind::Video,
        MediaKind::Voice => core::MediaKind::Voice,
        MediaKind::Animation => core::MediaKind::Animation,
        MediaKind::Sticker => core::MediaKind::Sticker,
        MediaKind::Audio => core::MediaKind::Audio,
        MediaKind::Document => core::MediaKind::Document,
    }
}

/// What the chat list says of a message without text.
fn media_label(kind: MediaKind) -> &'static str {
    match kind {
        MediaKind::Photo => "Photo",
        MediaKind::Video => "Video",
        MediaKind::Voice => "Voice message",
        MediaKind::Animation => "GIF",
        MediaKind::Sticker => "Sticker",
        MediaKind::Audio => "Audio",
        MediaKind::Document => "File",
    }
}

/// A message's text as a chat-list row shows it.
fn snippet(message: &Message) -> String {
    if !message.text.is_empty() {
        return message.text.clone();
    }
    if let Some(media) = message.media.first() {
        return media_label(media.kind).to_owned();
    }
    if let Some(share) = &message.share {
        return crate::convert::share_label(share).to_owned();
    }
    message.unsupported.clone().unwrap_or_default()
}

/// What a message this client cannot draw says instead.
fn unsupported_text(what: &str) -> String {
    format!("{what}: not supported here yet")
}

/// A file's type from its name, for what Instagram asks with an upload and
/// does not say of a received file.
pub(crate) fn mime_of(name: &str, kind: core::MediaKind) -> &'static str {
    let extension = Path::new(name)
        .extension()
        .map(|extension| extension.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "heic" => "image/heic",
        "mp4" => "video/mp4",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "pdf" => "application/pdf",
        "txt" => "text/plain",
        _ => match kind {
            core::MediaKind::Photo => "image/jpeg",
            core::MediaKind::Video | core::MediaKind::VideoNote => "video/mp4",
            core::MediaKind::Voice => "audio/ogg",
            _ => "application/octet-stream",
        },
    }
}

/// A voice message's loudness as the page draws it: 0–31, at most
/// `WAVEFORM_SAMPLES` samples.
fn waveform(samples: &[u8]) -> Vec<u8> {
    let step = samples.len().div_ceil(WAVEFORM_SAMPLES).max(1);
    samples
        .chunks(step)
        .map(|chunk| {
            let peak = chunk.iter().copied().max().unwrap_or(0);
            u8::try_from(u16::from(peak) * 31 / 255).unwrap_or(31)
        })
        .collect()
}

fn reactions(list: &[Reaction]) -> Vec<core::Reaction> {
    list.iter()
        .map(|reaction| core::Reaction {
            emoji: reaction.emoji.clone(),
            count: i32::try_from(reaction.count).unwrap_or(i32::MAX),
            chosen: reaction.chosen,
            custom: None,
        })
        .collect()
}

/// A message's reactions once `me` has put `emoji` there (or taken theirs
/// back): one reaction per person, a new one replacing the old.
fn react(list: &[Reaction], me: &str, emoji: Option<&str>) -> Vec<Reaction> {
    let mut rows: Vec<Reaction> = list
        .iter()
        .cloned()
        .filter_map(|mut row| {
            if row.chosen || row.senders.iter().any(|sender| sender == me) {
                row.senders.retain(|sender| sender != me);
                row.count = row.count.saturating_sub(1);
                row.chosen = false;
            }
            (row.count > 0).then_some(row)
        })
        .collect();
    if let Some(emoji) = emoji {
        match rows.iter_mut().find(|row| row.emoji == emoji) {
            Some(row) => {
                row.count += 1;
                row.chosen = true;
                row.senders.push(me.to_owned());
            }
            None => rows.push(Reaction {
                emoji: emoji.to_owned(),
                count: 1,
                chosen: true,
                senders: vec![me.to_owned()],
            }),
        }
    }
    rows
}

/// A profile picture's lasting name: its CDN address without the query,
/// which carries the signature and its expiry.
fn picture_key(url: &str) -> Option<String> {
    let parsed = url::Url::parse(url).ok()?;
    Some(format!(
        "picture:{}{}",
        parsed.host_str().unwrap_or_default(),
        parsed.path()
    ))
}

/// How many of a chat's newest messages (`newest_first`) came from others
/// after this account's read mark (`read_at`, Unix milliseconds).
fn unread_after(newest_first: &[Message], read_at: i64) -> i32 {
    let count = newest_first
        .iter()
        .take_while(|message| message.date.saturating_mul(1000) > read_at)
        .filter(|message| !message.outgoing)
        .count();
    i32::try_from(count).unwrap_or(i32::MAX)
}

/// The row's mark on this account's newest message: read once someone
/// else has read up to it (`read_outbox`, Unix seconds), else sent.
fn receipt(chat: &Chat) -> core::Receipt {
    if !chat.last_outgoing {
        core::Receipt::None
    } else if chat.read_outbox > 0 && chat.read_outbox >= chat.date {
        core::Receipt::Read
    } else {
        core::Receipt::Sent
    }
}

/// A chat-list row.
/// What a chat is for every member. A group goes by the long id: the short
/// one may be this account's alone.
pub(crate) fn one_of(chat: &Chat) -> Option<core::One> {
    match (chat.kind, chat.members.as_slice()) {
        (ChatKind::Group, _) => core::One::group(&chat.legacy_id),
        (ChatKind::Dialog, [with]) => core::One::with(&with.id),
        (ChatKind::Dialog, _) => None,
    }
}

fn preview(account: &str, chat: &Chat, unread: i32, photo: Option<i32>) -> core::ChatPreview {
    core::ChatPreview {
        id: namespaced(account, &chat.id),
        text: chat.text.clone(),
        label: chat.label,
        by: core::ChatPreview::by(&chat_kind(chat.kind), false, || chat.last_by.clone()),
        by_id: core::ChatPreview::by_id(&chat_kind(chat.kind), false, || chat.last_by_id.clone()),
        date: clamp(chat.date),
        unread: if chat.unread { unread.max(1) } else { 0 },
        unread_at_least: false,
        receipt: receipt(chat),
        draft: String::new(),
        photo,
        mini: None,
        title: chat.title.clone(),
        kind: chat_kind(chat.kind),
        pinned: chat.pinned,
        archived: false,
        order: chat.date.max(0).to_string(),
        muted: chat.muted,
        folders: Vec::new(),
        marked_unread: false,
        read_outbox: core::ReadMark::until(chat.read_outbox),
        auto_delete: 0,
        can_delete_for_all: false,
        forum: false,
        thread: None,
        scheduled: false,
        mentions: if chat.unread { chat.mentions } else { 0 },
        carriage: None,
        closed: None,
        read_inbox: String::new(),
        reactions: 0,
        badge: None,
        sim: None,
        encrypted: false,
        bot: false,
        mute_for_good: false,
        service_line: chat.service_line,
        shared: chat.shared,
        thread_name: None,
        one: one_of(chat),
    }
}

fn account_of(id: &str, live: &Live) -> core::Account {
    let overview = lock(&live.overview);
    core::Account {
        id: id.to_owned(),
        title: overview.title(),
        network: core::Network::Instagram,
        chats: overview
            .chats
            .iter()
            .map(|chat| core::Chat {
                id: namespaced(id, &chat.id),
                title: chat.title.clone(),
                kind: chat_kind(chat.kind),
            })
            .collect(),
        user: overview.user_id.clone(),
        handle: core::Reach::by_username(&overview.username).handle(),
        reach: core::Reach::by_username(&overview.username),
        added: renewal::added(&live.dir),
    }
}

/// How long a read made before the account is connected waits for it.
const READ_WAITS: Duration = Duration::from_secs(60);
const READ_POLL: Duration = Duration::from_millis(250);

/// What the page is told when Instagram is not reachable for a command.
fn not_connected(state: core::Connection, problem: Option<String>) -> String {
    match state {
        core::Connection::LoggedOut => {
            "Instagram logged this account out. Log in again under Accounts.".to_owned()
        }
        core::Connection::ActionRequired => pace::paused_text("Instagram"),
        _ => match problem {
            Some(problem) => format!("Instagram is not connected yet: {problem}"),
            None => "Instagram is not connected yet.".to_owned(),
        },
    }
}

impl Live {
    fn new(
        id: &str,
        dir: PathBuf,
        overview: Overview,
        connection: core::Connection,
        haste: u32,
        clock: Clock,
    ) -> Self {
        let texts = KeptTexts::of(&dir);
        Self {
            id: id.to_owned(),
            news: OnceLock::new(),
            pacer: Pacer::open(&dir, clock),
            dir,
            client: RwLock::new(None),
            writer: Mutex::default(),
            overview: Mutex::new(overview),
            saved: Mutex::new((Instant::now(), false)),
            applying: AtomicBool::new(false),
            events: Mutex::new(Vec::new()),
            notify: Notify::new(),
            connection: Mutex::new(connection),
            problem: Mutex::new(None),
            trouble: Mutex::default(),
            pump: Mutex::new(None),
            files: Mutex::new(Files::default()),
            renewing: tokio::sync::Mutex::default(),
            reactions: Mutex::new(HashMap::new()),
            times: Mutex::new(HashMap::new()),
            mine: Mutex::default(),
            parts: Mutex::new(HashMap::new()),
            lines: Mutex::default(),
            bodies: Mutex::default(),
            pins: Mutex::default(),
            typists: Mutex::default(),
            activity: Arc::default(),
            looks: themes::Looks::default(),
            notes: crm_chat_network::Recent::new(notes::GOOD_FOR),
            reading: tokio::sync::Mutex::default(),
            shares: Mutex::new(HashMap::new()),
            usernames: Mutex::new(HashMap::new()),
            bios: crm_chat_network::Recent::new(people::BIO_GOOD_FOR),
            trays: crm_chat_network::Recent::new(stickers::TRAY_GOOD_FOR),
            cursors: Mutex::new(HashMap::new()),
            opened: Mutex::new(HashSet::new()),
            wanted: Mutex::new(list::Wanted::default()),
            more: Arc::new(Notify::new()),
            unlisted: Mutex::new(HashMap::new()),
            haste,
            restart: Arc::new(Notify::new()),
            cut: Arc::new(Notify::new()),
            outbox: Arc::default(),
            texts,
            #[cfg(any(test, feature = "testing"))]
            lost: Mutex::default(),
        }
    }

    /// [`paced`], at this account's haste.
    fn pause(&self, base: Duration) -> Duration {
        paced(base) / self.haste
    }

    /// The client, for what only Instagram can do.
    fn client(&self) -> Result<Arc<Client>, String> {
        let state = *lock(&self.connection);
        let client = self
            .client
            .read()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        match client {
            Some(client) if state != core::Connection::LoggedOut => Ok(client),
            _ => Err(not_connected(state, lock(&self.problem).clone())),
        }
    }

    fn set_client(&self, client: Arc<Client>) {
        *lock(&self.writer) = Arc::downgrade(&client);
        *self
            .client
            .write()
            .unwrap_or_else(|poison| poison.into_inner()) = Some(client);
    }

    /// The login's file goes to another client: the one before writes no more.
    fn retire_client(&self) {
        if let Some(client) = std::mem::take(&mut *lock(&self.writer)).upgrade() {
            client.retire();
        }
    }

    fn me(&self) -> String {
        lock(&self.overview).user_id.clone()
    }

    fn push(&self, events: impl IntoIterator<Item = core::LiveEvent>) {
        let events: Vec<core::LiveEvent> = events.into_iter().collect();
        if let Err(error) = self.texts.apply(&events) {
            tracing::warn!("instagram: {error}");
        }
        let mut queue = lock(&self.events);
        let before = queue.len();
        let news = events.iter().any(crm_chat_network::news::is_news);
        queue.extend(events);
        if queue.len() > before {
            drop(queue);
            self.notify.notify_one();
            if let (true, Some(count)) = (news, self.news.get()) {
                count.raise();
            }
        }
    }

    fn connection(&self, state: core::Connection) {
        let changed = std::mem::replace(&mut *lock(&self.connection), state) != state;
        if changed {
            self.push([core::LiveEvent::Connection { state }]);
        }
    }

    /// Tells the person why the chats are not here, or that they are.
    fn trouble(&self, text: String, page: Option<String>) {
        let now = (text, page);
        let before = std::mem::replace(&mut *lock(&self.trouble), now.clone());
        if before != now {
            let (text, page) = now;
            self.push([core::LiveEvent::Trouble { text, page }]);
        }
    }

    /// The connection is gone. How far its page's requests came is kept.
    fn disconnected(&self) {
        let client = self
            .client
            .write()
            .unwrap_or_else(|poison| poison.into_inner())
            .take();
        if let Some(client) = client {
            client.keep_page();
        }
    }

    /// Writes the overview now, or when it changed and was last written
    /// long enough ago.
    fn save(&self, now: bool) {
        let due = {
            let mut saved = lock(&self.saved);
            saved.1 |= !now;
            if self.applying.load(Ordering::Acquire) {
                saved.1 = true;
                return;
            }
            let due = now || (saved.1 && saved.0.elapsed() >= SAVE_EVERY);
            if due {
                *saved = (Instant::now(), false);
            }
            due
        };
        if due {
            let kept = write_newest(&self.dir.join(OVERVIEW), || {
                Some(lock(&self.overview).bytes())
            });
            if let Err(error) = kept {
                tracing::warn!("instagram: {error}");
                lock(&self.saved).1 = true;
            }
        }
    }

    /// A dialog's picture, the other person's, or a group's own.
    fn photo(&self, chat: &Chat) -> Option<i32> {
        let url = match chat.kind {
            ChatKind::Dialog => chat.members.first()?.picture.clone()?,
            ChatKind::Group => chat.picture.clone()?,
        };
        let key = picture_key(&url)?;
        lock(&self.files)
            .id(File {
                key,
                url,
                from: None,
            })
            .ok()
    }

    fn chat_preview(&self, chat: &Chat, unread: i32) -> core::ChatPreview {
        let photo = self.photo(chat);
        preview(&self.id, chat, unread, photo)
    }

    /// The chat list as it stands.
    fn previews(&self) -> Vec<core::ChatPreview> {
        let overview = lock(&self.overview).clone();
        overview
            .chats
            .iter()
            .map(|chat| {
                let unread = overview.unread.get(&chat.id).copied().unwrap_or(0);
                self.chat_preview(chat, unread)
            })
            .collect()
    }

    fn preview_of(&self, chat_id: &str) -> Option<core::LiveEvent> {
        let (chat, unread) = {
            let overview = lock(&self.overview);
            let chat = overview
                .chats
                .iter()
                .find(|chat| chat.id == chat_id)?
                .clone();
            let unread = overview.unread.get(chat_id).copied().unwrap_or(0);
            (chat, unread)
        };
        Some(core::LiveEvent::Preview {
            preview: self.chat_preview(&chat, unread),
        })
    }

    /// Counts the unread messages of the chats that are unread and moved
    /// since `before` (each chat's date before the list was read again):
    /// Instagram's inbox says only whether a chat is unread, so what came
    /// while there was no connection would count as one message. Their
    /// newest page's messages from others after this account's read mark
    /// are; at most `COUNTED` chats are read so.
    async fn count_unread(&self, client: &Client, before: &HashMap<String, i64>) {
        let due: Vec<(String, i64)> = lock(&self.overview)
            .chats
            .iter()
            .filter(|chat| {
                chat.unread
                    && chat.read_at_ms > 0
                    && before.get(&chat.id).is_none_or(|date| chat.date > *date)
            })
            .take(COUNTED)
            .map(|chat| (chat.id.clone(), chat.read_at_ms))
            .collect();
        for (chat_id, read_at) in due {
            tokio::time::sleep(self.pause(READ_SPACING)).await;
            let page = match client.history(&chat_id, None, HISTORY_LIMIT).await {
                Ok(page) => page,
                Err(error) => {
                    diag!("counting a chat's unread failed: {}", error.kind());
                    continue;
                }
            };
            let count = unread_after(&page.messages, read_at);
            if count > 0 {
                lock(&self.overview).unread.insert(chat_id, count);
            }
        }
    }

    /// The chats the page has opened that moved since `before` (each
    /// chat's date before the list was read again).
    fn moved(&self, before: &HashMap<String, i64>) -> Vec<String> {
        let opened = lock(&self.opened);
        lock(&self.overview)
            .chats
            .iter()
            .filter(|chat| {
                opened.contains(&chat.id)
                    && before.get(&chat.id).is_none_or(|date| chat.date > *date)
            })
            .map(|chat| chat.id.clone())
            .collect()
    }

    /// Brings the page what came while there was no connection, in the
    /// chats it has opened, after the chat list was read again. A live
    /// session that starts from a fresh list never brings those messages:
    /// the list says the
    /// chat is unread, the open chat lacks them, and opening it marks an
    /// older message read, which leaves the chat unread at Instagram.
    /// Runs once the client serves commands: the page marks read what it
    /// brings.
    async fn catch_up(&self, client: &Client, before: &HashMap<String, i64>) {
        let moved = self.moved(before);
        let mut caught = 0;
        for chat_id in &moved {
            tokio::time::sleep(self.pause(READ_SPACING)).await;
            match client.history(chat_id, None, HISTORY_LIMIT).await {
                Ok(page) => {
                    let events = self.missed(&page.messages);
                    caught += events.len();
                    self.push(events);
                    self.push(self.preview_of(chat_id));
                }
                Err(error) => diag!("catching up an open chat failed: {}", error.kind()),
            }
        }
        if !moved.is_empty() {
            diag!(
                "{} open chats moved while away: {caught} messages caught up",
                moved.len()
            );
        }
    }

    /// The page's live events for the messages of a chat's newest page
    /// (newest first, as Instagram gives them) that the page has not seen,
    /// oldest first.
    fn missed(&self, newest_first: &[Message]) -> Vec<core::LiveEvent> {
        let unseen: Vec<&Message> = {
            let times = lock(&self.times);
            newest_first
                .iter()
                .filter(|message| !times.contains_key(&message.id))
                .collect()
        };
        unseen
            .into_iter()
            .rev()
            .flat_map(|message| self.message_events(message))
            .collect()
    }

    /// A new message as the page's live events: one per page message.
    fn message_events(&self, message: &Message) -> Vec<core::LiveEvent> {
        let chat_id = namespaced(&self.id, &message.chat_id);
        match self.page_messages(message) {
            Ok(parts) => parts
                .into_iter()
                .map(|part| {
                    if message.outgoing {
                        // Sent from here or from another of the account's
                        // devices: it keeps its id.
                        core::LiveEvent::Sent {
                            chat_id: chat_id.clone(),
                            old_id: part.id.clone(),
                            message: part,
                        }
                    } else {
                        core::LiveEvent::Message {
                            chat_id: chat_id.clone(),
                            message: part,
                        }
                    }
                })
                .collect(),
            Err(error) => {
                tracing::warn!("instagram page: {error}");
                Vec::new()
            }
        }
    }

    /// A new connection stands: its client serves the commands, and the
    /// page gets the chat list again.
    fn serve(&self, client: Arc<Client>) {
        self.set_client(client);
        *lock(&self.problem) = None;
        self.trouble(String::new(), None);
        let previews = self.previews();
        self.push(
            previews
                .into_iter()
                .map(|preview| core::LiveEvent::Preview { preview }),
        );
    }

    /// Stops the account: the task that keeps it connected, then writes
    /// what it shows.
    async fn stop(&self) {
        let pump = lock(&self.pump).take();
        if let Some(pump) = pump {
            self.activity.leave().await;
            pump.abort();
            let _ = pump.await;
        }
        self.disconnected();
        self.retire_client();
        self.save(true);
    }

    /// A message as the page draws it: one page message per photo or video
    /// of an album (`<id>#<n>` after the first, sharing `album`), the text
    /// with the first.
    fn page_messages(&self, message: &Message) -> Result<Vec<core::Message>, String> {
        lock(&self.reactions).insert(message.id.clone(), message.reactions.clone());
        lock(&self.times).insert(message.id.clone(), message.date);
        if message.outgoing && message.service.is_none() {
            lock(&self.mine).insert(message.id.clone(), message.media.is_empty());
        }
        if message.service.is_some() {
            lock(&self.lines).insert(message.id.clone());
        }
        lock(&self.bodies).insert(message.id.clone(), chats::Body::of(message));
        let count = message.media.len().max(1);
        lock(&self.parts).insert(message.id.clone(), count);
        let (sender, reply) = {
            let overview = lock(&self.overview);
            let sender = core::Sender {
                id: message.sender.clone(),
                name: overview.name_of(&message.sender),
            };
            let reply = message.reply.as_ref().map(|reply| core::Reply {
                message_id: reply.message_id.clone(),
                chat_id: String::new(),
                sender: overview.name_of(&reply.sender),
                sender_id: reply.sender.clone(),
                text: reply.text.clone(),
                label: false,
                quoted: false,
            });
            (sender, reply)
        };
        let text = match (&message.unsupported, message.text.is_empty()) {
            (Some(what), true) if message.media.is_empty() => unsupported_text(what),
            _ => message.text.clone(),
        };
        let album = (count > 1).then(|| message.id.clone());
        let label = message.service.is_some() || (message.text.is_empty() && !text.is_empty());
        let base = core::Message {
            text,
            label,
            outgoing: message.outgoing,
            date: clamp(message.date),
            sender: Some(sender),
            edited: message.edited,
            album,
            service: message.service.clone(),
            // Instagram says that it was sent on, and not whose it was.
            forward: message.forwarded.then(core::Forward::default),
            shared: message.wordless,
            entities: if message.service.is_none() {
                mentions::entities(&message.mentions)
            } else {
                Vec::new()
            },
            ..core::Message::default()
        };
        if message.media.is_empty() {
            let shown = core::Message {
                id: message.id.clone(),
                reply,
                reactions: reactions(&message.reactions),
                link_preview: match &message.share {
                    Some(share) => Some(self.card(message, share)?),
                    None => None,
                },
                link_media: match &message.share {
                    Some(_) => self.kept(&message.id)?,
                    None => None,
                },
                ..base
            };
            if message.share.is_some() {
                lock(&self.shares).insert(message.id.clone(), shown.clone());
            }
            return Ok(vec![shown]);
        }
        message
            .media
            .iter()
            .enumerate()
            .map(|(index, media)| {
                let first = index == 0;
                let caption = if first {
                    base.text.clone()
                } else {
                    String::new()
                };
                Ok(core::Message {
                    id: part_id(&message.id, index),
                    text: caption.clone(),
                    media: Some(self.media(message, index, media, caption)?),
                    reply: if first { reply.clone() } else { None },
                    reactions: if first {
                        reactions(&message.reactions)
                    } else {
                        Vec::new()
                    },
                    ..base.clone()
                })
            })
            .collect()
    }

    /// A share as the page's link card.
    fn card(&self, message: &Message, share: &Share) -> Result<core::LinkPreview, String> {
        let media = match &share.picture {
            Some(url) => {
                let file_id = lock(&self.files).id(File {
                    key: format!("{}#share", message.id),
                    url: url.clone(),
                    from: Some(MediaAt {
                        chat_id: message.chat_id.clone(),
                        message_id: message.id.clone(),
                        index: 0,
                        preview: false,
                        share: true,
                    }),
                })?;
                vec![core::Media {
                    kind: core::MediaKind::Photo,
                    file_id,
                    thumb_file_id: None,
                    mini: None,
                    width: i32::try_from(share.width).unwrap_or(0),
                    height: i32::try_from(share.height).unwrap_or(0),
                    duration: 0,
                    name: String::new(),
                    mime: "image/jpeg".into(),
                    size: 0,
                    caption: String::new(),
                    secret: false,
                    spoiler: false,
                    destruct: None,
                    kept: false,
                    waveform: Vec::new(),
                    destroyed: false,
                    set_id: None,
                    listened: false,
                }]
            }
            None => Vec::new(),
        };
        let parsed = url::Url::parse(&share.url).ok();
        let host = parsed
            .as_ref()
            .and_then(url::Url::host_str)
            .map(|host| host.trim_start_matches("www.").to_owned())
            .unwrap_or_default();
        let site = if host == "instagram.com" {
            "Instagram".to_owned()
        } else {
            host
        };
        Ok(core::LinkPreview {
            url: share.url.clone(),
            site,
            title: share.title.clone(),
            description: share.description.clone(),
            large: !media.is_empty(),
            media,
            ..core::LinkPreview::default()
        })
    }

    /// The media downloaded from a message's link, its files numbered for
    /// this run (ids start over with the app; the files keep their names).
    fn kept(&self, message_id: &str) -> Result<Option<core::LinkMedia>, String> {
        let record = linked_dir(&self.dir).join(format!("{}.json", file_name(message_id)));
        let Some(mut kept) = std::fs::read(record)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<core::LinkMedia>(&bytes).ok())
        else {
            return Ok(None);
        };
        let mut files = lock(&self.files);
        for (index, media) in kept.media.iter_mut().enumerate() {
            media.file_id = files.id(linked_file(message_id, index))?;
        }
        Ok(Some(kept))
    }

    fn media(
        &self,
        message: &Message,
        index: usize,
        media: &Media,
        caption: String,
    ) -> Result<core::Media, String> {
        let at = |preview: bool| MediaAt {
            chat_id: message.chat_id.clone(),
            message_id: message.id.clone(),
            index,
            preview,
            share: false,
        };
        let key = format!("{}#{index}", message.id);
        let mut files = lock(&self.files);
        let file_id = files.id(File {
            key: key.clone(),
            url: media.url.clone(),
            from: Some(at(false)),
        })?;
        // A video's still, to show before it plays.
        let thumb_file_id = match (&media.preview, media.kind) {
            (Some(preview), MediaKind::Video | MediaKind::Animation) if *preview != media.url => {
                Some(files.id(File {
                    key: format!("{key}#preview"),
                    url: preview.clone(),
                    from: Some(at(true)),
                })?)
            }
            _ => None,
        };
        Ok(core::Media {
            kind: media_kind(media.kind),
            file_id,
            thumb_file_id,
            mini: None,
            width: i32::try_from(media.width).unwrap_or(0),
            height: i32::try_from(media.height).unwrap_or(0),
            duration: i32::try_from(media.duration).unwrap_or(0),
            name: media.name.clone(),
            mime: media.mime.clone(),
            size: i64::try_from(media.size).unwrap_or(i64::MAX),
            caption,
            secret: false,
            spoiler: false,
            destruct: None,
            kept: false,
            waveform: waveform(&media.waveform),
            destroyed: false,
            set_id: None,
            listened: false,
        })
    }

    /// The page message ids an Instagram message became.
    fn part_ids(&self, message_id: &str) -> Vec<String> {
        let count = lock(&self.parts).get(message_id).copied().unwrap_or(1);
        (0..count).map(|index| part_id(message_id, index)).collect()
    }

    /// Whether to read the chat list for a chat it does not have: a request
    /// or a hidden chat stays off it, and its every message would read the
    /// list again.
    fn look_for(&self, chat_id: &str) -> bool {
        let mut unlisted = lock(&self.unlisted);
        let now = Instant::now();
        let looked = unlisted
            .get(chat_id)
            .is_some_and(|at| now.duration_since(*at) < UNLISTED);
        if !looked {
            unlisted.insert(chat_id.to_owned(), now);
        }
        !looked
    }

    /// One of the client's live changes, as the page's live events. A
    /// message in a chat not listed yet reads the chat list's first page.
    async fn apply(&self, client: &Client, event: model::LiveEvent) -> Vec<core::LiveEvent> {
        let id = self.id.clone();
        match event {
            model::LiveEvent::Message { message } => {
                let known = lock(&self.overview)
                    .chats
                    .iter()
                    .any(|chat| chat.id == message.chat_id);
                if known {
                    lock(&self.overview).message(&message, snippet(&message));
                } else if self.look_for(&message.chat_id) {
                    // Instagram's row already has the message and its count.
                    match client.chats(None, CHAT_PAGE).await {
                        Ok(page) => lock(&self.overview).merge_chats(page.chats),
                        Err(error) => tracing::warn!("instagram: chat list: {error}"),
                    }
                }
                let mut events = self.message_events(&message);
                events.extend(self.wrote(&message.chat_id, &message.sender));
                events.extend(self.preview_of(&message.chat_id));
                events
            }
            model::LiveEvent::Edited {
                chat_id,
                message_id,
                text,
            } => {
                self.pin_edited(&chat_id, &message_id);
                self.body_edited(&message_id, &text);
                let entities = self.names_in(&chat_id, &text);
                vec![core::LiveEvent::Edited {
                    chat_id: namespaced(&id, &chat_id),
                    message_id,
                    text,
                    entities,
                    media: None,
                    poll: None,
                    link_preview: None,
                }]
            }
            model::LiveEvent::Deleted {
                chat_id,
                message_id,
            } => {
                self.pin_gone(&chat_id, &message_id);
                vec![core::LiveEvent::Deleted {
                    chat_id: namespaced(&id, &chat_id),
                    message_ids: self.part_ids(&message_id),
                    // This client keeps no messages of its own.
                    kept: Vec::new(),
                    expired: Vec::new(),
                }]
            }
            model::LiveEvent::Reactions {
                chat_id,
                message_id,
                reactions: list,
            } => {
                lock(&self.reactions).insert(message_id.clone(), list.clone());
                vec![core::LiveEvent::Reactions {
                    chat_id: namespaced(&id, &chat_id),
                    message_id,
                    reactions: reactions(&list),
                    comments: None,
                }]
            }
            model::LiveEvent::Read {
                chat_id,
                user_id,
                date,
            } => {
                let me = self.me();
                {
                    let mut overview = lock(&self.overview);
                    if user_id == me {
                        // Read on another of the account's devices; up to
                        // an older message leaves the chat unread.
                        let all = match overview.chat_mut(&chat_id) {
                            Some(chat) if date >= chat.date => {
                                chat.unread = false;
                                true
                            }
                            Some(_) => false,
                            None => true,
                        };
                        if all {
                            overview.unread.insert(chat_id.clone(), 0);
                        }
                    } else if let Some(chat) = overview.chat_mut(&chat_id) {
                        chat.read_outbox = chat.read_outbox.max(date);
                    }
                }
                self.preview_of(&chat_id).into_iter().collect()
            }
            model::LiveEvent::Chat { chat_id, change } => {
                if let model::ChatChange::Themed(theme) = change {
                    self.themed(&chat_id, theme);
                    return Vec::new();
                }
                if let Some(chat) = lock(&self.overview).chat_mut(&chat_id) {
                    chat.change(change);
                }
                self.preview_of(&chat_id).into_iter().collect()
            }
            model::LiveEvent::Pins {
                chat_id,
                pinned,
                unpinned,
            } => self.pins_changed(&chat_id, &pinned, &unpinned),
            model::LiveEvent::MarkedUnread { chat_id } => {
                {
                    let mut overview = lock(&self.overview);
                    if let Some(chat) = overview.chat_mut(&chat_id) {
                        chat.unread = true;
                    }
                    let count = overview.unread.entry(chat_id.clone()).or_default();
                    *count = (*count).max(1);
                }
                self.preview_of(&chat_id).into_iter().collect()
            }
            // `keep_open` handles the connection's own state.
            model::LiveEvent::Connection { .. } => Vec::new(),
        }
    }
}

fn fresh_part_name() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    format!("{nanos}-{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

/// A downloaded file's name on disk, from what it is (`File::key`): file
/// ids start over with the app, the files stay.
fn file_name(key: &str) -> String {
    use sha2::Digest;
    hex::encode(sha2::Sha256::digest(key.as_bytes()))
}

/// Where an account keeps what was downloaded from its messages' links:
/// a record per message (its `LinkMedia`); the files are with the others.
fn linked_dir(account: &Path) -> PathBuf {
    account.join("linked")
}

/// The `index`th file downloaded from a message's link. It has no address:
/// it is on this device or not at all.
fn linked_file(message_id: &str, index: usize) -> File {
    File {
        key: format!("{message_id}#link{index}"),
        url: String::new(),
        from: None,
    }
}

/// A message whose link the shell downloads (`Accounts::link_target`).
pub struct LinkTarget {
    live: Arc<Live>,
    message_id: String,
}

impl LinkTarget {
    /// The `index`th file's id, and where it goes.
    pub fn file(&self, index: usize) -> Result<(i32, PathBuf), String> {
        let file = linked_file(&self.message_id, index);
        let path = self.live.dir.join(FILES).join(file_name(&file.key));
        Ok((lock(&self.live.files).id(file)?, path))
    }

    /// A scratch directory for the downloads in progress.
    pub fn staging(&self) -> PathBuf {
        linked_dir(&self.live.dir).join(format!("{}.part", file_name(&self.message_id)))
    }

    /// The message with the media already downloaded from `url`, if any.
    pub fn kept(&self, url: &str) -> Result<Option<core::Message>, String> {
        match self.live.kept(&self.message_id)? {
            Some(kept) if kept.url == url => self.message(kept).map(Some),
            _ => Ok(None),
        }
    }

    /// Reports how far the download is, under the id the page chose. Only
    /// the newest report waits for the page.
    pub fn progress(&self, file_id: i32, done: i64, total: i64, complete: bool) {
        lock(&self.live.events).retain(|event| {
            !matches!(event, core::LiveEvent::Progress { file_id: known, .. } if *known == file_id)
        });
        self.live.push([core::LiveEvent::Progress {
            file_id,
            done,
            total,
            upload: false,
            complete,
        }]);
    }

    /// Keeps the downloaded media, its files already in place, and answers
    /// with the message that has it.
    pub fn keep(&self, media: core::LinkMedia) -> Result<core::Message, String> {
        let failed = |_| "could not save the media".to_owned();
        let dir = linked_dir(&self.live.dir);
        crm_chat_network::whole::make_inside(&self.live.dir, &dir).map_err(|_| failed(()))?;
        let bytes = serde_json::to_vec(&media).map_err(|_| failed(()))?;
        write_private(
            &dir.join(format!("{}.json", file_name(&self.message_id))),
            &bytes,
        )
        .map_err(|_| failed(()))?;
        self.message(media)
    }

    fn message(&self, media: core::LinkMedia) -> Result<core::Message, String> {
        let mut shares = lock(&self.live.shares);
        let message = shares.get_mut(&self.message_id).ok_or(NO_SHARE)?;
        message.link_media = Some(media);
        Ok(message.clone())
    }
}

const NO_SHARE: &str = "Open the chat again, then try once more.";

/// Part `name` of an account, when it is a name `fresh_part_name` makes.
fn part_path(account: &Path, name: &str) -> Result<PathBuf, String> {
    let valid = !name.is_empty()
        && name.len() <= 48
        && name
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b'-');
    if valid {
        Ok(account.join(PARTS).join(name))
    } else {
        Err("FILE_INVALID".into())
    }
}

/// Makes an account's directory, readable by this user only.
fn private_dir(dir: &Path) -> Result<(), String> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(dir).map_err(|error| error.to_string())
}

/// An error as the page shows it.
fn shown(error: Error) -> String {
    error.to_string()
}

impl Accounts {
    /// The accounts under `root`; none is opened until `restore` or a
    /// login.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        presence::number(&root);
        Self {
            root,
            open: tokio::sync::Mutex::new(HashMap::new()),
            opener: Arc::new(connect),
            adopting: tokio::sync::Mutex::new(()),
            haste: 1,
            clock: pace::wall_clock(),
            ghosts: Ghosts::default(),
            news: Arc::default(),
        }
    }

    pub(crate) fn dir(&self, id: &str) -> PathBuf {
        self.root.join(id)
    }

    /// Account `id`'s client while it is connected.
    pub(crate) async fn connected_client(&self, id: &str) -> Option<Arc<Client>> {
        let live = self.open.lock().await.get(id).cloned()?;
        live.client().ok()
    }

    async fn live(&self, id: &str) -> Result<Arc<Live>, String> {
        valid_id(id)?;
        self.open
            .lock()
            .await
            .get(id)
            .cloned()
            .ok_or_else(|| "Instagram account is not open".to_owned())
    }

    fn run(&self, live: &Arc<Live>, connected: Option<Connected>) {
        *lock(&live.pump) = Some(tokio::spawn(keep::keep_open(
            Arc::downgrade(live),
            self.opener.clone(),
            connected,
        )));
    }

    /// Shows an account as this device keeps it, and connects it behind
    /// that. One Instagram has logged out is shown only.
    async fn show(&self, id: &str) -> Result<Arc<Live>, String> {
        valid_id(id)?;
        let mut open = self.open.lock().await;
        if let Some(live) = open.get(id) {
            return Ok(live.clone());
        }
        let dir = self.dir(id);
        crate::store::clear_leftovers(&dir);
        let session = Session::load(&dir)
            .map_err(shown)?
            .ok_or("no saved login")?;
        let overview = Overview::load(&dir, &session.user_id);
        let live = if logged_out(&dir) {
            Arc::new(Live::new(
                id,
                dir,
                overview,
                core::Connection::LoggedOut,
                self.haste,
                self.clock.clone(),
            ))
        } else {
            let live = Arc::new(Live::new(
                id,
                dir,
                overview,
                core::Connection::Connecting,
                self.haste,
                self.clock.clone(),
            ));
            let _ = live.news.set(self.news.clone());
            self.run(&live, None);
            live
        };
        open.insert(id.to_owned(), live.clone());
        Ok(live)
    }

    /// The accounts this device keeps, at once: every directory under the
    /// root holding a saved login, as it last stood. They connect behind
    /// that (`updates` says when), however long the network is away. One
    /// Instagram has logged out stays, for the person to remove.
    pub async fn restore(&self) -> Result<Vec<core::Account>, String> {
        let entries = match std::fs::read_dir(&self.root) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error.to_string()),
        };
        let mut ids: Vec<String> = entries
            .flatten()
            .filter(|entry| Session::path(&entry.path()).is_file())
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|id| valid_id(id).is_ok())
            .collect();
        ids.sort();
        let mut accounts = Vec::new();
        for id in ids {
            match self.show(&id).await {
                Ok(live) => accounts.push(account_of(&id, &live)),
                Err(error) => tracing::warn!("instagram: restore {id}: {error}"),
            }
        }
        Ok(accounts)
    }

    /// Takes the cookies of Instagram's own login page (the shell's login
    /// window) as account `id`'s login, connects it and reads its chat list.
    /// `None` while the page is not logged in yet (no `sessionid`,
    /// `csrftoken` and `ds_user_id` cookies). A login Instagram does not
    /// take leaves nothing behind.
    ///
    /// A login of a user already here renews that account
    /// (`crm_chat_network::renewal`): the new session takes the place of the
    /// old in its folder, and one that fails leaves it the session it had.
    /// The replaced session is not ended at Instagram, as `logout` does not
    /// end one either: both logins can come from the same browser window,
    /// whose device cookies they share, and a logout sent right after a login
    /// is one more thing for Instagram to find odd. It is listed at Instagram
    /// under "Where you're logged in".
    pub async fn finish_login(
        &self,
        id: &str,
        cookies: CookieJar,
        identity: BrowserIdentity,
    ) -> Result<Option<core::AuthStep>, String> {
        valid_id(id)?;
        let Ok(session) = Session::from_cookies(cookies, identity) else {
            return Ok(None);
        };
        let _one = self.adopting.lock().await;
        let renewed = self.account_of(id, &session.user_id).await;
        let id = renewed.as_deref().unwrap_or(id);
        let dir = self.dir(id);
        let before = match &renewed {
            Some(_) => Some(self.set_aside(id).await?),
            None => None,
        };
        let opened = async {
            private_dir(&dir)?;
            session.save(&dir).map_err(shown)?;
            // A login that ended here before is not this one's.
            let _ = std::fs::remove_file(dir.join(LOGGED_OUT));
            // Nor was the push address registered for this session.
            crate::push::forget_registration(&dir);
            // Nor its page, or what was asked of it before.
            crate::client::forget_page(&dir);
            Pacer::open(&dir, self.clock.clone()).reset();
            let (client, viewer) = (self.opener)(dir.clone(), Start::Load((self.clock)()))
                .await
                .map_err(shown)?
                .ok_or("Instagram's page did not load")?;
            let live = Arc::new(Live::new(
                id,
                dir.clone(),
                Overview::load(&dir, &session.user_id),
                core::Connection::Updating,
                self.haste,
                self.clock.clone(),
            ));
            live.pacer.change(|pace, now| pace.reloaded(now, true));
            live.identify(&viewer);
            // A login starts from Instagram's list, whatever was kept.
            lock(&live.overview).position = None;
            live.read_newest(&client).await.map_err(shown)?;
            Ok::<_, String>((live, (client, viewer)))
        }
        .await;
        let (live, connected) = match opened {
            Ok(opened) => opened,
            Err(error) => {
                match before {
                    Some(before) => {
                        before.put_back().map_err(|error| error.to_string())?;
                        self.show(id).await?;
                    }
                    None => {
                        let _ = self.forget(id).await;
                    }
                }
                return Err(error);
            }
        };
        let account = account_of(id, &live);
        let _ = live.news.set(self.news.clone());
        self.run(&live, Some(connected));
        self.open.lock().await.insert(id.to_owned(), live);
        Ok(Some(core::AuthStep::Authorized { account }))
    }

    /// The browser account `id` logged in with, for the same person to log
    /// in again from: their Instagram user id and its device cookies. `None` for
    /// an account not kept here.
    pub fn device(&self, id: &str) -> Result<Option<(String, Vec<Cookie>)>, String> {
        valid_id(id)?;
        let session = Session::load(&self.dir(id)).map_err(|error| error.to_string())?;
        Ok(session.map(|session| (session.user_id.clone(), session.device_cookies())))
    }

    /// The account of Instagram's `user` that a login under `login` renews.
    async fn account_of(&self, login: &str, user: &str) -> Option<String> {
        let open = self.open.lock().await;
        let kept = open.values().map(|live| renewal::Kept {
            id: live.id.clone(),
            user: live.me(),
            works: *lock(&live.connection) != core::Connection::LoggedOut,
            added: renewal::added(&live.dir),
        });
        renewal::renews(kept, login, user)
    }

    /// Stops account `id` for a login to take its place, with the login it
    /// has.
    async fn set_aside(&self, id: &str) -> Result<renewal::Before, String> {
        let live = self.open.lock().await.remove(id);
        if let Some(live) = live {
            live.stop().await;
        }
        match renewal::Before::read(
            &self.dir(id),
            &[
                crate::session::FILE,
                LOGGED_OUT,
                crate::push::ADDRESS_FILE,
                pace::FILE,
            ],
        ) {
            Ok(before) => Ok(before),
            Err(error) => {
                self.show(id).await?;
                Err(error.to_string())
            }
        }
    }

    /// Where a login stands: the account once it is open.
    pub async fn poll(&self, id: &str) -> Result<Option<core::AuthStep>, String> {
        valid_id(id)?;
        let live = self.open.lock().await.get(id).cloned();
        Ok(live.map(|live| core::AuthStep::Authorized {
            account: account_of(id, &live),
        }))
    }

    /// Forgets everything this device kept of the account. The Instagram
    /// session itself stays valid until it ends there.
    pub async fn logout(&self, id: &str) -> Result<(), String> {
        self.forget(id).await
    }

    /// Disconnects every open account, writing what each shows.
    pub async fn close(&self) {
        let open: Vec<Arc<Live>> = self
            .open
            .lock()
            .await
            .drain()
            .map(|(_, live)| live)
            .collect();
        for live in open {
            live.stop().await;
        }
    }

    async fn forget(&self, id: &str) -> Result<(), String> {
        valid_id(id)?;
        let live = self.open.lock().await.remove(id);
        if let Some(live) = live {
            live.stop().await;
        }
        match tokio::fs::remove_dir_all(self.dir(id)).await {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.to_string()),
        }
    }

    pub async fn load_account(&self, id: &str) -> Result<core::Account, String> {
        let live = self.live(id).await?;
        let account = account_of(id, &live);
        Ok(account)
    }

    pub async fn chat_previews(&self, id: &str) -> Result<Vec<core::ChatPreview>, String> {
        Ok(self.live(id).await?.previews())
    }

    /// A chat's newest messages, or the page older than `before` (the
    /// oldest message the page has of it), oldest first.
    pub async fn messages(
        &self,
        id: &str,
        chat_id: &str,
        before: Option<&str>,
    ) -> Result<Vec<core::Message>, String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        let cursor = match before {
            Some(before) => {
                let key = format!("{chat}\n{}", base_id(before));
                // Only the oldest message of a page names an older one.
                match lock(&live.cursors).get(&key).cloned() {
                    Some(cursor) => Some(cursor),
                    None => return Ok(Vec::new()),
                }
            }
            None => None,
        };
        let limit = if before.is_some() {
            OLDER_PAGE
        } else {
            HISTORY_LIMIT
        };
        let _reading = match before {
            Some(_) => None,
            None => Some(live.reading.lock().await),
        };
        let page = live
            .client()?
            .history(chat, cursor.as_deref(), limit)
            .await
            .map_err(shown)?;
        if before.is_none() {
            let pinned = page.pinned.as_deref().unwrap_or_default();
            live.keep_pins(chat, pinned, &page.messages);
        }
        lock(&live.opened).insert(chat.to_owned());
        if let (Some(oldest), Some(cursor)) = (page.messages.last(), page.cursor) {
            lock(&live.cursors).insert(format!("{chat}\n{}", oldest.id), cursor);
        }
        let mut out = Vec::new();
        for message in page.messages.iter().rev() {
            let mut parts = live.page_messages(message)?;
            if let Some(first) = parts.first_mut() {
                first.pinned = live.is_pinned(chat, &message.id);
            }
            out.extend(parts);
        }
        if let Err(error) = live.texts.keep_page(chat_id, &out) {
            tracing::warn!("instagram: {error}");
        }
        if before.is_none() {
            out.extend(live.outbox.of(chat_id));
        }
        Ok(out)
    }

    /// The kept texts holding `query`, newest first; in one chat, from one
    /// person, when given.
    pub(crate) async fn search_texts(
        &self,
        id: &str,
        chat_id: Option<&str>,
        query: &str,
        sender: Option<&str>,
    ) -> crm_chat_network::Result<Vec<core::FoundMessage>> {
        let live = self.live(id).await?;
        let me = live.me();
        let sender = sender.map(|sender| if sender == "me" { me.as_str() } else { sender });
        live.texts.search(query, chat_id, sender)
    }

    /// Those who wrote in a chat and have `query` in their name.
    pub(crate) async fn writers(
        &self,
        id: &str,
        chat_id: &str,
        query: &str,
    ) -> crm_chat_network::Result<Vec<core::Sender>> {
        self.live(id).await?.texts.senders(chat_id, query)
    }

    /// Account `id`'s user id and chat list as last kept, without
    /// connecting (Android shows a push's message from it).
    pub(crate) async fn saved_chats(&self, id: &str) -> Result<(String, Vec<Chat>), String> {
        valid_id(id)?;
        let open = self.open.lock().await.get(id).cloned();
        if let Some(live) = open {
            let overview = lock(&live.overview);
            return Ok((overview.user_id.clone(), overview.chats.clone()));
        }
        let dir = self.dir(id);
        let session = Session::load(&dir)
            .map_err(shown)?
            .ok_or("no saved login")?;
        let overview = Overview::load(&dir, &session.user_id);
        Ok((overview.user_id, overview.chats))
    }

    /// Where account `id`'s connection stands, without taking any of its
    /// events (Android's push handling waits for `Ready`).
    pub async fn connection(&self, id: &str) -> Result<core::Connection, String> {
        let live = self.live(id).await?;
        let state = *lock(&live.connection);
        Ok(state)
    }

    /// The account's live events: waits up to 25 s for one, then returns
    /// everything queued. The page's first poll gets the connection state at
    /// once.
    pub async fn updates(&self, id: &str, first: bool) -> Result<Vec<core::LiveEvent>, String> {
        let live = self.live(id).await?;
        if first {
            let state = *lock(&live.connection);
            let mut events = vec![core::LiveEvent::Connection { state }];
            let (text, page) = lock(&live.trouble).clone();
            if !text.is_empty() {
                events.push(core::LiveEvent::Trouble { text, page });
            }
            events.append(&mut lock(&live.events));
            return Ok(events);
        }
        let notified = live.notify.notified();
        if lock(&live.events).is_empty() {
            let _ = tokio::time::timeout(POLL_WAIT, notified).await;
        }
        let events = std::mem::take(&mut *lock(&live.events));
        Ok(events)
    }

    /// Sends a text, as a reply when `reply_to` names a message. The
    /// message comes back live as `Sent`, keeping its id. While Instagram
    /// cannot be reached it waits, marked as being sent, and goes once it
    /// can.
    pub async fn send_message(
        &self,
        id: &str,
        chat_id: &str,
        text: &str,
        reply_to: Option<&str>,
    ) -> Result<core::Message, String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        let otid = offline_threading_id();
        let state = *lock(&live.connection);
        let waits = live.outbox.waits(chat_id)
            || matches!(
                state,
                core::Connection::Connecting | core::Connection::WaitingForNetwork
            );
        if !waits {
            let client = match live.client() {
                Ok(client) => Some(client),
                // Only for now: between two connections there is none.
                Err(_) if matches!(state, core::Connection::Ready | core::Connection::Updating) => {
                    None
                }
                Err(error) => return Err(error),
            };
            if let Some(client) = client {
                let answers = reply_to.map(base_id);
                let sent = live.send_written(&client, &otid, chat, text, answers);
                match sent.await {
                    Ok(message_id) => {
                        return Ok(core::Message {
                            entities: live.names_in(chat, text),
                            ..live.sent(&message_id, text, reply_to)
                        })
                    }
                    Err(Error::Http(_)) => {}
                    Err(error) => return Err(shown(error)),
                }
            }
        }
        Ok(live.queue(otid, chat, text, reply_to))
    }

    /// The id Direct's messaging knows the account by, as another account
    /// names it among a group's members.
    pub async fn own_user_id(&self, id: &str) -> Result<String, String> {
        let live = self.live(id).await?;
        live.client()?.messaging_id().await.map_err(shown)
    }

    /// Makes a group of the account and `members` (messaging ids), named
    /// `title`, and lists it.
    pub async fn create_group(
        &self,
        id: &str,
        title: &str,
        members: &[String],
    ) -> Result<core::Chat, String> {
        let live = self.live(id).await?;
        let client = live.client()?;
        let thread = client.create_group(title, members).await.map_err(shown)?;
        // Instagram tells no one of an empty new thread: the list is read
        // again, the group on it.
        let page = client.chats(None, CHAT_PAGE).await.map_err(shown)?;
        let title = {
            let mut overview = lock(&live.overview);
            overview.merge_chats(page.chats);
            overview
                .chats
                .iter()
                .find(|chat| chat.id == thread)
                .map_or_else(|| title.to_owned(), |chat| chat.title.clone())
        };
        live.save(false);
        if let Some(event) = live.preview_of(&thread) {
            live.push([event]);
        }
        Ok(core::Chat {
            id: namespaced(id, &thread),
            title,
            kind: core::ChatKind::Group,
        })
    }

    /// Leaves a group; it goes from the list.
    pub async fn leave_group(&self, id: &str, chat_id: &str) -> Result<(), String> {
        let live = self.live(id).await?;
        let thread = local(id, chat_id)?;
        let is_group = lock(&live.overview)
            .chats
            .iter()
            .any(|chat| chat.id == thread && chat.kind == ChatKind::Group);
        if !is_group {
            return Err(format!("{chat_id} is not a group"));
        }
        live.client()?.leave_group(thread).await.map_err(shown)?;
        live.texts.forget_chat(chat_id)?;
        {
            let mut overview = lock(&live.overview);
            overview.chats.retain(|chat| chat.id != thread);
            overview.unread.remove(thread);
        }
        live.save(true);
        Ok(())
    }

    /// Marks a chat read up to the newest of `message_ids`.
    pub async fn mark_read(
        &self,
        id: &str,
        chat_id: &str,
        message_ids: &[String],
    ) -> Result<(), String> {
        let telling = self.read_now(id, chat_id, message_ids);
        self.ghosts
            .during(id, chat_id, telling)
            .await
            .unwrap_or(Ok(()))
    }

    async fn read_now(
        &self,
        id: &str,
        chat_id: &str,
        message_ids: &[String],
    ) -> Result<(), String> {
        // Every way out says why in the log, without ids: the phone's log
        // is where a chat that stays unread is told apart.
        let live = self
            .live(id)
            .await
            .inspect_err(|_| diag!("mark read: the account is not open"))?;
        let chat =
            local(id, chat_id).inspect_err(|_| diag!("mark read: not this account's chat"))?;
        let newest = newest_read(&lock(&live.times), message_ids).map(str::to_owned);
        let Some(newest) = newest else {
            diag!("mark read: no message ids");
            return Ok(());
        };
        // Read straight after a start, before the account is connected: the
        // read waits for it rather than being lost.
        let mut waited = Duration::ZERO;
        let client = loop {
            match live.client() {
                Ok(client) => break client,
                Err(error) => {
                    let state = *lock(&live.connection);
                    let may_come = !matches!(
                        state,
                        core::Connection::LoggedOut | core::Connection::ActionRequired
                    );
                    if waited >= READ_WAITS || !may_come {
                        diag!("mark read: not connected");
                        return Err(error);
                    }
                }
            }
            tokio::time::sleep(READ_POLL).await;
            waited += READ_POLL;
        };
        let marked = match client.mark_read(chat, &newest).await {
            // Marking read needs the chat's older id, which reading it
            // teaches the client.
            Err(Error::Session(_)) => match client.history(chat, None, 1).await {
                Ok(_) => client.mark_read(chat, &newest).await,
                Err(error) => Err(error),
            },
            marked => marked,
        };
        match &marked {
            Ok(()) => diag!("marked a chat read"),
            Err(error) => diag!("mark read failed: {}", error.kind()),
        }
        marked.map_err(shown)?;
        {
            let mut overview = lock(&live.overview);
            overview.unread.insert(chat.to_owned(), 0);
            if let Some(row) = overview.chat_mut(chat) {
                row.unread = false;
            }
        }
        live.save(false);
        live.push(live.preview_of(chat));
        Ok(())
    }

    /// The device's network may have changed, or the page was away long
    /// enough for a phone to have dropped the connection: the live session
    /// starts over at once, and the chats the page has open get what came
    /// meanwhile. A dead connection would otherwise wait for a read to fail,
    /// and the messages of that while reach the chat list only.
    pub async fn network_changed(&self, id: &str) -> Result<(), String> {
        let live = self.live(id).await?;
        diag!("network changed: the live session starts over");
        live.restart.notify_waiters();
        Ok(())
    }

    /// The person wants the account connected now ("try again"): the next
    /// try waits for nothing, a full reload neither; or they did what
    /// Instagram asked on its page: the app looks at once. One that is
    /// connected stays so, and one Instagram logged out needs a login.
    pub async fn try_again(&self, id: &str) -> Result<(), String> {
        let live = self.live(id).await?;
        let state = *lock(&live.connection);
        match state {
            core::Connection::LoggedOut => Err(not_connected(state, None)),
            core::Connection::Ready | core::Connection::Updating => Ok(()),
            _ => {
                live.pacer.change(|pace, _| pace.person_asks());
                live.restart.notify_waiters();
                Ok(())
            }
        }
    }

    /// The person reached the end of the chat list, or searches it
    /// (`all`): the older chats not read yet come now, not at their slow
    /// pace.
    pub async fn more_chats(&self, id: &str, all: bool) -> Result<(), String> {
        let live = self.live(id).await?;
        live.want(if all {
            list::Wanted::All
        } else {
            list::Wanted::Page
        });
        Ok(())
    }

    /// Cuts account `id`'s live session from this side without a word, as
    /// a lost network does (the network half's `drop_connections`): the
    /// account says it waits for the network, then connects again by
    /// itself.
    #[cfg(feature = "testing")]
    pub(crate) async fn drop_connections(&self, id: &str) -> Result<(), String> {
        let live = self.live(id).await?;
        live.client()?;
        live.cut.notify_waiters();
        Ok(())
    }

    /// Takes the network from account `id`, or gives it back
    /// (`Network::lose_network`).
    #[cfg(any(test, feature = "testing"))]
    pub(crate) async fn lose_network(&self, id: &str, lost: bool) -> Result<(), String> {
        let live = self.live(id).await?;
        if lost {
            let client = live.client()?;
            client.http().lose_network(true);
            *lock(&live.lost) = Some(client);
            live.cut.notify_waiters();
        } else if let Some(client) = lock(&live.lost).take() {
            client.http().lose_network(false);
        }
        Ok(())
    }

    /// Instagram keeps no drafts on the web: nothing to do.
    pub async fn set_draft(&self, id: &str, chat_id: &str, _text: &str) -> Result<(), String> {
        self.live(id).await?;
        local(id, chat_id).map(|_| ())
    }

    /// Puts (`add`) or takes back this account's reaction. One reaction per
    /// person and message: a new one replaces the old.
    pub async fn react(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
        emoji: &str,
        add: bool,
    ) -> Result<(), String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        let message_id = base_id(message_id);
        live.client()?
            .react(chat, message_id, add.then_some(emoji))
            .await
            .map_err(shown)?;
        // Shown at once; Instagram's echo, if it sends one, says the same.
        let me = live.me();
        let list = {
            let mut all = lock(&live.reactions);
            let list = react(
                all.get(message_id).map(Vec::as_slice).unwrap_or_default(),
                &me,
                add.then_some(emoji),
            );
            all.insert(message_id.to_owned(), list.clone());
            list
        };
        live.push([core::LiveEvent::Reactions {
            chat_id: chat_id.to_owned(),
            message_id: message_id.to_owned(),
            reactions: reactions(&list),
            comments: None,
        }]);
        Ok(())
    }

    /// Hides a chat from this account's lists, as the web's "Delete chat"
    /// does: the others keep it, and a new message from them brings it
    /// back. Instagram deletes nothing for the others.
    pub async fn delete_chat(&self, id: &str, chat_id: &str, revoke: bool) -> Result<(), String> {
        let live = self.live(id).await?;
        let thread = local(id, chat_id)?;
        if revoke {
            return Err("Instagram deletes a chat for you alone, not for the others".into());
        }
        live.client()?.hide_thread(thread).await.map_err(shown)?;
        live.texts.forget_chat(chat_id)?;
        {
            let mut overview = lock(&live.overview);
            overview.chats.retain(|chat| chat.id != thread);
            overview.unread.remove(thread);
        }
        live.save(true);
        Ok(())
    }

    /// Changes a chat's row as `change` says, and shows it.
    fn changed(&self, live: &Live, thread: &str, change: impl FnOnce(&mut Chat, &mut i32)) {
        {
            let mut overview = lock(&live.overview);
            let mut unread = overview.unread.get(thread).copied().unwrap_or(0);
            if let Some(row) = overview.chat_mut(thread) {
                change(row, &mut unread);
                overview.unread.insert(thread.to_owned(), unread);
            }
        }
        live.save(false);
        live.push(live.preview_of(thread));
    }

    /// Mutes a chat for good, or unmutes it.
    pub async fn set_muted(&self, id: &str, chat_id: &str, muted: bool) -> Result<(), String> {
        let live = self.live(id).await?;
        let thread = local(id, chat_id)?;
        live.client()?.mute(thread, muted).await.map_err(shown)?;
        self.changed(&live, thread, |row, _| row.muted = muted);
        Ok(())
    }

    /// Pins a chat to the top of the list, or unpins it. Instagram has no
    /// Archive: `archived` is not read.
    pub async fn set_pinned(&self, id: &str, chat_id: &str, pinned: bool) -> Result<(), String> {
        let live = self.live(id).await?;
        let thread = local(id, chat_id)?;
        live.client()?.pin(thread, pinned).await.map_err(shown)?;
        self.changed(&live, thread, |row, _| row.pinned = pinned);
        Ok(())
    }

    /// Marks a whole chat unread as the list's "Mark as unread" does, or
    /// read: the mark goes, and the newest message is marked seen.
    pub async fn set_chat_read(&self, id: &str, chat_id: &str, read: bool) -> Result<(), String> {
        let telling = self.chat_read_now(id, chat_id, read);
        self.ghosts
            .during(id, chat_id, telling)
            .await
            .unwrap_or(Ok(()))
    }

    async fn chat_read_now(&self, id: &str, chat_id: &str, read: bool) -> Result<(), String> {
        let live = self.live(id).await?;
        let thread = local(id, chat_id)?;
        let client = live.client()?;
        client.mark_unread(thread, !read).await.map_err(shown)?;
        if read {
            let newest = client.history(thread, None, 1).await.map_err(shown)?;
            if let Some(message) = newest.messages.first() {
                client.mark_read(thread, &message.id).await.map_err(shown)?;
            }
        }
        self.changed(&live, thread, |row, unread| {
            row.unread = !read;
            *unread = if read { 0 } else { (*unread).max(1) };
        });
        Ok(())
    }

    /// What the person can do with a message.
    pub async fn message_actions(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
    ) -> Result<core::MessageActions, String> {
        let live = self.live(id).await?;
        local(id, chat_id)?;
        Ok(live.actions_on(message_id, now()))
    }

    /// Replaces the text of this account's message, within the quarter of
    /// an hour Instagram's web client allows; answers it as it is now.
    pub async fn edit_message(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        text: &str,
    ) -> Result<core::Message, String> {
        let live = self.live(id).await?;
        let thread = local(id, chat_id)?;
        let message = base_id(message);
        if text.trim().is_empty() {
            return Err("an edited message needs text".into());
        }
        let sent = lock(&live.times).get(message).copied();
        if sent.is_some_and(|at| now() - at > crate::api::EDIT_WINDOW_SECONDS) {
            return Err("Instagram edits a message only in the first 15 minutes".into());
        }
        let client = live.client()?;
        client.edit(thread, message, text).await.map_err(shown)?;
        live.pin_edited(thread, message);
        live.body_edited(message, text);
        let page = client
            .history(thread, None, HISTORY_LIMIT)
            .await
            .map_err(shown)?;
        let edited = page
            .messages
            .iter()
            .find(|kept| kept.id == message)
            .ok_or("Instagram edited the message but no longer shows it")?;
        let mut parts = live.page_messages(edited)?;
        if parts.is_empty() {
            return Err("Instagram edited the message but no longer shows it".into());
        }
        let mut shown = parts.remove(0);
        // The thread may lag behind the edit for a moment.
        shown.text = text.to_owned();
        shown.edited = true;
        Ok(shown)
    }

    /// Unsends this account's messages: they go for everyone. Instagram
    /// removes none for this account alone.
    pub async fn delete_messages(
        &self,
        id: &str,
        chat_id: &str,
        message_ids: &[String],
        revoke: bool,
    ) -> Result<(), String> {
        let live = self.live(id).await?;
        let thread = local(id, chat_id)?;
        if !revoke {
            return Err("Instagram unsends a message for everyone, not for you alone".into());
        }
        let client = live.client()?;
        let mut done: Vec<String> = Vec::new();
        for message in message_ids {
            let message = base_id(message);
            if done.iter().any(|gone| gone == message) {
                continue;
            }
            client.unsend(thread, message).await.map_err(shown)?;
            live.pin_gone(thread, message);
            done.push(message.to_owned());
        }
        let message_ids = done
            .iter()
            .flat_map(|message| live.part_ids(message))
            .collect();
        live.push([core::LiveEvent::Deleted {
            chat_id: chat_id.to_owned(),
            message_ids,
            kept: Vec::new(),
            expired: Vec::new(),
        }]);
        Ok(())
    }

    /// Whether this account ever wrote in a chat (`Network::talk`): its
    /// history, back to the start where that is near.
    pub async fn talk(&self, id: &str, chat_id: &str) -> Result<core::Talked, String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        let client = live.client()?;
        let mut said = Vec::new();
        let mut cursor: Option<String> = None;
        for page in 0..TALK_PAGES {
            if page > 0 {
                tokio::time::sleep(live.pause(READ_SPACING)).await;
            }
            let read = client.history(chat, cursor.as_deref(), HISTORY_LIMIT);
            let read = read.await.map_err(shown)?;
            said.extend(read.messages.iter().map(said_in));
            cursor = read.cursor;
            let talked = core::Talked::of(said.iter().copied(), cursor.is_none());
            let last = page + 1 == TALK_PAGES;
            if talked.talk != core::Talk::Unknown || cursor.is_none() || last {
                return Ok(talked);
            }
        }
        Ok(core::Talk::Unknown.into())
    }

    /// The chats waiting among the message requests, newest first.
    pub async fn message_requests(&self, id: &str) -> Result<Vec<core::ChatPreview>, String> {
        let live = self.live(id).await?;
        let requests = live
            .client()?
            .message_requests(REQUEST_PAGE)
            .await
            .map_err(shown)?;
        Ok(requests
            .iter()
            .map(|chat| live.chat_preview(chat, i32::from(chat.unread)))
            .collect())
    }

    /// Accepts a message request, and the chat joins the list; or deletes
    /// it, and its sender is not told.
    pub async fn answer_request(
        &self,
        id: &str,
        chat_id: &str,
        accept: bool,
    ) -> Result<(), String> {
        let live = self.live(id).await?;
        let thread = local(id, chat_id)?;
        let client = live.client()?;
        if !accept {
            client.delete_request(thread).await.map_err(shown)?;
            return Ok(());
        }
        client.accept_request(thread).await.map_err(shown)?;
        let page = client.chats(None, CHAT_PAGE).await.map_err(shown)?;
        let accepted = page.chats.into_iter().filter(|chat| chat.id == thread);
        lock(&live.overview).merge_chats(accepted.collect());
        live.save(false);
        live.push(live.preview_of(thread));
        Ok(())
    }

    /// The message a link's media is downloaded for; the page has shown it.
    pub async fn link_target(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
    ) -> Result<LinkTarget, String> {
        let live = self.live(id).await?;
        local(id, chat_id)?;
        if !lock(&live.shares).contains_key(message_id) {
            return Err(NO_SHARE.into());
        }
        Ok(LinkTarget {
            live,
            message_id: message_id.to_owned(),
        })
    }

    /// Where a file is on this device, downloading it first. A media URL
    /// that has expired is read again from the chat's newest messages.
    pub async fn file_path(&self, id: &str, file_id: i32) -> Result<String, String> {
        let live = self.live(id).await?;
        let file = lock(&live.files).get(file_id).ok_or("FILE_NOT_FOUND")?;
        let dir = self.dir(id).join(FILES);
        let path = dir.join(file_name(&file.key));
        if path.is_file() {
            return Ok(path.to_string_lossy().into_owned());
        }
        let client = live.client()?;
        let bytes = match client.download(&file.url).await {
            Ok(bytes) => bytes,
            // Its address expired. Without a network there is nothing to renew.
            Err(first @ Error::Status { .. }) => {
                match live.renewed(&client, file_id, &file).await {
                    Some(url) => client.download(&url).await.map_err(shown)?,
                    None => return Err(first.to_string()),
                }
            }
            Err(first) => return Err(first.to_string()),
        };
        crm_chat_network::whole::make_inside(&live.dir, &dir).map_err(|error| error.to_string())?;
        // Whole or not at all: what is at `path` is served as it is.
        let partial = dir.join(fresh_part_name());
        tokio::fs::write(&partial, bytes)
            .await
            .map_err(|error| error.to_string())?;
        tokio::fs::rename(&partial, &path)
            .await
            .map_err(|error| error.to_string())?;
        Ok(path.to_string_lossy().into_owned())
    }

    /// A file as base64, up to 64 MB.
    pub async fn file(&self, id: &str, file_id: i32) -> Result<String, String> {
        let path = self.file_path(id, file_id).await?;
        let bytes = tokio::fs::read(&path)
            .await
            .map_err(|error| error.to_string())?;
        if bytes.len() > MAX_FILE_BYTES {
            return Err("FILE_TOO_LARGE".into());
        }
        Ok(base64_encode(&bytes))
    }

    /// Writes one piece of a file the page streams before sending it (base64
    /// `data` at `offset`; a new part when `part` is None). Returns the
    /// part's name.
    pub async fn upload_part(
        &self,
        id: &str,
        part: Option<&str>,
        offset: u64,
        data: &str,
    ) -> Result<String, String> {
        self.live(id).await?;
        let bytes = base64_decode(data).ok_or("FILE_INVALID")?;
        if bytes.len() > MAX_PIECE_BYTES {
            return Err("FILE_INVALID".into());
        }
        let name = match part {
            Some(name) => name.to_owned(),
            None => fresh_part_name(),
        };
        let account = self.dir(id);
        let path = part_path(&account, &name)?;
        tokio::task::spawn_blocking(move || -> Result<(), String> {
            use std::io::Write;
            if let Some(parent) = path.parent() {
                crm_chat_network::whole::make_inside(&account, parent)
                    .map_err(|error| error.to_string())?;
            }
            let length = std::fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0);
            if length != offset {
                let _ = std::fs::remove_file(&path);
                return Err("FILE_INVALID".into());
            }
            if offset + bytes.len() as u64 > MAX_UPLOAD_BYTES {
                let _ = std::fs::remove_file(&path);
                return Err("FILE_TOO_LARGE".into());
            }
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path)
                .and_then(|mut file| file.write_all(&bytes))
                .map_err(|error| error.to_string())
        })
        .await
        .map_err(|error| error.to_string())??;
        Ok(name)
    }

    /// Removes a part the page gave up on.
    pub async fn upload_abort(&self, id: &str, part: &str) -> Result<(), String> {
        valid_id(id)?;
        match tokio::fs::remove_file(part_path(&self.dir(id), part)?).await {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.to_string()),
        }
    }

    /// Sends a photo, video, voice message or file, then its caption as a
    /// message of its own (Instagram has no captions). Returns the message
    /// as Instagram has it, with its media.
    pub async fn send_media(
        &self,
        id: &str,
        chat_id: &str,
        upload: core::Upload,
    ) -> Result<core::Message, String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        let client = live.client()?;
        let bytes = match &upload.part {
            Some(part) => {
                let path = part_path(&self.dir(id), part)?;
                let bytes = tokio::fs::read(&path)
                    .await
                    .map_err(|error| error.to_string());
                let _ = tokio::fs::remove_file(&path).await;
                bytes?
            }
            None => base64_decode(&upload.data).ok_or("FILE_INVALID")?,
        };
        let name = Path::new(&upload.name)
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .filter(|name| !name.is_empty() && !name.starts_with('.'))
            .unwrap_or_else(|| "file".to_owned());
        let mime = mime_of(&name, upload.kind);
        let file = match upload.kind {
            core::MediaKind::Voice => Upload::voice(&name, mime, bytes),
            _ => Upload::file(&name, mime, bytes),
        };
        let message_id = client
            .send_media(chat, &file, upload.reply_to.as_deref().map(base_id))
            .await
            .map_err(shown)?;
        let caption = upload.caption.trim();
        if !caption.is_empty() {
            let caption_id = client.send_text(chat, caption, None).await.map_err(shown)?;
            live.push([core::LiveEvent::Sent {
                chat_id: chat_id.to_owned(),
                old_id: caption_id.clone(),
                message: live.sent(&caption_id, caption, None),
            }]);
        }
        // The send answers with an id alone: the media's URL is Instagram's
        // to name, in the chat's history.
        let sent = match client.history(chat, None, 10).await {
            Ok(page) => page.messages.into_iter().find(|m| m.id == message_id),
            Err(error) => {
                tracing::warn!("instagram: the sent media: {error}");
                None
            }
        };
        match sent.map(|message| live.page_messages(&message)) {
            Some(Ok(parts)) if !parts.is_empty() => Ok(parts.into_iter().next().expect("a part")),
            _ => Ok(live.sent(&message_id, "", upload.reply_to.as_deref())),
        }
    }
}

impl Live {
    /// What Instagram allows for a message: one's own can be unsent, always
    /// for everyone, and a text of one's own edited for a while.
    fn actions_on(&self, message_id: &str, now: i64) -> core::MessageActions {
        let message = base_id(message_id);
        let mine = lock(&self.mine).get(message).copied();
        let sent = lock(&self.times).get(message).copied();
        core::MessageActions {
            can_edit: mine == Some(true)
                && sent.is_some_and(|at| now - at <= crate::api::EDIT_WINDOW_SECONDS),
            can_delete_for_all: mine.is_some(),
            can_delete_for_self: false,
            can_reply: true,
            can_translate: {
                let bodies = lock(&self.bodies);
                bodies.get(message).is_some_and(chats::Body::translates)
            },
            can_pin: !lock(&self.lines).contains(message),
            goes_with: Vec::new(),
            reactions: crm_chat_network::usual_reactions(),
            can_replace: false,
            only_listed_reactions: false,
            can_see_readers: false,
        }
    }

    /// Keeps a text until Instagram can be reached, and sends it then,
    /// always under the same `otid`.
    fn queue(
        self: &Arc<Self>,
        otid: String,
        chat: &str,
        text: &str,
        reply_to: Option<&str>,
    ) -> core::Message {
        let chat_id = namespaced(&self.id, chat);
        let shown_as = self.outbox.put(&chat_id, None, text, reply_to);
        diag!("Instagram cannot be reached: a text waits");
        let (outbox, live) = (self.outbox.clone(), Arc::downgrade(self));
        let (chat, id) = (chat.to_owned(), shown_as.id.clone());
        let (text, reply_to) = (text.to_owned(), reply_to.map(str::to_owned));
        tokio::spawn(async move {
            let attempt = || async {
                let Some(live) = live.upgrade() else {
                    return Attempt::Ended;
                };
                let state = *lock(&live.connection);
                if state == core::Connection::ActionRequired {
                    return Attempt::Held;
                }
                let client = match live.client() {
                    Ok(client) => client,
                    Err(error) if state == core::Connection::LoggedOut => {
                        return Attempt::Refused(error)
                    }
                    Err(_) => return Attempt::Unreached,
                };
                let answers = reply_to.as_deref().map(base_id);
                let sent = live.send_written(&client, &otid, &chat, &text, answers);
                match sent.await {
                    Ok(message_id) => {
                        Attempt::Sent(Box::new(live.sent(&message_id, &text, reply_to.as_deref())))
                    }
                    Err(Error::Http(_)) => Attempt::Unreached,
                    Err(error) => Attempt::Refused(shown(error)),
                }
            };
            let told = outbox
                .deliver(&chat_id, &id, attempt, tokio::time::sleep)
                .await;
            if let (Some(event), Some(live)) = (told, live.upgrade()) {
                live.push([event]);
            }
        });
        shown_as
    }

    /// A message this account just sent, as the page shows it until
    /// Instagram's echo replaces it.
    fn sent(&self, message_id: &str, text: &str, reply_to: Option<&str>) -> core::Message {
        let date = now();
        lock(&self.times).insert(message_id.to_owned(), date);
        lock(&self.mine).insert(message_id.to_owned(), !text.is_empty());
        lock(&self.bodies).insert(message_id.to_owned(), chats::Body::written(text));
        let me = self.me();
        let name = lock(&self.overview).title();
        core::Message {
            id: message_id.to_owned(),
            text: text.to_owned(),
            outgoing: true,
            date: clamp(date),
            sender: Some(core::Sender { id: me, name }),
            reply: reply_to.map(|reply| core::Reply {
                message_id: reply.to_owned(),
                chat_id: String::new(),
                sender: String::new(),
                sender_id: String::new(),
                text: String::new(),
                label: false,
                quoted: false,
            }),
            ..core::Message::default()
        }
    }
}

impl Live {
    /// The address of `file` once `file.url` has expired: Instagram signs
    /// them for a while. The chat is read again, back to the file's message,
    /// which renews every other file on the way; so one at a time.
    async fn renewed(&self, client: &Client, file_id: i32, file: &File) -> Option<String> {
        let from = file.from.as_ref()?;
        let mut in_vain = self.renewing.lock().await;
        let newer = || {
            let now = lock(&self.files).get(file_id)?.url;
            (now != file.url).then_some(now)
        };
        if let Some(url) = newer() {
            return Some(url);
        }
        // A chat read back in vain has no message older than that either.
        if in_vain
            .get(&from.chat_id)
            .is_some_and(|at| at.elapsed() < RENEW_REST)
        {
            return None;
        }
        let mut cursor = None;
        for _ in 0..RENEW_PAGES {
            let page = client.history(&from.chat_id, cursor.as_deref(), HISTORY_LIMIT);
            let page = page.await.ok()?;
            lock(&self.files).renew(&page.messages);
            if page.messages.iter().any(|m| m.id == from.message_id) {
                return newer();
            }
            cursor = page.cursor;
            if cursor.is_none() {
                break;
            }
        }
        in_vain.insert(from.chat_id.clone(), Instant::now());
        newer()
    }
}

/// The URL of the file at `from`, a place in this message.
fn url_at(message: &Message, from: &MediaAt) -> Option<String> {
    if from.share {
        return message.share.as_ref()?.picture.clone();
    }
    let media = message.media.get(from.index)?;
    if from.preview {
        media.preview.clone()
    } else {
        Some(media.url.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Reply, User};

    fn media(kind: MediaKind, url: &str) -> Media {
        Media {
            kind,
            url: url.into(),
            preview: None,
            width: 320,
            height: 240,
            duration: 0,
            name: String::new(),
            mime: "image/jpeg".into(),
            size: 0,
            waveform: Vec::new(),
            attachment: String::new(),
        }
    }

    fn message(id: &str, chat: &str, media: Vec<Media>) -> Message {
        Message {
            id: id.into(),
            chat_id: chat.into(),
            sender: "2002".into(),
            date: 1_797_000_000,
            media,
            ..Message::default()
        }
    }

    fn chat(id: &str, date: i64, unread: bool) -> Chat {
        Chat {
            id: id.into(),
            kind: ChatKind::Dialog,
            title: "Bob".into(),
            untitled: true,
            picture: None,
            members: vec![User {
                id: "2002".into(),
                username: "bob".into(),
                name: "Bob".into(),
                picture: Some("https://scontent.example/v/pic_n.jpg?sig=1".into()),
                ..User::default()
            }],
            text: "hi".into(),
            label: false,
            service_line: false,
            shared: false,
            date,
            unread,
            muted: false,
            pinned: false,
            request: false,
            read_outbox: 0,
            read_at_ms: 0,
            last_outgoing: false,
            last_by: String::new(),
            last_by_id: String::new(),
            mentions: 0,
            admins: None,
            legacy_id: String::new(),
        }
    }

    fn overview() -> Overview {
        Overview {
            user_id: "1001".into(),
            username: "ann".into(),
            name: "Ann".into(),
            chats: vec![chat("900", 100, false), chat("901", 50, true)],
            unread: HashMap::from([("901".to_owned(), 3)]),
            ..Overview::default()
        }
    }

    fn live(dir: &Path) -> Live {
        Live::new(
            "acc",
            dir.to_owned(),
            overview(),
            core::Connection::Connecting,
            1,
            pace::wall_clock(),
        )
    }

    fn temp_root() -> PathBuf {
        std::env::temp_dir().join(format!("crm-chat-ig-page-{}", uuid::Uuid::new_v4()))
    }

    #[test]
    fn the_row_marks_this_accounts_newest_message_read_once_seen() {
        let mut row = chat("900", 100, false);
        assert_eq!(receipt(&row), core::Receipt::None);
        row.last_outgoing = true;
        assert_eq!(receipt(&row), core::Receipt::Sent);
        row.read_outbox = 99;
        assert_eq!(receipt(&row), core::Receipt::Sent);
        row.read_outbox = 100;
        assert_eq!(receipt(&row), core::Receipt::Read);
        // A message in, then one out: the new one is not read yet.
        let mut overview = overview();
        overview.chats[0].read_outbox = 100;
        let mut out = message("mid.$o", "900", Vec::new());
        out.outgoing = true;
        out.date = 200;
        assert!(overview.message(&out, "hi".into()));
        assert_eq!(receipt(&overview.chats[0]), core::Receipt::Sent);
    }

    #[test]
    fn only_this_accounts_messages_are_edited_and_unsent_and_never_for_it_alone() {
        let root = temp_root();
        let live = live(&root);
        let mut theirs = message("mid.$in", "900", Vec::new());
        theirs.date = 1_000;
        let mut mine = message("mid.$out", "900", Vec::new());
        mine.outgoing = true;
        mine.date = 1_000;
        live.page_messages(&theirs).expect("theirs");
        live.page_messages(&mine).expect("mine");
        let of = |id: &str, now: i64| {
            let actions = live.actions_on(id, now);
            assert!(!actions.can_delete_for_self);
            assert!(!actions.reactions.is_empty());
            (actions.can_edit, actions.can_delete_for_all)
        };
        assert_eq!(of("mid.$in", 1_060), (false, false));
        assert_eq!(of("mid.$out", 1_060), (true, true));
        // An album's later part is its message; an hour on it stays put.
        assert_eq!(of("mid.$out#2", 1_060), (true, true));
        assert_eq!(of("mid.$out", 4_600), (false, true));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_messages_from_others_after_the_read_mark_are_unread() {
        let at = |id: &str, date: i64, outgoing: bool| {
            let mut message = message(id, "900", Vec::new());
            message.date = date;
            message.outgoing = outgoing;
            message
        };
        // Newest first, as Instagram gives a page.
        let page = [
            at("5", 1_000_050, false),
            at("4", 1_000_040, true),
            at("3", 1_000_030, false),
            at("2", 1_000_020, false),
            at("1", 1_000_010, false),
        ];
        assert_eq!(unread_after(&page, 1_000_015_000), 3);
        // Read in the second the message came: it is read.
        assert_eq!(unread_after(&page, 1_000_050_000), 0);
        assert_eq!(unread_after(&page, 0), 4);
        assert_eq!(unread_after(&[], 0), 0);
    }

    #[test]
    fn requests_nobody_asked_for_come_at_an_uneven_beat() {
        let pauses: Vec<_> = (0..64).map(|_| paced(READ_SPACING)).collect();
        for pause in &pauses {
            assert!(
                *pause >= READ_SPACING.mul_f64(0.8) && *pause <= READ_SPACING.mul_f64(1.6),
                "{pause:?}"
            );
        }
        assert!(
            pauses.iter().any(|pause| *pause != pauses[0]),
            "the same pause every time"
        );
    }

    #[test]
    fn ids_and_chat_names() {
        assert!(valid_id("0b9c3c5e-7d1a-4c55-9f41-0d5f3f2a9b1e").is_ok());
        assert!(valid_id("../etc").is_err());
        assert_eq!(namespaced("acc", "900"), "acc:900");
        assert_eq!(local("acc", "acc:900"), Ok("900"));
        assert!(local("acc", "other:900").is_err());
        assert!(local("acc", "acc:").is_err());
        assert!(local("acc", "acc:../x").is_err());
        assert_eq!(base_id("mid.$a#2"), "mid.$a");
        assert_eq!(base_id("mid.$a"), "mid.$a");
        assert_eq!(part_id("mid.$a", 0), "mid.$a");
        assert_eq!(part_id("mid.$a", 1), "mid.$a#1");
        assert!(part_path(Path::new("/x"), "123-4").is_ok());
        assert!(part_path(Path::new("/x"), "../../a").is_err());
    }

    #[test]
    fn a_saved_file_is_named_by_its_message_not_its_id() {
        // Two launches meet the same media in a different order: their file
        // ids differ, the name on disk does not.
        let file = |key: &str| File {
            key: key.into(),
            url: format!("https://cdn.example/{key}"),
            from: None,
        };
        let mut first = Files::default();
        let a = first.id(file("mid.a#0")).unwrap();
        let mut second = Files::default();
        second.id(file("mid.b#0")).unwrap();
        let again = second.id(file("mid.a#0")).unwrap();
        assert_ne!(a, again);
        assert_eq!(
            file_name(&first.get(a).unwrap().key),
            file_name(&second.get(again).unwrap().key)
        );
        assert_ne!(file_name("mid.a#0"), file_name("mid.b#0"));
        // A newer URL for the same media keeps its id.
        let mut newer = file("mid.a#0");
        newer.url = "https://cdn.example/fresh".into();
        assert_eq!(first.id(newer).unwrap(), a);
        assert_eq!(first.get(a).unwrap().url, "https://cdn.example/fresh");
        assert_eq!(
            picture_key("https://scontent.example/v/pic_n.jpg?sig=1"),
            picture_key("https://scontent.example/v/pic_n.jpg?sig=2")
        );
    }

    #[test]
    fn an_album_becomes_one_page_message_per_photo() {
        let live = live(&temp_root());
        let mut album = message(
            "mid.$a",
            "900",
            vec![
                media(MediaKind::Photo, "https://cdn.example/1"),
                media(MediaKind::Photo, "https://cdn.example/2"),
            ],
        );
        album.text = "two".into();
        album.reply = Some(Reply {
            message_id: "mid.$r".into(),
            sender: "1001".into(),
            text: "earlier".into(),
        });
        let parts = live.page_messages(&album).unwrap();
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].id, "mid.$a");
        assert_eq!(parts[1].id, "mid.$a#1");
        assert!(parts
            .iter()
            .all(|part| part.album.as_deref() == Some("mid.$a")));
        assert_eq!(parts[0].text, "two");
        assert_eq!(parts[0].media.as_ref().unwrap().caption, "two");
        assert_eq!(parts[1].text, "");
        let reply = parts[0].reply.as_ref().unwrap();
        assert_eq!(
            (reply.sender.as_str(), reply.text.as_str()),
            ("Ann", "earlier")
        );
        assert!(parts[1].reply.is_none());
        assert_eq!(parts[0].sender.as_ref().unwrap().name, "Bob");
        assert_eq!(live.part_ids("mid.$a"), vec!["mid.$a", "mid.$a#1"]);
    }

    #[test]
    fn a_message_this_client_cannot_draw_says_what_it_was() {
        let live = live(&temp_root());
        let mut gif = message("mid.$g", "900", Vec::new());
        gif.unsupported = Some("GIF or sticker".into());
        let parts = live.page_messages(&gif).unwrap();
        assert_eq!(parts[0].text, "GIF or sticker: not supported here yet");
        assert_eq!(snippet(&gif), "GIF or sticker");
        let photo = message("mid.$p", "900", vec![media(MediaKind::Photo, "u")]);
        assert_eq!(snippet(&photo), "Photo");
    }

    #[test]
    fn a_line_about_the_chat_is_grey_and_nobodys_to_change() {
        let root = temp_root();
        let live = live(&root);
        let mut line = message("mid.l", "900", Vec::new());
        line.outgoing = true;
        line.text = "You named the group Trip".into();
        line.service = Some(core::ServiceEvent::Note {
            text: line.text.clone(),
        });
        let shown = live.page_messages(&line).unwrap().remove(0);
        assert_eq!(shown.service, line.service);
        assert_eq!(shown.text, "You named the group Trip");
        let actions = live.actions_on("mid.l", now());
        assert!(!actions.can_edit && !actions.can_delete_for_all);
        assert!(lock(&live.overview).message(&line, snippet(&line)));
        let row = lock(&live.overview).chats[0].clone();
        assert_eq!(
            (row.text.as_str(), row.last_by.as_str()),
            ("You named the group Trip", "")
        );
    }

    #[test]
    fn a_shared_reel_is_a_link_card_and_keeps_its_download() {
        const REEL: &str = "https://www.instagram.com/reel/AbC/";
        let root = temp_root();
        let mut reel = message("mid.$r", "9", Vec::new());
        reel.share = Some(Share {
            url: REEL.into(),
            title: "bob".into(),
            description: String::new(),
            reel: true,
            picture: Some("https://cdn.example/r.jpg".into()),
            width: 640,
            height: 1136,
        });
        assert_eq!(snippet(&reel), "Reel");
        std::fs::create_dir_all(&root).unwrap();
        let first = Arc::new(live(&root));
        let shown = first.page_messages(&reel).unwrap().remove(0);
        assert_eq!(shown.text, "");
        let card = shown.link_preview.unwrap();
        assert_eq!((card.url.as_str(), card.site.as_str()), (REEL, "Instagram"));
        assert_eq!(card.title, "bob");
        assert_eq!((card.media[0].width, card.media[0].height), (640, 1136));
        assert!(shown.link_media.is_none());

        let target = LinkTarget {
            live: Arc::clone(&first),
            message_id: "mid.$r".into(),
        };
        assert!(target.kept(REEL).unwrap().is_none());
        target.progress(-5, 1, 10, false);
        target.progress(-5, 4, 10, false);
        assert_eq!(lock(&first.events).len(), 1);
        let (file_id, path) = target.file(0).unwrap();
        let mut video = card.media[0].clone();
        video.kind = core::MediaKind::Video;
        video.file_id = file_id;
        let kept = target
            .keep(core::LinkMedia {
                url: REEL.into(),
                site: "instagram".into(),
                media: vec![video],
                ..core::LinkMedia::default()
            })
            .unwrap();
        assert_eq!(kept.id, "mid.$r");
        assert!(target.kept(REEL).unwrap().is_some());

        // After a restart the message still has it, at the same place.
        let again = live(&root);
        lock(&again.files).id(linked_file("other", 0)).unwrap();
        let shown = again.page_messages(&reel).unwrap().remove(0);
        let media = &shown.link_media.unwrap().media[0];
        let file = lock(&again.files).get(media.file_id).unwrap();
        assert_eq!(root.join(FILES).join(file_name(&file.key)), path);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_video_has_its_still_and_a_voice_its_waveform() {
        let live = live(&temp_root());
        let mut video = media(MediaKind::Video, "https://cdn.example/v.mp4");
        video.preview = Some("https://cdn.example/v.jpg".into());
        video.duration = 7;
        let mut voice = media(MediaKind::Voice, "https://cdn.example/a.mp4");
        voice.waveform = (0..=255).collect();
        let video = live
            .page_messages(&message("mid.$v", "900", vec![video]))
            .unwrap();
        let video = video[0].media.as_ref().unwrap();
        assert!(video.thumb_file_id.is_some());
        assert_ne!(video.thumb_file_id, Some(video.file_id));
        assert_eq!(video.duration, 7);
        let voice = live
            .page_messages(&message("mid.$w", "900", vec![voice]))
            .unwrap();
        let wave = &voice[0].media.as_ref().unwrap().waveform;
        assert!(wave.len() <= WAVEFORM_SAMPLES);
        assert_eq!(wave.last(), Some(&31));
        assert!(wave.iter().all(|sample| *sample <= 31));
    }

    #[test]
    fn ones_own_reaction_replaces_the_last() {
        let list = vec![
            Reaction {
                emoji: "👍".into(),
                count: 2,
                chosen: true,
                senders: vec!["1001".into(), "2002".into()],
            },
            Reaction {
                emoji: "❤".into(),
                count: 1,
                chosen: false,
                senders: vec!["2002".into()],
            },
        ];
        let changed = react(&list, "1001", Some("❤"));
        assert_eq!(changed.len(), 2);
        assert_eq!((changed[0].count, changed[0].chosen), (1, false));
        assert_eq!((changed[1].count, changed[1].chosen), (2, true));
        let removed = react(&changed, "1001", None);
        assert_eq!(removed.iter().map(|r| r.count).sum::<u32>(), 2);
        assert!(removed.iter().all(|r| !r.chosen));
        let alone = react(&[], "1001", Some("😂"));
        assert_eq!(reactions(&alone)[0].count, 1);
        assert!(react(&alone, "1001", None).is_empty());
    }

    #[test]
    fn the_chat_list_follows_messages_and_reads() {
        let mut overview = overview();
        let mut incoming = message("m1", "901", Vec::new());
        incoming.date = 200;
        assert!(overview.message(&incoming, "new".into()));
        assert_eq!(overview.chats[0].id, "901");
        assert_eq!(overview.chats[0].text, "new");
        assert_eq!(overview.unread["901"], 4);
        let mut outgoing = message("m2", "900", Vec::new());
        outgoing.outgoing = true;
        outgoing.date = 300;
        overview.message(&outgoing, "mine".into());
        assert_eq!(overview.chats[0].id, "900");
        assert_eq!(overview.unread["900"], 0);
        assert!(!overview.message(&message("m3", "999", Vec::new()), String::new()));
        // A fresh list keeps the counts this device has seen.
        overview.replace_chats(vec![chat("901", 200, true), chat("900", 300, false)]);
        assert_eq!(overview.unread["901"], 4);
        assert_eq!(overview.unread["900"], 0);
        let row = preview("acc", &overview.chats[0], 4, None);
        assert_eq!((row.id.as_str(), row.unread), ("acc:901", 4));
        assert_eq!(overview.name_of("2002"), "Bob");
        assert_eq!(overview.name_of("1001"), "Ann");
        let live = Live::new(
            "acc",
            temp_root(),
            overview,
            core::Connection::Connecting,
            1,
            pace::wall_clock(),
        );
        let account = account_of("acc", &live);
        assert_eq!(account.network, core::Network::Instagram);
        assert_eq!(
            (account.user.as_str(), account.handle.as_str()),
            ("1001", "@ann")
        );
    }

    #[test]
    fn a_new_connection_brings_an_open_chat_what_it_missed() {
        let root = temp_root();
        let live = live(&root);
        // The page has opened chat 901 and shows m1.
        let mut seen = message("m1", "901", Vec::new());
        seen.text = "seen".into();
        live.page_messages(&seen).unwrap();
        lock(&live.opened).insert("901".to_owned());
        // No connection while b wrote in both chats and the account
        // answered from another device; then the list is read again.
        let before = lock(&live.overview).dates();
        lock(&live.overview).replace_chats(vec![chat("901", 300, true), chat("900", 300, true)]);
        assert_eq!(live.moved(&before), ["901"]);
        // A chat that did not move needs nothing.
        let now = lock(&live.overview).dates();
        assert!(live.moved(&now).is_empty());

        // Instagram's newest page, newest first.
        let mut theirs = message("m3", "901", Vec::new());
        theirs.text = "while away".into();
        let mut mine = message("m2", "901", Vec::new());
        mine.text = "from my phone".into();
        mine.outgoing = true;
        let events = live.missed(&[theirs, mine, seen]);
        let got: Vec<(&str, &str)> = events
            .iter()
            .map(|event| match event {
                core::LiveEvent::Message { chat_id, message } => {
                    (chat_id.as_str(), message.id.as_str())
                }
                core::LiveEvent::Sent {
                    chat_id, message, ..
                } => (chat_id.as_str(), message.id.as_str()),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(got, [("acc:901", "m2"), ("acc:901", "m3")]);
        assert!(matches!(events[0], core::LiveEvent::Sent { .. }));
        assert!(matches!(events[1], core::LiveEvent::Message { .. }));
        // The page has them now: marking read reaches m3, and they come
        // only once.
        assert!(lock(&live.times).contains_key("m3"));
        let again = message("m3", "901", Vec::new());
        assert!(live.missed(&[again]).is_empty());
    }

    fn ids(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|id| (*id).to_owned()).collect()
    }

    #[test]
    fn marking_read_reaches_the_newest_line_the_page_kept() {
        let root = temp_root();
        let live = live(&root);
        // The page kept m1..m3 from an earlier run (the phone's app
        // restarted): this run has seen none of them.
        let kept = ids(&["m1", "m2", "m3"]);
        assert_eq!(newest_read(&lock(&live.times), &kept), Some("m3"));
        // Scrolling up loads an older page: m1 and m0 get times, m3 not.
        // The newest is still m3, not the older m1.
        for (id, date) in [("m0", 1_796_000_000), ("m1", 1_796_000_100)] {
            let mut older = message(id, "901", Vec::new());
            older.date = date;
            live.page_messages(&older).unwrap();
        }
        let shown = ids(&["m0", "m1", "m2", "m3"]);
        assert_eq!(newest_read(&lock(&live.times), &shown), Some("m3"));
        // Once the run has seen them all, times decide, an album's parts
        // count as their message, and nothing comes of no ids.
        let mut newest = message("m3", "901", Vec::new());
        newest.date = 1_797_000_300;
        live.page_messages(&newest).unwrap();
        let mut album = message("m2", "901", Vec::new());
        album.date = 1_797_000_400;
        live.page_messages(&album).unwrap();
        let shown = ids(&["m0", "m1", "m2#1", "m3"]);
        assert_eq!(newest_read(&lock(&live.times), &shown), Some("m2"));
        assert_eq!(newest_read(&lock(&live.times), &[]), None);
    }

    #[tokio::test]
    async fn a_read_that_waits_for_the_connection_goes_by_ghost_mode() {
        let root = temp_root();
        let accounts = Accounts::new(&root);
        let account = live(&root);
        *lock(&account.connection) = core::Connection::Connecting;
        let mut open = accounts.open.lock().await;
        open.insert("acc".to_owned(), Arc::new(account));
        drop(open);
        let read = ids(&["m1"]);
        let turned_on = async {
            tokio::time::sleep(Duration::from_millis(200)).await;
            let rules = Arc::new(|chat: &str| chat == "acc:901");
            accounts.ghosts.set("acc", rules);
        };
        let both = async { tokio::join!(accounts.mark_read("acc", "acc:901", &read), turned_on) };
        // Not waiting any more, let alone sent once connected.
        let both = tokio::time::timeout(Duration::from_secs(5), both).await;
        assert_eq!(both.expect("over at once").0, Ok(()));
    }

    #[tokio::test]
    async fn marking_read_with_kept_lines_goes_to_instagram() {
        // An account opened as after a restart: the page sends the ids of
        // the lines it kept, which this run has never seen. It gets past
        // choosing the newest to the client, which is not connected here.
        let root = temp_root();
        let accounts = Accounts::new(&root);
        accounts
            .open
            .lock()
            .await
            .insert("acc".to_owned(), Arc::new(live(&root)));
        let error = accounts
            .mark_read("acc", "acc:901", &ids(&["m1", "m3"]))
            .await
            .unwrap_err();
        assert!(error.contains("not connected"), "{error}");
        // No ids, another account's chat, an account not open: refused,
        // each with its own log line.
        assert!(accounts.mark_read("acc", "acc:901", &[]).await.is_ok());
        assert!(accounts
            .mark_read("acc", "other:901", &ids(&["m1"]))
            .await
            .is_err());
        assert!(accounts
            .mark_read("other", "other:901", &ids(&["m1"]))
            .await
            .is_err());
    }

    // Starting up, against a stand-in for Instagram: no test here connects.

    /// An account's directory as a past run left it: the login and the
    /// overview.
    fn saved_account(root: &Path, id: &str) -> PathBuf {
        let dir = root.join(id);
        let cookies = CookieJar::import(
            r#"{"sessionid":"s","csrftoken":"c","ds_user_id":"1001"}"#,
            ".instagram.com",
        )
        .expect("cookies");
        Session::from_cookies(cookies, BrowserIdentity::default())
            .and_then(|session| session.save(&dir))
            .expect("a session");
        overview().save(&dir).expect("an overview");
        dir
    }

    /// The time tokio's pauses pass in, which these tests do not wait for.
    fn tokio_clock() -> Clock {
        let started = Instant::now();
        Arc::new(move || 1_797_000_000 + started.elapsed().as_secs() as i64)
    }

    /// Accounts whose every connect fails with `error`, counting them.
    fn failing(root: &Path, error: Error) -> (Accounts, Arc<AtomicU64>) {
        let asked = Arc::new(AtomicU64::new(0));
        let counter = asked.clone();
        let accounts = Accounts {
            root: root.to_owned(),
            open: tokio::sync::Mutex::new(HashMap::new()),
            opener: Arc::new(move |_, start| {
                if matches!(start, Start::Kept(_)) {
                    return Box::pin(async { Ok(None) });
                }
                counter.fetch_add(1, Ordering::Relaxed);
                let error = error.clone();
                Box::pin(async move { Err(error) })
            }),
            adopting: tokio::sync::Mutex::new(()),
            haste: 1,
            clock: tokio_clock(),
            ghosts: Ghosts::default(),
            news: Arc::default(),
        };
        (accounts, asked)
    }

    async fn state(accounts: &Accounts, id: &str) -> core::Connection {
        *lock(&accounts.live(id).await.unwrap().connection)
    }

    #[tokio::test(start_paused = true)]
    async fn a_renewal_that_does_not_open_leaves_the_session_it_had() {
        let root = temp_root();
        let dir = saved_account(&root, "acc");
        std::fs::write(dir.join(LOGGED_OUT), b"").unwrap();
        let (accounts, asked) = failing(&root, Error::Http("no route to host".into()));
        let listed = accounts.restore().await.unwrap();
        assert_eq!(listed[0].user, "1001");
        let login = |id: &'static str, user: &str| {
            let jar = format!(r#"{{"sessionid":"new","csrftoken":"c","ds_user_id":"{user}"}}"#);
            let jar = CookieJar::import(&jar, ".instagram.com").expect("cookies");
            accounts.finish_login(id, jar, BrowserIdentity::default())
        };
        login("b", "1001").await.expect_err("does not open");
        assert_eq!(asked.load(Ordering::Relaxed), 1, "tried with the new one");
        let kept = Session::load(&dir).unwrap().expect("a session");
        assert_eq!(kept.cookies.get("sessionid"), Some("s"));
        assert_eq!(state(&accounts, "acc").await, core::Connection::LoggedOut);
        assert!(!root.join("b").exists());
        // Another user's login leaves the account alone.
        login("c", "2002").await.expect_err("does not open");
        assert!(!root.join("c").exists());
        assert_eq!(accounts.restore().await.unwrap().len(), 1);
        accounts.close().await;
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test(start_paused = true)]
    async fn an_account_offline_at_start_is_listed_and_keeps_trying() {
        let root = temp_root();
        saved_account(&root, "acc");
        let (accounts, asked) = failing(&root, Error::Http("no route to host".into()));
        let listed = accounts.restore().await.unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].title, "Ann");
        assert_eq!(listed[0].chats.len(), 2);
        assert_eq!(accounts.chat_previews("acc").await.unwrap().len(), 2);
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert_eq!(
            state(&accounts, "acc").await,
            core::Connection::WaitingForNetwork
        );
        tokio::time::sleep(RETRY_LAST * 3).await;
        assert!(asked.load(Ordering::Relaxed) >= 4, "tried again");
        assert_eq!(
            state(&accounts, "acc").await,
            core::Connection::WaitingForNetwork
        );
        let error = accounts.messages("acc", "acc:900", None).await.unwrap_err();
        assert!(error.contains("not connected"), "{error}");
        assert!(!root.join("acc").join(LOGGED_OUT).exists());
        accounts.close().await;
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn a_changed_network_is_tried_at_once() {
        let root = temp_root();
        saved_account(&root, "acc");
        let (accounts, asked) = failing(&root, Error::Http("no route to host".into()));
        accounts.restore().await.unwrap();
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert_eq!(asked.load(Ordering::Relaxed), 1);
        // The page is back, or the network changed: no waiting out the
        // retry.
        let asked_at = Instant::now();
        accounts.network_changed("acc").await.unwrap();
        for _ in 0..20 {
            tokio::task::yield_now().await;
        }
        assert_eq!(asked.load(Ordering::Relaxed), 2);
        assert!(asked_at.elapsed() < RETRY_FIRST);
        assert!(accounts.network_changed("other").await.is_err());
        accounts.close().await;
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn a_check_instagram_asks_for_pauses_the_account_and_is_not_a_logout() {
        let page = "https://www.instagram.com/challenge/";
        let root = temp_root();
        saved_account(&root, "acc");
        let clock = tokio_clock();
        let (mut accounts, asked) = failing(&root, Error::Checkpoint(page.into()));
        accounts.clock = clock.clone();
        accounts.restore().await.unwrap();
        let minutes = |minutes: u64| tokio::time::sleep(Duration::from_secs(minutes * 60));
        let mut looks = Vec::new();
        for pause in [1, 5, 10, 20, 40] {
            minutes(pause).await;
            // The network changing is no reason to look earlier.
            accounts.network_changed("acc").await.unwrap();
            looks.push(asked.load(Ordering::Relaxed));
        }
        assert_eq!(looks, [1, 2, 3, 4, 5]);
        let paused = core::Connection::ActionRequired;
        assert_eq!(state(&accounts, "acc").await, paused);
        let told = accounts.updates("acc", true).await.unwrap();
        assert!(told.iter().any(|event| matches!(
            event,
            core::LiveEvent::Trouble { page: Some(at), .. } if at == page
        )));
        let error = accounts
            .send_message("acc", "acc:900", "x", None)
            .await
            .unwrap_err();
        assert!(error.contains("paused"), "{error}");
        accounts.close().await;

        // The next start asks nothing, and says so at once.
        let (mut accounts, asked) = failing(&root, Error::Checkpoint(page.into()));
        accounts.clock = clock;
        assert_eq!(accounts.restore().await.unwrap().len(), 1);
        minutes(60).await;
        assert_eq!(asked.load(Ordering::Relaxed), 0);
        assert_eq!(state(&accounts, "acc").await, paused);
        // "It is done" looks at once.
        accounts.try_again("acc").await.unwrap();
        minutes(1).await;
        assert_eq!(asked.load(Ordering::Relaxed), 1);
        // At the rarest every 20 hours.
        minutes(10 * 24 * 60).await;
        let looks = asked.load(Ordering::Relaxed);
        assert!((12..=16).contains(&looks), "{looks} in ten days");
        assert!(!root.join("acc").join(LOGGED_OUT).exists());
        accounts.close().await;
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn a_session_instagram_rejects_is_logged_out_and_not_tried_again() {
        let root = temp_root();
        saved_account(&root, "acc");
        let (accounts, asked) = failing(
            &root,
            Error::LoggedOut("the inbox redirects to login".into()),
        );
        assert_eq!(accounts.restore().await.unwrap().len(), 1);
        tokio::time::sleep(RETRY_LAST * 2).await;
        // Once more to make sure, and then no more.
        assert_eq!(asked.load(Ordering::Relaxed), 2);
        assert_eq!(state(&accounts, "acc").await, core::Connection::LoggedOut);
        let events = accounts.updates("acc", true).await.unwrap();
        assert_eq!(
            events.first(),
            Some(&core::LiveEvent::Connection {
                state: core::Connection::LoggedOut
            })
        );
        let error = accounts.messages("acc", "acc:900", None).await.unwrap_err();
        assert!(error.contains("logged this account out"), "{error}");
        accounts.close().await;

        // The next start shows it, logged out, without asking Instagram.
        let (accounts, asked) = failing(&root, Error::Http("unused".into()));
        let listed = accounts.restore().await.unwrap();
        assert_eq!(listed.len(), 1);
        tokio::time::sleep(RETRY_LAST).await;
        assert_eq!(asked.load(Ordering::Relaxed), 0);
        assert_eq!(state(&accounts, "acc").await, core::Connection::LoggedOut);
        accounts.logout("acc").await.unwrap();
        assert!(!root.join("acc").exists());
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test(start_paused = true)]
    async fn a_page_that_does_not_come_is_asked_for_rarely_whoever_restarts() {
        const DAY: Duration = Duration::from_secs(24 * 60 * 60);
        let root = temp_root();
        saved_account(&root, "acc");
        let down = || {
            let what = "the inbox page".into();
            Error::Status { what, status: 500 }
        };
        let clock = tokio_clock();
        let (mut accounts, asked) = failing(&root, down());
        accounts.clock = clock.clone();
        accounts.restore().await.unwrap();
        tokio::time::sleep(DAY).await;
        // 5, 10, 20 and 40 minutes, then hourly.
        let loads = asked.load(Ordering::Relaxed);
        assert!((24..=28).contains(&loads), "{loads} in a day");
        let told = accounts.updates("acc", true).await.unwrap();
        assert!(told.iter().any(|event| matches!(
            event,
            core::LiveEvent::Trouble { text, .. } if text.contains("try again")
        )));
        accounts.close().await;

        // Starting the app over and over loads nothing more.
        for _ in 0..5 {
            let (mut accounts, asked) = failing(&root, down());
            accounts.clock = clock.clone();
            accounts.restore().await.unwrap();
            accounts.network_changed("acc").await.unwrap();
            tokio::time::sleep(Duration::from_secs(60)).await;
            assert_eq!(asked.load(Ordering::Relaxed), 0);
            accounts.close().await;
        }
        // The person's own "try again" does, at once.
        let (mut accounts, asked) = failing(&root, down());
        accounts.clock = clock;
        accounts.restore().await.unwrap();
        tokio::time::sleep(Duration::from_secs(1)).await;
        accounts.try_again("acc").await.unwrap();
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert_eq!(asked.load(Ordering::Relaxed), 1);
        accounts.close().await;
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn a_saved_file_opens_offline_after_a_restart() {
        let root = temp_root();
        let dir = saved_account(&root, "acc");
        let (accounts, _) = failing(&root, Error::Http("offline".into()));
        accounts.restore().await.unwrap();
        let live = accounts.live("acc").await.unwrap();
        // This launch numbers another photo first.
        live.page_messages(&message(
            "mid.$b",
            "900",
            vec![media(MediaKind::Photo, "https://cdn.example/b")],
        ))
        .unwrap();
        let parts = live
            .page_messages(&message(
                "mid.$a",
                "900",
                vec![media(MediaKind::Photo, "https://cdn.example/a")],
            ))
            .unwrap();
        let file_id = parts[0].media.as_ref().unwrap().file_id;
        assert_eq!(file_id, 1);
        // What an earlier launch saved for `mid.$a`, when it was file 0.
        let saved = dir.join(FILES).join(file_name("mid.$a#0"));
        std::fs::create_dir_all(saved.parent().unwrap()).unwrap();
        std::fs::write(&saved, b"photo a").unwrap();
        let path = accounts.file_path("acc", file_id).await.unwrap();
        assert_eq!(Path::new(&path), saved);
        assert_eq!(
            accounts.file("acc", file_id).await.unwrap(),
            base64_encode(b"photo a")
        );
        let error = accounts.file_path("acc", 0).await.unwrap_err();
        assert!(error.contains("not connected"), "{error}");
        accounts.close().await;
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_overview_is_written_privately_and_read_back() {
        let dir = temp_root();
        std::fs::create_dir_all(&dir).unwrap();
        overview().save(&dir).unwrap();
        assert_eq!(Overview::load(&dir, "1001"), overview());
        // Another account's overview is not this one's.
        assert!(Overview::load(&dir, "7").chats.is_empty());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dir.join(OVERVIEW))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
