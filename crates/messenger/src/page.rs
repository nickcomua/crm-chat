//! Messenger accounts as the app's page sees them: the commands of
//! `desktop/src/messenger.rs`, answering with `crm_chat_core`'s page model
//! (the contract is in `desktop/src/networks.rs`).
//!
//! Each account lives in `<root>/<account id>/`: `session.json` from the
//! login (cookies of Messenger's own login page, kept by the shell's login
//! window), and what `Client` keeps beside it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use base64::Engine;
use crm_chat_core as core;
use tokio::sync::{mpsc, Notify};

use crate::{
    BrowserIdentity, Chat, ChatId, ChatKind, Client, ClientOptions, ConnectionState, CookieJar,
    Error, Event, HistoryCursor, Media, MediaKind, Message, ReceiptPolicy, Session, Upload,
};

const POLL_WAIT: Duration = Duration::from_secs(25);
/// How long a dropped connection waits before it is opened again: doubled
/// each time, up to the last, until one has held for `STABLE`.
const RETRY_FIRST: Duration = Duration::from_secs(5);
const RETRY_LAST: Duration = Duration::from_secs(300);
const STABLE: Duration = Duration::from_secs(60);
const HISTORY_LIMIT: usize = 40;
const OLDER_PAGE: usize = 100;
const MAX_FILE_BYTES: usize = 64 * 1024 * 1024;
const MAX_UPLOAD_BYTES: u64 = 100 * 1024 * 1024;
const MAX_PIECE_BYTES: usize = 8 * 1024 * 1024;
const FILES: &str = "files";
const PARTS: &str = "crm-chat-parts";

/// Every Messenger account of this device.
pub struct Accounts {
    root: PathBuf,
    receipts: ReceiptPolicy,
    open: tokio::sync::Mutex<HashMap<String, Arc<Live>>>,
}

/// One open account: the client, and what the page has not fetched yet.
struct Live {
    id: String,
    /// Replaced when a dropped connection comes back.
    client: RwLock<Arc<Client>>,
    events: Mutex<Vec<core::LiveEvent>>,
    notify: Notify,
    connection: Mutex<core::Connection>,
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

/// A chat-list row.
fn preview(account: &str, chat: &Chat, read_outbox: i64) -> core::ChatPreview {
    core::ChatPreview {
        id: namespaced(account, &chat.id),
        text: chat.snippet.clone(),
        date: seconds(chat.last_activity_ms),
        unread: i32::try_from(chat.unread.max(0)).unwrap_or(i32::MAX),
        receipt: core::Receipt::None,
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
        read_outbox: read_outbox.to_string(),
        auto_delete: 0,
        can_delete_for_all: false,
        forum: false,
        thread: None,
        scheduled: false,
    }
}

fn account_of(id: &str, client: &Client) -> core::Account {
    core::Account {
        id: id.to_owned(),
        title: client.name().to_owned(),
        network: core::Network::Messenger,
        chats: client
            .chats()
            .into_iter()
            .map(|chat| core::Chat {
                id: namespaced(id, &chat.id),
                title: chat.title,
                kind: kind(chat.kind),
            })
            .collect(),
    }
}

impl Live {
    fn client(&self) -> Arc<Client> {
        self.client
            .read()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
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
        let client = self.client();
        let me = client.user_id();
        let name = |user: &str| client.person_name(user).unwrap_or_default();
        Ok(core::Message {
            id: message.id.clone(),
            text: message.text.clone(),
            outgoing: message.outgoing,
            date: seconds(message.timestamp_ms),
            media,
            sender: Some(core::Sender {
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

    /// The chat list as it stands.
    fn previews(&self) -> Vec<core::ChatPreview> {
        let read = lock(&self.read).clone();
        self.client()
            .chats()
            .iter()
            .map(|chat| preview(&self.id, chat, read.get(&chat.id.0).copied().unwrap_or(0)))
            .collect()
    }

    fn preview_of(&self, chat_id: &ChatId) -> Option<core::LiveEvent> {
        let chat = self
            .client()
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
                    ConnectionState::LoggedOut { .. } | ConnectionState::Disconnected { .. } => {
                        core::Connection::WaitingForNetwork
                    }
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
                    reactions: reactions(self.client().user_id(), &list),
                    comments: None,
                }]
            }
            Event::Read {
                chat_id,
                reader_id,
                up_to_ms,
            } => {
                if reader_id == self.client().user_id() {
                    return Vec::new();
                }
                {
                    let mut read = lock(&self.read);
                    let at = read.entry(chat_id.0.clone()).or_default();
                    *at = (*at).max(up_to_ms / 1000);
                }
                self.preview_of(&chat_id).into_iter().collect()
            }
            Event::Chat { chat } => {
                let read = lock(&self.read).get(&chat.id.0).copied().unwrap_or(0);
                vec![core::LiveEvent::Preview {
                    preview: preview(id, &chat, read),
                }]
            }
        }
    }
}

/// Passes the client's events on, and opens it again when its connection
/// drops. Ends when Messenger has logged the account out, or with `live`.
async fn keep_open(
    live: std::sync::Weak<Live>,
    dir: PathBuf,
    options: ClientOptions,
    mut events: mpsc::UnboundedReceiver<Event>,
) {
    let mut wait = RETRY_FIRST;
    loop {
        let opened = Instant::now();
        loop {
            let event = events.recv().await;
            let Some(live) = live.upgrade() else {
                return;
            };
            let Some(event) = event else {
                break;
            };
            let state = match &event {
                Event::Connection { state } => Some(state.clone()),
                _ => None,
            };
            let page = live.apply(event);
            live.push(page);
            match state {
                Some(ConnectionState::LoggedOut { .. }) => return,
                Some(ConnectionState::Disconnected { .. }) => break,
                _ => {}
            }
        }
        // A connection that keeps dropping right away is asked for ever
        // more rarely.
        if opened.elapsed() > STABLE {
            wait = RETRY_FIRST;
        }
        events = loop {
            tokio::time::sleep(wait).await;
            wait = (wait * 2).min(RETRY_LAST);
            let Some(live) = live.upgrade() else {
                return;
            };
            live.connection(core::Connection::Connecting);
            // Both sockets go, and what the old client holds is written
            // before the new one reads it.
            let _ = live.client().close();
            match Client::open(&dir, options.clone()).await {
                Ok((client, events)) => {
                    *live
                        .client
                        .write()
                        .unwrap_or_else(|poison| poison.into_inner()) = Arc::new(client);
                    live.connection(core::Connection::Ready);
                    let previews = live.previews();
                    live.push(
                        previews
                            .into_iter()
                            .map(|preview| core::LiveEvent::Preview { preview }),
                    );
                    break events;
                }
                Err(error) => {
                    tracing::warn!("messenger: reconnect: {error}");
                    live.connection(core::Connection::WaitingForNetwork);
                    if matches!(error, Error::LoggedOut(_) | Error::Session(_)) {
                        return;
                    }
                }
            }
        };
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
        }
    }

    fn options(&self) -> ClientOptions {
        ClientOptions {
            receipts: self.receipts.clone(),
        }
    }

    fn dir(&self, id: &str) -> PathBuf {
        self.root.join(id)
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

    /// Opens an account's client (syncing its mailbox and connecting its
    /// encrypted-chat device) and starts passing its events on.
    async fn start(&self, id: &str) -> Result<Arc<Live>, String> {
        valid_id(id)?;
        let mut open = self.open.lock().await;
        if let Some(live) = open.get(id) {
            return Ok(live.clone());
        }
        let dir = self.dir(id);
        let (client, events) = Client::open(&dir, self.options())
            .await
            .map_err(|error| error.to_string())?;
        let live = Arc::new(Live {
            id: id.to_owned(),
            client: RwLock::new(Arc::new(client)),
            events: Mutex::new(Vec::new()),
            notify: Notify::new(),
            connection: Mutex::new(core::Connection::Ready),
            pump: Mutex::new(None),
            files: Mutex::new(Vec::new()),
            reactions: Mutex::new(HashMap::new()),
            read: Mutex::new(HashMap::new()),
            times: Mutex::new(HashMap::new()),
        });
        *lock(&live.pump) = Some(tokio::spawn(keep_open(
            Arc::downgrade(&live),
            dir,
            self.options(),
            events,
        )));
        open.insert(id.to_owned(), live.clone());
        Ok(live)
    }

    /// The accounts this device keeps, connected: every directory under the
    /// root holding a saved login. One Messenger turns down (logged out
    /// elsewhere) stays on disk, for the person to remove.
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
            match self.start(&id).await {
                Ok(live) => accounts.push(account_of(&id, &live.client())),
                Err(error) => tracing::warn!("messenger: restore {id}: {error}"),
            }
        }
        Ok(accounts)
    }

    /// Takes the cookies of Messenger's own login page (the shell's login
    /// window) as account `id`'s login, and opens it. `None` while the page
    /// is not logged in yet (no `c_user` and `xs` cookies).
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
        let dir = self.dir(id);
        std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
        session.save(&dir).map_err(|error| error.to_string())?;
        let live = match self.start(id).await {
            Ok(live) => live,
            Err(error) => {
                let _ = self.forget(id).await;
                return Err(error);
            }
        };
        Ok(Some(core::AuthStep::Authorized {
            account: account_of(id, &live.client()),
        }))
    }

    /// Where a login stands: the account once it is open.
    pub async fn poll(&self, id: &str) -> Result<Option<core::AuthStep>, String> {
        valid_id(id)?;
        let live = self.open.lock().await.get(id).cloned();
        Ok(live.map(|live| core::AuthStep::Authorized {
            account: account_of(id, &live.client()),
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
            if let Err(error) = live.client().close() {
                tracing::warn!("messenger: close: {error}");
            }
            if let Some(pump) = lock(&live.pump).take() {
                pump.abort();
            }
        }
    }

    async fn forget(&self, id: &str) -> Result<(), String> {
        valid_id(id)?;
        if let Some(live) = self.open.lock().await.remove(id) {
            let _ = live.client().close();
            if let Some(pump) = lock(&live.pump).take() {
                pump.abort();
            }
        }
        match tokio::fs::remove_dir_all(self.dir(id)).await {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.to_string()),
        }
    }

    pub async fn load_account(&self, id: &str) -> Result<core::Account, String> {
        let live = self.live(id).await?;
        Ok(account_of(id, &live.client()))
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
        let mut page = live
            .client()
            .history(&chat, cursor.as_ref(), limit)
            .await
            .map_err(|error| error.to_string())?
            .messages;
        page.reverse();
        page.iter().map(|message| live.message(message)).collect()
    }

    /// The account's live events: waits up to 25 s for one, then returns
    /// everything queued. The page's first poll gets the connection state at
    /// once.
    pub async fn updates(&self, id: &str, first: bool) -> Result<Vec<core::LiveEvent>, String> {
        let live = self.live(id).await?;
        if first {
            let state = *lock(&live.connection);
            let mut events = vec![core::LiveEvent::Connection { state }];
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
        let sent = live
            .client()
            .send_text(&chat, text, reply_to)
            .await
            .map_err(|error| error.to_string())?;
        live.message(&sent)
    }

    /// Read receipts, in encrypted dialogs (the mailbox's are not sent).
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
        live.client()
            .mark_read(&chat, message_ids)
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
        live.client()
            .react(&chat, message_id, add.then_some(emoji))
            .await
            .map_err(|error| error.to_string())?;
        // Messenger does not echo this device's own reaction.
        let me = live.client().user_id().to_owned();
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
                .client()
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

    /// Sends a photo, video, voice message, audio or file, then its caption
    /// as a message of its own (Messenger has no captions).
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
            .client()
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
                },
                upload.reply_to.as_deref(),
            )
            .await
            .map_err(|error| error.to_string())?;
        let caption = upload.caption.trim();
        if !caption.is_empty() {
            let text = live
                .client()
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
}
