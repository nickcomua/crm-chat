//! Messenger accounts as the app's page sees them: the commands of
//! `desktop/src/messenger.rs`, answering with `crm_chat_core`'s page model
//! (the contract is in `desktop/src/networks.rs`).
//!
//! Each account lives in `<root>/<account id>/`: `session.json` from the
//! login (cookies of Messenger's own login page, kept by the shell's login
//! window), and what `Client` keeps beside it.

#[cfg(test)]
mod against_server;
mod people;

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::Duration;

use base64::Engine;
use crm_chat_core as core;
use crm_chat_network::holds;
use crm_chat_network::kept_texts::{KeptTexts, FOUND};
use crm_chat_network::outbox::{Attempt, Outbox};
use crm_chat_network::pace::{self, Clock, Pace, Pacer};
use crm_chat_network::renewal;
use crm_chat_network::{news::News, Ghosts};
use tokio::sync::{mpsc, watch, Notify};
use tokio::time::Instant;

/// How long a read made before the connection stands waits for it.
const READ_WAITS: Duration = Duration::from_secs(60);

use crate::backup::{self, Backup, Secret, Standing};
use crate::client::{forget_page, Base};
use crate::diag::diag;
use crate::e2ee::history::History;
use crate::kept::Kept;
use crate::meta::http::Report;
use crate::store::write_private;
use crate::{
    BrowserIdentity, Chat, ChatId, ChatKind, Client, ClientOptions, ConnectionState, Cookie,
    CookieJar, Error, Event, HistoryCursor, HistoryPage, Media, MediaKind, MediaSource, Message,
    ReceiptPolicy, Session, Transport, Upload,
};

const POLL_WAIT: Duration = Duration::from_secs(25);
/// How long a dropped connection waits before it is opened again: doubled
/// each time, up to the last, until one has held for `STABLE`.
const RETRY_FIRST: Duration = Duration::from_secs(5);
const RETRY_LAST: Duration = Duration::from_secs(300);
/// The longest a connection may take to open before it is tried again.
const OPEN_LIMIT: Duration = Duration::from_secs(60);
const STABLE: Duration = Duration::from_secs(60);
/// After this many refusals in a row the page's own tokens are doubted, and
/// the messages page is loaded again, if it may be.
const DOUBT_AFTER: u32 = 3;
/// The longest sleep before the device's clock is looked at again.
const NAP: Duration = Duration::from_secs(60);
const HISTORY_LIMIT: usize = 40;
/// How many people's names are asked for on one connection or message.
const NAMES_AT_ONCE: usize = 20;
const OLDER_PAGE: usize = 100;
const MAX_FILE_BYTES: usize = 64 * 1024 * 1024;
pub(crate) const MAX_UPLOAD_BYTES: u64 = 100 * 1024 * 1024;
const MAX_PIECE_BYTES: usize = 8 * 1024 * 1024;
/// Beside a session Facebook has turned down: it is not tried again.
const LOGGED_OUT: &str = "logged-out";
const FILES: &str = "files";
const PARTS: &str = "crm-chat-parts";

/// Every Messenger account of this device.
pub struct Accounts {
    root: PathBuf,
    receipts: ReceiptPolicy,
    open: tokio::sync::Mutex<HashMap<String, Arc<Live>>>,
    opener: Opener,
    /// Logins are taken in one at a time (`finish_login`).
    adopting: tokio::sync::Mutex<()>,
    clock: Clock,
    /// The app is in the background (`set_hidden`), whatever the page last
    /// said of an account.
    hidden: Arc<AtomicBool>,
    /// Where ghost mode is on (`Network::ghosts`).
    pub(crate) ghosts: Ghosts,
    /// Counts what happened in any account (`Network::news`).
    pub(crate) news: Arc<News>,
}

/// Where an account's chats come from: the client once Messenger has been
/// reached, before that what this device kept.
enum Source {
    Kept(Box<Kept>),
    Client(Arc<Client>),
}

impl Source {
    fn user_id(&self) -> &str {
        match self {
            Self::Kept(kept) => &kept.overview.user_id,
            Self::Client(client) => client.user_id(),
        }
    }

    /// The account's name; it has none before its first connect.
    fn name(&self) -> &str {
        let name = match self {
            Self::Kept(kept) => &kept.overview.name,
            Self::Client(client) => client.name(),
        };
        if name.is_empty() {
            "Messenger"
        } else {
            name
        }
    }

    fn person_name(&self, user: &str) -> Option<String> {
        match self {
            Self::Kept(_) if user == self.user_id() => Some(self.name().to_owned()),
            Self::Kept(kept) => kept.overview.names.get(user).cloned(),
            Self::Client(client) => client.person_name(user),
        }
    }

    fn chats(&self) -> Vec<Chat> {
        match self {
            Self::Kept(kept) => kept.chats(),
            Self::Client(client) => client.chats(),
        }
    }

    /// Asks the encrypted chats' messages something.
    fn encrypted<T>(&self, ask: impl FnOnce(&History) -> T) -> T {
        match self {
            Self::Kept(kept) => ask(kept.encrypted()),
            Self::Client(client) => ask(&lock(client.encrypted())),
        }
    }

    async fn history(
        &self,
        chat: &ChatId,
        before: Option<&HistoryCursor>,
        limit: usize,
    ) -> Result<HistoryPage, Error> {
        match self {
            Self::Kept(kept) => kept.history(chat, before, limit),
            Self::Client(client) => client.history(chat, before, limit).await,
        }
    }

    fn close(&self) -> Result<(), Error> {
        match self {
            Self::Kept(_) => Ok(()),
            Self::Client(client) => client.close(),
        }
    }
}

type Opened = (Source, mpsc::UnboundedReceiver<Event>);
type Opening = Pin<Box<dyn Future<Output = Result<Opened, Error>> + Send>>;
type Paging = Pin<Box<dyn Future<Output = Result<Option<Base>, Error>> + Send>>;

/// Where a connection's page comes from, at this time in Unix seconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Start {
    /// The one an earlier run loaded: asks nobody, and finds none (`None`)
    /// when there is no usable one.
    Kept(i64),
    /// Facebook's messages page, loaded now: a full reload, which `Pacer`
    /// counts.
    Load(i64),
}

/// How an account in a directory is connected; a test's own ways.
#[derive(Clone)]
struct Opener {
    page: Arc<dyn Fn(PathBuf, Start) -> Paging + Send + Sync>,
    connect: Arc<dyn Fn(PathBuf, ClientOptions, Base) -> Opening + Send + Sync>,
}

impl Opener {
    fn messenger() -> Self {
        Self {
            page: Arc::new(|dir, start| {
                Box::pin(async move {
                    match start {
                        Start::Kept(now) => Base::kept(&dir, now),
                        Start::Load(now) => Base::load(&dir, now).await.map(Some),
                    }
                })
            }),
            connect: Arc::new(|dir, options, base| {
                Box::pin(async move {
                    let (client, events) = Client::connect(&dir, base, options).await?;
                    Ok((Source::Client(Arc::new(client)), events))
                })
            }),
        }
    }
}

/// One account: where its chats come from, and what the page has not fetched
/// yet.
struct Live {
    id: String,
    /// [`Accounts::news`], once the account is one of them.
    news: OnceLock<Arc<News>>,
    /// Replaced by each new connection.
    source: RwLock<Arc<Source>>,
    events: Mutex<Vec<core::LiveEvent>>,
    notify: Notify,
    connection: Mutex<core::Connection>,
    /// Why the last connect failed, for the person; empty once one stands.
    /// With the page where Facebook wants them to do something.
    trouble: Mutex<(String, Option<String>)>,
    pump: Mutex<Option<tokio::task::JoinHandle<()>>>,
    /// This account's own messages, by id: one it unsent goes, while what
    /// others unsend stays, marked.
    own: Mutex<HashSet<String>>,
    /// The media the page has seen, by file id (its index here).
    files: Mutex<Vec<(String, Media)>>,
    /// Held while Messenger is asked for a file's new address.
    renewing: tokio::sync::Mutex<()>,
    /// Each message's reactions, by sender, as last seen.
    reactions: Mutex<HashMap<String, Vec<crate::Reaction>>>,
    /// Per chat (Messenger's id): up to when the other side has read, in
    /// Unix seconds.
    read: Mutex<HashMap<String, i64>>,
    /// When each message the page has seen was sent (ms): the page names an
    /// older page by its oldest message's id alone.
    times: Mutex<HashMap<String, i64>>,
    /// Held (shared) by what writes into the account's directory on the
    /// person's behalf; `forget` waits for it.
    work: tokio::sync::RwLock<()>,
    /// The account is being removed: that work stops.
    ended: watch::Sender<bool>,
    /// Texts sent while the connection was down, waiting for it: per
    /// chat (Messenger's id), shown at the end of its newest page.
    outbox: Outbox,
    /// Told when the device's network changed: a connection waiting to
    /// be tried again is tried now.
    retry_now: Arc<Notify>,
    /// How often the messages page may be loaded.
    pacer: Arc<Pacer>,
    /// The person has the app in front of them (`set_in_use`).
    in_use: AtomicBool,
    /// [`Accounts::hidden`].
    hidden: Arc<AtomicBool>,
    /// Whose names were asked for since the app started (`ask_names`).
    names_asked: Mutex<HashSet<String>>,
    /// The texts of the mailbox's messages this device was given, for
    /// search. The encrypted chats' are kept whole (`e2ee/history.rs`).
    texts: KeptTexts,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poison| poison.into_inner())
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

fn namespaced(account: &str, chat: &ChatId) -> String {
    format!("{account}:{chat}")
}

/// A page chat id's Messenger part, when it is this account's.
fn local(account: &str, chat_id: &str) -> Result<ChatId, String> {
    chat_id
        .strip_prefix(account)
        .and_then(|rest| rest.strip_prefix(':'))
        .filter(|rest| !rest.is_empty())
        .ok_or_else(|| "chat is not this account's".to_owned())?
        .parse()
        .map_err(|error: crate::Error| error.to_string())
}

fn base64_encode(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn base64_decode(text: &str) -> Option<Vec<u8>> {
    base64::engine::general_purpose::STANDARD.decode(text).ok()
}

fn seconds(ms: i64) -> i32 {
    i32::try_from((ms / 1000).clamp(0, i64::from(i32::MAX))).unwrap_or_default()
}

fn kind(kind: ChatKind) -> core::ChatKind {
    match kind {
        ChatKind::Dialog => core::ChatKind::Dialog,
        ChatKind::Group => core::ChatKind::Group,
        ChatKind::Channel => core::ChatKind::Channel,
    }
}

fn media_kind(kind: MediaKind) -> core::MediaKind {
    match kind {
        MediaKind::Photo => core::MediaKind::Photo,
        MediaKind::Video => core::MediaKind::Video,
        MediaKind::Animation => core::MediaKind::Animation,
        MediaKind::Sticker => core::MediaKind::Sticker,
        MediaKind::Voice => core::MediaKind::Voice,
        MediaKind::Audio => core::MediaKind::Audio,
        MediaKind::Document => core::MediaKind::Document,
    }
}

fn upload_kind(kind: core::MediaKind) -> MediaKind {
    match kind {
        core::MediaKind::Photo => MediaKind::Photo,
        core::MediaKind::Video | core::MediaKind::VideoNote => MediaKind::Video,
        core::MediaKind::Animation => MediaKind::Animation,
        core::MediaKind::Sticker => MediaKind::Sticker,
        core::MediaKind::Voice => MediaKind::Voice,
        core::MediaKind::Audio => MediaKind::Audio,
        core::MediaKind::Document => MediaKind::Document,
    }
}

/// A file's type from its name, for what Messenger asks with an upload.
fn mime_of(name: &str, kind: MediaKind) -> &'static str {
    let extension = Path::new(name)
        .extension()
        .map(|extension| extension.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "mp4" => "video/mp4",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "pdf" => "application/pdf",
        "txt" => "text/plain",
        _ => match kind {
            MediaKind::Photo => "image/jpeg",
            MediaKind::Voice => "audio/ogg",
            _ => "application/octet-stream",
        },
    }
}

/// A message's reactions as the page counts them: one row per emoji.
fn reactions(me: &str, list: &[crate::Reaction]) -> Vec<core::Reaction> {
    let mut rows: Vec<core::Reaction> = Vec::new();
    for reaction in list {
        let chosen = reaction.sender_id == me;
        match rows.iter_mut().find(|row| row.emoji == reaction.emoji) {
            Some(row) => {
                row.count += 1;
                row.chosen |= chosen;
            }
            None => rows.push(core::Reaction {
                emoji: reaction.emoji.clone(),
                count: 1,
                chosen,
                custom: None,
            }),
        }
    }
    rows
}

/// Holds a text sent while the connection is down: it shows as sending at
/// the end of its chat's newest page, goes once the connection stands
/// again, and is then replaced by what was sent (`Sent`), or marked failed.
fn queue(live: Arc<Live>, chat: ChatId, text: &str, reply_to: Option<&str>) -> core::Message {
    let chat_id = namespaced(&live.id, &chat);
    let waiting = live.outbox.put(&chat_id, None, text, reply_to);
    let (id, text, reply_to) = (
        waiting.id.clone(),
        text.to_owned(),
        reply_to.map(str::to_owned),
    );
    tokio::spawn(async move {
        let attempt = || async {
            if *live.ended.borrow() {
                return Attempt::Ended;
            }
            match *lock(&live.connection) {
                core::Connection::Ready => {}
                core::Connection::ActionRequired => return Attempt::Held,
                _ => return Attempt::Unreached,
            }
            let Ok(client) = live.client() else {
                return Attempt::Unreached;
            };
            match client.send_text(&chat, &text, reply_to.as_deref()).await {
                Ok(sent) => match live.message(&sent) {
                    Ok(message) => Attempt::Sent(Box::new(message)),
                    Err(error) => Attempt::Refused(error),
                },
                Err(Error::Http(_)) if *lock(&live.connection) != core::Connection::Ready => {
                    Attempt::Unreached
                }
                Err(error) => Attempt::Refused(error.to_string()),
            }
        };
        let told = live
            .outbox
            .deliver(&chat_id, &id, attempt, tokio::time::sleep)
            .await;
        live.push(told);
    });
    waiting
}

/// The row's tick: on this account's own last message, read once the other
/// side read up to its time (`read_outbox`, Unix seconds).
fn receipt(chat: &Chat, read_outbox: i64) -> core::Receipt {
    if !chat.last_outgoing {
        core::Receipt::None
    } else if read_outbox > 0 && read_outbox >= i64::from(seconds(chat.last_activity_ms)) {
        core::Receipt::Read
    } else {
        core::Receipt::Sent
    }
}

/// A chat-list row.
/// What a chat is for every member. A person's encrypted chat stands beside
/// the plain one.
fn one_of(chat: &Chat) -> Option<core::One> {
    let id = chat.id.0.as_str();
    match chat.kind {
        ChatKind::Dialog => match (chat.id.thread_key(), chat.id.encrypted_user()) {
            (Some(user), _) => core::One::with(user.to_string()),
            (None, Some(user)) => core::One::with_by(user, "e"),
            (None, None) => None,
        },
        ChatKind::Group | ChatKind::Channel => core::One::group(id),
    }
}

fn preview(account: &str, chat: &Chat, read_outbox: i64, photo: Option<i32>) -> core::ChatPreview {
    core::ChatPreview {
        id: namespaced(account, &chat.id),
        text: chat.snippet.clone(),
        // The server's words are in the account's own language.
        label: chat.label || chat.service_line,
        by: core::ChatPreview::by(&kind(chat.kind), chat.last_outgoing, || {
            chat.last_by.clone()
        }),
        by_id: core::ChatPreview::by_id(&kind(chat.kind), chat.last_outgoing, || {
            chat.last_by_id.clone()
        }),
        date: seconds(chat.last_activity_ms),
        unread: i32::try_from(chat.unread.max(0)).unwrap_or(i32::MAX),
        unread_at_least: false,
        receipt: receipt(chat, read_outbox),
        draft: String::new(),
        photo,
        mini: None,
        title: chat.title.clone(),
        kind: kind(chat.kind),
        pinned: false,
        archived: chat.archived,
        order: chat.last_activity_ms.max(0).to_string(),
        muted: chat.muted,
        folders: Vec::new(),
        marked_unread: chat.marked_unread,
        read_outbox: core::ReadMark::until(read_outbox),
        auto_delete: 0,
        can_delete_for_all: false,
        forum: false,
        thread: None,
        scheduled: false,
        mentions: 0,
        carriage: None,
        read_inbox: String::new(),
        reactions: 0,
        closed: (chat.kind == ChatKind::Channel).then_some(core::Closed::AdminsOnly),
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

fn account_of(id: &str, live: &Live, dir: &Path) -> core::Account {
    let source = live.source();
    core::Account {
        id: id.to_owned(),
        title: source.name().to_owned(),
        network: core::Network::Messenger,
        chats: source
            .chats()
            .into_iter()
            .map(|chat| core::Chat {
                id: namespaced(id, &chat.id),
                title: chat.title,
                kind: kind(chat.kind),
            })
            .collect(),
        user: source.user_id().to_owned(),
        // Messenger shows no number or user name.
        handle: String::new(),
        reach: core::Reach::default(),
        added: renewal::added(dir),
    }
}

impl Live {
    fn new(
        id: &str,
        source: Source,
        connection: core::Connection,
        pacer: Arc<Pacer>,
        hidden: Arc<AtomicBool>,
        dir: &Path,
    ) -> Self {
        Self {
            texts: KeptTexts::of(dir),
            pacer,
            in_use: AtomicBool::new(false),
            hidden,
            names_asked: Mutex::default(),
            id: id.to_owned(),
            news: OnceLock::new(),
            source: RwLock::new(Arc::new(source)),
            events: Mutex::new(Vec::new()),
            notify: Notify::new(),
            connection: Mutex::new(connection),
            trouble: Mutex::default(),
            pump: Mutex::new(None),
            own: Mutex::default(),
            files: Mutex::new(Vec::new()),
            renewing: tokio::sync::Mutex::default(),
            reactions: Mutex::new(HashMap::new()),
            read: Mutex::new(HashMap::new()),
            times: Mutex::new(HashMap::new()),
            work: tokio::sync::RwLock::new(()),
            ended: watch::Sender::new(false),
            outbox: Outbox::default(),
            retry_now: Arc::new(Notify::new()),
        }
    }

    /// Does `work` unless the account is removed first.
    async fn until_removed<T>(
        &self,
        work: impl Future<Output = Result<T, String>>,
    ) -> Result<T, String> {
        let mut ended = self.ended.subscribe();
        let _work = self.work.read().await;
        tokio::select! {
            biased;
            _ = ended.wait_for(|ended| *ended) => Err("This account was removed.".into()),
            done = work => done,
        }
    }

    /// Stops what `until_removed` does, and waits until it has stopped.
    async fn end_work(&self) {
        self.ended.send_replace(true);
        drop(self.work.write().await);
    }

    fn source(&self) -> Arc<Source> {
        self.source
            .read()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }

    /// The client, for what only Messenger can do.
    fn client(&self) -> Result<Arc<Client>, String> {
        match *lock(&self.connection) {
            core::Connection::LoggedOut => {
                return Err("Facebook logged this account out. Log in again under Accounts.".into())
            }
            core::Connection::ActionRequired => return Err(pace::paused_text("Messenger")),
            _ => {}
        }
        match &*self.source() {
            Source::Client(client) => Ok(client.clone()),
            Source::Kept(_) => Err("Messenger is not connected yet.".into()),
        }
    }

    /// The person has this account in front of them now.
    fn used_now(&self) -> bool {
        self.in_use.load(Ordering::SeqCst) && !self.hidden.load(Ordering::SeqCst)
    }

    /// Tells the encrypted chats' server whether this device is in use.
    fn tell_in_use(&self) {
        if let Source::Client(client) = &*self.source() {
            client.set_available(self.used_now());
        }
    }

    /// Asks Messenger who the people of the encrypted chats are that it did
    /// not tell of, each once, and shows their chats by name then.
    fn ask_names(self: &Arc<Self>) {
        let Source::Client(client) = &*self.source() else {
            return;
        };
        let ask: Vec<String> = client
            .nameless()
            .into_iter()
            .filter(|user| lock(&self.names_asked).insert(user.clone()))
            .take(NAMES_AT_ONCE)
            .collect();
        if ask.is_empty() {
            return;
        }
        let (live, client) = (Arc::downgrade(self), client.clone());
        tokio::spawn(async move {
            for (at, user) in ask.iter().enumerate() {
                let asked = client.ask_name(user).await;
                let Some(live) = live.upgrade() else {
                    return;
                };
                if let Err(error) = asked {
                    tracing::warn!("messenger: a name was not told: {error}");
                    // The next connection or message asks again.
                    let mut known = lock(&live.names_asked);
                    for user in &ask[at..] {
                        known.remove(user);
                    }
                    return;
                }
                live.push(live.preview_of(&ChatId::encrypted_dialog(user)));
            }
        });
    }

    /// A new connection stands: its chats replace what was shown.
    fn connected(&self, source: Source) {
        *self
            .source
            .write()
            .unwrap_or_else(|poison| poison.into_inner()) = Arc::new(source);
        // One it was told nothing of counts as not in use.
        if self.used_now() {
            self.tell_in_use();
        }
        self.trouble(String::new(), None);
        self.connection(core::Connection::Ready);
        let previews = self.previews();
        self.push(
            previews
                .into_iter()
                .map(|preview| core::LiveEvent::Preview { preview }),
        );
    }

    /// Stops the account: the task that would connect it again, then the
    /// connection.
    async fn stop(&self) -> Result<(), Error> {
        let pump = lock(&self.pump).take();
        if let Some(pump) = pump {
            pump.abort();
            let _ = pump.await;
        }
        self.source().close()
    }

    fn push(&self, events: impl IntoIterator<Item = core::LiveEvent>) {
        let events: Vec<core::LiveEvent> = events.into_iter().collect();
        self.keep(&events);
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

    /// Keeps the texts of what happened in the mailbox's chats.
    fn keep(&self, events: &[core::LiveEvent]) {
        let mailbox = events.iter().filter(|event| {
            let (core::LiveEvent::Message { chat_id, .. }
            | core::LiveEvent::Sent { chat_id, .. }
            | core::LiveEvent::Edited { chat_id, .. }
            | core::LiveEvent::Deleted { chat_id, .. }) = event
            else {
                return false;
            };
            local(&self.id, chat_id).is_ok_and(|chat| chat.transport() == Transport::Mailbox)
        });
        if let Err(error) = self.texts.apply(mailbox) {
            tracing::warn!("messenger: {error}");
        }
    }

    /// The file id of a message's media, numbering it on first sight.
    fn file_id(&self, message_id: &str, index: usize, media: &Media) -> Result<i32, String> {
        let key = format!("{message_id}#{index}");
        let mut files = lock(&self.files);
        let at = match files.iter().position(|(known, _)| *known == key) {
            Some(at) => {
                files[at].1 = media.clone();
                at
            }
            None => {
                files.push((key, media.clone()));
                files.len() - 1
            }
        };
        i32::try_from(at).map_err(|_| "too many files".to_owned())
    }

    /// The file numbered `file_id` with a newer address than `media` has, if
    /// Messenger gives one. One at a time: one answer renews many.
    async fn fresh_media(
        &self,
        client: &Client,
        file_id: i32,
        key: &str,
        media: &Media,
    ) -> Option<Media> {
        let at = usize::try_from(file_id).ok()?;
        let _one = self.renewing.lock().await;
        let known = lock(&self.files).get(at).map(|(_, media)| media.clone())?;
        if known.source != media.source {
            return Some(known);
        }
        // A person's picture has no message to ask for.
        let message = key.strip_suffix("#0")?;
        if message.starts_with("picture:") {
            return None;
        }
        let fresh = client.fresh_media(message, &media.source).await?;
        if let Some(file) = lock(&self.files).get_mut(at) {
            file.1 = fresh.clone();
        }
        Some(fresh)
    }

    /// Holds a file number for a message that has no id yet, under a name
    /// for [`name_file`](Self::name_file).
    fn next_file(&self, kind: MediaKind) -> Result<(i32, String), String> {
        let name = fresh_part_name();
        let nothing = Media {
            kind,
            source: MediaSource::Url { url: String::new() },
            mime: String::new(),
            name: String::new(),
            size: 0,
            width: 0,
            height: 0,
            duration_ms: 0,
            preview_url: None,
        };
        Ok((self.file_id(&name, 0, &nothing)?, name))
    }

    /// The held file is the first one of this message.
    fn name_file(&self, held: &str, message_id: &str) {
        let (held, key) = (format!("{held}#0"), format!("{message_id}#0"));
        let mut files = lock(&self.files);
        if let Some(file) = files.iter_mut().find(|(known, _)| *known == held) {
            file.0 = key;
        }
    }

    /// Tells the page how far a file is, until it is whole.
    fn reporting(self: &Arc<Self>, file_id: i32, upload: bool) -> Report {
        let live = Arc::downgrade(self);
        Arc::new(move |done, total| {
            if let Some(live) = live.upgrade() {
                live.push([core::LiveEvent::Progress {
                    file_id,
                    done: i64::try_from(done).unwrap_or(i64::MAX),
                    total: i64::try_from(total).unwrap_or(i64::MAX),
                    upload,
                    complete: total > 0 && done >= total,
                }]);
            }
        })
    }

    /// A message as the page draws it. Messenger sends a caption as its
    /// own text; a second file of a message is not shown yet.
    fn message(&self, message: &Message) -> Result<core::Message, String> {
        lock(&self.reactions).insert(message.id.clone(), message.reactions.clone());
        lock(&self.times).insert(message.id.clone(), message.timestamp_ms);
        if message.outgoing {
            lock(&self.own).insert(message.id.clone());
        }
        let media = match message.media.first() {
            Some(media) => Some(core::Media {
                kind: media_kind(media.kind),
                file_id: self.file_id(&message.id, 0, media)?,
                thumb_file_id: None,
                mini: None,
                width: i32::try_from(media.width).unwrap_or(0),
                height: i32::try_from(media.height).unwrap_or(0),
                duration: i32::try_from(media.duration_ms / 1000).unwrap_or(0),
                name: media.name.clone(),
                mime: media.mime.clone(),
                size: media.size,
                caption: message.text.clone(),
                secret: false,
                spoiler: false,
                destruct: None,
                kept: false,
                waveform: Vec::new(),
                destroyed: false,
                set_id: None,
                listened: false,
            }),
            None => None,
        };
        // A card is not drawn yet: this says what it is.
        let bare = message.shared && message.text.is_empty() && media.is_none();
        let source = self.source();
        let me = source.user_id();
        let name = |user: &str| source.person_name(user).unwrap_or_default();
        Ok(core::Message {
            id: message.id.clone(),
            text: if bare {
                "Shared post".to_owned()
            } else {
                message.text.clone()
            },
            location: message.location.clone(),
            contacts: message.contacts.clone(),
            outgoing: message.outgoing,
            date: seconds(message.timestamp_ms),
            media,
            // An older message that cannot be read may not say whose it is.
            sender: (!message.sender_id.is_empty()).then(|| core::Sender {
                id: message.sender_id.clone(),
                name: name(&message.sender_id),
            }),
            reply: message.reply_to.as_ref().map(|reply| core::Reply {
                message_id: reply.message_id.clone(),
                chat_id: String::new(),
                sender: reply.sender_id.as_deref().map(name).unwrap_or_default(),
                sender_id: reply.sender_id.clone().unwrap_or_default(),
                text: reply.text.clone().unwrap_or_default(),
                label: false,
                quoted: false,
            }),
            edited: message.edited,
            reactions: reactions(me, &message.reactions),
            deleted: message.deleted,
            // "You are now friends": nobody wrote it.
            service: message.service.then(|| core::ServiceEvent::Note {
                text: message.text.clone(),
            }),
            label: message.service || bare,
            shared: message.shared,
            ..core::Message::default()
        })
    }

    fn connection(&self, state: core::Connection) {
        *lock(&self.connection) = state;
        self.push([core::LiveEvent::Connection { state }]);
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

    /// A chat's row, with its picture.
    fn row(&self, chat: &Chat, read_outbox: i64) -> core::ChatPreview {
        let photo = self.picture(chat.picture_url.as_deref());
        preview(&self.id, chat, read_outbox, photo)
    }

    /// The chat list as it stands.
    fn previews(&self) -> Vec<core::ChatPreview> {
        let read = lock(&self.read).clone();
        self.source()
            .chats()
            .iter()
            .map(|chat| self.row(chat, read.get(&chat.id.0).copied().unwrap_or(0)))
            .collect()
    }

    fn preview_of(&self, chat_id: &ChatId) -> Option<core::LiveEvent> {
        let chat = self
            .source()
            .chats()
            .into_iter()
            .find(|chat| chat.id == *chat_id)?;
        let read = lock(&self.read).get(&chat_id.0).copied().unwrap_or(0);
        Some(core::LiveEvent::Preview {
            preview: self.row(&chat, read),
        })
    }

    /// One of the client's events, as the page's live events.
    fn apply(&self, event: Event) -> Vec<core::LiveEvent> {
        let id = &self.id;
        match event {
            Event::Connection { state } => {
                let state = match state {
                    ConnectionState::Connected => core::Connection::Ready,
                    ConnectionState::Connecting => core::Connection::Connecting,
                    ConnectionState::LoggedOut { .. } => core::Connection::LoggedOut,
                    ConnectionState::Disconnected { .. } => core::Connection::WaitingForNetwork,
                };
                *lock(&self.connection) = state;
                vec![core::LiveEvent::Connection { state }]
            }
            Event::Message { message } => match self.message(&message) {
                Ok(page) => {
                    let chat_id = namespaced(id, &message.chat_id);
                    let mut events = vec![if message.outgoing {
                        // Sent from here or from another of the account's
                        // devices: either way it keeps its id.
                        core::LiveEvent::Sent {
                            chat_id,
                            old_id: message.id.clone(),
                            message: page,
                        }
                    } else {
                        core::LiveEvent::Message {
                            chat_id,
                            message: page,
                        }
                    }];
                    events.extend(self.preview_of(&message.chat_id));
                    events
                }
                Err(error) => {
                    tracing::warn!("messenger page: {error}");
                    Vec::new()
                }
            },
            Event::Edited {
                chat_id,
                message_id,
                text,
            } => vec![core::LiveEvent::Edited {
                chat_id: namespaced(id, &chat_id),
                message_id,
                text,
                entities: Vec::new(),
                media: None,
                poll: None,
                link_preview: None,
            }],
            Event::Deleted {
                chat_id,
                message_id,
            } => {
                let own = lock(&self.own).contains(&message_id);
                let mut events = vec![core::LiveEvent::Deleted {
                    chat_id: namespaced(id, &chat_id),
                    // This client keeps what it received, marked deleted.
                    kept: if own {
                        Vec::new()
                    } else {
                        vec![message_id.clone()]
                    },
                    expired: Vec::new(),
                    message_ids: vec![message_id],
                }];
                events.extend(self.preview_of(&chat_id));
                events
            }
            Event::Reaction {
                chat_id,
                message_id,
                sender_id,
                emoji,
            } => {
                let list = {
                    let mut all = lock(&self.reactions);
                    let list = all.entry(message_id.clone()).or_default();
                    list.retain(|reaction| reaction.sender_id != sender_id);
                    if let Some(emoji) = emoji {
                        list.push(crate::Reaction { emoji, sender_id });
                    }
                    list.clone()
                };
                vec![core::LiveEvent::Reactions {
                    chat_id: namespaced(id, &chat_id),
                    message_id,
                    reactions: reactions(self.source().user_id(), &list),
                    comments: None,
                }]
            }
            Event::Read {
                chat_id,
                reader_id,
                up_to_ms,
            } => {
                if reader_id == self.source().user_id() {
                    // Read on another of the person's devices: the row's
                    // unread count fell.
                    return self.preview_of(&chat_id).into_iter().collect();
                }
                {
                    let mut read = lock(&self.read);
                    let at = read.entry(chat_id.0.clone()).or_default();
                    *at = (*at).max(up_to_ms / 1000);
                }
                self.preview_of(&chat_id).into_iter().collect()
            }
            Event::Typing {
                chat_id,
                sender_id,
                typing,
            } => {
                let source = self.source();
                let group = source
                    .chats()
                    .iter()
                    .any(|chat| chat.id == chat_id && chat.kind == ChatKind::Group);
                vec![core::LiveEvent::Activity(core::ChatActivity {
                    chat_id: namespaced(id, &chat_id),
                    name: group
                        .then(|| source.person_name(&sender_id))
                        .flatten()
                        .unwrap_or_default(),
                    sender_id,
                    action: if typing {
                        core::Activity::Typing
                    } else {
                        core::Activity::Cancel
                    },
                })]
            }
            Event::Chat { chat } => {
                // As the list has it: with what this device keeps of it.
                if let Some(row) = self.preview_of(&chat.id) {
                    return vec![row];
                }
                let read = lock(&self.read).get(&chat.id.0).copied().unwrap_or(0);
                vec![core::LiveEvent::Preview {
                    preview: self.row(&chat, read),
                }]
            }
        }
    }
}

/// Why there is no page to connect from.
enum NoPage {
    /// It would have to be loaded, and was not long ago.
    TooSoon,
    Failed(Error),
}

/// The page to connect from: the last connection's, the one an earlier run
/// kept, or one loaded now if that may be.
async fn page(
    live: &Live,
    dir: &Path,
    open: &Opener,
    last: &mut Option<Base>,
) -> Result<Base, NoPage> {
    let now = live.pacer.now();
    // Looking whether what Facebook asked for is done is a page load, and
    // has its own pauses.
    let looking = live.pacer.look(|pace, _| pace.action().is_some());
    let kept = if looking {
        None
    } else {
        if let Some(base) = last.as_ref() {
            if base.fresh(now) || !live.pacer.look(Pace::reload_in).is_zero() {
                return Ok(base.clone());
            }
        }
        let kept = (open.page)(dir.to_owned(), Start::Kept(now)).await;
        kept.map_err(NoPage::Failed)?
    };
    let base = match kept {
        Some(base) => base,
        None if !looking && !live.pacer.look(Pace::reload_in).is_zero() => {
            return Err(NoPage::TooSoon)
        }
        None => {
            if !looking {
                live.connection(core::Connection::Connecting);
            }
            let load = (open.page)(dir.to_owned(), Start::Load(now));
            match in_time(load).await {
                Ok(Some(base)) => {
                    live.pacer.change(|pace, now| {
                        pace.reloaded(now, true);
                        pace.go_on(now);
                    });
                    base
                }
                Ok(None) => return Err(NoPage::TooSoon),
                Err(error) => {
                    if error.answered() {
                        live.pacer.change(|pace, now| {
                            pace.reloaded(now, false);
                            if matches!(error, Error::LoggedOut(_)) {
                                pace.go_on(now);
                            }
                        });
                    }
                    return Err(NoPage::Failed(error));
                }
            }
        }
    };
    Ok(last.insert(base).clone())
}

/// A connection that never answers is tried again, as one that fails is.
async fn in_time<T>(work: impl Future<Output = Result<T, Error>>) -> Result<T, Error> {
    let limit = OPEN_LIMIT.as_secs();
    tokio::time::timeout(OPEN_LIMIT, work)
        .await
        .unwrap_or_else(|_| Err(Error::Http(format!("no connection after {limit} s"))))
}

/// Facebook wants the person to do something at `page`: found just now, for
/// the first time or again.
fn stop(live: &Live, dir: &Path, page: &str) {
    diag!("Facebook wants the person first: the account is paused");
    live.pacer.change(|pace, now| pace.stop(now, page));
    forget_page(dir);
}

/// While Facebook wants the person to do something on its page, the account
/// says so, closes what is open and holds still until it is time to look
/// again.
async fn rest_while_asked(live: &std::sync::Weak<Live>) {
    let Some(live) = live.upgrade() else {
        return;
    };
    let page = live
        .pacer
        .look(|pace, _| pace.action().map(|action| action.page.clone()));
    let Some(page) = page else {
        return;
    };
    let _ = live.source().close();
    live.trouble(pace::action_text("Messenger"), Some(page));
    live.connection(core::Connection::ActionRequired);
    let pacer = live.pacer.clone();
    rest(live, |pace, now| pace.look_in(now).unwrap_or_default()).await;
    pacer.change(|pace, _| pace.look_begins());
}

/// What becomes of an account Facebook turned down.
enum Turned {
    /// Maybe only the page's tokens: one more full reload makes sure.
    Again,
    /// The login is over. Later starts do not try it again either.
    Out,
}

fn turned_down(live: &Live, dir: &Path, error: &Error) -> Turned {
    if matches!(error, Error::LoggedOut(_)) && live.pacer.change(Pace::doubt_logout) {
        diag!("the login was refused, making sure: {}", error.reason());
        forget_page(dir);
        live.connection(core::Connection::Connecting);
        return Turned::Again;
    }
    diag!("not connected, and not tried again: {}", error.reason());
    live.trouble(String::new(), None);
    if matches!(error, Error::LoggedOut(_)) {
        if let Err(error) = write_private(&dir.join(LOGGED_OUT), b"") {
            diag!("could not keep that it is logged out: {}", error.reason());
        }
    }
    live.connection(core::Connection::LoggedOut);
    Turned::Out
}

/// Connects the account when it is not (`connected` is none), passes the
/// client's events on, and connects again when that connection drops. Ends
/// when Facebook has logged the account out, or with `live`.
///
/// A connection that drops costs two new sockets: the page stays, and the
/// mailbox goes on from where it stood. Facebook's page is loaded again (a
/// full reload) only when that stopped working or is a day old, and by
/// itself once an hour at most (`Pacer`).
async fn keep_open(
    live: std::sync::Weak<Live>,
    dir: PathBuf,
    options: ClientOptions,
    open: Opener,
    connected: Option<(Base, mpsc::UnboundedReceiver<Event>)>,
) {
    let mut wait = RETRY_FIRST;
    let mut refusals = 0;
    let (mut base, mut events) = match connected {
        Some((base, events)) => (Some(base), Some(events)),
        None => (None, None),
    };
    loop {
        // Nothing is asked of Facebook while it waits for the person.
        rest_while_asked(&live).await;
        let mut coming = match events.take() {
            Some(events) => events,
            None => {
                let Some(live) = live.upgrade() else {
                    return;
                };
                // Both sockets go, and what the old client holds is written
                // before the new one reads it.
                let _ = live.source().close();
                let opened = match page(&live, &dir, &open, &mut base).await {
                    Ok(base) => {
                        live.connection(core::Connection::Connecting);
                        in_time((open.connect)(dir.clone(), options.clone(), base)).await
                    }
                    Err(NoPage::Failed(error)) => Err(error),
                    Err(NoPage::TooSoon) => {
                        diag!("Facebook's page was loaded not long ago: waiting");
                        live.trouble(
                            "Messenger stopped working with this connection. The app starts a \
                             new one within the hour, or when you try again."
                                .to_owned(),
                            None,
                        );
                        live.connection(core::Connection::WaitingForNetwork);
                        rest(live, Pace::reload_in).await;
                        continue;
                    }
                };
                match opened {
                    Ok((source, events)) => {
                        refusals = 0;
                        live.connected(source);
                        push_on_connect(&dir, &live.source());
                        events
                    }
                    Err(error @ (Error::LoggedOut(_) | Error::Session(_))) => {
                        match turned_down(&live, &dir, &error) {
                            Turned::Out => return,
                            Turned::Again => {
                                base = None;
                                let retry_now = live.retry_now.clone();
                                drop(live);
                                pause(&retry_now, RETRY_FIRST).await;
                                continue;
                            }
                        }
                    }
                    Err(Error::Checkpoint(page)) => {
                        stop(&live, &dir, &page);
                        base = None;
                        continue;
                    }
                    // It stays paused until Facebook itself says otherwise.
                    Err(error) if live.pacer.look(|pace, _| pace.action().is_some()) => {
                        live.pacer.change(|pace, now| {
                            let page = pace.action().map(|action| action.page.clone());
                            match page.filter(|_| error.answered()) {
                                Some(page) => pace.stop(now, &page),
                                None => pace.look_failed(now),
                            }
                        });
                        continue;
                    }
                    Err(error) => {
                        diag!(
                            "not connected, next try in {} s: {}",
                            wait.as_secs(),
                            error.reason()
                        );
                        // Out of reach says nothing about the page.
                        if error.answered() {
                            refusals += 1;
                        }
                        if let Some(base) = &mut base {
                            if matches!(error, Error::Status { .. }) {
                                base.forget_token();
                            }
                        }
                        // While the page may not be loaded, the one there is
                        // goes on being tried.
                        if refusals >= DOUBT_AFTER && live.pacer.look(Pace::reload_in).is_zero() {
                            refusals = 0;
                            base = None;
                            forget_page(&dir);
                        }
                        let text = format!("{} The app keeps trying.", error.for_person());
                        live.trouble(text, None);
                        live.connection(core::Connection::WaitingForNetwork);
                        let retry_now = live.retry_now.clone();
                        drop(live);
                        wait = pause(&retry_now, wait).await;
                        continue;
                    }
                }
            }
        };
        let opened = Instant::now();
        let asking = base.clone();
        if let Some(live) = live.upgrade() {
            live.ask_names();
        }
        loop {
            let event = tokio::select! {
                event = coming.recv() => match event {
                    Some(event) => event,
                    None => break,
                },
                page = async {
                    match &asking {
                        Some(base) => base.asked().await,
                        None => std::future::pending().await,
                    }
                } => {
                    let Some(live) = live.upgrade() else {
                        return;
                    };
                    stop(&live, &dir, &page);
                    base = None;
                    break;
                }
            };
            let Some(live) = live.upgrade() else {
                return;
            };
            if let Event::Connection {
                state: ConnectionState::LoggedOut { reason },
            } = &event
            {
                let _ = live.source().close();
                match turned_down(&live, &dir, &Error::LoggedOut(reason.clone())) {
                    Turned::Out => return,
                    Turned::Again => {
                        base = None;
                        break;
                    }
                }
            }
            let dropped = match &event {
                Event::Connection {
                    state: ConnectionState::Disconnected { reason },
                } => Some(Error::Http(reason.clone())),
                _ => None,
            };
            let message = matches!(event, Event::Message { .. });
            let page = live.apply(event);
            live.push(page);
            if message {
                live.ask_names();
            }
            if let Some(reason) = dropped {
                diag!("the connection dropped: {}", reason.reason());
                break;
            }
        }
        let paused = |live: Arc<Live>| live.pacer.look(|pace, _| pace.action().is_some());
        if live.upgrade().is_some_and(paused) {
            continue;
        }
        // A connection that keeps dropping right away is asked for ever
        // more rarely.
        if opened.elapsed() > STABLE {
            wait = RETRY_FIRST;
        }
        let Some(retry_now) = live.upgrade().map(|live| live.retry_now.clone()) else {
            return;
        };
        wait = pause(&retry_now, wait).await;
    }
}

/// Waits until `due` says it is time, by the device's clock (which goes on
/// while the device sleeps). The person's "try again" makes it time.
async fn rest(live: Arc<Live>, due: impl Fn(&Pace, i64) -> Duration) {
    let (retry_now, pacer) = (live.retry_now.clone(), live.pacer.clone());
    // Not held while waiting: the account may end meanwhile.
    drop(live);
    loop {
        let left = pacer.look(&due);
        if left.is_zero() {
            return;
        }
        tokio::select! {
            () = tokio::time::sleep(left.min(NAP)) => {}
            () = retry_now.notified() => {}
        }
    }
}

/// Waits `wait` before the next try, or less when the network changed
/// (`retry_now`); the next wait, doubled, or the first again after a
/// change.
async fn pause(retry_now: &Notify, wait: Duration) -> Duration {
    tokio::select! {
        () = tokio::time::sleep(wait) => (wait * 2).min(RETRY_LAST),
        () = retry_now.notified() => RETRY_FIRST,
    }
}

/// A connection stands: the push address goes to Facebook if it changed
/// (`push`).
fn push_on_connect(dir: &Path, source: &Source) {
    if let Source::Client(client) = source {
        crate::push::on_connect(dir.to_owned(), client.clone());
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

/// A downloaded file's name on disk, from the message it came with: file ids
/// start over with the app, the files stay.
fn file_name(key: &str) -> String {
    use sha2::Digest;
    hex::encode(sha2::Sha256::digest(key.as_bytes()))
}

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

impl Accounts {
    /// The accounts under `root`; none is opened until `restore` or a
    /// login. Delivery receipts go out as `receipts` says.
    pub fn new(root: impl Into<PathBuf>, receipts: ReceiptPolicy) -> Self {
        Self {
            root: root.into(),
            receipts,
            open: tokio::sync::Mutex::new(HashMap::new()),
            adopting: tokio::sync::Mutex::new(()),
            opener: Opener::messenger(),
            clock: pace::wall_clock(),
            hidden: Arc::default(),
            ghosts: Ghosts::default(),
            news: Arc::default(),
        }
    }

    fn options(&self) -> ClientOptions {
        ClientOptions {
            receipts: self.receipts.clone(),
        }
    }

    pub(crate) fn dir(&self, id: &str) -> PathBuf {
        self.root.join(id)
    }

    /// The device's network changed: a standing connection is opened again
    /// on the new one, and one waiting to be tried again is tried now.
    pub async fn network_changed(&self, id: &str) -> Result<(), String> {
        let live = self.live(id).await?;
        if let Ok(client) = live.client() {
            client.close_sockets();
        }
        live.retry_now.notify_one();
        Ok(())
    }

    /// The person wants the account connected now ("try again"): the next
    /// try waits for nothing, a full reload neither; or they did what
    /// Facebook asked on its page: the app looks at once. One that is
    /// connected stays so, and one Facebook logged out needs a login.
    pub async fn try_again(&self, id: &str) -> Result<(), String> {
        let live = self.live(id).await?;
        let state = *lock(&live.connection);
        match state {
            core::Connection::LoggedOut => live.client().map(|_| ()),
            core::Connection::Ready => Ok(()),
            _ => {
                live.pacer.change(|pace, _| pace.person_asks());
                live.retry_now.notify_one();
                Ok(())
            }
        }
    }

    /// Account `id`'s client, while it is connected.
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
            .ok_or_else(|| "Messenger account is not open".to_owned())
    }

    /// Connects an account that has just logged in, and starts passing its
    /// events on.
    async fn start(&self, id: &str) -> Result<Arc<Live>, Error> {
        let mut open = self.open.lock().await;
        if let Some(live) = open.get(id) {
            return Ok(live.clone());
        }
        let dir = self.dir(id);
        // What was asked for an earlier login here is not this one's.
        forget_page(&dir);
        let pacer = Arc::new(Pacer::open(&dir, self.clock.clone()));
        pacer.reset();
        let opened = async {
            let page = (self.opener.page)(dir.clone(), Start::Load(pacer.now())).await?;
            let base = page.ok_or_else(|| Error::Http("no page".to_owned()))?;
            pacer.change(|pace, now| pace.reloaded(now, true));
            let connect = (self.opener.connect)(dir.clone(), self.options(), base.clone());
            connect.await.map(|(source, events)| (base, source, events))
        };
        let (base, source, events) = opened.await?;
        push_on_connect(&dir, &source);
        let live = Arc::new(Live::new(
            id,
            source,
            core::Connection::Ready,
            pacer,
            self.hidden.clone(),
            &dir,
        ));
        let _ = live.news.set(self.news.clone());
        self.run(&live, Some((base, events)));
        open.insert(id.to_owned(), live.clone());
        Ok(live)
    }

    /// Shows an account as this device keeps it, and connects it behind that.
    /// One Facebook has logged out is shown only.
    async fn show(&self, id: &str) -> Result<Arc<Live>, String> {
        valid_id(id)?;
        let mut open = self.open.lock().await;
        if let Some(live) = open.get(id) {
            return Ok(live.clone());
        }
        let dir = self.dir(id);
        crate::store::clear_leftovers(&dir);
        let text = |error: Error| error.to_string();
        let session = Session::load(&dir).map_err(text)?.ok_or("no saved login")?;
        let kept = Source::Kept(Box::new(Kept::open(&dir, &session.user_id).map_err(text)?));
        let pacer = Arc::new(Pacer::open(&dir, self.clock.clone()));
        let live = if dir.join(LOGGED_OUT).is_file() {
            Arc::new(Live::new(
                id,
                kept,
                core::Connection::LoggedOut,
                pacer,
                self.hidden.clone(),
                &dir,
            ))
        } else {
            let live = Arc::new(Live::new(
                id,
                kept,
                core::Connection::Connecting,
                pacer,
                self.hidden.clone(),
                &dir,
            ));
            let _ = live.news.set(self.news.clone());
            self.run(&live, None);
            live
        };
        open.insert(id.to_owned(), live.clone());
        Ok(live)
    }

    fn run(&self, live: &Arc<Live>, connected: Option<(Base, mpsc::UnboundedReceiver<Event>)>) {
        *lock(&live.pump) = Some(tokio::spawn(keep_open(
            Arc::downgrade(live),
            self.dir(&live.id),
            self.options(),
            self.opener.clone(),
            connected,
        )));
    }

    /// The accounts this device keeps, at once: every directory under the
    /// root holding a saved login, as it last stood. They connect behind that
    /// (`updates` says when), however long the network is away. One Facebook
    /// has logged out stays, readable, for the person to remove.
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
        let mut unread = 0;
        for id in ids {
            match self.show(&id).await {
                Ok(live) => accounts.push(account_of(&id, &live, &self.dir(&id))),
                Err(_) => unread += 1,
            }
        }
        if unread > 0 {
            diag!("{unread} saved accounts could not be read");
            if accounts.is_empty() {
                return Err("The saved Messenger accounts could not be read.".into());
            }
        }
        Ok(accounts)
    }

    /// Takes the cookies of Messenger's own login page (the shell's login
    /// window) as account `id`'s login, and opens it. `None` while the page
    /// is not logged in yet (no `c_user` and `xs` cookies).
    ///
    /// A login of a user already here renews that account
    /// (`crm_chat_network::renewal`, `renew`).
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
        let opened = if renewed.is_some() {
            self.renew(id, &session).await?
        } else {
            let dir = self.dir(id);
            std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
            session.save(&dir).map_err(|error| error.to_string())?;
            let opened = self.start(id).await;
            if opened.is_err() {
                let _ = self.forget(id).await;
            }
            opened
        };
        let live = opened.map_err(|error| {
            diag!("the new login did not open: {}", error.reason());
            format!(
                "Facebook logged you in, but your chats could not be loaded. {} Log in again to retry.",
                error.for_person()
            )
        })?;
        Ok(Some(core::AuthStep::Authorized {
            account: account_of(id, &live, &self.dir(id)),
        }))
    }

    /// The account of Facebook's `user` that a login under `login` renews.
    async fn account_of(&self, login: &str, user: &str) -> Option<String> {
        let open = self.open.lock().await;
        let kept = open.values().map(|live| renewal::Kept {
            id: live.id.clone(),
            user: live.source().user_id().to_owned(),
            works: *lock(&live.connection) != core::Connection::LoggedOut,
            added: renewal::added(&self.dir(&live.id)),
        });
        renewal::renews(kept, login, user)
    }

    /// Puts a new login in the place of account `id`'s. The rest of its
    /// folder stays: the encrypted chats, their history and restored backup,
    /// and the device they come to, which is the account's rather than the
    /// login's. If Facebook has dropped that device with the old login, a new
    /// one is registered. A login that does not open leaves the account the
    /// session it had: the outer error is this device's (its files), the
    /// inner one Messenger's.
    ///
    /// The replaced session is not ended at Facebook, as `logout` does not
    /// end one either: both logins can come from the same browser window,
    /// whose device cookies they share, and ending it could take the
    /// encrypted device both use. It is listed at Facebook under "Where
    /// you're logged in".
    async fn renew(&self, id: &str, session: &Session) -> Result<Result<Arc<Live>, Error>, String> {
        let dir = self.dir(id);
        let text = |error: std::io::Error| error.to_string();
        let live = self.open.lock().await.remove(id);
        if let Some(live) = live {
            live.end_work().await;
            let _ = live.stop().await;
        }
        let before = match renewal::Before::read(
            &dir,
            &[
                crate::session::FILE,
                LOGGED_OUT,
                crate::push::FILE,
                pace::FILE,
            ],
        ) {
            Ok(before) => before,
            Err(error) => {
                self.show(id).await?;
                return Err(text(error));
            }
        };
        let opened = async {
            session.save(&dir)?;
            // A login that ended here before is not this one's.
            let _ = std::fs::remove_file(dir.join(LOGGED_OUT));
            // Nor was the push address registered for this session.
            crate::push::forget_registration(&dir).await;
            match self.start(id).await {
                Err(Error::LoggedOut(_)) => {}
                opened => return opened,
            }
            let device = renewal::Before::read(&dir, &[crate::e2ee::store::FILE])
                .map_err(|error| Error::Io(error.to_string()))?;
            let _ = std::fs::remove_file(dir.join(crate::e2ee::store::FILE));
            let opened = self.start(id).await;
            if opened.is_err() {
                device
                    .put_back()
                    .map_err(|error| Error::Io(error.to_string()))?;
            }
            opened
        }
        .await;
        if opened.is_err() {
            before.put_back().map_err(text)?;
            self.show(id).await?;
        }
        Ok(opened)
    }

    /// The browser account `id` logged in with, for the same person to log
    /// in again from: their Facebook user id and its device cookies. `None` for
    /// an account not kept here.
    pub fn device(&self, id: &str) -> Result<Option<(String, Vec<Cookie>)>, String> {
        valid_id(id)?;
        let session = Session::load(&self.dir(id)).map_err(|error| error.to_string())?;
        Ok(session.map(|session| (session.user_id.clone(), session.device_cookies())))
    }

    /// Where a login stands: the account once it is open.
    pub async fn poll(&self, id: &str) -> Result<Option<core::AuthStep>, String> {
        valid_id(id)?;
        let live = self.open.lock().await.get(id).cloned();
        Ok(live.map(|live| core::AuthStep::Authorized {
            account: account_of(id, &live, &self.dir(id)),
        }))
    }

    /// Forgets everything this device kept of the account. The Facebook
    /// session itself stays valid until it ends there.
    pub async fn logout(&self, id: &str) -> Result<(), String> {
        self.forget(id).await
    }

    /// Disconnects every open account, writing what each still holds.
    pub async fn close(&self) {
        let open: Vec<Arc<Live>> = self
            .open
            .lock()
            .await
            .drain()
            .map(|(_, live)| live)
            .collect();
        for live in open {
            if let Err(error) = live.stop().await {
                tracing::warn!("messenger: close: {error}");
            }
        }
    }

    async fn forget(&self, id: &str) -> Result<(), String> {
        valid_id(id)?;
        let live = self.open.lock().await.remove(id);
        if let Some(live) = live {
            live.end_work().await;
            let _ = live.stop().await;
        }
        match tokio::fs::remove_dir_all(self.dir(id)).await {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.to_string()),
        }
    }

    pub async fn load_account(&self, id: &str) -> Result<core::Account, String> {
        let live = self.live(id).await?;
        Ok(account_of(id, &live, &self.dir(id)))
    }

    pub async fn chat_previews(&self, id: &str) -> Result<Vec<core::ChatPreview>, String> {
        Ok(self.live(id).await?.previews())
    }

    /// A chat's newest messages, or up to a page older than `before`,
    /// oldest first.
    pub async fn messages(
        &self,
        id: &str,
        chat_id: &str,
        before: Option<&str>,
    ) -> Result<Vec<core::Message>, String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        let mut cursor = match before {
            Some(before) => {
                let sent = lock(&live.times).get(before).copied();
                // Only a message this page was given names an older page.
                let Some(timestamp_ms) = sent else {
                    return Ok(Vec::new());
                };
                Some(HistoryCursor {
                    timestamp_ms,
                    message_id: before.to_owned(),
                })
            }
            None => None,
        };
        let limit = if before.is_some() {
            OLDER_PAGE
        } else {
            HISTORY_LIMIT
        };
        let source = live.source();
        let mut page = loop {
            let mut page = live
                .until_removed(async {
                    let page = source.history(&chat, cursor.as_ref(), limit).await;
                    page.map_err(|error| match error {
                        // The encrypted chats' are sentences for the person.
                        Error::Http(text) | Error::Protocol(text) | Error::Io(text)
                            if chat.transport() == Transport::Encrypted =>
                        {
                            text
                        }
                        error => error.to_string(),
                    })
                })
                .await?
                .messages;
            let oldest = page.last().map(|message| HistoryCursor {
                timestamp_ms: message.timestamp_ms,
                message_id: message.id.clone(),
            });
            // What this account unsent is gone.
            page.retain(|message| !(message.outgoing && message.deleted));
            // An empty page would be the chat's end.
            if !page.is_empty() || oldest.is_none() {
                break page;
            }
            cursor = oldest;
        };
        page.reverse();
        let mut page = page
            .iter()
            .map(|message| live.message(message))
            .collect::<Result<Vec<_>, _>>()?;
        if chat.transport() == Transport::Mailbox {
            if let Err(error) = live.texts.keep_page(chat_id, &page) {
                tracing::warn!("messenger: {error}");
            }
        }
        if before.is_none() {
            page.extend(live.outbox.of(&namespaced(id, &chat)));
        }
        Ok(page)
    }

    /// The messages this device has that hold `query`, newest first; in one
    /// chat, from one person, when given.
    pub(crate) async fn search_texts(
        &self,
        id: &str,
        chat_id: Option<&str>,
        query: &str,
        sender: Option<&str>,
    ) -> crm_chat_network::Result<Vec<core::FoundMessage>> {
        if query.trim().is_empty() && sender.is_none() {
            return Ok(Vec::new());
        }
        let live = self.live(id).await?;
        let chat = chat_id.map(|chat_id| local(id, chat_id)).transpose()?;
        let source = live.source();
        let sender = sender.map(|sender| match sender {
            "me" => source.user_id(),
            sender => sender,
        });
        let mut found = live.texts.search(query, chat_id, sender)?;
        for message in source.encrypted(|kept| kept.holding(query, chat.as_ref(), sender, FOUND)) {
            found.push(core::FoundMessage {
                chat_id: namespaced(id, &message.chat_id),
                message: live.message(&message)?,
            });
        }
        found.sort_by_key(|found| std::cmp::Reverse(found.message.date));
        found.truncate(FOUND);
        Ok(found)
    }

    /// Those who wrote in a chat and have `query` in their name.
    pub(crate) async fn writers(
        &self,
        id: &str,
        chat_id: &str,
        query: &str,
    ) -> crm_chat_network::Result<Vec<core::Sender>> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        if chat.transport() == Transport::Mailbox {
            return live.texts.senders(chat_id, query);
        }
        let source = live.source();
        let writers = source.encrypted(|kept| kept.writers(&chat));
        Ok(writers
            .into_iter()
            .map(|id| core::Sender {
                name: source.person_name(&id).unwrap_or_default(),
                id,
            })
            .filter(|writer| !writer.name.is_empty() && holds(&writer.name, query))
            .collect())
    }

    /// Whether this chat's earlier messages can come from the account's
    /// encrypted backup. Asks nobody.
    pub async fn backup(&self, id: &str, chat_id: &str) -> Result<core::BackupState, String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        if chat.encrypted_user().is_none() || *lock(&live.connection) == core::Connection::LoggedOut
        {
            return Ok(core::BackupState::Off);
        }
        Ok(match Backup::new(&self.dir(id)).standing() {
            Standing::Off => core::BackupState::Off,
            Standing::None => core::BackupState::Missing,
            Standing::Unfinished => core::BackupState::Unfinished,
            Standing::Ready => core::BackupState::Ready,
        })
    }

    /// Asks Messenger whether there is a backup with a PIN, and how many
    /// attempts are left. Uses none, and changes nothing.
    pub async fn backup_check(&self, id: &str) -> Result<core::BackupCheck, String> {
        let live = self.live(id).await?;
        let client = live.client()?;
        let status = live
            .until_removed(async {
                let status = client.backup_check().await;
                status.map_err(|error| error.to_string())
            })
            .await?;
        Ok(core::BackupCheck {
            pin: status.pin,
            attempts: status.attempts,
            refusal: status.pin_refusal().map(|error| error.to_string()),
        })
    }

    /// Opens the backup with the PIN or the recovery code, and adds this
    /// device to it. One call is one attempt. `messages` brings the older
    /// messages from then on.
    pub async fn backup_restore(
        &self,
        id: &str,
        method: core::BackupMethod,
        secret: Option<String>,
    ) -> Result<(), String> {
        // Wiped when it is dropped, whatever happens next.
        let secret = Secret::from(secret.unwrap_or_default());
        let method = match method {
            core::BackupMethod::Code => backup::Method::Code(secret),
            core::BackupMethod::Pin => backup::Method::Pin(secret),
            core::BackupMethod::Finish => backup::Method::Finish,
        };
        let live = self.live(id).await?;
        let client = live.client()?;
        live.until_removed(async {
            let done = client.backup_restore(method).await;
            done.map_err(|error| error.to_string())
        })
        .await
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

    pub async fn send_message(
        &self,
        id: &str,
        chat_id: &str,
        text: &str,
        reply_to: Option<&str>,
    ) -> Result<core::Message, String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        // A connection that stood and dropped is coming back: a text waits
        // for it. Before the first one, or once logged out, it fails.
        // While Facebook wants the person first, it always waits.
        let dropped = || match *lock(&live.connection) {
            core::Connection::ActionRequired => true,
            core::Connection::WaitingForNetwork | core::Connection::Connecting => {
                matches!(&*live.source(), Source::Client(_))
            }
            _ => false,
        };
        if live.outbox.waits(&namespaced(id, &chat)) || dropped() {
            return Ok(queue(live, chat, text, reply_to));
        }
        match live.client()?.send_text(&chat, text, reply_to).await {
            Ok(sent) => live.message(&sent),
            // The connection went while sending (the first request only
            // asks for the devices to encrypt to): it waits.
            Err(Error::Http(_)) if dropped() => Ok(queue(live, chat, text, reply_to)),
            Err(error) => Err(error.to_string()),
        }
    }

    /// Marks messages read, and the chat's unread count here falls. Nothing
    /// in encrypted groups, which cannot be read here.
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
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        if chat.encrypted_user().is_none() && chat.thread_key().is_none() {
            return Ok(());
        }
        // Read straight after a start, before the connection stands: the
        // read waits for it rather than being lost.
        let mut waited = Duration::ZERO;
        let client = loop {
            match live.client() {
                Ok(client) => break client,
                Err(error)
                    if waited >= READ_WAITS || !matches!(&*live.source(), Source::Kept(_)) =>
                {
                    return Err(error)
                }
                Err(_) => {
                    tokio::time::sleep(Duration::from_millis(250)).await;
                    waited += Duration::from_millis(250);
                }
            }
        };
        client
            .mark_read(&chat, message_ids)
            .map_err(|error| error.to_string())?;
        live.push(live.preview_of(&chat));
        Ok(())
    }

    /// Deletes a chat from this account's list (`deleteChat`). Messenger
    /// deletes it for this account only.
    pub async fn delete_chat(&self, id: &str, chat_id: &str) -> Result<(), String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        live.client()?
            .delete_chat(&chat)
            .await
            .map_err(|error| error.to_string())?;
        Ok(live.texts.forget_chat(chat_id)?)
    }

    /// A chat's row changed here: the page hears it.
    fn changed(live: &Live, chat: &ChatId) {
        live.push(live.preview_of(chat));
    }

    pub async fn set_archived(
        &self,
        id: &str,
        chat_id: &str,
        archived: bool,
    ) -> Result<(), String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        live.client()?
            .set_archived(&chat, archived)
            .await
            .map_err(|error| error.to_string())?;
        Self::changed(&live, &chat);
        Ok(())
    }

    pub async fn set_muted(&self, id: &str, chat_id: &str, muted: bool) -> Result<(), String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        live.client()?
            .set_muted(&chat, muted)
            .await
            .map_err(|error| error.to_string())?;
        Self::changed(&live, &chat);
        Ok(())
    }

    pub async fn set_chat_read(&self, id: &str, chat_id: &str, read: bool) -> Result<(), String> {
        let telling = self.chat_read_now(id, chat_id, read);
        self.ghosts
            .during(id, chat_id, telling)
            .await
            .unwrap_or(Ok(()))
    }

    async fn chat_read_now(&self, id: &str, chat_id: &str, read: bool) -> Result<(), String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        live.client()?
            .set_read(&chat, read)
            .await
            .map_err(|error| error.to_string())?;
        Self::changed(&live, &chat);
        Ok(())
    }

    /// Whether the person has the app in front of them. Messenger tells a
    /// device who is typing in its encrypted chats only while it is; and one
    /// that always says so may keep their phone from notifying. Kept, and
    /// said again on every connect.
    pub async fn set_in_use(&self, id: &str, in_use: bool) -> Result<(), String> {
        let live = self.live(id).await?;
        live.in_use.store(in_use, Ordering::SeqCst);
        live.tell_in_use();
        Ok(())
    }

    /// The app went to the background, or came back: while it is there no
    /// account is in use, whatever the page last said. For a shell whose
    /// page may not hear of it (Android's). Messenger hears it from
    /// [`tell_hidden`](Self::tell_hidden).
    pub fn set_hidden(&self, hidden: bool) {
        self.hidden.store(hidden, Ordering::SeqCst);
    }

    /// Tells Messenger what [`set_hidden`](Self::set_hidden) changed.
    pub async fn tell_hidden(&self) {
        for live in self.open.lock().await.values() {
            live.tell_in_use();
        }
    }

    /// Typing or not in a chat; recording and the rest say nothing.
    pub async fn chat_action(&self, id: &str, chat_id: &str, typing: bool) -> Result<(), String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        live.client()?
            .typing(&chat, typing)
            .map_err(|error| error.to_string())
    }

    /// What the person can do with a message.
    pub async fn message_actions(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
    ) -> Result<core::MessageActions, String> {
        let live = self.live(id).await?;
        let message = live
            .client()?
            .message(&local(id, chat_id)?, message_id)
            .ok_or("The message is not there any more")?;
        let now = crate::meta::cookies::unix_now() * 1000;
        Ok(crate::client::actions_on(&message, now))
    }

    pub async fn edit_message(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        text: &str,
    ) -> Result<core::Message, String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        let edited = live
            .client()?
            .edit(&chat, message, text)
            .await
            .map_err(|error| error.to_string())?;
        live.message(&edited)
    }

    /// Unsends this account's messages for everyone; Messenger removes a
    /// message for this account alone only in its own apps.
    pub async fn delete_messages(
        &self,
        id: &str,
        chat_id: &str,
        message_ids: &[String],
        revoke: bool,
    ) -> Result<(), String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        if !revoke {
            return Err("Messenger removes a message for everyone here, not for you alone".into());
        }
        live.client()?
            .unsend(&chat, message_ids)
            .await
            .map_err(|error| error.to_string())?;
        for message_id in message_ids {
            live.push(live.apply(Event::Deleted {
                chat_id: chat.clone(),
                message_id: message_id.clone(),
            }));
        }
        Ok(())
    }

    /// Whether this account ever wrote in a chat (`Network::talk`).
    pub async fn talk(&self, id: &str, chat_id: &str) -> Result<core::Talked, String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        let client = live.client()?;
        live.until_removed(async {
            let talk = client.talk(&chat).await;
            talk.map_err(|error| error.to_string())
        })
        .await
    }

    /// The chats among the message requests.
    pub async fn message_requests(&self, id: &str) -> Result<Vec<core::ChatPreview>, String> {
        let live = self.live(id).await?;
        let client = live.client()?;
        Ok(client
            .requests()
            .iter()
            .map(|chat| live.row(chat, 0))
            .collect())
    }

    pub async fn answer_request(
        &self,
        id: &str,
        chat_id: &str,
        accept: bool,
    ) -> Result<(), String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        live.client()?
            .answer_request(&chat, accept)
            .await
            .map_err(|error| error.to_string())?;
        if accept {
            Self::changed(&live, &chat);
        }
        Ok(())
    }

    pub async fn leave_group(&self, id: &str, chat_id: &str) -> Result<(), String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        live.client()?
            .leave_group(&chat)
            .await
            .map_err(|error| error.to_string())
    }

    /// Messenger keeps no drafts: nothing to do.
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
        live.client()?
            .react(&chat, message_id, add.then_some(emoji))
            .await
            .map_err(|error| error.to_string())?;
        // Messenger does not echo this device's own reaction.
        let me = live.source().user_id().to_owned();
        let event = Event::Reaction {
            chat_id: chat,
            message_id: message_id.to_owned(),
            sender_id: me,
            emoji: add.then(|| emoji.to_owned()),
        };
        let events = live.apply(event);
        live.push(events);
        Ok(())
    }

    /// Where a message's media is on this device, downloading it first.
    pub async fn file_path(&self, id: &str, file_id: i32) -> Result<String, String> {
        let live = self.live(id).await?;
        let (key, media) = usize::try_from(file_id)
            .ok()
            .and_then(|at| lock(&live.files).get(at).cloned())
            .ok_or("FILE_NOT_FOUND")?;
        let dir = self.dir(id).join(FILES);
        let path = dir.join(file_name(&key));
        if !path.is_file() {
            let report = live.reporting(file_id, false);
            let client = live.client()?;
            let coming = async {
                let bytes = match client.download(&media, &report).await {
                    // Its address expired: Messenger signs them for a while.
                    Err(status @ Error::Status { .. }) => {
                        let fresh = live.fresh_media(&client, file_id, &key, &media).await;
                        match fresh {
                            Some(fresh) => client.download(&fresh, &report).await,
                            None => Err(status),
                        }
                    }
                    bytes => bytes,
                };
                bytes.map_err(|error| error.to_string())
            };
            self.keep_file(id, &path, coming).await?;
            let size = u64::try_from(media.size).unwrap_or(0).max(1);
            report(size, size);
        }
        Ok(path.to_string_lossy().into_owned())
    }

    /// Writes what is `coming` to `path` in account `id`'s folder. An account
    /// that is removed meanwhile does not come back with it.
    async fn keep_file(
        &self,
        id: &str,
        path: &Path,
        coming: impl std::future::Future<Output = Result<Vec<u8>, String>>,
    ) -> Result<(), String> {
        let bytes = coming.await?;
        let dir = path.parent().ok_or("FILE_NOT_FOUND")?;
        crm_chat_network::whole::make_inside(&self.dir(id), dir)
            .map_err(|error| error.to_string())?;
        // Whole or not at all: what is at `path` is served as it is.
        let partial = dir.join(fresh_part_name());
        tokio::fs::write(&partial, bytes)
            .await
            .map_err(|error| error.to_string())?;
        tokio::fs::rename(&partial, path)
            .await
            .map_err(|error| error.to_string())
    }

    /// A message's media as base64, up to 64 MB.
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

    /// Sends a photo, video, voice message, audio or file. A photo or a
    /// video takes its caption; another file's caption follows as a
    /// message of its own (Messenger's other files have none).
    pub async fn send_media(
        &self,
        id: &str,
        chat_id: &str,
        upload: core::Upload,
    ) -> Result<core::Message, String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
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
        let kind = upload_kind(upload.kind);
        let dimension = |value: i32| u32::try_from(value).unwrap_or(0);
        // The file's number is the one its message will have.
        let (file_id, holding) = live.next_file(kind)?;
        let report = live.reporting(file_id, true);
        let size = (bytes.len() as u64).max(1);
        let sent = live
            .client()?
            .send_media(
                &chat,
                Upload {
                    kind,
                    bytes: &bytes,
                    name: &name,
                    mime: mime_of(&name, kind),
                    width: dimension(upload.width),
                    height: dimension(upload.height),
                    seconds: dimension(upload.duration),
                    caption: upload.caption.trim(),
                },
                upload.reply_to.as_deref(),
                report.clone(),
            )
            .await;
        report(size, size);
        let sent = sent.map_err(|error| error.to_string())?;
        live.name_file(&holding, &sent.id);
        let caption = upload.caption.trim();
        if !caption.is_empty() && !crate::client::takes_caption(kind) {
            let text = live
                .client()?
                .send_text(&chat, caption, None)
                .await
                .map_err(|error| error.to_string())?;
            let page = live.message(&text)?;
            live.push([core::LiveEvent::Sent {
                chat_id: chat_id.to_owned(),
                old_id: text.id.clone(),
                message: page,
            }]);
        }
        live.message(&sent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bootstrap::PageConfig;

    #[test]
    fn ids_and_chat_names() {
        assert!(valid_id("0b9c3c5e-7d1a-4c55-9f41-0d5f3f2a9b1e").is_ok());
        assert!(valid_id("../etc").is_err());
        assert_eq!(namespaced("acc", &ChatId::encrypted_dialog("7")), "acc:e:7");
        assert_eq!(local("acc", "acc:e:7"), Ok(ChatId::encrypted_dialog("7")));
        assert_eq!(local("acc", "acc:m:12"), Ok(ChatId::mailbox(12)));
        assert!(local("acc", "other:e:7").is_err());
        assert!(local("acc", "acc:x").is_err());
        assert!(part_path(Path::new("/x"), "123-4").is_ok());
        assert!(part_path(Path::new("/x"), "../../a").is_err());
    }

    #[test]
    fn the_row_ticks_only_the_accounts_own_last_message() {
        let chat = |last_outgoing| Chat {
            id: ChatId::encrypted_dialog("7"),
            kind: ChatKind::Dialog,
            title: "Bob".into(),
            picture_url: None,
            last_activity_ms: 5_500,
            snippet: "hi".into(),
            unread: 0,
            muted: false,
            peer_id: Some("7".into()),
            last_outgoing,
            last_by: String::new(),
            last_by_id: String::new(),
            archived: false,
            marked_unread: false,
            service_line: false,
            label: false,
            shared: false,
        };
        assert_eq!(receipt(&chat(false), 9), core::Receipt::None);
        assert_eq!(receipt(&chat(true), 0), core::Receipt::Sent);
        assert_eq!(receipt(&chat(true), 4), core::Receipt::Sent);
        assert_eq!(receipt(&chat(true), 5), core::Receipt::Read);
    }

    #[test]
    fn a_downloaded_file_is_named_by_its_message() {
        let name = file_name("mid.1#0");
        assert_eq!(name, file_name("mid.1#0"));
        assert_ne!(name, file_name("mid.2#0"));
        assert!(name.bytes().all(|byte| byte.is_ascii_hexdigit()));
    }

    #[test]
    fn reactions_are_counted_by_emoji() {
        let list = [
            crate::Reaction {
                emoji: "👍".into(),
                sender_id: "1".into(),
            },
            crate::Reaction {
                emoji: "👍".into(),
                sender_id: "2".into(),
            },
            crate::Reaction {
                emoji: "❤".into(),
                sender_id: "2".into(),
            },
        ];
        let rows = reactions("1", &list);
        assert_eq!(rows.len(), 2);
        assert_eq!((rows[0].count, rows[0].chosen), (2, true));
        assert_eq!((rows[1].count, rows[1].chosen), (1, false));
    }

    #[tokio::test]
    async fn a_login_that_does_not_open_says_why_without_ids() {
        let root = std::env::temp_dir().join(format!("crm-chat-page-{}", uuid::Uuid::new_v4()));
        let shape = Error::Protocol("the messages page has no Lightspeed version".into());
        let messenger = Messenger::new(&[
            Err(shape),
            Err(Error::Http(
                "could not connect: https://x/?id=100099".into(),
            )),
        ]);
        let accounts = messenger.accounts(&root);
        let mut said = Vec::new();
        for _ in 0..2 {
            let jar = CookieJar::import("c_user=100099; xs=x", ".facebook.com").expect("a jar");
            let login = accounts.finish_login("a", jar, BrowserIdentity::default());
            said.push(login.await.expect_err("does not open"));
        }
        assert!(said[0].contains("your chats could not be loaded"));
        assert!(said[0].contains("the messages page has no Lightspeed version"));
        assert!(said[1].contains("http: could not connect)"), "{}", said[1]);
        assert!(!said[1].contains("100099"));
        assert!(!root.join("a").exists());
        std::fs::remove_dir_all(root).expect("cleans up");
    }

    #[tokio::test(start_paused = true)]
    async fn a_failed_connect_is_told_until_one_stands() {
        let root = saved_account("a");
        let messenger = Messenger::new(&[offline(), Ok(())]);
        let accounts = messenger.accounts(&root);
        accounts.restore().await.expect("restores");
        until(&accounts, core::Connection::WaitingForNetwork).await;
        let trouble = |events: &[core::LiveEvent]| {
            let mut texts = events.iter().filter_map(|event| match event {
                core::LiveEvent::Trouble { text, .. } => Some(text.clone()),
                _ => None,
            });
            texts.next()
        };
        // A page that starts listening now hears it too.
        let first = accounts.updates("a", true).await.expect("updates");
        assert!(trouble(&first)
            .expect("told")
            .contains("could not be reached"));
        let seen = until(&accounts, core::Connection::Ready).await;
        assert_eq!(trouble(&seen).as_deref(), Some(""));
        accounts.close().await;
        std::fs::remove_dir_all(root).expect("cleans up");
    }

    async fn login(accounts: &Accounts, id: &str, xs: &str) -> Result<core::Account, String> {
        let jar = CookieJar::import(
            &format!("c_user=9; xs={xs}; datr={xs}-browser"),
            ".facebook.com",
        );
        let jar = jar.expect("a jar");
        let step = accounts.finish_login(id, jar, BrowserIdentity::default());
        match step.await?.expect("logged in") {
            core::AuthStep::Authorized { account } => Ok(account),
            other => panic!("not let in: {other:?}"),
        }
    }

    fn xs(root: &Path, id: &str) -> Option<String> {
        let session = Session::load(&root.join(id)).expect("readable")?;
        session.cookies.get("xs").map(str::to_owned)
    }

    #[tokio::test(start_paused = true)]
    async fn a_login_of_the_same_user_renews_the_account() {
        let root = saved_account("a");
        std::fs::write(root.join("a").join(LOGGED_OUT), b"").expect("marked");
        let messenger = Messenger::new(&[Ok(())]);
        let accounts = messenger.accounts(&root);
        let restored = accounts.restore().await.expect("restores");
        assert_eq!(restored[0].user, "9");
        let account = login(&accounts, "b", "new").await.expect("logs in");
        assert_eq!(account.id, "a");
        assert_eq!(xs(&root, "a").as_deref(), Some("new"));
        assert!(!root.join("b").exists());
        assert!(!root.join("a").join(LOGGED_OUT).exists());
        let state = accounts.connection("a").await;
        assert_eq!(state, Ok(core::Connection::Ready));
        assert_eq!(texts(&accounts).await, ["kept"], "its history stays");
        // The next login starts from this one's browser, for the same person.
        let (user, cookies) = accounts.device("a").expect("readable").expect("kept");
        assert_eq!(user, "9");
        let cookies: Vec<_> = cookies.iter().map(|c| c.value.as_str()).collect();
        assert_eq!(cookies, ["new-browser"]);
        assert!(accounts.device("b").expect("readable").is_none());
        accounts.close().await;
        std::fs::remove_dir_all(root).expect("cleans up");
    }

    #[tokio::test(start_paused = true)]
    async fn a_renewal_that_does_not_open_leaves_the_session_it_had() {
        let root = saved_account("a");
        let device = root.join("a").join(crate::e2ee::store::FILE);
        std::fs::write(&device, b"{}").expect("a device");
        // The old one connects; the new one is refused, also with a new
        // device; the old one connects again.
        let messenger = Messenger::new(&[Ok(()), turned_down(), turned_down(), Ok(())]);
        let accounts = messenger.accounts(&root);
        accounts.restore().await.expect("restores");
        until(&accounts, core::Connection::Ready).await;
        login(&accounts, "b", "new").await.expect_err("refused");
        assert_eq!(xs(&root, "a").as_deref(), Some("x"));
        assert_eq!(std::fs::read(&device).expect("still there"), b"{}");
        assert!(!root.join("b").exists());
        until(&accounts, core::Connection::Ready).await;
        assert_eq!(messenger.asked(), 4);
        accounts.close().await;
        std::fs::remove_dir_all(root).expect("cleans up");
    }

    // Starting up, against a stand-in for Messenger: no test here connects.

    /// An account's directory as a past run left it: the login, the overview
    /// and one encrypted message.
    fn saved_account(id: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("crm-chat-page-{}", uuid::Uuid::new_v4()));
        let dir = root.join(id);
        let cookie = |name: &str, value: &str| crate::Cookie {
            name: name.into(),
            value: value.into(),
            domain: ".facebook.com".into(),
            path: "/".into(),
            expires: None,
            secure: true,
            http_only: true,
        };
        let jar = CookieJar::new(vec![cookie("c_user", "9"), cookie("xs", "x")]);
        Session::from_cookies(jar, BrowserIdentity::default())
            .and_then(|session| session.save(&dir))
            .expect("a session");
        overview("Ann", &[]).save(&dir).expect("an overview");
        crate::e2ee::history::History::open(&dir)
            .expect("a history")
            .insert(Message {
                id: "m1".into(),
                chat_id: ChatId::encrypted_dialog("7"),
                sender_id: "7".into(),
                outgoing: false,
                timestamp_ms: 5_000,
                text: "kept".into(),
                media: Vec::new(),
                reply_to: None,
                reactions: Vec::new(),
                edited: false,
                deleted: false,
                service: false,
                unreadable: false,
                shared: false,
                location: None,
                contacts: Vec::new(),
            });
        root
    }

    fn overview(name: &str, groups: &[(i64, &str)]) -> crate::kept::Overview {
        crate::kept::Overview {
            user_id: "9".into(),
            name: name.into(),
            chats: groups
                .iter()
                .map(|(key, title)| Chat {
                    id: ChatId::mailbox(*key),
                    kind: ChatKind::Group,
                    title: (*title).into(),
                    picture_url: None,
                    last_activity_ms: 6_000,
                    snippet: String::new(),
                    unread: 0,
                    muted: false,
                    peer_id: None,
                    last_outgoing: false,
                    last_by: String::new(),
                    last_by_id: String::new(),
                    archived: false,
                    marked_unread: false,
                    service_line: false,
                    label: false,
                    shared: false,
                })
                .collect(),
            names: HashMap::from([("7".to_owned(), "Bob".to_owned())]),
        }
    }

    /// The messages page as it was loaded at `now`, kept in `dir`.
    fn made_up_page(dir: &Path, now: i64) -> Result<Base, Error> {
        let page = PageConfig {
            user_id: "9".into(),
            name: "Ann".into(),
            dtsg: "d".into(),
            lsd: "l".into(),
            app_id: "2".into(),
            ls_version: 3,
            region_hint: None,
            locale: "en_US".into(),
            cat: None,
            revision: 1,
            haste_session: String::new(),
            hsi: String::new(),
            spin_t: 1,
            session_id: None,
        };
        Base::made_up(dir, now, page)
    }

    /// Answers each connect in turn, the last one again and again, and
    /// counts them. A connect that succeeds finds one more group.
    struct Messenger {
        answers: Mutex<Vec<Result<(), Error>>>,
        asked: AtomicU64,
        /// How often the page was loaded.
        loads: AtomicU64,
        /// The time tokio's pauses pass in, over restarts of the app.
        clock: Clock,
        /// Says what happens on the connection that stands.
        wire: Mutex<Option<mpsc::UnboundedSender<Event>>>,
    }

    impl Messenger {
        fn new(answers: &[Result<(), Error>]) -> Arc<Self> {
            Arc::new(Self {
                answers: Mutex::new(answers.to_vec()),
                asked: AtomicU64::new(0),
                loads: AtomicU64::new(0),
                clock: {
                    let started = Instant::now();
                    Arc::new(move || 1_797_000_000 + started.elapsed().as_secs() as i64)
                },
                wire: Mutex::new(None),
            })
        }

        fn loads(&self) -> u64 {
            self.loads.load(Ordering::Relaxed)
        }

        fn asked(&self) -> u64 {
            self.asked.load(Ordering::Relaxed)
        }

        fn say(&self, state: ConnectionState) {
            let wire = lock(&self.wire);
            let wire = wire.as_ref().expect("connected");
            wire.send(Event::Connection { state }).expect("heard");
        }

        fn accounts(self: &Arc<Self>, root: &Path) -> Accounts {
            let messenger = self.clone();
            let server = self.clone();
            let page = Arc::new(move |dir: PathBuf, start| -> Paging {
                if let Start::Load(_) = start {
                    server.loads.fetch_add(1, Ordering::Relaxed);
                }
                Box::pin(async move {
                    match start {
                        Start::Kept(now) => Base::kept(&dir, now),
                        Start::Load(now) => made_up_page(&dir, now).map(Some),
                    }
                })
            });
            Accounts {
                clock: self.clock.clone(),
                opener: Opener {
                    page,
                    connect: Arc::new(move |dir, _, _| {
                        messenger.asked.fetch_add(1, Ordering::Relaxed);
                        let answer = {
                            let mut answers = lock(&messenger.answers);
                            if answers.len() > 1 {
                                answers.remove(0)
                            } else {
                                answers[0].clone()
                            }
                        };
                        let messenger = messenger.clone();
                        Box::pin(async move {
                            answer?;
                            let (wire, events) = mpsc::unbounded_channel();
                            *lock(&messenger.wire) = Some(wire);
                            let mut kept = Kept::open(&dir, "9")?;
                            kept.overview = overview("Ann", &[(3, "Team")]);
                            Ok((Source::Kept(Box::new(kept)), events))
                        })
                    }),
                },
                ..Accounts::new(root, ReceiptPolicy::None)
            }
        }
    }

    fn offline() -> Result<(), Error> {
        Err(Error::Http("no network".into()))
    }

    fn turned_down() -> Result<(), Error> {
        Err(Error::LoggedOut("the login page".into()))
    }

    /// The events up to `state`, which has to come.
    async fn until(accounts: &Accounts, state: core::Connection) -> Vec<core::LiveEvent> {
        let mut seen = Vec::new();
        for _ in 0..50 {
            seen.extend(accounts.updates("a", false).await.expect("updates"));
            if seen.contains(&core::LiveEvent::Connection { state }) {
                return seen;
            }
        }
        panic!("never {state:?}");
    }

    async fn texts(accounts: &Accounts) -> Vec<String> {
        let messages = accounts.messages("a", "a:e:7", None).await;
        let messages = messages.expect("kept history");
        messages.into_iter().map(|m| m.text).collect()
    }

    #[tokio::test(start_paused = true)]
    async fn an_offline_start_shows_what_is_kept_and_keeps_trying() {
        let root = saved_account("a");
        let messenger = Messenger::new(&[offline()]);
        let accounts = messenger.accounts(&root);
        let restored = accounts.restore().await.expect("restores");
        assert_eq!(restored.len(), 1);
        assert_eq!(restored[0].title, "Ann");
        assert_eq!(restored[0].chats[0].title, "Bob");
        let first = accounts.updates("a", true).await.expect("updates");
        assert!(matches!(
            first[0],
            core::LiveEvent::Connection { state } if state != core::Connection::Ready
        ));
        until(&accounts, core::Connection::WaitingForNetwork).await;
        assert_eq!(texts(&accounts).await, ["kept"]);
        let previews = accounts.chat_previews("a").await.expect("previews");
        assert_eq!(previews[0].text, "kept");
        let sent = accounts.send_message("a", "a:e:7", "hi", None).await;
        assert_eq!(sent, Err("Messenger is not connected yet.".to_owned()));
        tokio::time::sleep(Duration::from_secs(3600)).await;
        // Every five minutes at the rarest, and never in a rush.
        let asked = messenger.asked();
        assert!((12..=20).contains(&asked), "asked {asked} times in an hour");
        accounts.close().await;
        std::fs::remove_dir_all(root).expect("cleans up");
    }

    #[tokio::test(start_paused = true)]
    async fn a_chat_says_whether_its_earlier_messages_can_be_restored() {
        let root = saved_account("a");
        let messenger = Messenger::new(&[offline()]);
        let accounts = messenger.accounts(&root);
        accounts.restore().await.expect("restores");
        let state = |chat: &'static str| accounts.backup("a", chat);
        assert_eq!(state("a:e:7").await, Ok(core::BackupState::Missing));
        assert_eq!(state("a:m:3").await, Ok(core::BackupState::Off));
        // Nothing can be asked before Messenger is reached.
        let said = Err("Messenger is not connected yet.".to_owned());
        assert_eq!(accounts.backup_check("a").await.map(|_| ()), said);
        let pin = Some("123456".to_owned());
        let method = core::BackupMethod::Pin;
        assert_eq!(accounts.backup_restore("a", method, pin).await, said);

        // Not restored: the chat begins where this device's messages do.
        assert_eq!(texts(&accounts).await, ["kept"]);
        let older = || accounts.messages("a", "a:e:7", Some("m1"));
        assert_eq!(older().await, Ok(Vec::new()));
        crate::backup::made_up_device(&root.join("a"));
        assert_eq!(state("a:e:7").await, Ok(core::BackupState::Ready));
        // Offline there may be more, which is no beginning of the chat.
        let said = "Older messages show once Messenger is connected.";
        assert_eq!(older().await, Err(said.to_owned()));
        // The keys go with the account.
        accounts.logout("a").await.expect("removes");
        assert!(!root.join("a").exists());
        std::fs::remove_dir_all(root).expect("cleans up");
    }

    #[tokio::test]
    async fn an_account_is_in_use_only_while_the_app_is_on_screen() {
        let root = saved_account("a");
        let accounts = Accounts::new(&root, ReceiptPolicy::All);
        let source = Source::Kept(Box::new(Kept::open(&root.join("a"), "9").expect("opens")));
        let pacer = Arc::new(Pacer::open(&root.join("a"), pace::wall_clock()));
        let live = Arc::new(Live::new(
            "a",
            source,
            core::Connection::Ready,
            pacer,
            accounts.hidden.clone(),
            &root.join("a"),
        ));
        accounts
            .open
            .lock()
            .await
            .insert("a".to_owned(), live.clone());
        assert!(!live.used_now(), "until the page says so");
        accounts.set_in_use("a", true).await.expect("kept");
        assert!(live.used_now());
        // The app left the screen, and its page did not hear of it.
        accounts.set_hidden(true);
        assert!(!live.used_now());
        accounts.set_hidden(false);
        assert!(live.used_now());
        accounts.set_in_use("a", false).await.expect("kept");
        assert!(!live.used_now());
        std::fs::remove_dir_all(root).expect("cleans up");
    }

    #[tokio::test]
    async fn removing_an_account_stops_its_work_first() {
        let kept = saved_account("a");
        let source = Source::Kept(Box::new(Kept::open(&kept.join("a"), "9").expect("opens")));
        let pacer = Arc::new(Pacer::open(&kept.join("a"), pace::wall_clock()));
        let live = Arc::new(Live::new(
            "a",
            source,
            core::Connection::Ready,
            pacer,
            Arc::default(),
            &kept.join("a"),
        ));
        let stopped = Arc::new(AtomicU64::new(0));
        let work = tokio::spawn({
            let (live, stopped) = (live.clone(), stopped.clone());
            async move {
                let guard = crate::kept::Undo::new(move || {
                    stopped.fetch_add(1, Ordering::Relaxed);
                });
                let done = live.until_removed(std::future::pending::<Result<(), String>>());
                let done = done.await;
                drop(guard);
                done
            }
        });
        tokio::task::yield_now().await;
        live.end_work().await;
        assert!(work.await.expect("ends").is_err());
        assert_eq!(stopped.load(Ordering::Relaxed), 1);
        let late = live.until_removed(async { Ok(()) }).await;
        assert!(late.is_err(), "nothing starts after");
        std::fs::remove_dir_all(kept).expect("cleans up");
    }

    #[tokio::test]
    async fn a_read_that_waits_for_the_connection_goes_by_ghost_mode() {
        let root = saved_account("a");
        let accounts = Messenger::new(&[offline()]).accounts(&root);
        accounts.restore().await.expect("restores");
        let read = ["m1".to_owned()];
        let turned_on = async {
            tokio::time::sleep(Duration::from_millis(200)).await;
            accounts
                .ghosts
                .set("a", Arc::new(|chat: &str| chat == "a:m:3"));
        };
        let both = async { tokio::join!(accounts.mark_read("a", "a:m:3", &read), turned_on) };
        // Not waiting any more, let alone sent once connected.
        let both = tokio::time::timeout(Duration::from_secs(5), both).await;
        assert_eq!(both.expect("over at once").0, Ok(()));
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test(start_paused = true)]
    async fn the_account_connects_once_the_network_is_back_and_after_a_drop() {
        let root = saved_account("a");
        let messenger = Messenger::new(&[offline(), offline(), Ok(())]);
        let accounts = messenger.accounts(&root);
        accounts.restore().await.expect("restores");
        let seen = until(&accounts, core::Connection::Ready).await;
        assert_eq!(messenger.asked(), 3);
        assert!(seen.iter().any(|event| matches!(
            event,
            core::LiveEvent::Preview { preview } if preview.title == "Team"
        )));
        assert_eq!(
            accounts.load_account("a").await.expect("loads").chats.len(),
            2
        );
        messenger.say(ConnectionState::Disconnected {
            reason: "closed".into(),
        });
        until(&accounts, core::Connection::WaitingForNetwork).await;
        until(&accounts, core::Connection::Ready).await;
        assert_eq!(messenger.asked(), 4);
        assert_eq!(messenger.loads(), 1, "the page stays");
        // It stays over a restart of the app, too, for a day.
        accounts.close().await;
        let accounts = messenger.accounts(&root);
        accounts.restore().await.expect("restores");
        until(&accounts, core::Connection::Ready).await;
        assert_eq!(messenger.loads(), 1);
        tokio::time::sleep(pace::PAGE_LASTS).await;
        messenger.say(ConnectionState::Disconnected {
            reason: "closed".into(),
        });
        until(&accounts, core::Connection::WaitingForNetwork).await;
        until(&accounts, core::Connection::Ready).await;
        assert_eq!(messenger.loads(), 2);
        accounts.close().await;
        std::fs::remove_dir_all(root).expect("cleans up");
    }

    #[tokio::test(start_paused = true)]
    async fn a_changed_network_is_tried_at_once() {
        let root = saved_account("a");
        let messenger = Messenger::new(&[offline()]);
        let accounts = messenger.accounts(&root);
        accounts.restore().await.expect("restores");
        until(&accounts, core::Connection::WaitingForNetwork).await;
        // A few failures in: the next try is a while off.
        tokio::time::sleep(Duration::from_secs(100)).await;
        let before = messenger.asked();
        accounts.network_changed("a").await.expect("told");
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert_eq!(messenger.asked(), before + 1);
        accounts.close().await;
        std::fs::remove_dir_all(root).expect("cleans up");
    }

    #[tokio::test(start_paused = true)]
    async fn a_page_that_stopped_working_is_loaded_once_an_hour_at_most() {
        let refused = || Error::Status {
            what: "the gateway",
            status: 500,
        };
        let root = saved_account("a");
        let messenger = Messenger::new(&[Err(refused())]);
        let accounts = messenger.accounts(&root);
        accounts.restore().await.expect("restores");
        tokio::time::sleep(pace::PAGE_LASTS).await;
        let loads = messenger.loads();
        assert!((12..=24).contains(&loads), "{loads} in a day");
        accounts.close().await;
        // Restarts load nothing more, and "try again" does so at once.
        for _ in 0..5 {
            let accounts = messenger.accounts(&root);
            accounts.restore().await.expect("restores");
            tokio::time::sleep(Duration::from_secs(30)).await;
            accounts.close().await;
        }
        assert!(messenger.loads() <= loads + 1);
        let accounts = messenger.accounts(&root);
        accounts.restore().await.expect("restores");
        until(&accounts, core::Connection::WaitingForNetwork).await;
        forget_page(&root.join("a"));
        accounts.close().await;
        let accounts = messenger.accounts(&root);
        accounts.restore().await.expect("restores");
        until(&accounts, core::Connection::WaitingForNetwork).await;
        let before = messenger.loads();
        accounts.try_again("a").await.expect("tries");
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert_eq!(messenger.loads(), before + 1);
        accounts.close().await;
        std::fs::remove_dir_all(root).expect("cleans up");
    }

    #[tokio::test(start_paused = true)]
    async fn a_check_pauses_the_account_and_a_text_waits_through_it() {
        let page = "https://www.facebook.com/checkpoint/1/";
        let root = saved_account("a");
        let check = || Err(Error::Checkpoint(page.into()));
        let messenger = Messenger::new(&[check(), check(), check()]);
        let accounts = messenger.accounts(&root);
        accounts.restore().await.expect("restores");
        until(&accounts, core::Connection::ActionRequired).await;
        let told = accounts.updates("a", true).await.expect("updates");
        assert!(told.iter().any(|event| matches!(
            event,
            core::LiveEvent::Trouble { page: Some(at), .. } if at == page
        )));
        // A text sent now waits, shown, for as long as it takes.
        let sent = accounts.send_message("a", "a:e:7", "later", None).await;
        assert_eq!(sent.expect("waits").sending, Some(core::Sending::Pending));
        let hour = || tokio::time::sleep(Duration::from_secs(3600));
        hour().await;
        assert_eq!(texts(&accounts).await, ["kept", "later"]);
        // 5, 10, 20 and 40 minutes: each a page load, whatever the network
        // does meanwhile.
        accounts.network_changed("a").await.expect("told");
        assert_eq!(messenger.loads(), 4);
        assert!(!root.join("a").join(LOGGED_OUT).exists());
        accounts.close().await;

        // The next start says so at once, and asks nobody.
        let accounts = messenger.accounts(&root);
        accounts.restore().await.expect("restores");
        until(&accounts, core::Connection::ActionRequired).await;
        assert_eq!(messenger.loads(), 4);
        // The person did it: the app looks, and goes on.
        *lock(&messenger.answers) = vec![Ok(())];
        accounts.try_again("a").await.expect("looks");
        until(&accounts, core::Connection::Ready).await;
        assert_eq!(messenger.loads(), 5);
        let first = accounts.updates("a", true).await.expect("updates");
        assert!(!first
            .iter()
            .any(|event| matches!(event, core::LiveEvent::Trouble { .. })));
        accounts.close().await;
        std::fs::remove_dir_all(root).expect("cleans up");
    }

    #[tokio::test(start_paused = true)]
    async fn a_login_facebook_turned_down_is_shown_and_never_tried_again() {
        let root = saved_account("a");
        let messenger = Messenger::new(&[turned_down()]);
        let accounts = messenger.accounts(&root);
        assert_eq!(accounts.restore().await.expect("restores").len(), 1);
        until(&accounts, core::Connection::LoggedOut).await;
        tokio::time::sleep(Duration::from_secs(3600)).await;
        // Once more, with a new page, to make sure; then never.
        assert_eq!((messenger.asked(), messenger.loads()), (2, 2));
        accounts.close().await;
        // Nor by the next start of the app.
        let accounts = messenger.accounts(&root);
        assert_eq!(accounts.restore().await.expect("restores").len(), 1);
        let first = accounts.updates("a", true).await.expect("updates");
        let state = core::Connection::LoggedOut;
        assert_eq!(first, [core::LiveEvent::Connection { state }]);
        assert_eq!(texts(&accounts).await, ["kept"]);
        let sent = accounts.send_message("a", "a:e:7", "hi", None).await;
        assert!(sent
            .expect_err("not sent")
            .contains("logged this account out"));
        tokio::time::sleep(Duration::from_secs(3600)).await;
        assert_eq!((messenger.asked(), messenger.loads()), (2, 2));
        // Removing it leaves nothing behind.
        accounts.logout("a").await.expect("removes");
        assert!(!root.join("a").exists());
        std::fs::remove_dir_all(root).expect("cleans up");
    }

    /// A message in the encrypted dialog with Bob (7) from Bob, or from Ann
    /// (`outgoing`).
    fn encrypted(id: &str, timestamp_ms: i64, text: &str, outgoing: bool) -> Message {
        Message {
            id: id.into(),
            chat_id: ChatId::encrypted_dialog("7"),
            sender_id: if outgoing { "9" } else { "7" }.into(),
            outgoing,
            timestamp_ms,
            text: text.into(),
            media: Vec::new(),
            reply_to: None,
            reactions: Vec::new(),
            edited: false,
            deleted: false,
            service: false,
            unreadable: false,
            shared: false,
            location: None,
            contacts: Vec::new(),
        }
    }

    #[tokio::test(start_paused = true)]
    async fn what_this_account_unsent_is_gone_and_what_bob_unsent_stays() {
        let root = saved_account("a");
        {
            let mut history = crate::e2ee::history::History::open(&root.join("a")).expect("opens");
            for mut message in [
                encrypted("m2", 6_000, "Bob took this back", false),
                encrypted("m3", 7_000, "I took this back", true),
            ] {
                message.deleted = true;
                history.insert(message);
            }
        }
        let messenger = Messenger::new(&[offline()]);
        let accounts = messenger.accounts(&root);
        accounts.restore().await.expect("restores");
        assert_eq!(texts(&accounts).await, ["kept", "Bob took this back"]);
        let previews = accounts.chat_previews("a").await.expect("previews");
        let row = previews.iter().find(|row| row.id == "a:e:7");
        assert_ne!(row.expect("the dialog").text, "I took this back");
        accounts.close().await;
        std::fs::remove_dir_all(root).expect("cleans up");
    }

    #[tokio::test]
    async fn a_message_that_comes_live_is_news() {
        use crm_chat_network::Network;
        let root = saved_account("a");
        let messenger = Messenger::new(&[Ok(())]);
        let accounts = messenger.accounts(&root);
        accounts.restore().await.expect("restores");
        until(&accounts, core::Connection::Ready).await;
        let seen = accounts.news(0, Duration::ZERO).await.expect("told");
        let message = encrypted("m9", 9_000, "hello", false);
        lock(&messenger.wire)
            .as_ref()
            .expect("connected")
            .send(Event::Message { message })
            .expect("heard");
        let now = accounts.news(seen, Duration::from_secs(5)).await;
        assert!(now > Some(seen));
        accounts.close().await;
    }

    #[tokio::test(start_paused = true)]
    async fn unread_encrypted_messages_are_counted_and_notified() {
        let root = saved_account("a");
        {
            let mut history = crate::e2ee::history::History::open(&root.join("a")).expect("opens");
            // Ann answered what Bob wrote ("kept"); he wrote twice since.
            history.insert(encrypted("m2", 6_000, "answer", true));
            history.insert(encrypted("m3", 7_000, "first", false));
            history.insert(encrypted("m4", 8_000, "second", false));
        }
        let messenger = Messenger::new(&[offline()]);
        let accounts = messenger.accounts(&root);
        accounts.restore().await.expect("restores");
        let previews = accounts.chat_previews("a").await.expect("previews");
        let row = previews
            .iter()
            .find(|row| row.id == "a:e:7")
            .expect("the dialog");
        assert_eq!((row.unread, row.text.as_str()), (2, "second"));
        let groups = crm_chat_network::Network::notices(&accounts, "a")
            .await
            .expect("notices");
        assert_eq!(groups.len(), 1, "one notification, for the dialog");
        assert_eq!(
            (groups[0].account.as_str(), groups[0].chat_id.as_str()),
            ("a", "a:e:7")
        );
        assert_eq!(groups[0].title, "Bob");
        assert!(!groups[0].is_group);
        let texts: Vec<&str> = groups[0].notices.iter().map(|n| n.text.as_str()).collect();
        assert_eq!(texts, ["first", "second"], "both, oldest first");
        assert!(groups[0].notices.iter().all(|n| n.sender == "Bob"));
        accounts.close().await;
        std::fs::remove_dir_all(root).expect("cleans up");
    }

    #[tokio::test(start_paused = true)]
    async fn a_login_ended_while_connected_is_not_tried_again() {
        let root = saved_account("a");
        let messenger = Messenger::new(&[Ok(())]);
        let accounts = messenger.accounts(&root);
        accounts.restore().await.expect("restores");
        until(&accounts, core::Connection::Ready).await;
        let refused = || ConnectionState::LoggedOut {
            reason: "refused".into(),
        };
        // It may be the page's tokens only: one full reload.
        messenger.say(refused());
        until(&accounts, core::Connection::Ready).await;
        assert_eq!((messenger.asked(), messenger.loads()), (2, 2));
        messenger.say(refused());
        until(&accounts, core::Connection::LoggedOut).await;
        tokio::time::sleep(Duration::from_secs(3600)).await;
        assert_eq!((messenger.asked(), messenger.loads()), (2, 2));
        assert!(root.join("a").join(LOGGED_OUT).is_file());
        accounts.close().await;
        std::fs::remove_dir_all(root).expect("cleans up");
    }
}
