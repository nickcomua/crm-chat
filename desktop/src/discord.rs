//! Discord commands for the desktop and Android shells (`networks.rs`).
//!
//! Translates `crm_chat_discord` (personal user-account Gateway v9, REST v9,
//! and QR Remote Auth v2) into the `crm_chat_core` page contract shared across
//! networks:
//! - DMs are `ChatKind::Dialog`.
//! - Group DMs are `ChatKind::Group`.
//! - Discord servers are Forums (`ChatKind::Group` with `forum = true`), and
//!   their readable text channels and threads are `ForumTopic`s accessed via
//!   `<account>:<forum_id>~t<topic_num>`.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::future::Future;
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use crm_chat_core::{
    Account, Activity, AuthStep, Chat, ChatActivity, ChatKind, ChatPreview, Connection, ForumTopic,
    LiveEvent, Media, MediaKind, Message, MessageActions, Network, Presence, Reaction, Receipt,
    Reply, SendOptions, Sender, TopicInfo, TopicPage, Upload,
};
use crm_chat_discord::model::{self as dmodel, guess_mime};
use crm_chat_discord::snowflake;
use crm_chat_discord::{Client, PendingQrLogin, QrPollState, SessionStore, UploadMedia};
use sha2::{Digest, Sha256};
use tauri::Manager;
use tokio::sync::{Notify, RwLock};

use crate::networks::Handler;
use crate::{downloads, files, on_heap};

const UPDATES_TIMEOUT: Duration = Duration::from_secs(25);
const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_PIECE_BYTES: usize = 8 * 1024 * 1024;
const MAX_UPLOAD_BYTES: u64 = 64 * 1024 * 1024;
const MAX_QUEUED_EVENTS: usize = 2048;
const MAX_MESSAGE_META: usize = 4096;
const HISTORY_LIMIT: u8 = 50;
const TOPICS_PAGE_SIZE: usize = 100;
const PARTS_DIR: &str = "parts";
/// Downloaded copies, named by what they are (`file_copy_path`).
const FILES_DIR: &str = "files";
/// The earlier cache, named by the file number of one run: removed at start,
/// never served.
const OLD_CACHE_DIR: &str = "cache";
const DRAFTS_FILE: &str = "drafts.json";

/// Telegram's six standard topic icon colors so Discord topics render cleanly in
/// the shared forum-topic list.
const TOPIC_COLORS: &[i32] = &[
    0x6F_B9_F0, 0xFF_D6_7E, 0xCB_86_DB, 0x8E_EE_98, 0xFF_93_B2, 0xFB_6F_5F,
];

/// Managed Tauri state holding all live Discord accounts and in-progress QR logins.
pub(crate) struct DiscordState {
    accounts: RwLock<HashMap<String, Arc<AccountRuntime>>>,
    logins: RwLock<HashMap<String, PendingQrLogin>>,
}

impl DiscordState {
    pub(crate) fn new() -> Self {
        Self {
            accounts: RwLock::new(HashMap::new()),
            logins: RwLock::new(HashMap::new()),
        }
    }

    /// Ends every connection, a login under way included.
    async fn close(&self) {
        self.logins.write().await.clear();
        for (_, rt) in self.accounts.write().await.drain() {
            rt.shutdown();
        }
    }
}

struct FileEntry {
    url: String,
    filename: String,
    cached_path: Option<PathBuf>,
}

struct CachedMessageMeta {
    outgoing: bool,
    reactions: Vec<Reaction>,
}

struct AccountInner {
    connection: Connection,
    events: VecDeque<LiveEvent>,
    topic_to_num: HashMap<String, i32>,
    num_to_topic: HashMap<i32, String>,
    next_topic_num: i32,
    url_to_file_id: HashMap<String, i32>,
    files: HashMap<i32, FileEntry>,
    next_file_id: i32,
    drafts: BTreeMap<String, String>,
    last_messages: HashMap<String, Message>,
    message_meta: HashMap<String, CachedMessageMeta>,
    meta_order: VecDeque<String>,
    closed: bool,
}

impl AccountInner {
    fn new(drafts: BTreeMap<String, String>) -> Self {
        Self {
            connection: Connection::Ready,
            events: VecDeque::new(),
            topic_to_num: HashMap::new(),
            num_to_topic: HashMap::new(),
            next_topic_num: 1,
            url_to_file_id: HashMap::new(),
            files: HashMap::new(),
            next_file_id: 1,
            drafts,
            last_messages: HashMap::new(),
            message_meta: HashMap::new(),
            meta_order: VecDeque::new(),
            closed: false,
        }
    }

    fn topic_num(&mut self, topic_snowflake: &str) -> i32 {
        if let Some(&num) = self.topic_to_num.get(topic_snowflake) {
            return num;
        }
        let num = self.next_topic_num;
        self.next_topic_num = self.next_topic_num.saturating_add(1);
        self.topic_to_num.insert(topic_snowflake.to_owned(), num);
        self.num_to_topic.insert(num, topic_snowflake.to_owned());
        num
    }

    fn topic_snowflake(&self, num: i32) -> Option<String> {
        self.num_to_topic.get(&num).cloned()
    }

    fn register_file(&mut self, url: &str, filename: &str) -> i32 {
        if let Some(&existing) = self.url_to_file_id.get(url) {
            return existing;
        }
        let id = self.next_file_id;
        self.next_file_id = self.next_file_id.saturating_add(1);
        self.url_to_file_id.insert(url.to_owned(), id);
        self.files.insert(
            id,
            FileEntry {
                url: url.to_owned(),
                filename: filename.to_owned(),
                cached_path: None,
            },
        );
        id
    }

    fn push_event(&mut self, event: LiveEvent) {
        if self.events.len() >= MAX_QUEUED_EVENTS {
            self.events.pop_front();
        }
        self.events.push_back(event);
    }

    fn record_message_meta(&mut self, message_id: &str, outgoing: bool, reactions: Vec<Reaction>) {
        if !self.message_meta.contains_key(message_id) {
            if self.meta_order.len() >= MAX_MESSAGE_META {
                if let Some(oldest) = self.meta_order.pop_front() {
                    self.message_meta.remove(&oldest);
                }
            }
            self.meta_order.push_back(message_id.to_owned());
        }
        self.message_meta.insert(
            message_id.to_owned(),
            CachedMessageMeta {
                outgoing,
                reactions,
            },
        );
    }

    fn apply_reaction_delta(
        &mut self,
        message_id: &str,
        emoji: &str,
        custom_id: Option<&str>,
        is_self: bool,
        added: bool,
    ) -> Option<Vec<Reaction>> {
        let meta = self.message_meta.get_mut(message_id)?;
        let idx = meta.reactions.iter().position(|r| match custom_id {
            Some(cid) => r.custom.as_deref() == Some(cid),
            None => r.custom.is_none() && r.emoji == emoji,
        });
        if added {
            if let Some(i) = idx {
                meta.reactions[i].count = meta.reactions[i].count.saturating_add(1);
                if is_self {
                    meta.reactions[i].chosen = true;
                }
            } else {
                meta.reactions.push(Reaction {
                    emoji: if custom_id.is_some() {
                        String::new()
                    } else {
                        emoji.to_owned()
                    },
                    count: 1,
                    chosen: is_self,
                    custom: custom_id.map(ToOwned::to_owned),
                });
            }
        } else if let Some(i) = idx {
            meta.reactions[i].count = meta.reactions[i].count.saturating_sub(1);
            if is_self {
                meta.reactions[i].chosen = false;
            }
            if meta.reactions[i].count <= 0 {
                meta.reactions.remove(i);
            }
        }
        Some(meta.reactions.clone())
    }
}

/// Opens a saved account's client: connects and waits for Discord's `READY`.
/// A parameter so tests can stand in for Discord.
type Connector = Arc<
    dyn Fn(PathBuf) -> Pin<Box<dyn Future<Output = crm_chat_discord::Result<Client>> + Send>>
        + Send
        + Sync,
>;

fn discord_connector() -> Connector {
    Arc::new(|dir| Box::pin(async move { Client::open(dir).await }))
}

/// What an account Discord has logged out answers to anything but reading
/// what is here.
const LOGGED_OUT_ERROR: &str = "Discord logged this account out. Remove it and log in again.";

/// The file in an account's folder that says Discord refused its login, so
/// later starts do not try it again.
const LOGGED_OUT_FILE: &str = "logged-out";

/// Whether Discord refused the account's login (HTTP 401, or the gateway's
/// close code 4004), rather than not being reachable.
fn login_rejected(error: &crm_chat_discord::Error) -> bool {
    matches!(error, crm_chat_discord::Error::Unauthorized(_))
}

/// A saved account. It exists before Discord answers: at launch it is listed
/// without chats and connects behind that (`keep_connecting`); its chats
/// arrive as previews once it has. One whose login Discord refused stays, for
/// the person to remove.
struct AccountRuntime {
    id: String,
    dir: PathBuf,
    /// The account's name as saved at login, shown until Discord answers.
    title: String,
    client: std::sync::OnceLock<Arc<Client>>,
    self_user_id: String,
    inner: Mutex<AccountInner>,
    notify: Arc<Notify>,
    forwarder: Mutex<Option<tokio::task::JoinHandle<()>>>,
    retry: Mutex<Option<tokio::task::JoinHandle<()>>>,
    logged_out: std::sync::atomic::AtomicBool,
}

impl AccountRuntime {
    /// The account from its saved session, without contacting Discord.
    async fn open(id: String, dir: PathBuf) -> Result<Arc<Self>, String> {
        let _ = tokio::fs::remove_dir_all(dir.join(PARTS_DIR)).await;
        let _ = tokio::fs::remove_dir_all(dir.join(OLD_CACHE_DIR)).await;
        let session = SessionStore::new(&dir)
            .load()
            .await
            .map_err(|err| err.to_string())?
            .ok_or_else(|| "no saved login".to_owned())?;
        let logged_out = tokio::fs::metadata(dir.join(LOGGED_OUT_FILE)).await.is_ok();
        let drafts = load_drafts(&dir).await;
        let mut inner = AccountInner::new(drafts);
        inner.connection = if logged_out {
            Connection::LoggedOut
        } else {
            Connection::Connecting
        };
        Ok(Arc::new(Self {
            id,
            dir,
            title: session
                .display_name
                .filter(|name| !name.is_empty())
                .unwrap_or(session.username),
            client: std::sync::OnceLock::new(),
            self_user_id: session.user_id,
            inner: Mutex::new(inner),
            notify: Arc::new(Notify::new()),
            forwarder: Mutex::new(None),
            retry: Mutex::new(None),
            logged_out: std::sync::atomic::AtomicBool::new(logged_out),
        }))
    }

    /// The connected client, or the page's error while there is none.
    fn client(&self) -> Result<&Arc<Client>, String> {
        if self.logged_out.load(Ordering::Relaxed) {
            return Err(LOGGED_OUT_ERROR.to_owned());
        }
        self.client
            .get()
            .ok_or_else(|| "Discord is not connected yet.".to_owned())
    }

    /// Tries to connect once. False when Discord could not be reached, so
    /// that trying again makes sense.
    async fn try_connect(self: &Arc<Self>, connect: &Connector) -> bool {
        self.set_connection(Connection::Connecting);
        match connect(self.dir.clone()).await {
            Ok(client) => {
                self.attach(client).await;
                true
            }
            Err(error) if login_rejected(&error) => {
                self.login_refused().await;
                true
            }
            Err(_) => {
                self.set_connection(Connection::WaitingForNetwork);
                false
            }
        }
    }

    /// Connects behind the list: at once, then waiting longer each time (from
    /// `first_wait` up to a minute), until Discord answers or refuses the
    /// login. An account already logged out is not tried.
    fn keep_connecting(self: &Arc<Self>, connect: Connector, first_wait: Duration) {
        if self.logged_out.load(Ordering::Relaxed) {
            return;
        }
        let weak = Arc::downgrade(self);
        let handle = tokio::spawn(async move {
            let mut wait = first_wait;
            loop {
                let Some(rt) = weak.upgrade() else {
                    return;
                };
                if rt.try_connect(&connect).await {
                    // The page listed the account without its chats.
                    for preview in rt.build_previews().await.unwrap_or_default() {
                        rt.push_event(LiveEvent::Preview { preview });
                    }
                    return;
                }
                drop(rt);
                tokio::time::sleep(wait).await;
                wait = (wait * 2).min(Duration::from_secs(60));
            }
        });
        *self.retry.lock().expect("retry lock") = Some(handle);
    }

    /// Discord refused the login: the account says so and is not tried again,
    /// also not at later starts.
    async fn login_refused(&self) {
        self.logged_out.store(true, Ordering::Relaxed);
        if let Err(err) = tokio::fs::write(self.dir.join(LOGGED_OUT_FILE), b"").await {
            eprintln!("discord: could not keep that an account is logged out: {err}");
        }
        self.set_connection(Connection::LoggedOut);
    }

    fn set_connection(&self, state: Connection) {
        self.inner.lock().expect("discord account lock").connection = state;
        self.push_event(LiveEvent::Connection { state });
    }

    /// The account as listed before Discord answers: its saved name, no chats.
    fn offline_account(&self) -> Account {
        Account {
            id: self.id.clone(),
            title: self.title.clone(),
            network: Network::Discord,
            chats: Vec::new(),
        }
    }

    /// Takes a connected client: its forums' topics numbered, its events
    /// forwarded to the page.
    async fn attach(self: &Arc<Self>, client: Client) {
        let rx = client.events().ok();
        if self.client.set(Arc::new(client)).is_err() {
            return;
        }
        let Ok(client) = self.client() else {
            return;
        };
        if let Ok(chats) = client.chats().await {
            let mut inner = self.inner.lock().expect("discord account lock");
            for chat in &chats {
                for topic in &chat.topics {
                    inner.topic_num(&topic.id);
                }
            }
        }
        self.set_connection(Connection::Ready);

        if let Some(mut rx) = rx {
            let weak = Arc::downgrade(self);
            let handle = tokio::spawn(async move {
                loop {
                    match rx.recv().await {
                        Ok(event) => {
                            let Some(rt) = weak.upgrade() else {
                                break;
                            };
                            rt.handle_gateway_event(event).await;
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    }
                }
            });
            *self.forwarder.lock().expect("forwarder lock") = Some(handle);
        }
    }

    fn shutdown(&self) {
        if let Some(handle) = self.forwarder.lock().expect("forwarder lock").take() {
            handle.abort();
        }
        if let Some(handle) = self.retry.lock().expect("retry lock").take() {
            handle.abort();
        }
        {
            let mut inner = self.inner.lock().expect("discord account lock");
            inner.closed = true;
        }
        self.notify.notify_waiters();
    }

    fn push_event(&self, event: LiveEvent) {
        {
            let mut inner = self.inner.lock().expect("discord account lock");
            inner.push_event(event);
        }
        self.notify.notify_waiters();
    }

    async fn handle_gateway_event(&self, event: dmodel::LiveEvent) {
        let mut emitted = Vec::new();
        let mut needs_preview_chat: Option<(String, Option<String>)> = None;

        match event {
            dmodel::LiveEvent::Connection {
                state: dmodel::ConnectionState::LoggedOut,
            } => self.login_refused().await,
            dmodel::LiveEvent::Connection { state } => {
                let mapped = map_connection(state);
                let mut inner = self.inner.lock().expect("discord account lock");
                inner.connection = mapped;
                emitted.push(LiveEvent::Connection { state: mapped });
            }
            dmodel::LiveEvent::Message {
                chat_id,
                topic_id,
                message,
            } => {
                let mut inner = self.inner.lock().expect("discord account lock");
                let thread = topic_id
                    .as_deref()
                    .map(|tid| format!("t{}", inner.topic_num(tid)));
                let core_msg = convert_message(&message, thread, &mut inner);
                let target_key = topic_id.as_deref().unwrap_or(&chat_id).to_owned();
                inner.last_messages.insert(target_key, core_msg.clone());
                if topic_id.is_some() {
                    inner.last_messages.insert(chat_id.clone(), core_msg.clone());
                }
                let base_chat_id = format!("{}:{chat_id}", self.id);
                emitted.push(LiveEvent::Message {
                    chat_id: base_chat_id,
                    message: core_msg,
                });
                needs_preview_chat = Some((chat_id, topic_id));
            }
            dmodel::LiveEvent::Edited {
                chat_id,
                message_id,
                text,
                media,
                ..
            } => {
                if text.is_some() || media.is_some() {
                    let mut inner = self.inner.lock().expect("discord account lock");
                    let core_media = media
                        .as_ref()
                        .and_then(|list| list.first())
                        .map(|m| convert_media(m, text.as_deref().unwrap_or(""), &mut inner));
                    let new_text = text.unwrap_or_default();
                    emitted.push(LiveEvent::Edited {
                        chat_id: format!("{}:{chat_id}", self.id),
                        message_id,
                        text: new_text,
                        entities: Vec::new(),
                        media: core_media,
                        poll: None,
                        link_preview: None,
                    });
                }
            }
            dmodel::LiveEvent::Deleted {
                chat_id,
                message_ids,
                ..
            } => {
                emitted.push(LiveEvent::Deleted {
                    chat_id: format!("{}:{chat_id}", self.id),
                    message_ids,
                    kept: Vec::new(),
                });
            }
            dmodel::LiveEvent::ReactionAdded {
                chat_id,
                message_id,
                user_id,
                emoji,
                custom_id,
                ..
            } => {
                let is_self = user_id == self.self_user_id;
                let updated = {
                    let mut inner = self.inner.lock().expect("discord account lock");
                    inner.apply_reaction_delta(
                        &message_id,
                        &emoji,
                        custom_id.as_deref(),
                        is_self,
                        true,
                    )
                };
                if let Some(reactions) = updated {
                    emitted.push(LiveEvent::Reactions {
                        chat_id: format!("{}:{chat_id}", self.id),
                        message_id,
                        reactions,
                        comments: None,
                    });
                }
            }
            dmodel::LiveEvent::ReactionRemoved {
                chat_id,
                message_id,
                user_id,
                emoji,
                custom_id,
                ..
            } => {
                let is_self = user_id == self.self_user_id;
                let updated = {
                    let mut inner = self.inner.lock().expect("discord account lock");
                    inner.apply_reaction_delta(
                        &message_id,
                        &emoji,
                        custom_id.as_deref(),
                        is_self,
                        false,
                    )
                };
                if let Some(reactions) = updated {
                    emitted.push(LiveEvent::Reactions {
                        chat_id: format!("{}:{chat_id}", self.id),
                        message_id,
                        reactions,
                        comments: None,
                    });
                }
            }
            dmodel::LiveEvent::Read {
                chat_id,
                topic_id,
                last_read_message_id,
                mention_count,
            } => {
                if let Some(ref tid) = topic_id {
                    let topic_num = {
                        let mut inner = self.inner.lock().expect("discord account lock");
                        inner.topic_num(tid)
                    };
                    emitted.push(LiveEvent::Topic {
                        chat_id: format!("{}:{chat_id}", self.id),
                        topic_id: topic_num,
                        info: None,
                        state: Some(crm_chat_core::TopicState {
                            pinned: false,
                            read_inbox: last_read_message_id.unwrap_or_default(),
                            mentions: i32::try_from(mention_count).unwrap_or(i32::MAX),
                            muted: false,
                        }),
                    });
                }
                needs_preview_chat = Some((chat_id, topic_id));
            }
            dmodel::LiveEvent::Typing {
                chat_id,
                topic_id,
                user_id,
                user_name,
                ..
            } => {
                if user_id != self.self_user_id {
                    let target_chat_id = match topic_id {
                        Some(ref tid) => {
                            let mut inner = self.inner.lock().expect("discord account lock");
                            let num = inner.topic_num(tid);
                            format!("{}:{chat_id}~t{num}", self.id)
                        }
                        None => format!("{}:{chat_id}", self.id),
                    };
                    emitted.push(LiveEvent::Activity(ChatActivity {
                        chat_id: target_chat_id,
                        sender_id: format!("user:{user_id}"),
                        name: user_name,
                        action: Activity::Typing,
                    }));
                }
            }
        }

        if let Some((raw_chat_id, topic_id)) = needs_preview_chat {
            if let Ok(chats) = self.chats().await {
                if let Some(chat) = chats.iter().find(|c| c.id == raw_chat_id) {
                    let mut inner = self.inner.lock().expect("discord account lock");
                    let thread = topic_id
                        .as_deref()
                        .map(|tid| format!("t{}", inner.topic_num(tid)));
                    let mut preview = convert_preview(&self.id, chat, &mut inner);
                    preview.thread = thread;
                    emitted.push(LiveEvent::Preview { preview });
                }
            }
        }

        if !emitted.is_empty() {
            {
                let mut inner = self.inner.lock().expect("discord account lock");
                for ev in emitted {
                    inner.push_event(ev);
                }
            }
            self.notify.notify_waiters();
        }
    }

    /// The chat list, once connected.
    async fn chats(&self) -> Result<Vec<dmodel::ChatPreview>, String> {
        self.client()?.chats().await.map_err(|err| err.to_string())
    }

    async fn build_account(&self) -> Result<Account, String> {
        let Some(client) = self.client.get() else {
            return Ok(self.offline_account());
        };
        let profile = client.account().await.map_err(|err| err.to_string())?;
        let chats = client.chats().await.map_err(|err| err.to_string())?;
        let core_chats = chats
            .iter()
            .map(|c| Chat {
                id: format!("{}:{}", self.id, c.id),
                title: c.title.clone(),
                kind: map_chat_kind(c.kind),
            })
            .collect();
        Ok(Account {
            id: self.id.clone(),
            title: profile.display_name,
            network: Network::Discord,
            chats: core_chats,
        })
    }

    async fn build_previews(&self) -> Result<Vec<ChatPreview>, String> {
        // Not connected yet: its chats come as previews once it is.
        let Some(client) = self.client.get() else {
            return Ok(Vec::new());
        };
        let chats = client.chats().await.map_err(|err| err.to_string())?;
        let mut inner = self.inner.lock().expect("discord account lock");
        let previews = chats
            .iter()
            .map(|c| {
                for topic in &c.topics {
                    inner.topic_num(&topic.id);
                }
                convert_preview(&self.id, c, &mut inner)
            })
            .collect();
        Ok(previews)
    }

    /// Resolves a namespaced chat or topic ID (`<account>:<chat>` or
    /// `<account>:<forum>~t<num>`) into `(discord_target_id, base_chat_id,
    /// draft_key, optional_forum_and_topic_snowflakes, optional_thread_tag)`.
    fn resolve_target(&self, chat_id: &str) -> Result<ResolvedTarget, String> {
        let stripped = strip_account_prefix(&self.id, chat_id)?;
        if let Some((forum_id, suffix)) = stripped.split_once('~') {
            if let Some(num_str) = suffix.strip_prefix('t') {
                let topic_num: i32 = num_str
                    .parse()
                    .map_err(|_| "invalid Discord topic id".to_owned())?;
                let topic_snowflake = {
                    let inner = self.inner.lock().expect("discord account lock");
                    inner.topic_snowflake(topic_num)
                }
                .ok_or_else(|| "unknown Discord topic".to_owned())?;
                return Ok(ResolvedTarget {
                    discord_target: format!("{forum_id}~t{topic_snowflake}"),
                    raw_chat_id: forum_id.to_owned(),
                    base_chat_id: format!("{}:{forum_id}", self.id),
                    draft_key: format!("{forum_id}~t{topic_snowflake}"),
                    forum_topic: Some((forum_id.to_owned(), topic_snowflake)),
                    thread_tag: Some(format!("t{topic_num}")),
                });
            }
            return Err("unsupported Discord thread id".to_owned());
        }
        Ok(ResolvedTarget {
            discord_target: stripped.to_owned(),
            raw_chat_id: stripped.to_owned(),
            base_chat_id: format!("{}:{stripped}", self.id),
            draft_key: stripped.to_owned(),
            forum_topic: None,
            thread_tag: None,
        })
    }

    async fn ensure_file_cached(&self, file_id: i32) -> Result<PathBuf, String> {
        let (url, dest, existing) = {
            let inner = self.inner.lock().expect("discord account lock");
            let entry = inner
                .files
                .get(&file_id)
                .ok_or_else(|| "FILE_NOT_FOUND".to_owned())?;
            let dest = file_copy_path(&self.dir, &inner, file_id)
                .ok_or_else(|| "FILE_NOT_FOUND".to_owned())?;
            (entry.url.clone(), dest, entry.cached_path.clone())
        };

        if let Some(path) = existing {
            if tokio::fs::metadata(&path).await.is_ok() {
                return Ok(path);
            }
        }

        let cache_dir = self.dir.join(FILES_DIR);
        tokio::fs::create_dir_all(&cache_dir)
            .await
            .map_err(|err| format!("FILE_NOT_DOWNLOADED: {err}"))?;
        if tokio::fs::metadata(&dest).await.is_ok() {
            let mut inner = self.inner.lock().expect("discord account lock");
            if let Some(entry) = inner.files.get_mut(&file_id) {
                entry.cached_path = Some(dest.clone());
            }
            return Ok(dest);
        }

        let bytes = self
            .client()?
            .download_url(&url)
            .await
            .map_err(|err| format!("FILE_NOT_DOWNLOADED: {err}"))?;
        // A leading dot: no copy's name starts with one (`safe_filename`).
        let tmp = cache_dir.join(format!(".{}.tmp", fresh_part_name()));
        tokio::fs::write(&tmp, &bytes)
            .await
            .map_err(|err| format!("FILE_NOT_DOWNLOADED: {err}"))?;
        tokio::fs::rename(&tmp, &dest)
            .await
            .map_err(|err| format!("FILE_NOT_DOWNLOADED: {err}"))?;

        let mut inner = self.inner.lock().expect("discord account lock");
        if let Some(entry) = inner.files.get_mut(&file_id) {
            entry.cached_path = Some(dest.clone());
        }
        Ok(dest)
    }

    fn schedule_sent_confirmation(
        self: &Arc<Self>,
        target: &ResolvedTarget,
        core_msg: Message,
    ) {
        let rt = Arc::clone(self);
        let base_chat_id = target.base_chat_id.clone();
        let raw_chat_id = target.raw_chat_id.clone();
        let thread_tag = target.thread_tag.clone();
        tokio::spawn(async move {
            // Brief yield so the page applies the IPC response before the Sent
            // confirmation clears its optimistic `sending: true` state.
            tokio::time::sleep(Duration::from_millis(80)).await;
            let old_id = core_msg.id.clone();
            rt.push_event(LiveEvent::Sent {
                chat_id: base_chat_id,
                old_id,
                message: core_msg,
            });
            if let Ok(chats) = rt.chats().await {
                if let Some(chat) = chats.iter().find(|c| c.id == raw_chat_id) {
                    let mut preview = {
                        let mut inner = rt.inner.lock().expect("discord account lock");
                        convert_preview(&rt.id, chat, &mut inner)
                    };
                    preview.thread = thread_tag;
                    rt.push_event(LiveEvent::Preview { preview });
                }
            }
        });
    }
}

struct ResolvedTarget {
    discord_target: String,
    raw_chat_id: String,
    base_chat_id: String,
    draft_key: String,
    forum_topic: Option<(String, String)>,
    thread_tag: Option<String>,
}

fn valid_account_id(id: &str) -> Result<(), String> {
    let ok = !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    if ok {
        Ok(())
    } else {
        Err("invalid Discord account id".to_owned())
    }
}

fn strip_account_prefix<'a>(account_id: &str, chat_id: &'a str) -> Result<&'a str, String> {
    let prefix = format!("{account_id}:");
    chat_id
        .strip_prefix(&prefix)
        .filter(|rest| !rest.is_empty())
        .ok_or_else(|| "chat id does not belong to this Discord account".to_owned())
}

fn discord_root(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_data_dir()
        .map_err(|_| "could not resolve the desktop data directory".to_owned())?
        .join("discord"))
}

fn state(app: &tauri::AppHandle) -> Result<tauri::State<'_, DiscordState>, String> {
    app.try_state::<DiscordState>()
        .ok_or_else(|| "Discord is not running".to_owned())
}

/// Disconnects the open accounts as the app ends (see `run` in `lib.rs`).
pub(crate) async fn close(app: &tauri::AppHandle) {
    if let Ok(st) = state(app) {
        st.close().await;
    }
}

async fn active_account(app: &tauri::AppHandle, id: &str) -> Result<Arc<AccountRuntime>, String> {
    valid_account_id(id)?;
    let st = state(app)?;
    let accounts = st.accounts.read().await;
    accounts
        .get(id)
        .cloned()
        .ok_or_else(|| "Discord account is not logged in".to_owned())
}

/// Used by `tdfile:` in `lib.rs` to serve cached Discord files past the base64 limit.
pub(crate) async fn file_path_if_owned(
    app: &tauri::AppHandle,
    account_id: &str,
    file_id: i32,
) -> Option<Result<String, String>> {
    let st = app.try_state::<DiscordState>()?;
    let rt = { st.accounts.read().await.get(account_id).cloned() }?;
    Some(
        rt.ensure_file_cached(file_id)
            .await
            .map(|p| p.to_string_lossy().into_owned()),
    )
}

fn map_chat_kind(kind: dmodel::ChatKind) -> ChatKind {
    match kind {
        dmodel::ChatKind::Dialog => ChatKind::Dialog,
        dmodel::ChatKind::Group | dmodel::ChatKind::Forum => ChatKind::Group,
    }
}

fn map_connection(state: dmodel::ConnectionState) -> Connection {
    match state {
        dmodel::ConnectionState::Connecting => Connection::Connecting,
        dmodel::ConnectionState::Ready => Connection::Ready,
        dmodel::ConnectionState::Reconnecting => Connection::Updating,
        dmodel::ConnectionState::Disconnected => Connection::WaitingForNetwork,
        dmodel::ConnectionState::LoggedOut => Connection::LoggedOut,
    }
}

fn map_media_kind(kind: dmodel::MediaKind) -> MediaKind {
    match kind {
        dmodel::MediaKind::Photo => MediaKind::Photo,
        dmodel::MediaKind::Video => MediaKind::Video,
        dmodel::MediaKind::Animation => MediaKind::Animation,
        dmodel::MediaKind::Sticker => MediaKind::Sticker,
        dmodel::MediaKind::Voice => MediaKind::Voice,
        dmodel::MediaKind::Audio => MediaKind::Audio,
        dmodel::MediaKind::Document => MediaKind::Document,
    }
}

fn media_preview_label(media: &dmodel::Media) -> String {
    match media.kind {
        dmodel::MediaKind::Photo => "Photo".to_owned(),
        dmodel::MediaKind::Video => "Video".to_owned(),
        dmodel::MediaKind::Animation => "GIF".to_owned(),
        dmodel::MediaKind::Sticker => "Sticker".to_owned(),
        dmodel::MediaKind::Voice => "Voice message".to_owned(),
        dmodel::MediaKind::Audio => {
            if media.filename.is_empty() {
                "Audio".to_owned()
            } else {
                media.filename.clone()
            }
        }
        dmodel::MediaKind::Document => {
            if media.filename.is_empty() {
                "File".to_owned()
            } else {
                media.filename.clone()
            }
        }
    }
}

fn convert_media(media: &dmodel::Media, caption: &str, inner: &mut AccountInner) -> Media {
    let file_id = inner.register_file(&media.url, &media.filename);
    let mime = media
        .mime
        .split(';')
        .next()
        .unwrap_or(&media.mime)
        .trim()
        .to_owned();
    let waveform: Vec<u8> = media.waveform.iter().map(|&b| b >> 3).collect();
    Media {
        kind: map_media_kind(media.kind),
        file_id,
        thumb_file_id: None,
        mini: None,
        width: media.width.and_then(|v| i32::try_from(v).ok()).unwrap_or(0),
        height: media.height.and_then(|v| i32::try_from(v).ok()).unwrap_or(0),
        duration: media
            .duration_secs
            .map(|d| d.round().clamp(0.0, i32::MAX as f64) as i32)
            .unwrap_or(0),
        name: media.filename.clone(),
        mime,
        size: i64::try_from(media.size).unwrap_or(i64::MAX),
        caption: caption.to_owned(),
        secret: false,
        spoiler: media.spoiler,
        destruct: None,
        kept: false,
        waveform,
        destroyed: false,
        set_id: None,
        listened: false,
    }
}

fn convert_message(
    msg: &dmodel::Message,
    thread: Option<String>,
    inner: &mut AccountInner,
) -> Message {
    let first_media = msg.media.first();
    let media = first_media.map(|m| convert_media(m, &msg.text, inner));
    let text = if !msg.text.is_empty() {
        msg.text.clone()
    } else if let Some(m) = first_media {
        media_preview_label(m)
    } else {
        String::new()
    };

    let reactions: Vec<Reaction> = msg
        .reactions
        .iter()
        .map(|r| Reaction {
            emoji: if r.custom_id.is_some() {
                String::new()
            } else {
                r.emoji.clone()
            },
            count: i32::try_from(r.count).unwrap_or(i32::MAX),
            chosen: r.chosen,
            custom: r.custom_id.clone(),
        })
        .collect();

    inner.record_message_meta(&msg.id, msg.outgoing, reactions.clone());

    let reply = msg.reply.as_ref().map(|r| Reply {
        message_id: r.message_id.clone(),
        chat_id: String::new(),
        sender: r.sender.clone(),
        text: r.text.clone(),
    });

    Message {
        id: msg.id.clone(),
        text,
        entities: Vec::new(),
        big_emoji: None,
        outgoing: msg.outgoing,
        date: i32::try_from(msg.date).unwrap_or(0),
        media,
        sending: None,
        sender: Some(Sender {
            id: format!("user:{}", msg.sender.id),
            name: msg.sender.name.clone(),
        }),
        reply,
        forward: None,
        album: None,
        edited: msg.edited,
        reactions,
        earlier: Vec::new(),
        deleted: false,
        pinned: msg.pinned,
        thread,
        comments: None,
        poll: None,
        scheduled: None,
        link_preview: None,
        link_media: None,
    }
}

fn convert_preview(
    account_id: &str,
    chat: &dmodel::ChatPreview,
    inner: &mut AccountInner,
) -> ChatPreview {
    let photo = chat
        .icon_url
        .as_deref()
        .map(|url| inner.register_file(url, &format!("avatar_{}.png", chat.id)));
    let cached_last = inner.last_messages.get(&chat.id);
    let (text, receipt) = match cached_last {
        Some(last) => (
            last.text.clone(),
            if last.outgoing {
                Receipt::Sent
            } else {
                Receipt::None
            },
        ),
        None => (String::new(), Receipt::None),
    };
    let draft = inner.drafts.get(&chat.id).cloned().unwrap_or_default();
    // The sort key is the last activity's time, as WhatsApp's: one chat list
    // holds every network's chats, so a key in snowflakes would rank
    // Discord's above the others. "0" would mean a chat in no list.
    let order = chat.date.max(1).to_string();
    let unread = if chat.unread {
        i32::try_from(chat.mentions.max(1)).unwrap_or(i32::MAX)
    } else {
        0
    };

    ChatPreview {
        id: format!("{account_id}:{}", chat.id),
        text,
        date: i32::try_from(chat.date).unwrap_or(0),
        unread,
        receipt,
        draft,
        photo,
        mini: None,
        title: chat.title.clone(),
        kind: map_chat_kind(chat.kind),
        pinned: false,
        archived: false,
        order,
        muted: chat.muted,
        folders: Vec::new(),
        marked_unread: false,
        read_outbox: String::new(),
        auto_delete: 0,
        can_delete_for_all: false,
        forum: chat.kind == dmodel::ChatKind::Forum,
        thread: None,
        scheduled: false,
    }
}

fn topic_color(name: &str) -> i32 {
    let hash = name
        .bytes()
        .fold(0usize, |acc, b| acc.wrapping_mul(31).wrapping_add(usize::from(b)));
    TOPIC_COLORS[hash % TOPIC_COLORS.len()]
}

fn convert_topic(topic: &dmodel::Topic, inner: &mut AccountInner) -> ForumTopic {
    let topic_num = inner.topic_num(&topic.id);
    let draft_key = format!("{}~t{}", topic.forum_id, topic.id);
    let draft = inner.drafts.get(&draft_key).cloned().unwrap_or_default();
    let last = inner.last_messages.get(&topic.id).cloned();
    let order = topic
        .last_message_id
        .clone()
        .filter(|s| !s.is_empty() && s != "0")
        .unwrap_or_else(|| (1_000_000 - topic.position.clamp(0, 999_999)).max(1).to_string());
    let unread = if topic.unread {
        i32::try_from(topic.mentions.max(1)).unwrap_or(i32::MAX)
    } else {
        0
    };

    ForumTopic {
        info: TopicInfo {
            id: topic_num,
            name: topic.name.clone(),
            color: topic_color(&topic.name),
            emoji: String::new(),
            general: topic.name.eq_ignore_ascii_case("general"),
            closed: false,
            hidden: false,
        },
        pinned: false,
        unread,
        mentions: i32::try_from(topic.mentions).unwrap_or(i32::MAX),
        order,
        last,
        read_outbox: String::new(),
        draft,
        muted: topic.muted,
    }
}

fn safe_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .collect();
    let cleaned = cleaned.trim_start_matches('.');
    if cleaned.is_empty() {
        "file".to_owned()
    } else {
        cleaned.chars().take(80).collect()
    }
}

/// Where a file's downloaded copy is kept. File numbers start over at every
/// start, so the name is the file's own: a hash of its URL's path (Discord's
/// signed query changes as the link is refreshed; the path does not) and its
/// name.
fn file_copy_path(account_dir: &Path, inner: &AccountInner, file_id: i32) -> Option<PathBuf> {
    let entry = inner.files.get(&file_id)?;
    let path = entry.url.split(['?', '#']).next().unwrap_or(&entry.url);
    let digest = Sha256::digest(path.as_bytes());
    let key: String = digest[..16].iter().map(|b| format!("{b:02x}")).collect();
    Some(
        account_dir
            .join(FILES_DIR)
            .join(format!("{key}_{}", safe_filename(&entry.filename))),
    )
}

fn fresh_part_name() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    format!("{nanos}-{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

fn part_path(account_dir: &Path, name: &str) -> Option<PathBuf> {
    let valid = !name.is_empty()
        && name.len() <= 48
        && name.bytes().all(|b| b.is_ascii_digit() || b == b'-');
    valid.then(|| account_dir.join(PARTS_DIR).join(name))
}

async fn load_drafts(dir: &Path) -> BTreeMap<String, String> {
    let path = dir.join(DRAFTS_FILE);
    let Ok(bytes) = tokio::fs::read(&path).await else {
        return BTreeMap::new();
    };
    serde_json::from_slice(&bytes).unwrap_or_default()
}

async fn save_drafts(dir: &Path, drafts: &BTreeMap<String, String>) -> Result<(), String> {
    tokio::fs::create_dir_all(dir)
        .await
        .map_err(|err| format!("save drafts: {err}"))?;
    let path = dir.join(DRAFTS_FILE);
    let tmp = dir.join(format!("{DRAFTS_FILE}.tmp"));
    let data = serde_json::to_vec(drafts).map_err(|err| format!("encode drafts: {err}"))?;
    tokio::fs::write(&tmp, data)
        .await
        .map_err(|err| format!("write drafts: {err}"))?;
    tokio::fs::rename(&tmp, &path)
        .await
        .map_err(|err| format!("rename drafts: {err}"))?;
    Ok(())
}

/// Unpacks Telegram's 5-bit packed base64 voice waveform into Discord's
/// `0..=255` waveform amplitude samples.
fn unpack_telegram_waveform_to_discord(b64: &str) -> Option<Vec<u8>> {
    if b64.is_empty() {
        return None;
    }
    let packed = STANDARD.decode(b64).ok()?;
    let total_bits = packed.len() * 8;
    let count = (total_bits / 5).min(256);
    if count == 0 {
        return None;
    }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let bit = i * 5;
        let byte_idx = bit / 8;
        let shift = bit % 8;
        let low = u16::from(packed[byte_idx]);
        let high = packed.get(byte_idx + 1).copied().map(u16::from).unwrap_or(0);
        let sample_5bit = (((low | (high << 8)) >> shift) & 0x1f) as u8;
        out.push((sample_5bit << 3) | (sample_5bit >> 2));
    }
    Some(out)
}

async fn read_upload_bytes(account_dir: &Path, upload: &Upload) -> Result<Vec<u8>, String> {
    if let Some(ref part_name) = upload.part {
        let path = part_path(account_dir, part_name).ok_or_else(|| "FILE_INVALID".to_owned())?;
        let bytes = tokio::fs::read(&path)
            .await
            .map_err(|_| "FILE_INVALID".to_owned())?;
        let _ = tokio::fs::remove_file(&path).await;
        if bytes.is_empty() {
            return Err("FILE_INVALID".to_owned());
        }
        return Ok(bytes);
    }
    if upload.data.is_empty() {
        return Err("FILE_INVALID".to_owned());
    }
    STANDARD
        .decode(&upload.data)
        .map_err(|_| "FILE_INVALID".to_owned())
}

async fn send_single_upload(
    rt: &Arc<AccountRuntime>,
    target: &ResolvedTarget,
    upload: Upload,
) -> Result<Message, String> {
    let bytes = read_upload_bytes(&rt.dir, &upload).await?;
    let caption = (!upload.caption.trim().is_empty()).then_some(upload.caption.as_str());
    let sent = if upload.kind == MediaKind::Voice {
        let duration = (upload.duration > 0).then_some(f64::from(upload.duration));
        let waveform = unpack_telegram_waveform_to_discord(&upload.waveform);
        rt.client()?
            .send_voice(
                &target.discord_target,
                &bytes,
                duration,
                waveform.as_deref(),
                upload.reply_to.as_deref(),
            )
            .await
            .map_err(|err| err.to_string())?
    } else {
        let filename = if upload.name.is_empty() {
            "attachment.bin".to_owned()
        } else {
            upload.name.clone()
        };
        let mime = guess_mime(&filename).to_owned();
        let media = UploadMedia {
            filename,
            mime,
            bytes,
            description: None,
        };
        rt.client()?
            .send_media(
                &target.discord_target,
                &media,
                caption,
                upload.reply_to.as_deref(),
            )
            .await
            .map_err(|err| err.to_string())?
    };

    let core_msg = {
        let mut inner = rt.inner.lock().expect("discord account lock");
        let core_msg = convert_message(&sent, target.thread_tag.clone(), &mut inner);
        let key = target
            .forum_topic
            .as_ref()
            .map(|(_, tid)| tid.clone())
            .unwrap_or_else(|| target.raw_chat_id.clone());
        inner.last_messages.insert(key, core_msg.clone());
        if target.forum_topic.is_some() {
            inner
                .last_messages
                .insert(target.raw_chat_id.clone(), core_msg.clone());
        }
        core_msg
    };

    rt.schedule_sent_confirmation(target, core_msg.clone());
    Ok(core_msg)
}

/// How long an account offline at launch waits before trying again (then
/// twice as long each time, up to a minute).
const RECONNECT_FIRST_WAIT: Duration = Duration::from_secs(5);

#[tauri::command]
async fn discord_restore(app: tauri::AppHandle) -> Result<Vec<Account>, String> {
    on_heap(async move {
        let root = discord_root(&app)?;
        let st = state(&app)?;
        Ok(restore_saved(&st, &root, discord_connector(), RECONNECT_FIRST_WAIT).await)
    })
    .await
}

/// The accounts saved under `root`, listed at once and connecting behind
/// that. One Discord has logged out is listed too, and not tried.
async fn restore_saved(
    st: &DiscordState,
    root: &Path,
    connect: Connector,
    first_wait: Duration,
) -> Vec<Account> {
    let Ok(mut entries) = tokio::fs::read_dir(root).await else {
        return Vec::new();
    };
    let mut ids = Vec::new();
    while let Ok(Some(entry)) = entries.next_entry().await {
        let Ok(ft) = entry.file_type().await else {
            continue;
        };
        if !ft.is_dir() {
            continue;
        }
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if valid_account_id(&name).is_err() {
            continue;
        }
        if tokio::fs::metadata(entry.path().join("session.json"))
            .await
            .is_ok()
        {
            ids.push(name);
        }
    }
    ids.sort();

    let mut restored = Vec::new();
    // Held throughout, so two restores at once do not connect one twice.
    let mut accounts = st.accounts.write().await;
    for id in ids {
        if let Some(rt) = accounts.get(&id) {
            // Restored before (a page reload): as it is now.
            if let Ok(account) = rt.build_account().await {
                restored.push(account);
            }
            continue;
        }
        let rt = match AccountRuntime::open(id.clone(), root.join(&id)).await {
            Ok(rt) => rt,
            Err(err) => {
                eprintln!("discord_restore: skipping an account: {err}");
                continue;
            }
        };
        rt.keep_connecting(Arc::clone(&connect), first_wait);
        if let Ok(account) = rt.build_account().await {
            restored.push(account);
        }
        accounts.insert(id, rt);
    }
    restored
}

#[tauri::command]
async fn discord_begin_login(app: tauri::AppHandle, id: String) -> Result<AuthStep, String> {
    on_heap(async move {
        valid_account_id(&id)?;
        let st = state(&app)?;
        let pending = PendingQrLogin::start()
            .await
            .map_err(|err| err.to_string())?;
        let link = pending.qr_url().to_owned();
        if let Some(old) = st.logins.write().await.insert(id.clone(), pending) {
            old.cancel();
        }
        Ok(AuthStep::Qr { id, link })
    })
    .await
}

#[tauri::command]
async fn discord_poll(app: tauri::AppHandle, id: String) -> Result<AuthStep, String> {
    on_heap(async move {
        valid_account_id(&id)?;
        let st = state(&app)?;
        let known = { st.accounts.read().await.get(&id).cloned() };
        if let Some(rt) = known.filter(|rt| !rt.logged_out.load(Ordering::Relaxed)) {
            let account = rt.build_account().await?;
            return Ok(AuthStep::Authorized { account });
        }

        let poll_state = {
            let logins = st.logins.read().await;
            let pending = logins
                .get(&id)
                .ok_or_else(|| "Discord login session not found".to_owned())?;
            pending.poll()
        };

        match poll_state {
            QrPollState::Pending { url } => Ok(AuthStep::Qr { id, link: url }),
            QrPollState::Failed(msg) => {
                st.logins.write().await.remove(&id);
                Err(msg)
            }
            QrPollState::Authorized(session) => {
                st.logins.write().await.remove(&id);
                let dir = discord_root(&app)?.join(&id);
                SessionStore::new(&dir)
                    .save(&session)
                    .await
                    .map_err(|err| err.to_string())?;
                // A login anew takes an earlier refusal back.
                let _ = tokio::fs::remove_file(dir.join(LOGGED_OUT_FILE)).await;
                let rt = AccountRuntime::open(id.clone(), dir).await?;
                let connect = discord_connector();
                if !rt.try_connect(&connect).await {
                    rt.keep_connecting(connect, RECONNECT_FIRST_WAIT);
                }
                let account = rt.build_account().await?;
                st.accounts.write().await.insert(id, rt);
                Ok(AuthStep::Authorized { account })
            }
        }
    })
    .await
}

#[tauri::command]
async fn discord_logout(app: tauri::AppHandle, id: String) -> Result<(), String> {
    on_heap(async move {
        valid_account_id(&id)?;
        let st = state(&app)?;
        if let Some(pending) = st.logins.write().await.remove(&id) {
            pending.cancel();
        }
        if let Some(rt) = st.accounts.write().await.remove(&id) {
            rt.shutdown();
        }
        let dir = discord_root(&app)?.join(&id);
        match tokio::fs::remove_dir_all(&dir).await {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(format!("could not remove Discord session: {err}")),
        }
    })
    .await
}

#[tauri::command]
async fn discord_load_account(app: tauri::AppHandle, id: String) -> Result<Account, String> {
    on_heap(async move { active_account(&app, &id).await?.build_account().await }).await
}

#[tauri::command]
async fn discord_chat_previews(
    app: tauri::AppHandle,
    id: String,
) -> Result<Vec<ChatPreview>, String> {
    on_heap(async move { active_account(&app, &id).await?.build_previews().await }).await
}

#[tauri::command]
async fn discord_forum_topics(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    next: Option<String>,
) -> Result<TopicPage, String> {
    on_heap(async move {
        let rt = active_account(&app, &id).await?;
        let stripped = strip_account_prefix(&id, &chat_id)?;
        let forum_id = stripped.split('~').next().unwrap_or(stripped);
        let all_topics = rt.client()?.topics(forum_id).await;
        let total = i32::try_from(all_topics.len()).unwrap_or(i32::MAX);
        let start = next
            .as_deref()
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(0);
        let slice = if start >= all_topics.len() {
            &[][..]
        } else {
            let end = (start + TOPICS_PAGE_SIZE).min(all_topics.len());
            &all_topics[start..end]
        };
        let next_cursor = (start + slice.len() < all_topics.len())
            .then(|| (start + slice.len()).to_string());

        let topics = {
            let mut inner = rt.inner.lock().expect("discord account lock");
            slice
                .iter()
                .map(|t| convert_topic(t, &mut inner))
                .collect()
        };
        Ok(TopicPage {
            topics,
            next: next_cursor,
            total,
        })
    })
    .await
}

#[tauri::command]
async fn discord_forum_topic(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    topic_id: i32,
) -> Result<ForumTopic, String> {
    on_heap(async move {
        let rt = active_account(&app, &id).await?;
        let stripped = strip_account_prefix(&id, &chat_id)?;
        let forum_id = stripped.split('~').next().unwrap_or(stripped);
        let topic_snowflake = {
            let inner = rt.inner.lock().expect("discord account lock");
            inner.topic_snowflake(topic_id)
        }
        .ok_or_else(|| "unknown Discord topic".to_owned())?;
        let all_topics = rt.client()?.topics(forum_id).await;
        let topic = all_topics
            .iter()
            .find(|t| t.id == topic_snowflake)
            .ok_or_else(|| "Discord topic not found".to_owned())?;
        let mut inner = rt.inner.lock().expect("discord account lock");
        Ok(convert_topic(topic, &mut inner))
    })
    .await
}

#[tauri::command]
async fn discord_messages(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    before: Option<String>,
) -> Result<Vec<Message>, String> {
    on_heap(async move {
        let rt = active_account(&app, &id).await?;
        let target = rt.resolve_target(&chat_id)?;
        if let Some((ref forum_id, ref topic_snowflake)) = target.forum_topic {
            let _ = rt.client()?.subscribe_topic(forum_id, Some(topic_snowflake));
        }

        let page = rt
            .client()?
            .history(&target.discord_target, before.as_deref(), HISTORY_LIMIT)
            .await
            .map_err(|err| err.to_string())?;

        // `crates/discord::Client::history` returns newest first; the page
        // contract expects oldest first.
        let mut messages = {
            let mut inner = rt.inner.lock().expect("discord account lock");
            page.messages
                .iter()
                .rev()
                .map(|m| convert_message(m, target.thread_tag.clone(), &mut inner))
                .collect::<Vec<_>>()
        };

        if before.is_none() {
            if let Some(newest) = messages.last().cloned() {
                {
                    let mut inner = rt.inner.lock().expect("discord account lock");
                    let key = target
                        .forum_topic
                        .as_ref()
                        .map(|(_, tid)| tid.clone())
                        .unwrap_or_else(|| target.raw_chat_id.clone());
                    inner.last_messages.insert(key, newest.clone());
                    if target.forum_topic.is_some() {
                        inner.last_messages.insert(target.raw_chat_id.clone(), newest);
                    }
                }
                if let Ok(chats) = rt.chats().await {
                    if let Some(chat) = chats.iter().find(|c| c.id == target.raw_chat_id) {
                        let preview = {
                            let mut inner = rt.inner.lock().expect("discord account lock");
                            convert_preview(&rt.id, chat, &mut inner)
                        };
                        rt.push_event(LiveEvent::Preview { preview });
                    }
                }
            }
        }

        // Keep chronological order explicit.
        messages.sort_by_key(|m| snowflake::parse_id(&m.id).unwrap_or(0));
        Ok(messages)
    })
    .await
}

#[tauri::command]
async fn discord_updates(
    app: tauri::AppHandle,
    id: String,
    first: Option<bool>,
) -> Result<Vec<LiveEvent>, String> {
    on_heap(async move {
        let rt = active_account(&app, &id).await?;
        let is_first = first == Some(true);
        // Registered before the queue is read, so an event pushed in between
        // still wakes this wait (`notify_waiters` keeps no permit).
        let mut notified = std::pin::pin!(rt.notify.notified());
        notified.as_mut().enable();
        let immediate = {
            let mut inner = rt.inner.lock().expect("discord account lock");
            if inner.closed {
                return Err("Discord account is not logged in".to_owned());
            }
            let mut out = Vec::new();
            if is_first {
                out.push(LiveEvent::Connection {
                    state: inner.connection,
                });
            }
            out.extend(inner.events.drain(..));
            out
        };
        if !immediate.is_empty() || is_first {
            return Ok(immediate);
        }

        let _ = tokio::time::timeout(UPDATES_TIMEOUT, notified).await;

        let mut inner = rt.inner.lock().expect("discord account lock");
        if inner.closed {
            return Err("Discord account is not logged in".to_owned());
        }
        Ok(inner.events.drain(..).collect())
    })
    .await
}

#[tauri::command]
async fn discord_send_message(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    text: String,
    reply_to: Option<String>,
    options: Option<SendOptions>,
) -> Result<Message, String> {
    let _ = options;
    on_heap(async move {
        let rt = active_account(&app, &id).await?;
        let target = rt.resolve_target(&chat_id)?;
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err("message is empty".to_owned());
        }
        let sent = match reply_to.as_deref() {
            Some(reply_id) if !reply_id.is_empty() => rt
                .client()?
                .reply_text(&target.discord_target, reply_id, trimmed)
                .await
                .map_err(|err| err.to_string())?,
            _ => rt
                .client()?
                .send_text(&target.discord_target, trimmed)
                .await
                .map_err(|err| err.to_string())?,
        };

        let (core_msg, updated_drafts) = {
            let mut inner = rt.inner.lock().expect("discord account lock");
            let core_msg = convert_message(&sent, target.thread_tag.clone(), &mut inner);
            let key = target
                .forum_topic
                .as_ref()
                .map(|(_, tid)| tid.clone())
                .unwrap_or_else(|| target.raw_chat_id.clone());
            inner.last_messages.insert(key, core_msg.clone());
            if target.forum_topic.is_some() {
                inner
                    .last_messages
                    .insert(target.raw_chat_id.clone(), core_msg.clone());
            }
            let cleared = inner.drafts.remove(&target.draft_key).is_some();
            let drafts_snapshot = cleared.then(|| inner.drafts.clone());
            (core_msg, drafts_snapshot)
        };
        if let Some(drafts) = updated_drafts {
            let _ = save_drafts(&rt.dir, &drafts).await;
        }
        rt.schedule_sent_confirmation(&target, core_msg.clone());
        Ok(core_msg)
    })
    .await
}

#[tauri::command]
async fn discord_edit_message(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    message_id: String,
    text: String,
) -> Result<Message, String> {
    on_heap(async move {
        let rt = active_account(&app, &id).await?;
        let target = rt.resolve_target(&chat_id)?;
        let edited = rt
            .client()?
            .edit_message(&target.discord_target, &message_id, &text)
            .await
            .map_err(|err| err.to_string())?;
        let mut inner = rt.inner.lock().expect("discord account lock");
        Ok(convert_message(&edited, target.thread_tag, &mut inner))
    })
    .await
}

#[tauri::command]
async fn discord_delete_messages(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    message_ids: Vec<String>,
    revoke: Option<bool>,
) -> Result<(), String> {
    let _ = revoke;
    on_heap(async move {
        let rt = active_account(&app, &id).await?;
        let target = rt.resolve_target(&chat_id)?;
        for (idx, mid) in message_ids.iter().enumerate() {
            if idx > 0 {
                tokio::time::sleep(Duration::from_millis(400)).await;
            }
            rt.client()?
                .delete_message(&target.discord_target, mid)
                .await
                .map_err(|err| err.to_string())?;
        }
        Ok(())
    })
    .await
}

#[tauri::command]
async fn discord_message_actions(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    message_id: String,
) -> Result<MessageActions, String> {
    on_heap(async move {
        let rt = active_account(&app, &id).await?;
        let _ = rt.resolve_target(&chat_id)?;
        let outgoing = {
            let inner = rt.inner.lock().expect("discord account lock");
            inner
                .message_meta
                .get(&message_id)
                .is_some_and(|m| m.outgoing)
        };
        Ok(MessageActions {
            can_edit: outgoing,
            can_delete_for_all: outgoing,
            can_delete_for_self: false,
            can_forward: false,
            can_reply: true,
            can_save: false,
            can_translate: false,
            can_pin: false,
            reactions: ["👍", "❤️", "😂", "😮", "😢", "🔥", "🎉"]
                .into_iter()
                .map(ToOwned::to_owned)
                .collect(),
        })
    })
    .await
}

#[tauri::command]
async fn discord_react(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    message_id: String,
    emoji: String,
    add: bool,
) -> Result<(), String> {
    on_heap(async move {
        let rt = active_account(&app, &id).await?;
        let target = rt.resolve_target(&chat_id)?;
        if add {
            rt.client()?
                .react(&target.discord_target, &message_id, &emoji)
                .await
                .map_err(|err| err.to_string())
        } else {
            rt.client()?
                .unreact(&target.discord_target, &message_id, &emoji)
                .await
                .map_err(|err| err.to_string())
        }
    })
    .await
}

#[tauri::command]
async fn discord_mark_read(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    message_ids: Vec<String>,
) -> Result<(), String> {
    on_heap(async move {
        let rt = active_account(&app, &id).await?;
        let target = rt.resolve_target(&chat_id)?;
        let newest = message_ids
            .iter()
            .filter_map(|mid| snowflake::parse_id(mid).ok().map(|n| (n, mid.as_str())))
            .max_by_key(|(n, _)| *n)
            .map(|(_, s)| s);
        let Some(newest_id) = newest else {
            return Ok(());
        };
        rt.client()?
            .ack(&target.discord_target, newest_id)
            .await
            .map_err(|err| err.to_string())
    })
    .await
}

#[tauri::command]
async fn discord_set_draft(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    text: String,
) -> Result<(), String> {
    on_heap(async move {
        let rt = active_account(&app, &id).await?;
        let target = rt.resolve_target(&chat_id)?;
        let snapshot = {
            let mut inner = rt.inner.lock().expect("discord account lock");
            if text.trim().is_empty() {
                inner.drafts.remove(&target.draft_key);
            } else {
                inner.drafts.insert(target.draft_key, text);
            }
            inner.drafts.clone()
        };
        save_drafts(&rt.dir, &snapshot).await
    })
    .await
}

#[tauri::command]
async fn discord_chat_action(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    action: Activity,
) -> Result<(), String> {
    on_heap(async move {
        let rt = active_account(&app, &id).await?;
        let target = rt.resolve_target(&chat_id)?;
        if matches!(
            action,
            Activity::Typing
                | Activity::RecordingVoice
                | Activity::UploadingPhoto
                | Activity::UploadingVideo
                | Activity::UploadingDocument
        ) {
            rt.client()?
                .send_typing(&target.discord_target)
                .await
                .map_err(|err| err.to_string())?;
        }
        Ok(())
    })
    .await
}

#[tauri::command]
async fn discord_file(app: tauri::AppHandle, id: String, file_id: i32) -> Result<String, String> {
    on_heap(async move {
        let rt = active_account(&app, &id).await?;
        let path = rt.ensure_file_cached(file_id).await?;
        let meta = tokio::fs::metadata(&path)
            .await
            .map_err(|_| "FILE_NOT_DOWNLOADED".to_owned())?;
        if meta.len() > MAX_FILE_BYTES {
            return Err("FILE_TOO_LARGE".to_owned());
        }
        let bytes = tokio::fs::read(&path)
            .await
            .map_err(|_| "FILE_NOT_DOWNLOADED".to_owned())?;
        Ok(STANDARD.encode(bytes))
    })
    .await
}

#[tauri::command]
async fn discord_file_path(
    app: tauri::AppHandle,
    id: String,
    file_id: i32,
) -> Result<String, String> {
    on_heap(async move {
        let rt = active_account(&app, &id).await?;
        let path = rt.ensure_file_cached(file_id).await?;
        Ok(path.to_string_lossy().into_owned())
    })
    .await
}

#[tauri::command]
async fn discord_save_file(
    app: tauri::AppHandle,
    id: String,
    file_id: i32,
    name: String,
) -> Result<String, String> {
    on_heap(async move {
        let rt = active_account(&app, &id).await?;
        let source = rt.ensure_file_cached(file_id).await?;
        let folder = downloads(&app)?;
        let saved =
            tauri::async_runtime::spawn_blocking(move || files::save_copy(&source, &folder, &name))
                .await
                .map_err(|_| "Could not save the file.".to_owned())?
                .map_err(|error| format!("Could not save the file: {error}"))?;
        Ok(files::shown(&saved))
    })
    .await
}

#[tauri::command]
async fn discord_upload_part(
    app: tauri::AppHandle,
    id: String,
    part: Option<String>,
    offset: u64,
    data: String,
) -> Result<String, String> {
    on_heap(async move {
        let rt = active_account(&app, &id).await?;
        let bytes = STANDARD
            .decode(&data)
            .map_err(|_| "FILE_INVALID".to_owned())?;
        let (name, fresh) = match part {
            Some(name) => (name, false),
            None if offset == 0 => (fresh_part_name(), true),
            None => return Err("FILE_INVALID".to_owned()),
        };
        let path = part_path(&rt.dir, &name).ok_or_else(|| "FILE_INVALID".to_owned())?;
        let end = u64::try_from(bytes.len())
            .ok()
            .and_then(|len| offset.checked_add(len));
        if bytes.len() > MAX_PIECE_BYTES || end.is_none_or(|e| e > MAX_UPLOAD_BYTES) {
            let _ = tokio::fs::remove_file(&path).await;
            return Err("FILE_TOO_LARGE".to_owned());
        }
        let path_write = path.clone();
        let written = tauri::async_runtime::spawn_blocking(move || -> std::io::Result<bool> {
            let mut file = if fresh {
                if let Some(parent) = path_write.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&path_write)?
            } else {
                std::fs::OpenOptions::new().write(true).open(&path_write)?
            };
            if file.metadata()?.len() != offset {
                return Ok(false);
            }
            file.seek(SeekFrom::Start(offset))?;
            file.write_all(&bytes)?;
            Ok(true)
        })
        .await;
        if matches!(written, Ok(Ok(true))) {
            Ok(name)
        } else {
            let _ = tokio::fs::remove_file(&path).await;
            Err("FILE_INVALID".to_owned())
        }
    })
    .await
}

#[tauri::command]
async fn discord_upload_abort(
    app: tauri::AppHandle,
    id: String,
    part: String,
) -> Result<(), String> {
    on_heap(async move {
        valid_account_id(&id)?;
        let dir = discord_root(&app)?.join(&id);
        if let Some(path) = part_path(&dir, &part) {
            let _ = tokio::fs::remove_file(&path).await;
        }
        Ok(())
    })
    .await
}

#[tauri::command]
async fn discord_send_media(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    upload: Upload,
) -> Result<Message, String> {
    on_heap(async move {
        let rt = active_account(&app, &id).await?;
        let target = rt.resolve_target(&chat_id)?;
        send_single_upload(&rt, &target, upload).await
    })
    .await
}

#[tauri::command]
async fn discord_send_album(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    uploads: Vec<Upload>,
) -> Result<Vec<Message>, String> {
    on_heap(async move {
        let rt = active_account(&app, &id).await?;
        let target = rt.resolve_target(&chat_id)?;
        let mut sent = Vec::with_capacity(uploads.len());
        for (idx, upload) in uploads.into_iter().enumerate() {
            if idx > 0 {
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
            sent.push(send_single_upload(&rt, &target, upload).await?);
        }
        Ok(sent)
    })
    .await
}

#[tauri::command]
async fn discord_pinned_message(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
) -> Result<Option<Message>, String> {
    let _ = (app, id, chat_id);
    Ok(None)
}

#[tauri::command]
async fn discord_presence(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
) -> Result<Presence, String> {
    let _ = (app, id, chat_id);
    Ok(Presence::Hidden)
}

#[tauri::command]
async fn discord_set_online(
    app: tauri::AppHandle,
    id: String,
    online: bool,
) -> Result<(), String> {
    let _ = (app, id, online);
    Ok(())
}

#[tauri::command]
async fn discord_open_content(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    message_id: String,
) -> Result<(), String> {
    let _ = (app, id, chat_id, message_id);
    Ok(())
}

#[tauri::command]
async fn discord_network_changed(app: tauri::AppHandle, id: String) -> Result<(), String> {
    let _ = (app, id);
    Ok(())
}

pub(crate) fn commands() -> Handler {
    Box::new(tauri::generate_handler![
        discord_restore,
        discord_begin_login,
        discord_poll,
        discord_logout,
        discord_load_account,
        discord_chat_previews,
        discord_forum_topics,
        discord_forum_topic,
        discord_messages,
        discord_updates,
        discord_send_message,
        discord_edit_message,
        discord_delete_messages,
        discord_message_actions,
        discord_react,
        discord_mark_read,
        discord_set_draft,
        discord_chat_action,
        discord_file,
        discord_file_path,
        discord_save_file,
        discord_upload_part,
        discord_upload_abort,
        discord_send_media,
        discord_send_album,
        discord_pinned_message,
        discord_presence,
        discord_set_online,
        discord_open_content,
        discord_network_changed,
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder with one saved account, `dc-1`, and the root it is in.
    async fn saved_account(test: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "crm-chat-discord-{test}-{}",
            std::process::id()
        ));
        let _ = tokio::fs::remove_dir_all(&root).await;
        let session = crm_chat_discord::Session::new(
            "not-a-token".into(),
            "1".into(),
            "tester".into(),
            Some("Test Person".into()),
            None,
            1,
        );
        SessionStore::new(root.join("dc-1"))
            .save(&session)
            .await
            .expect("session saved");
        root
    }

    /// Stands in for Discord: unreachable, or refusing the login once
    /// `refuse` is set. Counts the attempts.
    fn fake_discord(attempts: Arc<AtomicU64>, refuse: Arc<std::sync::atomic::AtomicBool>) -> Connector {
        Arc::new(move |_dir| {
            attempts.fetch_add(1, Ordering::SeqCst);
            let refused = refuse.load(Ordering::SeqCst);
            Box::pin(async move {
                Err(if refused {
                    crm_chat_discord::Error::Unauthorized("401: Unauthorized".into())
                } else {
                    crm_chat_discord::Error::Gateway("network unreachable".into())
                })
            })
        })
    }

    /// Waits for the account to say `state`.
    async fn until(rt: &AccountRuntime, state: Connection) {
        for _ in 0..1000 {
            if rt.inner.lock().expect("lock").connection == state {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("never {state:?}");
    }

    const SOON: Duration = Duration::from_millis(5);

    #[test]
    fn offline_at_launch_the_account_is_listed_and_keeps_trying() {
        tauri::async_runtime::block_on(async {
            let root = saved_account("offline").await;
            let attempts = Arc::new(AtomicU64::new(0));
            let refuse = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let st = DiscordState::new();
            let connect = fake_discord(Arc::clone(&attempts), Arc::clone(&refuse));

            let listed = restore_saved(&st, &root, connect, SOON).await;
            assert_eq!(listed.len(), 1);
            assert_eq!(listed[0].id, "dc-1");
            assert_eq!(listed[0].title, "Test Person");
            assert_eq!(listed[0].network, Network::Discord);
            assert!(listed[0].chats.is_empty());

            let rt = st.accounts.read().await.get("dc-1").cloned().expect("kept");
            assert_eq!(rt.build_previews().await.map(|p| p.len()), Ok(0));
            assert_eq!(
                rt.chats().await.err().as_deref(),
                Some("Discord is not connected yet.")
            );
            until(&rt, Connection::WaitingForNetwork).await;

            // It tries again by itself, and stays logged in.
            for _ in 0..1000 {
                if attempts.load(Ordering::SeqCst) >= 3 {
                    break;
                }
                tokio::time::sleep(SOON).await;
            }
            assert!(attempts.load(Ordering::SeqCst) >= 3);
            assert!(!root.join("dc-1").join(LOGGED_OUT_FILE).exists());

            // Until Discord refuses the login.
            refuse.store(true, Ordering::SeqCst);
            until(&rt, Connection::LoggedOut).await;
            let after = attempts.load(Ordering::SeqCst);
            tokio::time::sleep(Duration::from_millis(100)).await;
            assert_eq!(attempts.load(Ordering::SeqCst), after, "not tried again");
            let _ = tokio::fs::remove_dir_all(&root).await;
        });
    }

    #[test]
    fn a_slow_connection_does_not_hold_up_the_list() {
        tauri::async_runtime::block_on(async {
            let root = saved_account("slow").await;
            let st = DiscordState::new();
            let connect: Connector = Arc::new(|_dir| Box::pin(std::future::pending()));
            let listed = tokio::time::timeout(
                Duration::from_secs(5),
                restore_saved(&st, &root, connect, SOON),
            )
            .await
            .expect("listed at once");
            assert_eq!(listed.len(), 1);
            let rt = st.accounts.read().await.get("dc-1").cloned().expect("kept");
            assert_eq!(
                rt.inner.lock().expect("lock").connection,
                Connection::Connecting
            );
            // The app ends while it still connects.
            st.close().await;
            assert!(st.accounts.read().await.is_empty());
            assert!(rt.inner.lock().expect("lock").closed);
            assert!(rt.retry.lock().expect("lock").is_none());
            let _ = tokio::fs::remove_dir_all(&root).await;
        });
    }

    #[test]
    fn a_refused_login_shows_logged_out_and_is_not_tried_again() {
        tauri::async_runtime::block_on(async {
            let root = saved_account("refused").await;
            let attempts = Arc::new(AtomicU64::new(0));
            let refuse = Arc::new(std::sync::atomic::AtomicBool::new(true));
            let connect = fake_discord(Arc::clone(&attempts), refuse);

            let st = DiscordState::new();
            let listed = restore_saved(&st, &root, Arc::clone(&connect), SOON).await;
            assert_eq!(listed.len(), 1);
            let rt = st.accounts.read().await.get("dc-1").cloned().expect("kept");
            until(&rt, Connection::LoggedOut).await;
            assert_eq!(rt.chats().await.err().as_deref(), Some(LOGGED_OUT_ERROR));
            // Still polled by the page, so it hears the state.
            assert!(!rt.inner.lock().expect("lock").closed);

            // The app starts again: still listed, and Discord is not asked.
            let st = DiscordState::new();
            let listed = restore_saved(&st, &root, connect, SOON).await;
            assert_eq!(listed.len(), 1);
            assert_eq!(listed[0].title, "Test Person");
            let rt = st.accounts.read().await.get("dc-1").cloned().expect("kept");
            assert_eq!(
                rt.inner.lock().expect("lock").connection,
                Connection::LoggedOut
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
            assert_eq!(attempts.load(Ordering::SeqCst), 1);
            let _ = tokio::fs::remove_dir_all(&root).await;
        });
    }

    #[test]
    fn a_login_ended_while_connected_shows_logged_out() {
        tauri::async_runtime::block_on(async {
            let root = saved_account("ended").await;
            let rt = AccountRuntime::open("dc-1".into(), root.join("dc-1"))
                .await
                .expect("opens");
            rt.handle_gateway_event(dmodel::LiveEvent::Connection {
                state: dmodel::ConnectionState::Disconnected,
            })
            .await;
            assert!(!root.join("dc-1").join(LOGGED_OUT_FILE).exists());
            rt.handle_gateway_event(dmodel::LiveEvent::Connection {
                state: dmodel::ConnectionState::LoggedOut,
            })
            .await;
            let heard: Vec<_> = rt.inner.lock().expect("lock").events.drain(..).collect();
            assert_eq!(
                heard,
                [Connection::WaitingForNetwork, Connection::LoggedOut]
                    .map(|state| LiveEvent::Connection { state })
            );
            assert!(root.join("dc-1").join(LOGGED_OUT_FILE).exists());
            let _ = tokio::fs::remove_dir_all(&root).await;
        });
    }

    #[test]
    fn a_file_number_used_again_after_a_restart_names_another_copy() {
        let dir = Path::new("/accounts/dc-1");
        let photo = "https://cdn.discordapp.com/attachments/10/11/image.png";
        let other = "https://cdn.discordapp.com/attachments/10/12/image.png";

        let mut before = AccountInner::new(BTreeMap::new());
        let first = before.register_file(&format!("{photo}?ex=1&hm=a"), "image.png");
        let kept = file_copy_path(dir, &before, first).expect("registered");

        // A restart numbers files from 1 again.
        let mut after = AccountInner::new(BTreeMap::new());
        let again = after.register_file(&format!("{other}?ex=1&hm=b"), "image.png");
        assert_eq!(first, again);
        assert_ne!(file_copy_path(dir, &after, again), Some(kept.clone()));

        // The same attachment behind a refreshed signed link is the same copy.
        let refreshed = after.register_file(&format!("{photo}?ex=2&hm=c"), "image.png");
        assert_eq!(file_copy_path(dir, &after, refreshed), Some(kept.clone()));

        // Never the earlier cache's `{n}_{name}` copies.
        assert!(!kept.starts_with(dir.join(OLD_CACHE_DIR)));
        assert_ne!(kept.file_name(), Some(std::ffi::OsStr::new("1_image.png")));
    }

    #[test]
    fn maps_discord_forum_dialog_group_previews() {
        let mut inner = AccountInner::new(BTreeMap::from([("100".into(), "hello draft".into())]));
        let dialog = dmodel::ChatPreview {
            id: "100".into(),
            title: "Alice".into(),
            kind: dmodel::ChatKind::Dialog,
            last_message_id: Some("1500000000000000004".into()),
            date: 1_776_000_000,
            unread: true,
            mentions: 0,
            muted: false,
            icon_url: Some("https://cdn.discordapp.com/avatars/20/abc.png?size=128".into()),
            recipient_ids: vec!["20".into()],
            topics: Vec::new(),
        };
        let p_dialog = convert_preview("dc-1", &dialog, &mut inner);
        assert_eq!(p_dialog.id, "dc-1:100");
        assert_eq!(p_dialog.kind, ChatKind::Dialog);
        assert!(!p_dialog.forum);
        assert_eq!(p_dialog.unread, 1);
        assert_eq!(p_dialog.draft, "hello draft");
        assert_eq!(p_dialog.order, "1776000000");
        assert!(p_dialog.photo.is_some());

        let forum = dmodel::ChatPreview {
            id: "200".into(),
            title: "Dev Server".into(),
            kind: dmodel::ChatKind::Forum,
            last_message_id: Some("1500000000000000005".into()),
            date: 1_776_000_001,
            unread: false,
            mentions: 0,
            muted: true,
            icon_url: None,
            recipient_ids: Vec::new(),
            topics: vec![dmodel::Topic {
                id: "201".into(),
                forum_id: "200".into(),
                name: "general".into(),
                description: String::new(),
                category: None,
                position: 0,
                kind: dmodel::TopicKind::Text,
                last_message_id: Some("1500000000000000005".into()),
                last_read_message_id: Some("1500000000000000005".into()),
                unread: false,
                mentions: 0,
                muted: false,
            }],
        };
        let p_forum = convert_preview("dc-1", &forum, &mut inner);
        assert_eq!(p_forum.id, "dc-1:200");
        assert_eq!(p_forum.kind, ChatKind::Group);
        assert!(p_forum.forum);
        assert!(p_forum.muted);

        let topic = convert_topic(&forum.topics[0], &mut inner);
        assert_eq!(topic.info.id, 1);
        assert_eq!(topic.info.name, "general");
        assert!(topic.info.general);
        assert_eq!(inner.topic_snowflake(1).as_deref(), Some("201"));
    }

    #[test]
    fn converts_message_with_voice_waveform_and_caption() {
        let mut inner = AccountInner::new(BTreeMap::new());
        let msg = dmodel::Message {
            id: "9001".into(),
            chat_id: "100".into(),
            topic_id: None,
            text: "check this".into(),
            outgoing: true,
            date: 1_776_000_000,
            edited: true,
            edited_date: Some(1_776_000_010),
            pinned: false,
            sender: dmodel::Sender {
                id: "10".into(),
                name: "Me".into(),
                username: "me".into(),
                avatar_url: None,
            },
            reply: Some(dmodel::Reply {
                message_id: "9000".into(),
                target_id: Some("100".into()),
                sender: "Alice".into(),
                text: "ping".into(),
            }),
            media: vec![dmodel::Media {
                id: "att1".into(),
                kind: dmodel::MediaKind::Voice,
                url: "https://cdn.discordapp.com/attachments/100/att1/voice.ogg".into(),
                proxy_url: None,
                filename: "voice.ogg".into(),
                mime: "audio/ogg; codecs=opus".into(),
                size: 1234,
                width: None,
                height: None,
                duration_secs: Some(3.6),
                waveform: vec![0, 128, 255],
                spoiler: false,
            }],
            reactions: vec![dmodel::Reaction {
                emoji: "🔥".into(),
                count: 1,
                chosen: true,
                custom_id: None,
            }],
        };

        let core = convert_message(&msg, None, &mut inner);
        assert_eq!(core.id, "9001");
        assert!(core.outgoing);
        assert!(core.edited);
        assert_eq!(core.reply.as_ref().expect("reply").message_id, "9000");
        let media = core.media.expect("media");
        assert_eq!(media.kind, MediaKind::Voice);
        assert_eq!(media.mime, "audio/ogg");
        assert_eq!(media.duration, 4);
        assert_eq!(media.caption, "check this");
        assert_eq!(media.waveform, vec![0, 16, 31]);

        let updated = inner
            .apply_reaction_delta("9001", "🔥", None, false, true)
            .expect("delta");
        assert_eq!(updated.len(), 1);
        assert_eq!(updated[0].count, 2);
        assert!(updated[0].chosen);

        let removed = inner
            .apply_reaction_delta("9001", "🔥", None, true, false)
            .expect("delta");
        assert_eq!(removed.len(), 1);
        assert_eq!(removed[0].count, 1);
        assert!(!removed[0].chosen);
    }

    #[test]
    fn unpacks_telegram_5bit_waveform_to_discord_8bit() {
        // 4 samples: 0, 15, 31, 8 packed LSB-first at 5 bits each:
        // bits: 00000 | 01111 | 11111 | 01000 = 20 bits -> 3 bytes (0xE0, 0x7D, 0x04)
        let samples = [0u8, 15, 31, 8];
        let mut packed = [0u8; 3];
        for (i, &s) in samples.iter().enumerate() {
            let bit = i * 5;
            let val = u16::from(s) << (bit % 8);
            packed[bit / 8] |= (val & 0xff) as u8;
            if bit / 8 + 1 < packed.len() {
                packed[bit / 8 + 1] |= (val >> 8) as u8;
            }
        }
        let b64 = STANDARD.encode(packed);
        let decoded = unpack_telegram_waveform_to_discord(&b64).expect("waveform");
        assert_eq!(&decoded[..4], &[0, 123, 255, 66]);
    }

    #[test]
    fn validates_account_ids_and_part_names() {
        assert!(valid_account_id("account2").is_ok());
        assert!(valid_account_id("a1b2-c3_d4").is_ok());
        assert!(valid_account_id("../etc").is_err());
        assert!(valid_account_id("").is_err());

        let dir = Path::new("/tmp/dc");
        assert!(part_path(dir, "12345-0").is_some());
        assert!(part_path(dir, "../session.json").is_none());
        assert!(part_path(dir, "abc").is_none());
    }
}
