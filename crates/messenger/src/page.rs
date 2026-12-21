//! Messenger accounts as the app's page sees them: the commands of
//! `desktop/src/messenger.rs`, answering with `crm_chat_core`'s page model
//! (the contract is in `desktop/src/networks.rs`).
//!
//! Each account lives in `<root>/<account id>/`: `session.json` from the
//! login (cookies of Messenger's own login page, kept by the shell's login
//! window), and what `Client` keeps beside it.

use std::collections::HashMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use base64::Engine;
use crm_chat_core as core;
use crm_chat_network::renewal;
use tokio::sync::{mpsc, watch, Notify};
use tokio::time::Instant;

/// How long a read made before the connection stands waits for it.
const READ_WAITS: Duration = Duration::from_secs(60);

use crate::backup::{self, Backup, Secret, Standing};
use crate::diag::diag;
use crate::kept::Kept;
use crate::store::write_private;
use crate::{
    BrowserIdentity, Chat, ChatId, ChatKind, Client, ClientOptions, ConnectionState, CookieJar,
    Error, Event, HistoryCursor, HistoryPage, Media, MediaKind, Message, ReceiptPolicy, Session,
    Transport, Upload,
};

const POLL_WAIT: Duration = Duration::from_secs(25);
/// How long a dropped connection waits before it is opened again: doubled
/// each time, up to the last, until one has held for `STABLE`.
const RETRY_FIRST: Duration = Duration::from_secs(5);
const RETRY_LAST: Duration = Duration::from_secs(300);
/// The longest a connection may take to open before it is tried again.
const OPEN_LIMIT: Duration = Duration::from_secs(60);
const STABLE: Duration = Duration::from_secs(60);
const HISTORY_LIMIT: usize = 40;
const OLDER_PAGE: usize = 100;
const MAX_FILE_BYTES: usize = 64 * 1024 * 1024;
const MAX_UPLOAD_BYTES: u64 = 100 * 1024 * 1024;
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
/// How an account in a directory is connected: `connect`, or a test's own.
type Opener = Arc<dyn Fn(PathBuf, ClientOptions) -> Opening + Send + Sync>;

fn connect(dir: PathBuf, options: ClientOptions) -> Opening {
    Box::pin(async move {
        let (client, events) = Client::open(&dir, options).await?;
        Ok((Source::Client(Arc::new(client)), events))
    })
}

/// One account: where its chats come from, and what the page has not fetched
/// yet.
struct Live {
    id: String,
    /// Replaced by each new connection.
    source: RwLock<Arc<Source>>,
    events: Mutex<Vec<core::LiveEvent>>,
    notify: Notify,
    connection: Mutex<core::Connection>,
    /// Why the last connect failed, for the person; empty once one stands.
    trouble: Mutex<String>,
    pump: Mutex<Option<tokio::task::JoinHandle<()>>>,
    /// The media the page has seen, by file id (its index here).
    files: Mutex<Vec<(String, Media)>>,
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
    outbox: Mutex<Vec<(ChatId, core::Message)>>,
    /// Told when the device's network changed: a connection waiting to
    /// be tried again is tried now.
    retry_now: Arc<Notify>,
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

/// How long a text sent while the connection was down waits for it.
const OUTBOX_WAITS: Duration = Duration::from_secs(600);

/// Holds a text sent while the connection is down: it shows as sending at
/// the end of its chat's newest page, goes once the connection stands
/// again, and is then replaced by what was sent (`Sent`), or marked failed.
fn queue(live: Arc<Live>, chat: ChatId, text: &str, reply_to: Option<&str>) -> core::Message {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let old_id = format!(
        "outbox-{}",
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    );
    let date = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |now| i32::try_from(now.as_secs()).unwrap_or(i32::MAX));
    let waiting = core::Message {
        id: old_id.clone(),
        text: text.to_owned(),
        outgoing: true,
        date,
        sending: Some(core::Sending::Pending),
        ..core::Message::default()
    };
    lock(&live.outbox).push((chat.clone(), waiting.clone()));
    let (text, reply_to) = (text.to_owned(), reply_to.map(str::to_owned));
    tokio::spawn(async move {
        let chat_id = namespaced(&live.id, &chat);
        let started = tokio::time::Instant::now();
        let outcome = loop {
            if *live.ended.borrow() {
                return;
            }
            let ready = *lock(&live.connection) == core::Connection::Ready;
            if let (true, Ok(client)) = (ready, live.client()) {
                match client.send_text(&chat, &text, reply_to.as_deref()).await {
                    Ok(sent) => break live.message(&sent),
                    Err(Error::Http(_)) if *lock(&live.connection) != core::Connection::Ready => {}
                    Err(error) => break Err(error.to_string()),
                }
            }
            if started.elapsed() >= OUTBOX_WAITS {
                break Err("the connection did not come back".to_owned());
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        };
        let waiting = {
            let mut outbox = lock(&live.outbox);
            let at = outbox.iter().position(|(_, message)| message.id == old_id);
            at.map(|at| outbox.remove(at).1)
        };
        let event = match outcome {
            Ok(message) => core::LiveEvent::Sent {
                chat_id,
                old_id,
                message,
            },
            Err(error) => core::LiveEvent::SendFailed {
                chat_id,
                old_id,
                message: core::Message {
                    sending: Some(core::Sending::Failed { error, retry: true }),
                    ..waiting.unwrap_or_default()
                },
            },
        };
        live.push([event]);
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
fn preview(account: &str, chat: &Chat, read_outbox: i64) -> core::ChatPreview {
    core::ChatPreview {
        id: namespaced(account, &chat.id),
        text: chat.snippet.clone(),
        date: seconds(chat.last_activity_ms),
        unread: i32::try_from(chat.unread.max(0)).unwrap_or(i32::MAX),
        receipt: receipt(chat, read_outbox),
        draft: String::new(),
        photo: None,
        mini: None,
        title: chat.title.clone(),
        kind: kind(chat.kind),
        pinned: false,
        archived: false,
        order: chat.last_activity_ms.max(0).to_string(),
        muted: chat.muted,
        folders: Vec::new(),
        marked_unread: false,
        read_outbox: core::ReadMark::until(read_outbox),
        auto_delete: 0,
        can_delete_for_all: false,
        forum: false,
        thread: None,
        scheduled: false,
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
        added: renewal::added(dir),
    }
}

impl Live {
    fn new(id: &str, source: Source, connection: core::Connection) -> Self {
        Self {
            id: id.to_owned(),
            source: RwLock::new(Arc::new(source)),
            events: Mutex::new(Vec::new()),
            notify: Notify::new(),
            connection: Mutex::new(connection),
            trouble: Mutex::new(String::new()),
            pump: Mutex::new(None),
            files: Mutex::new(Vec::new()),
            reactions: Mutex::new(HashMap::new()),
            read: Mutex::new(HashMap::new()),
            times: Mutex::new(HashMap::new()),
            work: tokio::sync::RwLock::new(()),
            ended: watch::Sender::new(false),
            outbox: Mutex::new(Vec::new()),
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
        if *lock(&self.connection) == core::Connection::LoggedOut {
            return Err("Facebook logged this account out. Log in again under Accounts.".into());
        }
        match &*self.source() {
            Source::Client(client) => Ok(client.clone()),
            Source::Kept(_) => Err("Messenger is not connected yet.".into()),
        }
    }

    /// A new connection stands: its chats replace what was shown.
    fn connected(&self, source: Source) {
        *self
            .source
            .write()
            .unwrap_or_else(|poison| poison.into_inner()) = Arc::new(source);
        self.trouble(String::new());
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
        let mut queue = lock(&self.events);
        let before = queue.len();
        queue.extend(events);
        if queue.len() > before {
            drop(queue);
            self.notify.notify_one();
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

    /// A message as the page draws it. Messenger sends a caption as its
    /// own text; a second file of a message is not shown yet.
    fn message(&self, message: &Message) -> Result<core::Message, String> {
        lock(&self.reactions).insert(message.id.clone(), message.reactions.clone());
        lock(&self.times).insert(message.id.clone(), message.timestamp_ms);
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
        let source = self.source();
        let me = source.user_id();
        let name = |user: &str| source.person_name(user).unwrap_or_default();
        Ok(core::Message {
            id: message.id.clone(),
            text: message.text.clone(),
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
                text: reply.text.clone().unwrap_or_default(),
            }),
            edited: message.edited,
            reactions: reactions(me, &message.reactions),
            deleted: message.deleted,
            ..core::Message::default()
        })
    }

    fn connection(&self, state: core::Connection) {
        *lock(&self.connection) = state;
        self.push([core::LiveEvent::Connection { state }]);
    }

    /// Tells the person why the chats are not here, or that they are.
    fn trouble(&self, text: String) {
        let before = std::mem::replace(&mut *lock(&self.trouble), text.clone());
        if before != text {
            self.push([core::LiveEvent::Trouble { text }]);
        }
    }

    /// The chat list as it stands.
    fn previews(&self) -> Vec<core::ChatPreview> {
        let read = lock(&self.read).clone();
        self.source()
            .chats()
            .iter()
            .map(|chat| preview(&self.id, chat, read.get(&chat.id.0).copied().unwrap_or(0)))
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
            preview: preview(&self.id, &chat, read),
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
            } => vec![core::LiveEvent::Deleted {
                chat_id: namespaced(id, &chat_id),
                // This client keeps what it received, marked deleted.
                kept: vec![message_id.clone()],
                message_ids: vec![message_id],
            }],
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
            Event::Chat { chat } => {
                // As the list has it: with what this device keeps of it.
                if let Some(row) = self.preview_of(&chat.id) {
                    return vec![row];
                }
                let read = lock(&self.read).get(&chat.id.0).copied().unwrap_or(0);
                vec![core::LiveEvent::Preview {
                    preview: preview(id, &chat, read),
                }]
            }
        }
    }
}

/// Connects the account when it is not (`events` is none), passes the
/// client's events on, and connects again when that connection drops. Ends
/// when Facebook has logged the account out, or with `live`.
async fn keep_open(
    live: std::sync::Weak<Live>,
    dir: PathBuf,
    options: ClientOptions,
    open: Opener,
    mut events: Option<mpsc::UnboundedReceiver<Event>>,
) {
    let mut wait = RETRY_FIRST;
    loop {
        let mut coming = match events.take() {
            Some(events) => events,
            None => {
                let Some(live) = live.upgrade() else {
                    return;
                };
                live.connection(core::Connection::Connecting);
                // Both sockets go, and what the old client holds is written
                // before the new one reads it.
                let _ = live.source().close();
                // A connection that never answers is tried again, as one that
                // fails is.
                let opened = tokio::time::timeout(OPEN_LIMIT, open(dir.clone(), options.clone()))
                    .await
                    .unwrap_or_else(|_| {
                        Err(Error::Http(format!(
                            "no connection after {} s",
                            OPEN_LIMIT.as_secs()
                        )))
                    });
                match opened {
                    Ok((source, events)) => {
                        live.connected(source);
                        push_on_connect(&dir, &live.source());
                        events
                    }
                    Err(error @ (Error::LoggedOut(_) | Error::Session(_))) => {
                        diag!("not connected, and not tried again: {}", error.reason());
                        live.trouble(String::new());
                        // Facebook turned the login down: later starts do
                        // not try it again either.
                        if matches!(error, Error::LoggedOut(_)) {
                            if let Err(error) = write_private(&dir.join(LOGGED_OUT), b"") {
                                diag!("could not keep that it is logged out: {}", error.reason());
                            }
                        }
                        live.connection(core::Connection::LoggedOut);
                        return;
                    }
                    Err(error) => {
                        diag!(
                            "not connected, next try in {} s: {}",
                            wait.as_secs(),
                            error.reason()
                        );
                        live.trouble(format!("{} The app keeps trying.", error.for_person()));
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
        while let Some(event) = coming.recv().await {
            let Some(live) = live.upgrade() else {
                return;
            };
            let state = match &event {
                Event::Connection { state } => Some(state.clone()),
                _ => None,
            };
            let page = live.apply(event);
            live.push(page);
            match state {
                Some(ConnectionState::LoggedOut { reason }) => {
                    diag!("the login ended: {}", Error::LoggedOut(reason).reason());
                    let _ = live.source().close();
                    return;
                }
                Some(ConnectionState::Disconnected { reason }) => {
                    diag!("the connection dropped: {}", Error::Http(reason).reason());
                    break;
                }
                _ => {}
            }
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
            opener: Arc::new(connect),
            adopting: tokio::sync::Mutex::new(()),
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
        let (source, events) = (self.opener)(self.dir(id), self.options()).await?;
        push_on_connect(&self.dir(id), &source);
        let live = Arc::new(Live::new(id, source, core::Connection::Ready));
        self.run(&live, Some(events));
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
        let text = |error: Error| error.to_string();
        let session = Session::load(&dir).map_err(text)?.ok_or("no saved login")?;
        let kept = Source::Kept(Box::new(Kept::open(&dir, &session.user_id).map_err(text)?));
        let live = if dir.join(LOGGED_OUT).is_file() {
            Arc::new(Live::new(id, kept, core::Connection::LoggedOut))
        } else {
            let live = Arc::new(Live::new(id, kept, core::Connection::Connecting));
            self.run(&live, None);
            live
        };
        open.insert(id.to_owned(), live.clone());
        Ok(live)
    }

    fn run(&self, live: &Arc<Live>, events: Option<mpsc::UnboundedReceiver<Event>>) {
        *lock(&live.pump) = Some(tokio::spawn(keep_open(
            Arc::downgrade(live),
            self.dir(&live.id),
            self.options(),
            self.opener.clone(),
            events,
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
    async fn renew(
        &self,
        id: &str,
        session: &Session,
    ) -> Result<Result<Arc<Live>, Error>, String> {
        let dir = self.dir(id);
        let text = |error: std::io::Error| error.to_string();
        let live = self.open.lock().await.remove(id);
        if let Some(live) = live {
            live.end_work().await;
            let _ = live.stop().await;
        }
        let before = match renewal::Before::read(
            &dir,
            &[crate::session::FILE, LOGGED_OUT, crate::push::FILE],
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
        let cursor = match before {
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
        page.reverse();
        let mut page = page
            .iter()
            .map(|message| live.message(message))
            .collect::<Result<Vec<_>, _>>()?;
        if before.is_none() {
            page.extend(
                lock(&live.outbox)
                    .iter()
                    .filter(|(waiting, _)| *waiting == chat)
                    .map(|(_, message)| message.clone()),
            );
        }
        Ok(page)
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
            let text = lock(&live.trouble).clone();
            if !text.is_empty() {
                events.push(core::LiveEvent::Trouble { text });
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
        let dropped = || {
            matches!(&*live.source(), Source::Client(_))
                && matches!(
                    *lock(&live.connection),
                    core::Connection::WaitingForNetwork | core::Connection::Connecting
                )
        };
        if dropped() {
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

    /// Read receipts, in encrypted dialogs (the mailbox's are not sent),
    /// and the dialog's unread count here falls.
    pub async fn mark_read(
        &self,
        id: &str,
        chat_id: &str,
        message_ids: &[String],
    ) -> Result<(), String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        if chat.encrypted_user().is_none() {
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
            let bytes = live
                .client()?
                .download(&media)
                .await
                .map_err(|error| error.to_string())?;
            tokio::fs::create_dir_all(&dir)
                .await
                .map_err(|error| error.to_string())?;
            // Whole or not at all: what is at `path` is served as it is.
            let partial = dir.join(fresh_part_name());
            tokio::fs::write(&partial, bytes)
                .await
                .map_err(|error| error.to_string())?;
            tokio::fs::rename(&partial, &path)
                .await
                .map_err(|error| error.to_string())?;
        }
        Ok(path.to_string_lossy().into_owned())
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
        let path = part_path(&self.dir(id), &name)?;
        tokio::task::spawn_blocking(move || -> Result<(), String> {
            use std::io::Write;
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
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
            )
            .await
            .map_err(|error| error.to_string())?;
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
                core::LiveEvent::Trouble { text } => Some(text.clone()),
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
        let jar = CookieJar::import(&format!("c_user=9; xs={xs}"), ".facebook.com");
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
                })
                .collect(),
            names: HashMap::from([("7".to_owned(), "Bob".to_owned())]),
        }
    }

    /// Answers each connect in turn, the last one again and again, and
    /// counts them. A connect that succeeds finds one more group.
    struct Messenger {
        answers: Mutex<Vec<Result<(), Error>>>,
        asked: AtomicU64,
        /// Says what happens on the connection that stands.
        wire: Mutex<Option<mpsc::UnboundedSender<Event>>>,
    }

    impl Messenger {
        fn new(answers: &[Result<(), Error>]) -> Arc<Self> {
            Arc::new(Self {
                answers: Mutex::new(answers.to_vec()),
                asked: AtomicU64::new(0),
                wire: Mutex::new(None),
            })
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
            Accounts {
                opener: Arc::new(move |dir, _| {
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
    async fn removing_an_account_stops_its_work_first() {
        let kept = saved_account("a");
        let source = Source::Kept(Box::new(Kept::open(&kept.join("a"), "9").expect("opens")));
        let live = Arc::new(Live::new("a", source, core::Connection::Ready));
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
    async fn a_login_facebook_turned_down_is_shown_and_never_tried_again() {
        let root = saved_account("a");
        let messenger = Messenger::new(&[turned_down()]);
        let accounts = messenger.accounts(&root);
        assert_eq!(accounts.restore().await.expect("restores").len(), 1);
        until(&accounts, core::Connection::LoggedOut).await;
        tokio::time::sleep(Duration::from_secs(3600)).await;
        assert_eq!(messenger.asked(), 1);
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
        assert_eq!(messenger.asked(), 1);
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
        }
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
        messenger.say(ConnectionState::LoggedOut {
            reason: "refused".into(),
        });
        until(&accounts, core::Connection::LoggedOut).await;
        tokio::time::sleep(Duration::from_secs(3600)).await;
        assert_eq!(messenger.asked(), 1);
        accounts.close().await;
        std::fs::remove_dir_all(root).expect("cleans up");
    }
}
