// The tests run natively only (clippy.toml).
#![cfg_attr(test, allow(clippy::disallowed_methods))]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::Value;
use tdlib_rs::enums::{self, AuthorizationState, ChatType, MessageContent, Update};
use tdlib_rs::{functions, types};
use tokio::sync::{mpsc, watch};

/// A timing line for the app's log (logcat on Android, stderr on the
/// desktop): what a send did and how long it took. Ids, sizes and times
/// only, never message contents. Not in the browser, where stderr is the
/// page's console.
macro_rules! diag {
    ($($arg:tt)*) => {{
        #[cfg(not(any(target_os = "emscripten", test)))]
        eprintln!("crm-chat: {}", format_args!($($arg)*));
        // Elsewhere the values still count as used.
        #[cfg(any(target_os = "emscripten", test))]
        let _ = || {
            let _ = format_args!($($arg)*);
        };
    }};
}
pub(crate) use diag;

mod actions;
mod article;
mod backfill;
mod bio;
mod bots;
mod chat_view;
mod chats;
mod clone;
mod details;
mod devices;
mod enrich;
mod extras;
#[cfg(not(target_os = "emscripten"))]
pub mod fatal;
mod forums;
mod history;
mod join;
mod kept;
mod link_preview;
pub mod linked;
mod live;
mod marks;
mod media;
mod mute;
pub mod network;
mod origin;
mod outbox;
mod own_details;
mod own_photos;
mod parts;
mod password;
mod people;
mod places;
mod polls;
mod privacy;
mod profile;
mod proxy;
#[cfg(test)]
mod proxy_trace;
mod push;
#[cfg(not(target_os = "emscripten"))]
pub mod quit;
mod readers;
mod refusals;
mod renewal;
mod rich;
mod rights;
mod rooms;
mod rt;
mod schedule;
mod search;
mod secrets;
mod service;
mod speech;
mod stickers;
mod storage;
mod themes;
mod threads;
mod typing;

pub use actions::{MessageActions, Translation};
pub use crm_chat_core::{FcmToken, Notice, NoticeGroup, PushAddress, WebPushAddress};
pub use details::{DetailsFile, DetailsForward, DetailsPeer, MessageDetails};
pub use join::{parse_link, ChatLink, InviteInfo, Joined, LinkTarget, Membership};
pub use live::{Connection, Folder, LiveEvent, Presence};
pub use media::UPLOADS;
pub use media::{
    decode_waveform, encode_waveform, Destruct, Media, MediaKind, Upload, UploadThumbnail,
};
pub use network::Telegram;
pub use origin::{ForwardOrigin, ForwardTarget};
pub use polls::{NewPoll, Poll, PollOption};
pub use profile::{ChatProfile, SavedTopic, SharedCount, SharedKind, SharedPage};
pub use rich::{BigEmoji, CustomEmoji, Entity, EntityKind};
pub use schedule::{Schedule, SendOptions};
pub use search::{FoundChat, FoundMessage};
pub use stickers::{StickerItem, StickerPack};
pub use threads::{CommentThread, ForumTopic, TopicInfo, TopicPage, TopicState};
pub use typing::{Activity, ChatActivity};
// The page model lives in crates/core; these keep `crm_chat_telegram::X`
// naming every type the shells pass to the page.
pub use crm_chat_core::{
    Account, AuthStep, Chat, ChatKind, ChatPreview, Forward, Later, LaterChange, LaterFile,
    Message, Network, One, Reach, Reaction, Receipt, Reminder, Reply, Sender, Sending,
};

/// Browser only: runs a queued task that may suspend on the file system. The
/// module's `crm_run_suspendable` export calls this; see `rt.rs`.
#[cfg(target_os = "emscripten")]
pub use rt::run_suspendable_task;

/// Browser only: runs `work` on a stack that may suspend on the file system.
/// See `rt.rs`.
#[cfg(target_os = "emscripten")]
pub use rt::blocking;

/// Browser only: the future's result, if it comes in time. See `rt.rs`.
#[cfg(target_os = "emscripten")]
pub use rt::within;

/// Browser only: wakes the receive loop; called on every WebSocket event.
#[cfg(target_os = "emscripten")]
pub use rt::socket_activity;

/// What a reply quotes when the message it answers was deleted for everyone.
pub(crate) const DELETED_REPLY: &str = "Deleted message";
/// What a reply quotes when it answers a story.
pub(crate) const STORY_REPLY: &str = "Story";
const OPEN_TIMEOUT: Duration = Duration::from_secs(30);
const STEP_TIMEOUT: Duration = Duration::from_secs(60);
/// What a command gets while a new session takes its account's place.
const SWITCHING: &str = "The account is moving to its new login. Try again in a moment.";
const HISTORY_LIMIT: usize = 40;
/// Older history loads in pages of this many messages, getChatHistory's maximum.
const OLDER_PAGE: usize = 100;
const CHAT_LIMIT: i32 = 100;
/// TDLib's ids of messages Telegram has are multiples of this; a message
/// still being sent has a temporary id between two of them.
const SERVER_ID_STEP: i64 = 1 << 20;

static RECEIVER_STARTED: AtomicBool = AtomicBool::new(false);

/// TDLib defaults to verbose stderr logging, which includes phone numbers,
/// login codes, passwords, `api_hash`, and the database key. Both calls are
/// synchronous and must finish before a client exists and before `receive` runs.
fn silence_tdlib_logs() -> Result<(), String> {
    functions::set_log_verbosity_level_sync(0)
        .and_then(|()| functions::set_log_stream_sync(enums::LogStream::Empty))
        .map_err(|_| "could not silence TDLib logs".to_owned())
}

/// What Telegram calls the chat with oneself.
pub const SAVED_MESSAGES: &str = "Saved Messages";

#[derive(Debug, Clone, PartialEq, Eq)]
enum Phase {
    Opening,
    WaitPhone,
    WaitCode,
    WaitEmail,
    /// With the address as Telegram shows it, most of it hidden.
    WaitEmailCode(String),
    /// With the person's own hint, which may be empty.
    WaitPassword(String),
    WaitQr(String),
    Ready,
    Closed,
    Failed(String),
}

/// TDLib's types are large: with this, decoding them seldom needs a stack of
/// its own (third_party/tdlib-rs, payload.rs).
#[cfg(not(target_os = "emscripten"))]
const STACK: usize = 8 * 1024 * 1024;

struct Slot {
    /// Where the proxies are kept. Not the directory's parent: that one is
    /// resolved, and an account's folder may be a link to another place.
    root: PathBuf,
    directory: PathBuf,
    api_id: i32,
    api_hash: String,
    phase: watch::Sender<Phase>,
    /// Advances when Telegram publishes a new authorization state, not when
    /// poll re-reads the current one. A login request waits until the phase
    /// itself changes, so a generation bump that leaves the phase in place
    /// does not finish the wait.
    generation: u64,
    parameters_sent: bool,
    /// TDLib said Closed: it is done with the account's folder (a log out
    /// has destroyed its database by then). `Phase::Closed` comes earlier,
    /// with LoggingOut and Closing.
    closed: bool,
}

/// Taken by one call at a time.
type Turn = std::sync::Arc<tokio::sync::Mutex<()>>;

/// How long something the other side is told waits for a connection being
/// made (the app has just started, or an answer from a notification).
const CONNECTING: std::time::Duration = std::time::Duration::from_secs(15);

/// Waits up to `limit` for a connection; answers whether one stands.
async fn stands(connected: impl Fn() -> bool, limit: std::time::Duration) -> bool {
    let look = async {
        while !connected() {
            rt::sleep(std::time::Duration::from_millis(100)).await;
        }
    };
    connected() || rt::timeout(limit, look).await.is_ok()
}

struct Shared {
    /// Where ghost mode is on, for what is told late.
    ghosts: crm_chat_network::Ghosts,
    slots: Mutex<std::collections::HashMap<i32, Slot>>,
    ids: Mutex<std::collections::HashMap<String, i32>>,
    /// Each logged-in client's own user id, for telling Saved Messages apart.
    me: Mutex<std::collections::HashMap<i32, i64>>,
    /// Each client's latest connection state (`live::Connection`).
    connection: Mutex<std::collections::HashMap<i32, live::Connection>>,
    /// Each client's Telegram folders, as TDLib last reported them.
    folders: Mutex<std::collections::HashMap<i32, Vec<live::Folder>>>,
    /// The live locations each client has to move, as TDLib last listed
    /// them (`places.rs`).
    live_shares: Mutex<std::collections::HashMap<i32, Vec<places::Share>>>,
    /// What each account is in its groups and channels (`rights.rs`).
    standings: Mutex<rights::Standings>,
    /// The names of the people TDLib told of.
    people: service::People,
    /// Badges, headcounts (`rooms.rs`).
    told: rooms::Told,
    /// Saved Messages topics TDLib sent, per client (`profile.rs`).
    saved_topics: Mutex<std::collections::HashMap<i32, profile::Topics>>,
    /// Each client's active stories by the chat that posted them, as TDLib
    /// last sent them (`people.rs`).
    stories: Mutex<people::ActiveStories>,
    /// The themes a chat can have (`themes.rs`), per TDLib client.
    chat_themes: Mutex<std::collections::HashMap<i32, Vec<types::EmojiChatTheme>>>,
    /// The free tries of Telegram's speech recogniser each client has, as
    /// TDLib last named them (`speech.rs`).
    speech_trials:
        Mutex<std::collections::HashMap<i32, tdlib_rs::types::UpdateSpeechRecognitionTrial>>,
    /// Who each phone number asked about is, per client (`people.rs`): a
    /// number is asked of Telegram once.
    phones: Mutex<people::Phones>,
    /// Texts of messages this client has shown, to keep what an edit or a
    /// delete replaces (see `history.rs`).
    history: Mutex<history::Seen>,
    /// Chats' histories downloading: "Go to the first message" and the
    /// background download (`backfill.rs`).
    backfill: Mutex<backfill::Registry>,
    /// When each media message this client sent was handed to TDLib, and
    /// when each upload started, by client and id: for the timing log.
    sends: Mutex<std::collections::HashMap<(i32, i64), std::time::Instant>>,
    uploads: Mutex<std::collections::HashMap<(i32, i32), std::time::Instant>>,
    /// The clients without a network, as they did not take the proxy in use
    /// (`proxy.rs`).
    unproxied: Mutex<std::collections::HashSet<i32>>,
    /// Updates waiting for the page, per TDLib client.
    live: Mutex<live::Queues>,
    /// What is unread of each forum, by its topics (`forums.rs`).
    forums: forums::Forums,
    /// Bumped whenever `live` gains an update, to wake pollers.
    live_tick: watch::Sender<u64>,
    /// The effects a message can be sent with, as TDLib last listed them,
    /// per client (`extras.rs`).
    effects: Mutex<std::collections::HashMap<i32, Vec<i64>>>,
    /// Notification groups per TDLib client (`push.rs`), kept only with
    /// `push`.
    notifications: Mutex<push::Notifications>,
    /// The push address Telegram last took for each account in this
    /// process: it keeps a session's address, so the same one is not sent
    /// again (Telegram limits `registerDevice`).
    registered: Mutex<std::collections::HashMap<String, PushAddress>>,
    /// The reaction each client's double tap gives (`chat_view.rs`).
    quick: Mutex<std::collections::HashMap<i32, String>>,
    /// The FCM token Telegram refused for good for each account's session
    /// in this process (`push::REFUSED`): it is not asked again.
    refused: Mutex<std::collections::HashMap<String, PushAddress>>,
    /// Held while a chat is being muted or unmuted (`Client::set_muted`).
    muting: Mutex<std::collections::HashMap<(i32, i64), Turn>>,
    /// Accounts logging in again from their own session (`clone.rs`).
    cloning: Mutex<std::collections::HashSet<String>>,
    /// Those whose old session is closed and whose new one is not open yet:
    /// their folder is being replaced.
    switching: Mutex<std::collections::HashSet<String>>,
    /// Logins that renewed an account here (`renewal.rs`), by the id each
    /// had. Held while one does.
    renewed: tokio::sync::Mutex<std::collections::HashMap<String, String>>,
    /// The app shows notifications: TDLib keeps them (`Client::enable_push`).
    push: AtomicBool,
    /// Counts what happened in any account (`Network::news`).
    news: crm_chat_network::news::News,
}

impl Shared {
    fn new() -> Self {
        Self {
            ghosts: crm_chat_network::Ghosts::default(),
            slots: Mutex::new(std::collections::HashMap::new()),
            standings: Mutex::default(),
            people: service::People::default(),
            told: rooms::Told::default(),
            ids: Mutex::new(std::collections::HashMap::new()),
            me: Mutex::new(std::collections::HashMap::new()),
            live_shares: Mutex::default(),
            effects: Mutex::default(),
            connection: Mutex::new(std::collections::HashMap::new()),
            folders: Mutex::new(std::collections::HashMap::new()),
            saved_topics: Mutex::new(std::collections::HashMap::new()),
            stories: Mutex::default(),
            chat_themes: Mutex::default(),
            speech_trials: Mutex::default(),
            phones: Mutex::default(),
            quick: Mutex::default(),
            history: Mutex::new(history::Seen::default()),
            backfill: Mutex::new(backfill::Registry::default()),
            sends: Mutex::new(std::collections::HashMap::new()),
            uploads: Mutex::new(std::collections::HashMap::new()),
            unproxied: Mutex::default(),
            live: Mutex::new(std::collections::HashMap::new()),
            forums: forums::Forums::default(),
            live_tick: watch::Sender::new(0),
            notifications: Mutex::new(std::collections::HashMap::new()),
            registered: Mutex::new(std::collections::HashMap::new()),
            refused: Mutex::new(std::collections::HashMap::new()),
            muting: Mutex::default(),
            cloning: Mutex::new(std::collections::HashSet::new()),
            switching: Mutex::new(std::collections::HashSet::new()),
            renewed: tokio::sync::Mutex::new(std::collections::HashMap::new()),
            push: AtomicBool::new(false),
            news: crm_chat_network::news::News::default(),
        }
    }
}

/// Applies one TDLib update: authorization moves the login phase, the rest
/// may be queued for the page.
async fn handle_update(shared: &Shared, client_id: i32, update: Update) {
    match update {
        Update::AuthorizationState(update) => {
            apply_authorization(shared, client_id, update.authorization_state).await;
        }
        Update::ChatActiveStories(update) => {
            people::record(shared, client_id, update.active_stories);
        }
        Update::EmojiChatThemes(update) => {
            shared
                .chat_themes
                .lock()
                .expect("chat themes")
                .insert(client_id, update.chat_themes);
        }
        Update::SpeechRecognitionTrial(trial) => {
            shared
                .speech_trials
                .lock()
                .expect("speech trials")
                .insert(client_id, trial);
        }
        update => {
            service::record(shared, &update);
            rooms::record(shared, client_id, &update);
            forums::record(shared, client_id, &update);
            if let Some(chat_id) = rights::record(shared, client_id, &update) {
                live::rights_changed(shared, client_id, chat_id);
            }
            if let Some(update) = push::record(shared, client_id, update) {
                live::record(shared, client_id, update);
            }
        }
    }
}

pub struct Client {
    root: PathBuf,
    shared: Arc<Shared>,
    #[cfg(not(target_os = "emscripten"))]
    _runtime: Option<tokio::runtime::Runtime>,
}

pub fn database_root_from(data_home: &Path) -> PathBuf {
    data_home.join("app.crmchat.desktop").join("tdlib")
}

pub fn database_root() -> PathBuf {
    if let Ok(override_dir) = std::env::var("CRM_CHAT_TDLIB_DIR") {
        if !override_dir.is_empty() {
            return PathBuf::from(override_dir);
        }
    }
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let home = std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_default();
            home.join(".local").join("share")
        });
    database_root_from(&data_home)
}

/// Opens a throwaway TDLib database and asks Telegram for a QR login.
/// Success means the application credentials were accepted. The login link is
/// not returned. The temporary database is deleted.
pub async fn prove_application_credentials(api_id: i32, api_hash: &str) -> Result<(), String> {
    let root = std::env::temp_dir().join(format!("crm-chat-tdlib-prove-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let client = Client::open(root.clone())?;
    let step = client.begin_qr("probe", api_id, api_hash).await;
    let _ = client.logout("probe").await;
    let _ = std::fs::remove_dir_all(&root);
    match step {
        Ok(AuthStep::Qr { .. } | AuthStep::Authorized { .. } | AuthStep::Password { .. }) => Ok(()),
        Ok(AuthStep::Code { .. } | AuthStep::Email { .. } | AuthStep::EmailCode { .. }) => {
            Err("Telegram asked for a code during a QR check".into())
        }
        Ok(AuthStep::Window { .. } | AuthStep::Emoji { .. } | AuthStep::PairCode { .. }) => {
            Err("Telegram has no login window".into())
        }
        Err(error) => Err(error),
    }
}

/// A chat's kind; `me` is the account's own user id, whose private chat is
/// Saved Messages.
pub fn chat_kind(chat_type: &ChatType, me: i64) -> ChatKind {
    match chat_type {
        ChatType::Private(private) if private.user_id == me => ChatKind::Saved,
        ChatType::Private(_) | ChatType::Secret(_) => ChatKind::Dialog,
        ChatType::BasicGroup(_) => ChatKind::Group,
        ChatType::Supergroup(supergroup) if supergroup.is_channel => ChatKind::Channel,
        ChatType::Supergroup(_) => ChatKind::Group,
    }
}

/// The desktop `Authorized` value is `{_tag: "Authorized", account}` with the
/// account id, title, and chats nested. Code and Password carry a top-level id.
/// Authorized does not.
pub fn require_desktop_authorized(account: &Account) -> Result<(), String> {
    let value = serde_json::to_value(&AuthStep::Authorized {
        account: account.clone(),
    })
    .map_err(|_| "could not encode Authorized".to_owned())?;
    let step = value
        .as_object()
        .ok_or("Authorized is not an object".to_owned())?;
    if step.len() != 2 || step.get("_tag").and_then(Value::as_str) != Some("Authorized") {
        return Err("desktop auth step is not Authorized".into());
    }
    let encoded = step
        .get("account")
        .and_then(Value::as_object)
        .ok_or("Authorized is missing the account".to_owned())?;
    // id, title, network, chats, user, handle, reach and added
    // (crm_chat_core::Account).
    if encoded.len() != 8 {
        return Err("Authorized account does not match the desktop shape".into());
    }
    if encoded.get("network").and_then(Value::as_str) != Some(Network::Telegram.as_str()) {
        return Err("Authorized account is not a Telegram account".into());
    }
    let id = encoded
        .get("id")
        .and_then(Value::as_str)
        .ok_or("Authorized account id is missing".to_owned())?;
    if id != account.id || valid_account_id(id).is_err() {
        return Err("Authorized account id is not a local identifier".into());
    }
    let title = encoded
        .get("title")
        .and_then(Value::as_str)
        .ok_or("Authorized account has no title".to_owned())?;
    if title.is_empty() || title != account.title {
        return Err("Authorized account has no title".into());
    }
    let chats = encoded
        .get("chats")
        .and_then(Value::as_array)
        .ok_or("Authorized account has no chats".to_owned())?;
    if chats.len() != account.chats.len() {
        return Err("Authorized chats do not match the desktop shape".into());
    }
    for (chat, expected) in chats.iter().zip(&account.chats) {
        let chat = chat
            .as_object()
            .ok_or("Authorized chat does not match the desktop shape".to_owned())?;
        if chat.len() != 3 {
            return Err("Authorized chat does not match the desktop shape".into());
        }
        let chat_id = chat
            .get("id")
            .and_then(Value::as_str)
            .ok_or("Authorized chat id is missing".to_owned())?;
        let chat_title = chat
            .get("title")
            .and_then(Value::as_str)
            .ok_or("Authorized chat has no title".to_owned())?;
        let kind = chat
            .get("kind")
            .and_then(Value::as_str)
            .ok_or("Authorized chat kind is missing".to_owned())?;
        if chat_id != expected.id || chat_title != expected.title || chat_title.is_empty() {
            return Err("Authorized chat does not match the desktop shape".into());
        }
        chat_tdlib_id(&account.id, chat_id)?;
        let expected_kind = match expected.kind {
            ChatKind::Dialog => "Dialog",
            ChatKind::Group => "Group",
            ChatKind::Channel => "Channel",
            ChatKind::Saved => "Saved",
        };
        if kind != expected_kind {
            return Err("Authorized chat kind is not a desktop kind".into());
        }
    }
    Ok(())
}

fn valid_account_id(id: &str) -> Result<(), String> {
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

/// A session as all the account's sessions name it.
fn session_name(session: &types::Session) -> String {
    format!("{}:{}", session.log_in_date, session.device_model)
}

/// Keeps Telegram's upper-case error codes. Free-text messages can echo
/// request contents, so they become `REQUEST_FAILED`.
fn public_error(error: types::Error) -> String {
    // A flood wait names itself, so a caller can tell it from a refusal.
    if let Some(wait) = backfill::retry_after(&error) {
        return format!("FLOOD_WAIT_{}", wait.as_secs());
    }
    let message = error.message;
    if !message.is_empty()
        && message.chars().all(|character| {
            character.is_ascii_uppercase() || character.is_ascii_digit() || character == '_'
        })
    {
        message
    } else {
        "REQUEST_FAILED".into()
    }
}
fn apply_refreshed_phase(phase: &watch::Sender<Phase>, next: Phase) {
    if phase.borrow().clone() != next {
        publish(phase, next);
    }
}

fn publish(phase: &watch::Sender<Phase>, next: Phase) {
    // send() discards the value when no one is subscribed. ensure() drops the
    // initial receiver, and poll does not subscribe, so Ready never replaced
    // WaitQr. send_replace keeps the value for the next borrow.
    phase.send_replace(next);
}

fn publish_authorization(slot: &mut Slot, next: Phase) {
    // Bump before send_replace so a waiter woken by changed() reads the new
    // generation.
    slot.generation += 1;
    publish(&slot.phase, next);
}

fn phase_from_authorization(state: AuthorizationState) -> Phase {
    match state {
        AuthorizationState::WaitTdlibParameters => Phase::Opening,
        AuthorizationState::WaitPhoneNumber => Phase::WaitPhone,
        AuthorizationState::WaitCode(_) => Phase::WaitCode,
        AuthorizationState::WaitPassword(password) => Phase::WaitPassword(password.password_hint),
        AuthorizationState::WaitOtherDeviceConfirmation(confirmation) => {
            Phase::WaitQr(confirmation.link)
        }
        AuthorizationState::Ready => Phase::Ready,
        AuthorizationState::Closed
        | AuthorizationState::Closing
        | AuthorizationState::LoggingOut => Phase::Closed,
        AuthorizationState::WaitEmailAddress(_) => Phase::WaitEmail,
        AuthorizationState::WaitEmailCode(wait) => {
            Phase::WaitEmailCode(wait.code_info.email_address_pattern)
        }
        AuthorizationState::WaitRegistration(_) => {
            Phase::Failed("Create your Telegram account in an official app first.".into())
        }
        AuthorizationState::WaitPremiumPurchase(_) => Phase::Failed(
            "Telegram asks for Telegram Premium to send this number a code. Log in by QR code, or in an official app first."
                .into(),
        ),
    }
}

impl Client {
    pub fn open(root: PathBuf) -> Result<Self, String> {
        if RECEIVER_STARTED.swap(true, Ordering::SeqCst) {
            return Err("TDLib receiver is already running".into());
        }
        // The receive thread is spawned only after every fallible step below.
        // Clearing the flag on error lets a later open try again.
        match Self::open_receiver(root) {
            Ok(client) => Ok(client),
            Err(error) => {
                RECEIVER_STARTED.store(false, Ordering::SeqCst);
                Err(error)
            }
        }
    }

    /// In the browser `root` is the directory the host mounted the Origin
    /// Private File System at, so it already exists. Creating it here would
    /// touch the file system outside a suspendable task.
    #[cfg(target_os = "emscripten")]
    fn open_receiver(root: PathBuf) -> Result<Self, String> {
        silence_tdlib_logs()?;
        let shared = Arc::new(Shared::new());
        // Same shape as native: the receiver decodes, a task applies.
        let (tx, mut rx) = mpsc::unbounded_channel::<(Update, i32)>();
        let handler = Arc::clone(&shared);
        rt::spawn_local(async move {
            while let Some((update, client_id)) = rx.recv().await {
                handle_update(&handler, client_id, update).await;
            }
        });
        rt::spawn_receiver(move |payload| {
            if let Some(update) = tdlib_rs::decode_incoming(&payload) {
                let _ = tx.send(update);
            }
        });
        Ok(Self { root, shared })
    }

    #[cfg(not(target_os = "emscripten"))]
    #[allow(clippy::disallowed_methods)]
    fn open_receiver(root: PathBuf) -> Result<Self, String> {
        silence_tdlib_logs()?;
        std::fs::create_dir_all(&root)
            .map_err(|_| "could not create the TDLib directory".to_owned())?;
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_stack_size(STACK)
            .enable_time()
            .build()
            .map_err(|_| "could not start the Telegram runtime".to_owned())?;
        let shared = Arc::new(Shared::new());
        let (tx, mut rx) = mpsc::channel::<(Update, i32)>(256);
        let handler = Arc::clone(&shared);
        runtime.spawn(async move {
            while let Some((update, client_id)) = rx.recv().await {
                handle_update(&handler, client_id, update).await;
            }
        });
        quit::prepare();
        let receiver = std::thread::Builder::new()
            .name("tdlib-receive".into())
            .stack_size(STACK)
            .spawn(move || {
                let mut clients = quit::Clients::default();
                while !quit::quitting() {
                    if let Some(update) = tdlib_rs::receive() {
                        clients.see(&update);
                        if tx.blocking_send(update).is_err() {
                            break;
                        }
                    }
                }
                if quit::quitting() {
                    clients.close();
                }
            })
            .map_err(|_| "could not start TDLib".to_owned())?;
        quit::keep(receiver);
        Ok(Self {
            root,
            shared,
            _runtime: Some(runtime),
        })
    }
}

#[cfg(not(target_os = "emscripten"))]
impl Drop for Client {
    fn drop(&mut self) {
        if let Some(runtime) = self._runtime.take() {
            std::thread::spawn(move || drop(runtime)).join().ok();
        }
    }
}

impl Client {
    pub fn root(&self) -> &Path {
        &self.root
    }

    pub async fn begin_phone(
        &self,
        id: &str,
        api_id: i32,
        api_hash: &str,
        phone: &str,
    ) -> Result<AuthStep, String> {
        let client_id = self.ensure(id, api_id, api_hash).await?;
        self.wait_until(client_id, OPEN_TIMEOUT, |_, phase| {
            matches!(phase, Phase::WaitPhone | Phase::Ready | Phase::Failed(_))
        })
        .await?;
        if matches!(self.phase(client_id), Phase::Ready) {
            return self.authorized(id, client_id).await;
        }
        let seen = self.phase(client_id);
        functions::set_authentication_phone_number(phone.to_owned(), None, client_id)
            .await
            .map_err(public_error)?;
        self.step_after_request(id, client_id, seen).await
    }

    pub async fn begin_qr(
        &self,
        id: &str,
        api_id: i32,
        api_hash: &str,
    ) -> Result<AuthStep, String> {
        let client_id = self.ensure(id, api_id, api_hash).await?;
        self.wait_until(client_id, OPEN_TIMEOUT, |_, phase| {
            matches!(
                phase,
                Phase::WaitPhone | Phase::WaitQr(_) | Phase::Ready | Phase::Failed(_)
            )
        })
        .await?;
        if matches!(self.phase(client_id), Phase::Ready) {
            return self.authorized(id, client_id).await;
        }
        if matches!(self.phase(client_id), Phase::WaitQr(_)) {
            return self.step_from_phase(id, client_id).await;
        }
        let seen = self.phase(client_id);
        functions::request_qr_code_authentication(Vec::new(), client_id)
            .await
            .map_err(public_error)?;
        self.step_after_request(id, client_id, seen).await
    }

    /// The code Telegram sent: to the account's e-mail address where the
    /// login stands there, else to its app or phone.
    pub async fn submit_code(&self, id: &str, code: &str) -> Result<AuthStep, String> {
        let client_id = self.client_id(id)?;
        let seen = self.phase(client_id);
        if matches!(seen, Phase::WaitEmailCode(_)) {
            let code = types::EmailAddressAuthenticationCode {
                code: code.trim().to_owned(),
            };
            functions::check_authentication_email_code(
                enums::EmailAddressAuthentication::Code(code),
                client_id,
            )
            .await
        } else {
            functions::check_authentication_code(code.to_owned(), client_id).await
        }
        .map_err(public_error)?;
        self.step_after_request(id, client_id, seen).await
    }

    /// The e-mail address Telegram sends this account's codes to from now
    /// on; it sends one there at once.
    pub async fn submit_email(&self, id: &str, address: &str) -> Result<AuthStep, String> {
        let client_id = self.client_id(id)?;
        let seen = self.phase(client_id);
        functions::set_authentication_email_address(address.trim().to_owned(), client_id)
            .await
            .map_err(public_error)?;
        self.step_after_request(id, client_id, seen).await
    }

    pub async fn submit_password(&self, id: &str, password: &str) -> Result<AuthStep, String> {
        let client_id = self.client_id(id)?;
        let seen = self.phase(client_id);
        functions::check_authentication_password(password.to_owned(), client_id)
            .await
            .map_err(public_error)?;
        self.step_after_request(id, client_id, seen).await
    }

    /// Confirms a QR login started on another client. The link is not logged.
    pub async fn confirm_qr(&self, id: &str, link: &str) -> Result<(), String> {
        if !link.starts_with("tg://login") {
            return Err("QR login link was not accepted".into());
        }
        let client_id = self.client_id(id)?;
        functions::confirm_qr_code_authentication(link.to_owned(), client_id)
            .await
            .map_err(public_error)?;
        Ok(())
    }

    /// This session, as the account's other sessions see it. Telegram
    /// gives a session its own id as 0 (the id is the authorization's
    /// hash, which only the others are told), so it is named by what every
    /// session sees alike: when it logged in and on which device,
    /// `<log_in_date>:<device_model>`.
    pub async fn this_session(&self, id: &str) -> Result<String, String> {
        let client_id = self.ready_client(id)?;
        let enums::Sessions::Sessions(sessions) = functions::get_active_sessions(client_id)
            .await
            .map_err(public_error)?;
        sessions
            .sessions
            .iter()
            .find(|session| session.is_current)
            .map(session_name)
            .ok_or_else(|| "Telegram lists no current session".to_owned())
    }

    /// Ends another of the account's sessions (`terminateSession`), named
    /// as [`this_session`](Self::this_session) names it there.
    pub async fn end_session(&self, id: &str, session: &str) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let enums::Sessions::Sessions(sessions) = functions::get_active_sessions(client_id)
            .await
            .map_err(public_error)?;
        let found = sessions
            .sessions
            .iter()
            .find(|other| !other.is_current && session_name(other) == session)
            .ok_or_else(|| format!("no other session of the account is {session}"))?;
        functions::terminate_session(found.id, client_id)
            .await
            .map_err(public_error)
    }

    pub async fn poll(&self, id: &str) -> Result<AuthStep, String> {
        let client_id = self.client_id(id)?;
        let _ = rt::timeout(Duration::from_secs(2), self.refresh_phase(client_id)).await;
        self.step_from_phase(id, client_id).await
    }

    pub async fn load_account(&self, id: &str) -> Result<Account, String> {
        let client_id = self.client_id(id)?;
        if !matches!(self.phase(client_id), Phase::Ready) {
            return Err("account is not logged in".into());
        }
        self.push_ready(id, client_id).await;
        self.read_account(id, client_id).await
    }

    /// A page of a chat's history, oldest first. With `before` unset it is the
    /// newest `HISTORY_LIMIT` messages; with `before` (a message id from an
    /// earlier page) it is up to `OLDER_PAGE` messages older than that one.
    /// An empty page means the start of the chat was reached.
    pub async fn messages(
        &self,
        id: &str,
        chat_id: &str,
        before: Option<&str>,
    ) -> Result<Vec<Message>, String> {
        if let Some(thread) = threads::Thread::of(chat_id) {
            return self.thread_messages(id, chat_id, thread, before).await;
        }
        let client_id = self.client_id(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let (limit, mut from_message_id) = match before {
            None => (HISTORY_LIMIT, 0),
            Some(before) => (
                OLDER_PAGE,
                before
                    .parse::<i64>()
                    .map_err(|_| "message id is not a Telegram id".to_owned())?,
            ),
        };
        // getChatHistory includes `from_message_id` itself and may answer with
        // fewer messages than asked (only what it has cached), so page backwards
        // until `limit` or an empty page, skipping messages already seen.
        let mut seen: std::collections::HashSet<String> =
            before.map(str::to_owned).into_iter().collect();
        let mut parsed: Vec<Message> = Vec::new();
        while parsed.len() < limit {
            let remaining = i32::try_from(limit - parsed.len()).unwrap_or(1);
            let enums::Messages::Messages(page) = functions::get_chat_history(
                td_chat_id,
                from_message_id,
                0,
                remaining,
                false,
                client_id,
            )
            .await
            .map_err(public_error)?;
            let count = parsed.len();
            for message in page.messages.into_iter().flatten().map(message_from_td) {
                if seen.insert(message.id.clone()) {
                    parsed.push(message);
                }
            }
            if parsed.len() == count {
                break;
            }
            let Some(oldest) = parsed.last().and_then(|m| m.id.parse::<i64>().ok()) else {
                break;
            };
            // A message still being sent has a temporary id (not a multiple
            // of 2^20); history from it returns nothing, so page on from the
            // last real message id below it.
            from_message_id = if oldest % SERVER_ID_STEP == 0 {
                oldest
            } else {
                oldest - oldest % SERVER_ID_STEP
            };
        }
        parsed.reverse();
        // Keep every secret photo or video this client has not saved yet,
        // then show saved copies in place of (or for) what Telegram destroyed.
        for message in &parsed {
            if message
                .media
                .as_ref()
                .is_some_and(|media| media.secret && !media.kept)
            {
                if let Ok(message_id) = message.id.parse::<i64>() {
                    let _ = kept::keep(&self.root, id, td_chat_id, message_id, client_id).await;
                }
            }
        }
        let saved = kept::all(&self.root, id, td_chat_id).await;
        let page = kept::merge(parsed, saved, before.is_none());
        Ok(self
            .finish_page(id, td_chat_id, client_id, page, before.is_none())
            .await)
    }

    /// The last steps of every history page: names and reply previews,
    /// incoming messages remembered for `history.rs`, and the kept copies
    /// of edits and deletes put in.
    async fn finish_page(
        &self,
        id: &str,
        td_chat_id: i64,
        client_id: i32,
        mut page: Vec<Message>,
        newest: bool,
    ) -> Vec<Message> {
        enrich::enrich(&mut page, td_chat_id, client_id).await;
        let account_dir = self.root.join(id);
        history::remember_page(
            &self.shared.history,
            &account_dir,
            client_id,
            td_chat_id,
            &mut page,
        )
        .await;
        let mut page = history::merge(&account_dir, td_chat_id, page, newest).await;
        linked::attach(&mut page, &linked::all(&account_dir, td_chat_id).await);
        push::mark_silent(&self.shared, client_id, td_chat_id, &mut page);
        page
    }

    /// Sends a text message to a chat and returns it as TDLib first reports
    /// it: still pending, with a temporary id. A later history page carries
    /// the server id.
    pub async fn send_message(
        &self,
        id: &str,
        chat_id: &str,
        text: &str,
        reply_to: Option<&str>,
    ) -> Result<Message, String> {
        self.send_message_with(id, chat_id, text, reply_to, &SendOptions::default())
            .await
    }

    /// `send_message` without sound, or scheduled (`schedule.rs`).
    pub async fn send_message_with(
        &self,
        id: &str,
        chat_id: &str,
        text: &str,
        reply_to: Option<&str>,
        options: &SendOptions,
    ) -> Result<Message, String> {
        let client_id = self.client_id(id)?;
        if !matches!(self.phase(client_id), Phase::Ready) {
            return Err("account is not logged in".into());
        }
        let text = text.trim();
        if text.is_empty() {
            return Err("message is empty".into());
        }
        let reply = self.reply_target(id, chat_id, reply_to, options).await?;
        self.send_text(id, chat_id, text, reply, options).await
    }

    /// Sends `text` (already trimmed, not empty) as a reply to `reply_to`:
    /// a message, or a story (`people.rs`).
    pub(crate) async fn send_text(
        &self,
        id: &str,
        chat_id: &str,
        text: &str,
        reply_to: Option<enums::InputMessageReplyTo>,
        options: &SendOptions,
    ) -> Result<Message, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        // sendMessage needs the chat in TDLib's memory; getChat loads it.
        functions::get_chat(td_chat_id, client_id)
            .await
            .map_err(public_error)?;
        let content = match extras::thrown(text) {
            Some(emoji) => enums::InputMessageContent::InputMessageDice(types::InputMessageDice {
                emoji: emoji.to_owned(),
                clear_draft: true,
            }),
            None => {
                let text = rich::typed(text, client_id).await;
                let link_preview_options = match &options.link {
                    Some(choice) => Some(link_preview::options_for(choice, &text, client_id).await),
                    None => None,
                };
                enums::InputMessageContent::InputMessageText(types::InputMessageText {
                    text,
                    link_preview_options,
                    clear_draft: true,
                })
            }
        };
        let enums::Message::Message(sent) = functions::send_message(
            td_chat_id,
            threads::topic_of(chat_id),
            reply_to,
            schedule::send_options(options),
            content,
            client_id,
        )
        .await
        .map_err(public_error)?;
        let mut sent = vec![message_from_td(sent)];
        enrich::enrich(&mut sent, td_chat_id, client_id).await;
        sent.pop().ok_or_else(|| "REQUEST_FAILED".to_owned())
    }

    /// Saves a chat's unsent text as its Telegram draft, which syncs to the
    /// account's other devices. Blank text clears the draft.
    pub async fn set_draft(&self, id: &str, chat_id: &str, text: &str) -> Result<(), String> {
        let client_id = self.client_id(id)?;
        if !matches!(self.phase(client_id), Phase::Ready) {
            return Err("account is not logged in".into());
        }
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        functions::get_chat(td_chat_id, client_id)
            .await
            .map_err(public_error)?;
        let draft = (!text.trim().is_empty()).then(|| types::DraftMessage {
            reply_to: None,
            date: 0,
            content: enums::DraftMessageContent::Text(types::DraftMessageContentText {
                text: types::FormattedText {
                    text: text.to_owned(),
                    entities: Vec::new(),
                },
                link_preview_options: None,
            }),
            effect_id: 0,
            suggested_post_info: None,
        });
        functions::set_chat_draft_message(td_chat_id, threads::topic_of(chat_id), draft, client_id)
            .await
            .map_err(public_error)
    }

    /// Real-time updates for an account: waits up to 25 s for one, then
    /// returns every queued update. The page calls it in a loop.
    /// `first`: the page's first poll, answered at once with the connection
    /// state.
    pub async fn updates(&self, id: &str, first: bool) -> Result<Vec<LiveEvent>, String> {
        let client_id = self.ready_client(id)?;
        let account_dir = self.root.join(id);
        forums::open(&self.shared, &account_dir, client_id).await;
        let events = live::poll(&self.shared, id, client_id, &account_dir, first).await;
        forums::save(&self.shared, &account_dir, client_id).await;
        self.count_forums(client_id);
        Ok(events)
    }

    /// A file's bytes as base64, downloading it first if needed. Negative
    /// ids are this client's kept copies of secret media.
    pub async fn file(&self, id: &str, file_id: i32) -> Result<String, String> {
        let client_id = self.ready_client(id)?;
        let bytes = if file_id < 0 {
            valid_account_id(id)?;
            kept::bytes(&self.root, id, file_id).await?
        } else {
            media::download(file_id, client_id).await?
        };
        Ok(media::base64_encode(&bytes))
    }

    /// Where a file is, downloading it first if needed; no size limit. For a
    /// page that reads files itself (the browser, from OPFS).
    pub async fn file_path(&self, id: &str, file_id: i32) -> Result<String, String> {
        let client_id = self.ready_client(id)?;
        if file_id < 0 {
            valid_account_id(id)?;
            return Ok(kept::file_path(&self.root, id, file_id)
                .to_string_lossy()
                .into_owned());
        }
        media::local_path(file_id, client_id).await
    }

    /// Saves this client's copy of a message's secret media. Returns the
    /// message as kept, or the message itself when it has nothing to keep.
    pub async fn keep(&self, id: &str, chat_id: &str, message_id: &str) -> Result<Message, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let td_message_id = message_id
            .parse::<i64>()
            .map_err(|_| "message id is not a Telegram id".to_owned())?;
        if let Some(kept) = kept::keep(&self.root, id, td_chat_id, td_message_id, client_id).await?
        {
            return Ok(kept);
        }
        let enums::Message::Message(message) =
            functions::get_message(td_chat_id, td_message_id, client_id)
                .await
                .map_err(public_error)?;
        Ok(message_from_td(message))
    }

    /// Where the shell's link downloader (`crates/linkmedia`) puts a
    /// message's files before `keep_link_media`: the account's directory,
    /// and Telegram's chat and message ids.
    pub fn link_target(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
    ) -> Result<linked::Target, String> {
        valid_account_id(id)?;
        let chat = chat_tdlib_id(id, chat_id)?;
        let message = message_id
            .parse::<i64>()
            .map_err(|_| "message id is not a Telegram id".to_owned())?;
        Ok(linked::Target {
            account_dir: self.root.join(id),
            chat,
            message,
        })
    }

    /// Reports how far a link download is, as a file's progress under the
    /// first file's id (`linked::Target::file`), so the page's ring shows it.
    pub fn link_progress(&self, id: &str, file_id: i32, done: i64, total: i64, complete: bool) {
        let Ok(client_id) = self.client_id(id) else {
            return;
        };
        live::file_progress(
            &self.shared,
            client_id,
            LiveEvent::Progress {
                file_id,
                done,
                total,
                upload: false,
                complete,
            },
        );
    }

    /// Keeps media the shell downloaded from a message's link, its files
    /// already at `linked::file_path`. Returns the message as history
    /// will show it, with `link_media`.
    pub async fn keep_link_media(
        &self,
        id: &str,
        target: &linked::Target,
        media: crm_chat_core::LinkMedia,
    ) -> Result<Message, String> {
        let client_id = self.ready_client(id)?;
        linked::save(&target.account_dir, target.chat, target.message, &media).await?;
        let enums::Message::Message(message) =
            functions::get_message(target.chat, target.message, client_id)
                .await
                .map_err(public_error)?;
        Ok(Message {
            link_media: Some(media),
            ..message_from_td(message)
        })
    }

    /// Tells Telegram a voice or round video message was played
    /// (`openMessageContent`): it is listened to, for its sender too. Not
    /// in ghost mode (the page does not ask).
    pub async fn open_content(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
    ) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let td_message_id = message_id
            .parse::<i64>()
            .map_err(|_| "bad message id".to_owned())?;
        let opened = functions::open_message_content(td_chat_id, td_message_id, client_id);
        let telling = async { opened.await.map_err(public_error) };
        let told = self.telling(id, chat_id, client_id, telling);
        told.await.map(drop)
    }

    /// Opens secret media: Telegram starts its self-destruct timer. The copy
    /// is saved first, so this client keeps it after Telegram destroys it.
    /// Where ghost mode came on meanwhile it is only kept.
    pub async fn open_secret(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
    ) -> Result<Message, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let td_message_id = message_id
            .parse::<i64>()
            .map_err(|_| "message id is not a Telegram id".to_owned())?;
        let mut kept = kept::keep(&self.root, id, td_chat_id, td_message_id, client_id)
            .await?
            .ok_or("message has no secret media")?;
        let opened = functions::open_message_content(td_chat_id, td_message_id, client_id);
        let telling = async { opened.await.map_err(public_error) };
        let told = self.telling(id, chat_id, client_id, telling);
        if told.await?.is_none() {
            return self.keep(id, chat_id, message_id).await;
        }
        // Report the timer as TDLib now runs it.
        if let Ok(enums::Message::Message(fresh)) =
            functions::get_message(td_chat_id, td_message_id, client_id).await
        {
            if let (Some(media), Some(live)) = (kept.media.as_mut(), message_from_td(fresh).media) {
                media.destruct = live.destruct;
            }
        }
        Ok(kept)
    }

    /// Sends a photo, video, animation, sticker, voice note, video note,
    /// audio file, or document. Returns the message as TDLib queued it.
    pub async fn send_media(
        &self,
        id: &str,
        chat_id: &str,
        upload: Upload,
    ) -> Result<Message, String> {
        let part = upload.part.clone();
        let sent = self.send_staged_media(id, chat_id, upload).await;
        if sent.is_err() {
            // A part staging did not move is left over (see `parts.rs`).
            self.drop_parts(id, part.as_slice()).await;
        }
        sent
    }

    async fn send_staged_media(
        &self,
        id: &str,
        chat_id: &str,
        upload: Upload,
    ) -> Result<Message, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        functions::get_chat(td_chat_id, client_id)
            .await
            .map_err(public_error)?;
        // Staged in the account's own directory (OPFS in the browser), not a
        // temporary one, and noted in the outbox: after a reload the client
        // sends it again from there (see `outbox.rs`).
        let reply = self
            .reply_target(id, chat_id, upload.reply_to.as_deref(), &upload.options)
            .await?;
        let options = schedule::send_options(&upload.options);
        let started = std::time::Instant::now();
        let kind = upload.kind;
        let staged = media::stage(upload, &self.root.join(id)).await?;
        let bytes = media::staged_bytes(&staged).await;
        diag!(
            "send {kind:?}: {bytes} bytes staged in {} ms",
            started.elapsed().as_millis()
        );
        let sent = functions::send_message(
            td_chat_id,
            threads::topic_of(chat_id),
            reply,
            options,
            media::content(&staged, client_id).await,
            client_id,
        )
        .await;
        let enums::Message::Message(sent) = match sent {
            Ok(sent) => sent,
            Err(error) => {
                // No message names the staged file.
                outbox::forget(staged.dir).await;
                return Err(public_error(error));
            }
        };
        diag!(
            "send {kind:?}: queued as {} in {} ms",
            sent.id,
            started.elapsed().as_millis()
        );
        self.shared
            .sends
            .lock()
            .expect("sends")
            .insert((client_id, sent.id), started);
        outbox::record(outbox::Entry {
            chat_id: td_chat_id,
            message_id: sent.id,
            staged,
            retries: 0,
            replaced: Vec::new(),
        })
        .await;
        Ok(message_from_td(sent))
    }

    /// Sends photos and videos (or files, or audio) together as one album,
    /// as Telegram groups them. The first upload's `reply_to` applies.
    pub async fn send_album(
        &self,
        id: &str,
        chat_id: &str,
        uploads: Vec<Upload>,
    ) -> Result<Vec<Message>, String> {
        let parts = uploads
            .iter()
            .filter_map(|upload| upload.part.clone())
            .collect::<Vec<_>>();
        let sent = self.send_staged_album(id, chat_id, uploads).await;
        if sent.is_err() {
            self.drop_parts(id, &parts).await;
        }
        sent
    }

    async fn send_staged_album(
        &self,
        id: &str,
        chat_id: &str,
        uploads: Vec<Upload>,
    ) -> Result<Vec<Message>, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        functions::get_chat(td_chat_id, client_id)
            .await
            .map_err(public_error)?;
        let reply = match uploads.first() {
            Some(first) => {
                self.reply_target(id, chat_id, first.reply_to.as_deref(), &first.options)
                    .await?
            }
            None => None,
        };
        let options = uploads
            .first()
            .and_then(|upload| schedule::send_options(&upload.options));
        let mut staged = Vec::with_capacity(uploads.len());
        let mut failed = None;
        for upload in uploads {
            match media::stage(upload, &self.root.join(id)).await {
                Ok(one) => staged.push(one),
                Err(error) => {
                    failed = Some(error);
                    break;
                }
            }
        }
        let sent = match failed {
            Some(error) => Err(error),
            None => {
                let mut contents = Vec::with_capacity(staged.len());
                for one in &staged {
                    contents.push(media::content(one, client_id).await);
                }
                functions::send_message_album(
                    td_chat_id,
                    threads::topic_of(chat_id),
                    reply,
                    options,
                    contents,
                    client_id,
                )
                .await
                .map_err(public_error)
            }
        };
        let enums::Messages::Messages(sent) = match sent {
            Ok(sent) => sent,
            Err(error) => {
                // No message names the files staged so far.
                for one in staged {
                    outbox::forget(one.dir).await;
                }
                return Err(error);
            }
        };
        let mut messages = Vec::new();
        for (message, staged) in sent.messages.into_iter().zip(staged) {
            let Some(message) = message else {
                continue;
            };
            outbox::record(outbox::Entry {
                chat_id: td_chat_id,
                message_id: message.id,
                staged,
                retries: 0,
                replaced: Vec::new(),
            })
            .await;
            messages.push(message_from_td(message));
        }
        Ok(messages)
    }

    /// Last seen for a private chat's user; `Hidden` for groups and channels.
    pub async fn presence(&self, id: &str, chat_id: &str) -> Result<Presence, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let enums::Chat::Chat(chat) = functions::get_chat(td_chat_id, client_id)
            .await
            .map_err(public_error)?;
        let ChatType::Private(private) = chat.r#type else {
            return Ok(Presence::Hidden);
        };
        let enums::User::User(user) = functions::get_user(private.user_id, client_id)
            .await
            .map_err(public_error)?;
        Ok(live::presence(&user.status))
    }

    /// Sends again messages Telegram refused (a failed upload, a flood wait).
    pub async fn resend(
        &self,
        id: &str,
        chat_id: &str,
        message_ids: &[String],
    ) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let ids = message_ids
            .iter()
            .filter_map(|message| message.parse::<i64>().ok())
            .collect::<Vec<_>>();
        functions::resend_messages(td_chat_id, ids, None, 0, client_id)
            .await
            .map(|_| ())
            .map_err(public_error)
    }

    /// Deletes messages: for everyone with `revoke`, else only for this
    /// account (a failed send given up is deleted for everyone).
    pub async fn delete_messages(
        &self,
        id: &str,
        chat_id: &str,
        message_ids: &[String],
        revoke: bool,
    ) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let ids = message_ids
            .iter()
            .filter_map(|message| message.parse::<i64>().ok())
            .collect::<Vec<_>>();
        functions::delete_messages(td_chat_id, ids, revoke, client_id)
            .await
            .map_err(public_error)
    }

    /// Marks messages read, as when they are on screen in the open chat.
    pub async fn mark_read(
        &self,
        id: &str,
        chat_id: &str,
        message_ids: &[String],
    ) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let mut ids = message_ids
            .iter()
            .filter_map(|message| message.parse::<i64>().ok())
            .collect::<Vec<_>>();
        if ids.is_empty() {
            return Ok(());
        }
        let telling = async {
            ids.extend(threads::answered(chat_id, td_chat_id, &ids, client_id).await);
            if threads::source_of(chat_id).is_none() {
                ids.extend(schedule::went_out(td_chat_id, &ids, client_id).await);
            }
            let topic = threads::Thread::of(chat_id);
            let source = threads::source_of(chat_id);
            let upto = ids.iter().copied().max().unwrap_or(0);
            let viewed = ids.clone();
            let viewed = functions::view_messages(td_chat_id, viewed, source, true, client_id);
            viewed.await.map_err(public_error)?;
            if let Some(threads::Thread::Topic(topic)) = topic {
                self.topic_was_read(client_id, td_chat_id, topic, upto)
                    .await?;
            } else if topic.is_none() {
                self.read_in_topics(client_id, td_chat_id, &ids).await?;
            }
            Ok(())
        };
        let told = self.telling(id, chat_id, client_id, telling);
        told.await.map(drop)
    }

    /// The logged-in user: their Telegram user id and display name.
    pub async fn me(&self, id: &str) -> Result<(i64, String), String> {
        let client_id = self.ready_client(id)?;
        let enums::User::User(user) = functions::get_me(client_id).await.map_err(public_error)?;
        let name = format!("{} {}", user.first_name, user.last_name)
            .trim()
            .to_owned();
        Ok((user.id, name))
    }

    /// The private chat with a user (Saved Messages for oneself), as a
    /// namespaced chat id.
    pub async fn private_chat(&self, id: &str, user_id: i64) -> Result<String, String> {
        let client_id = self.ready_client(id)?;
        let enums::Chat::Chat(chat) = functions::create_private_chat(user_id, false, client_id)
            .await
            .map_err(public_error)?;
        Ok(format!("{id}:{}", chat.id))
    }

    /// Saved Messages, the chat with oneself, which Telegram has for every
    /// account even before anything is saved (it may not be in the chat
    /// list yet).
    pub async fn saved_messages(&self, id: &str) -> Result<Chat, String> {
        let client_id = self.ready_client(id)?;
        let enums::User::User(me) = functions::get_me(client_id).await.map_err(public_error)?;
        Ok(Chat {
            id: self.private_chat(id, me.id).await?,
            title: SAVED_MESSAGES.to_owned(),
            kind: ChatKind::Saved,
        })
    }

    /// Closes every open TDLib client and waits until each has closed, so
    /// its database directory can be removed safely. Sessions stay valid.
    pub async fn close(&self) {
        let clients = self
            .ids()
            .iter()
            .map(|(id, client_id)| (id.clone(), *client_id))
            .collect::<Vec<_>>();
        for (id, client_id) in clients {
            self.save_history(&id, client_id).await;
            let _ = functions::close(client_id).await;
            let _ = self
                .wait_until(client_id, OPEN_TIMEOUT, |_, phase| {
                    matches!(phase, Phase::Closed | Phase::Failed(_))
                })
                .await;
        }
        self.ids().clear();
    }

    /// Writes the account's remembered messages and its pending edits and
    /// deletes (`history.rs`) before its client closes: they are otherwise
    /// written at most every few seconds, and what was shown just before a
    /// close would be forgotten.
    async fn save_history(&self, id: &str, client_id: i32) {
        if valid_account_id(id).is_err() {
            return;
        }
        let kept = self
            .shared
            .live
            .lock()
            .expect("live")
            .get_mut(&client_id)
            .map(live::Queue::take_kept)
            .unwrap_or_default();
        history::save_now(&self.shared.history, &self.root.join(id), client_id, kept).await;
    }

    /// Closes one account's TDLib client, as `close` does every one's.
    pub async fn close_account(&self, id: &str) {
        let Some(client_id) = self.ids().get(id).copied() else {
            return;
        };
        self.save_history(id, client_id).await;
        let _ = functions::close(client_id).await;
        let _ = self
            .wait_until(client_id, OPEN_TIMEOUT, |_, phase| {
                matches!(phase, Phase::Closed | Phase::Failed(_))
            })
            .await;
        self.ids().remove(id);
    }

    /// How the account's connection stands now: TDLib's connection state
    /// once logged in, `LoggedOut` once Telegram asks for a phone number
    /// again.
    pub fn connection(&self, id: &str) -> Result<Connection, String> {
        let client_id = self.client_id(id)?;
        Ok(match self.phase(client_id) {
            Phase::Ready => self
                .shared
                .connection
                .lock()
                .expect("connection")
                .get(&client_id)
                .copied()
                .unwrap_or(Connection::Connecting),
            Phase::WaitPhone | Phase::Closed => Connection::LoggedOut,
            _ => Connection::Connecting,
        })
    }

    /// Where ghost mode is on (`Network::ghosts`).
    pub fn ghosts(&self) -> &crm_chat_network::Ghosts {
        &self.shared.ghosts
    }

    /// Tells the other side something in a chat (read, played, opened), or
    /// nothing once ghost mode comes on there. Only over a connection that
    /// stands: TDLib keeps what it is given without one, over restarts of
    /// the app too, tells it whenever it connects again, and takes nothing
    /// back. Whoever asked hears that it was not told, and asks again.
    async fn telling<T>(
        &self,
        id: &str,
        chat_id: &str,
        client_id: i32,
        telling: impl std::future::Future<Output = Result<T, String>>,
    ) -> Result<Option<T>, String> {
        let connected = || self.connected(client_id);
        let told = self.shared.ghosts.during(id, chat_id, async {
            if !stands(connected, CONNECTING).await {
                return Err("Telegram is not connected".to_owned());
            }
            telling.await
        });
        told.await.transpose()
    }

    /// Whether what this client sends goes out now.
    fn connected(&self, client_id: i32) -> bool {
        let connection = self.shared.connection.lock().expect("connection");
        matches!(
            connection.get(&client_id),
            Some(Connection::Ready | Connection::Updating)
        )
    }

    fn ready_client(&self, id: &str) -> Result<i32, String> {
        let client_id = self.client_id(id)?;
        if !matches!(self.phase(client_id), Phase::Ready) {
            return Err("account is not logged in".into());
        }
        Ok(client_id)
    }

    /// The last message of every chat in the main list. Call after
    /// `load_account`, which loads the list.
    pub async fn chat_previews(&self, id: &str) -> Result<Vec<ChatPreview>, String> {
        let client_id = self.client_id(id)?;
        if !matches!(self.phase(client_id), Phase::Ready) {
            return Err("account is not logged in".into());
        }
        let me = self.me_id(client_id).await;
        let account_dir = self.root.join(id);
        forums::open(&self.shared, &account_dir, client_id).await;
        // TDLib places chats in a folder once the folder's list is loaded.
        let folders = self
            .shared
            .folders
            .lock()
            .expect("folders")
            .get(&client_id)
            .cloned()
            .unwrap_or_default();
        for folder in &folders {
            let list = enums::ChatList::Folder(types::ChatListFolder {
                chat_folder_id: folder.id,
            });
            let _ = functions::load_chats(Some(list), CHAT_LIMIT, client_id).await;
        }
        let mut previews = Vec::new();
        for list in [enums::ChatList::Main, enums::ChatList::Archive] {
            let Ok(enums::Chats::Chats(chats)) =
                functions::get_chats(Some(list), CHAT_LIMIT, client_id).await
            else {
                continue;
            };
            for td_chat_id in chats.chat_ids {
                if let Ok(enums::Chat::Chat(chat)) =
                    functions::get_chat(td_chat_id, client_id).await
                {
                    let chat = mute::with_default(chat, me, client_id).await;
                    previews.extend(chat_preview(&self.shared, client_id, id, chat, me));
                }
            }
        }
        self.count_forums(client_id);
        Ok(previews)
    }

    /// The account's own user id, cached once read.
    async fn me_id(&self, client_id: i32) -> i64 {
        if let Some(me) = self.shared.me.lock().expect("me").get(&client_id).copied() {
            return me;
        }
        match functions::get_me(client_id).await {
            Ok(enums::User::User(me)) => {
                self.shared.me.lock().expect("me").insert(client_id, me.id);
                me.id
            }
            Err(_) => 0,
        }
    }

    /// Logs the account out. Once TDLib has closed, the rest of the
    /// account's folder goes too (TDLib removes only its own database):
    /// kept secret media, history downloads, parts of uploads. Otherwise
    /// every launch would open a client for it again, logged out.
    pub async fn logout(&self, id: &str) -> Result<(), String> {
        let Some(client_id) = self.ids().get(id).copied() else {
            return Ok(());
        };
        backfill::stop_client(&self.shared, client_id);
        self.stop_live_shares(id).await;
        self.forget_registered(id);
        if let Err(error) = functions::log_out(client_id).await {
            let error = public_error(error);
            if error != "REQUEST_FAILED" {
                return Err(error);
            }
        }
        let _ = self
            .wait_until(client_id, STEP_TIMEOUT, |_, phase| {
                matches!(phase, Phase::Closed | Phase::WaitPhone | Phase::Failed(_))
            })
            .await;
        let closed = self.wait_closed(client_id, OPEN_TIMEOUT).await;
        self.ids().remove(id);
        if closed {
            valid_account_id(id)?;
            let folder = self.root.join(id);
            let _ = rt::blocking(move || std::fs::remove_dir_all(folder)).await;
        }
        Ok(())
    }

    /// Waits until TDLib says a client is Closed. False when it does not in
    /// time.
    async fn wait_closed(&self, client_id: i32, timeout: Duration) -> bool {
        let deadline = std::time::Instant::now() + timeout;
        loop {
            let closed = self
                .shared
                .slots
                .lock()
                .expect("slots")
                .get(&client_id)
                .is_some_and(|slot| slot.closed);
            if closed {
                return true;
            }
            if std::time::Instant::now() >= deadline {
                return false;
            }
            rt::sleep(Duration::from_millis(100)).await;
        }
    }

    pub async fn restore(&self, api_id: i32, api_hash: &str) -> Result<Vec<Account>, String> {
        let root = self.root.clone();
        // Not while a switch renames the folders itself.
        let settled = self.shared.switching.lock().expect("switching").is_empty();
        let mut ids = rt::blocking(move || {
            if settled {
                clone::recover(&root);
            }
            std::fs::read_dir(&root).map(|entries| {
                entries
                    .filter_map(|entry| entry.ok())
                    .filter(|entry| entry.path().is_dir())
                    .filter_map(|entry| entry.file_name().into_string().ok())
                    .filter(|id| valid_account_id(id).is_ok())
                    .collect::<Vec<_>>()
            })
        })
        .await
        .map_err(|_| "could not read the TDLib directory".to_owned())?;
        ids.sort();
        self.restore_accounts(&ids, api_id, api_hash).await
    }

    /// Opens these accounts of the root alone (`restore` opens every one),
    /// and lists those that are logged in.
    pub async fn restore_accounts(
        &self,
        ids: &[String],
        api_id: i32,
        api_hash: &str,
    ) -> Result<Vec<Account>, String> {
        let mut accounts = Vec::new();
        for id in ids {
            let id = id.as_str();
            // Files a closed or reloaded page was still streaming.
            parts::clear(&self.root.join(id)).await;
            let client_id = self.ensure(id, api_id, api_hash).await?;
            let phase = self
                .wait_until(client_id, OPEN_TIMEOUT, |_, phase| {
                    matches!(phase, Phase::Ready | Phase::WaitPhone | Phase::Failed(_))
                })
                .await
                .unwrap_or(Phase::Failed("timeout".into()));
            if matches!(phase, Phase::Ready) {
                // Uploads interrupted by the restart (a page reload) start
                // over cleanly rather than through TDLib's own resume.
                outbox::recover(&self.root.join(id), client_id).await;
                self.push_ready(id, client_id).await;
                accounts.push(self.read_account(id, client_id).await?);
            }
        }
        Ok(accounts)
    }

    async fn ensure(&self, id: &str, api_id: i32, api_hash: &str) -> Result<i32, String> {
        valid_account_id(id)?;
        if api_id <= 0 || api_hash.len() != 32 {
            return Err("API_ID_INVALID".into());
        }
        // A new session is taking the account's folder (`clone.rs`).
        let deadline = std::time::Instant::now() + STEP_TIMEOUT;
        while self.switching(id) {
            if std::time::Instant::now() >= deadline {
                return Err(SWITCHING.into());
            }
            rt::sleep(Duration::from_millis(100)).await;
        }
        if let Some(client_id) = self.ids().get(id).copied() {
            return Ok(client_id);
        }
        if self.push_enabled() {
            let root = self.root.clone();
            let api_hash = api_hash.to_owned();
            rt::blocking(move || push::save_application(&root, api_id, &api_hash)).await;
        }
        // A push may open the account before `restore` has run, and a folder
        // a switch left aside must be back before a new one is made.
        let root = self.root.clone();
        let folder = root.join(id);
        rt::blocking(move || {
            if !folder.exists() {
                clone::recover(&root);
            }
            for folder in [&root, &folder] {
                let _ = crm_chat_network::whole::clear_leftovers(folder);
            }
            // The name earlier versions wrote the proxies under.
            let _ = std::fs::remove_file(root.join(".proxies.json.part"));
        })
        .await;
        self.open_folder(id, api_id, api_hash).await
    }

    /// Opens a TDLib client on `key`'s folder of the root: an account's id,
    /// or a new session that is to replace one (`clone.rs`).
    async fn open_folder(&self, key: &str, api_id: i32, api_hash: &str) -> Result<i32, String> {
        if api_id <= 0 || api_hash.len() != 32 {
            return Err("API_ID_INVALID".into());
        }
        if let Some(client_id) = self.ids().get(key).copied() {
            return Ok(client_id);
        }
        let directory = self.root.join(key);
        let directory = rt::blocking(move || {
            std::fs::create_dir_all(&directory)
                .map_err(|_| "could not create the account directory".to_owned())?;
            directory
                .canonicalize()
                .map_err(|_| "could not resolve the account directory".to_owned())
        })
        .await?;
        // In the browser the file access above yields to other tasks, which
        // may have opened this account meanwhile.
        if let Some(client_id) = self.ids().get(key).copied() {
            return Ok(client_id);
        }
        let client_id = tdlib_rs::create_client();
        let (phase, _) = watch::channel(Phase::Opening);
        self.shared.slots.lock().expect("slots").insert(
            client_id,
            Slot {
                root: self.root.clone(),
                directory,
                api_id,
                api_hash: api_hash.to_owned(),
                phase,
                generation: 0,
                parameters_sent: false,
                closed: false,
            },
        );
        self.ids().insert(key.to_owned(), client_id);
        send_parameters(&self.shared, client_id).await;
        Ok(client_id)
    }

    fn ids(&self) -> std::sync::MutexGuard<'_, std::collections::HashMap<String, i32>> {
        self.shared.ids.lock().expect("ids")
    }

    fn observed(&self, client_id: i32) -> Option<(u64, Phase)> {
        self.shared
            .slots
            .lock()
            .expect("slots")
            .get(&client_id)
            .map(|slot| (slot.generation, slot.phase.borrow().clone()))
    }

    fn phase(&self, client_id: i32) -> Phase {
        self.observed(client_id)
            .map(|(_, phase)| phase)
            .unwrap_or(Phase::Closed)
    }

    #[cfg(test)]
    fn generation(&self, client_id: i32) -> u64 {
        self.observed(client_id)
            .map(|(generation, _)| generation)
            .unwrap_or(0)
    }

    async fn refresh_phase(&self, client_id: i32) -> Result<Phase, String> {
        let state = functions::get_authorization_state(client_id)
            .await
            .map_err(public_error)?;
        if matches!(state, AuthorizationState::WaitTdlibParameters) {
            apply_authorization(&self.shared, client_id, state).await;
        } else if let Some(slot) = self.shared.slots.lock().expect("slots").get(&client_id) {
            // A re-read is not a new authorization, so the generation stays.
            // A different phase is still published: the update may have
            // been missed, and the waiter must not sit until the timeout.
            apply_refreshed_phase(&slot.phase, phase_from_authorization(state));
        }
        Ok(self.phase(client_id))
    }

    async fn wait_until(
        &self,
        client_id: i32,
        timeout: Duration,
        pred: impl Fn(u64, &Phase) -> bool,
    ) -> Result<Phase, String> {
        let deadline = std::time::Instant::now() + timeout;
        loop {
            // Subscribe before reading so a publish between the read and the
            // wait still wakes this loop.
            let (mut rx, generation, phase) = {
                let slots = self.shared.slots.lock().expect("slots");
                let slot = slots.get(&client_id).ok_or("account is not open")?;
                let phase = slot.phase.borrow().clone();
                (slot.phase.subscribe(), slot.generation, phase)
            };
            if pred(generation, &phase) {
                return Ok(phase);
            }
            if std::time::Instant::now() >= deadline {
                return Err("Telegram did not answer in time".into());
            }
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            let slice = remaining.min(Duration::from_millis(500));
            tokio::select! {
                changed = rx.changed() => {
                    if changed.is_err() {
                        return Err("account is not open".into());
                    }
                }
                () = rt::sleep(slice) => {
                    let _ = rt::timeout(slice, self.refresh_phase(client_id)).await;
                }
            }
        }
    }

    /// `seen` is the phase captured before the request was sent. The wait
    /// finishes when the phase is no longer that one. A generation bump that
    /// leaves the phase unchanged does not count, and a phase that already
    /// moved (including one recovered by `getAuthorizationState`) returns
    /// immediately instead of sitting until the timeout.
    async fn step_after_request(
        &self,
        id: &str,
        client_id: i32,
        seen: Phase,
    ) -> Result<AuthStep, String> {
        self.wait_until(client_id, STEP_TIMEOUT, move |_, phase| phase != &seen)
            .await?;
        self.step_from_phase(id, client_id).await
    }

    async fn step_from_phase(&self, id: &str, client_id: i32) -> Result<AuthStep, String> {
        match self.phase(client_id) {
            Phase::WaitCode => Ok(AuthStep::Code { id: id.to_owned() }),
            Phase::WaitEmail => Ok(AuthStep::Email { id: id.to_owned() }),
            Phase::WaitEmailCode(address) => Ok(AuthStep::EmailCode {
                id: id.to_owned(),
                address,
            }),
            Phase::WaitPassword(hint) => Ok(AuthStep::Password {
                id: id.to_owned(),
                hint,
            }),
            Phase::WaitQr(link) => Ok(AuthStep::Qr {
                id: id.to_owned(),
                link,
            }),
            Phase::Ready => self.authorized(id, client_id).await,
            Phase::Failed(error) => Err(error),
            Phase::Closed => Err("Login expired. Add the account again.".into()),
            Phase::Opening | Phase::WaitPhone => Err("Telegram is still starting".into()),
        }
    }

    async fn authorized(&self, id: &str, client_id: i32) -> Result<AuthStep, String> {
        match rt::timeout(Duration::from_secs(5), self.read_account(id, client_id)).await {
            Ok(Ok(account)) => Ok(AuthStep::Authorized { account }),
            Ok(Err(_)) | Err(_) => {
                let added = renewal::added(&self.root.join(id)).await;
                let me = self.shared.me.lock().expect("me");
                Ok(AuthStep::Authorized {
                    account: Account {
                        id: id.to_owned(),
                        title: "Telegram account".to_owned(),
                        network: Network::Telegram,
                        chats: Vec::new(),
                        user: me.get(&client_id).map(i64::to_string).unwrap_or_default(),
                        handle: String::new(),
                        reach: Reach::default(),
                        added,
                    },
                })
            }
        }
    }

    async fn read_account(&self, id: &str, client_id: i32) -> Result<Account, String> {
        let enums::User::User(me) = functions::get_me(client_id).await.map_err(public_error)?;
        let title = [me.first_name.as_str(), me.last_name.as_str()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        let title = if title.is_empty() {
            "Telegram account".to_owned()
        } else {
            title
        };
        self.shared.me.lock().expect("me").insert(client_id, me.id);
        // The main list, then the Archive. loadChats answers 404 once every
        // chat is loaded, which is not a failure.
        let mut parsed = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for list in [enums::ChatList::Main, enums::ChatList::Archive] {
            let _ = functions::load_chats(Some(list.clone()), CHAT_LIMIT, client_id).await;
            let Ok(enums::Chats::Chats(chats)) =
                functions::get_chats(Some(list), CHAT_LIMIT, client_id).await
            else {
                continue;
            };
            for td_chat_id in chats.chat_ids {
                if !seen.insert(td_chat_id) {
                    continue;
                }
                let Ok(enums::Chat::Chat(chat)) = functions::get_chat(td_chat_id, client_id).await
                else {
                    continue;
                };
                let kind = chat_kind(&chat.r#type, me.id);
                parsed.push(Chat {
                    id: format!("{id}:{td_chat_id}"),
                    title: chat_title(&chat, &kind),
                    kind,
                });
            }
        }
        let reach = renewal::reach(me.usernames.as_ref(), &me.phone_number);
        Ok(Account {
            id: id.to_owned(),
            title,
            network: Network::Telegram,
            chats: parsed,
            user: me.id.to_string(),
            handle: reach.handle(),
            reach,
            added: renewal::added(&self.root.join(id)).await,
        })
    }

    fn switching(&self, id: &str) -> bool {
        self.shared
            .switching
            .lock()
            .expect("switching")
            .contains(id)
    }

    fn client_id(&self, id: &str) -> Result<i32, String> {
        if self.switching(id) {
            return Err(SWITCHING.into());
        }
        self.ids()
            .get(id)
            .copied()
            .ok_or_else(|| "Login expired. Add the account again.".into())
    }
}

fn apply_parameter_response(shared: &Shared, client_id: i32, response: Result<(), String>) {
    let Err(error) = response else {
        return;
    };
    let mut slots = shared.slots.lock().expect("slots");
    let Some(slot) = slots.get_mut(&client_id) else {
        return;
    };
    // A second setTdlibParameters is a free-text error. Storing it as Failed
    // after WaitQr or Ready leaves poll on the QR step. A real failure is
    // still recorded while parameters have not been accepted.
    let current = slot.phase.borrow().clone();
    if matches!(current, Phase::Opening) {
        publish_authorization(slot, Phase::Failed(error));
    }
}

async fn send_parameters(shared: &Shared, client_id: i32) {
    let (root, directory, api_id, api_hash) = {
        let mut slots = shared.slots.lock().expect("slots");
        let Some(slot) = slots.get_mut(&client_id) else {
            return;
        };
        if slot.parameters_sent {
            return;
        }
        slot.parameters_sent = true;
        (
            slot.root.clone(),
            slot.directory.clone(),
            slot.api_id,
            slot.api_hash.clone(),
        )
    };
    // The proxy goes first: TDLib takes requests made before its parameters
    // while it starts (`proxy.rs`).
    let through = async {
        if !cfg!(target_os = "emscripten") {
            proxy::at_start(shared, &root, client_id).await;
        }
    };
    let ((), response) = tokio::join!(through, start(&directory, api_id, api_hash, client_id));
    apply_parameter_response(shared, client_id, response);
}

async fn start(
    directory: &Path,
    api_id: i32,
    api_hash: String,
    client_id: i32,
) -> Result<(), String> {
    match (directory.to_str(), directory.join("files").to_str()) {
        (Some(database), Some(files)) => functions::set_tdlib_parameters(
            false,
            database.to_owned(),
            files.to_owned(),
            String::new(),
            true,
            true,
            true,
            false,
            api_id,
            api_hash,
            "en".into(),
            "CRM Chat".into(),
            String::new(),
            "0.1.0".into(),
            client_id,
        )
        .await
        .map_err(public_error),
        _ => Err("the TDLib directory is not UTF-8".into()),
    }
}

async fn apply_authorization(shared: &Shared, client_id: i32, state: AuthorizationState) {
    if matches!(state, AuthorizationState::WaitTdlibParameters) {
        send_parameters(shared, client_id).await;
        return;
    }
    let closed = matches!(state, AuthorizationState::Closed);
    let phase = phase_from_authorization(state);
    if let Some(slot) = shared.slots.lock().expect("slots").get_mut(&client_id) {
        slot.closed |= closed;
        publish_authorization(slot, phase);
    }
}

fn chat_tdlib_id(account_id: &str, chat_id: &str) -> Result<i64, String> {
    // A forum topic or comment thread is in its chat (`threads.rs`).
    let chat_id = threads::base(chat_id);
    let raw = chat_id
        .strip_prefix(&format!("{account_id}:"))
        .unwrap_or(chat_id);
    raw.parse::<i64>()
        .map_err(|_| "chat id is not a local identifier".into())
}

/// `read_up_to` is the chat's last_read_outbox_message_id.
fn receipt(outgoing: bool, message_id: i64, read_up_to: i64) -> Receipt {
    if !outgoing {
        Receipt::None
    } else if message_id <= read_up_to {
        Receipt::Read
    } else {
        Receipt::Sent
    }
}

/// A chat's title as the list shows it.
fn chat_title(chat: &types::Chat, kind: &ChatKind) -> String {
    if *kind == ChatKind::Saved {
        SAVED_MESSAGES.to_owned()
    } else if chat.title.is_empty() {
        "Unnamed chat".to_owned()
    } else {
        chat.title.clone()
    }
}

/// The chat's place in the main list, or else in the Archive.
fn list_position(chat: &types::Chat) -> Option<&types::ChatPosition> {
    let in_list = |list: fn(&enums::ChatList) -> bool| {
        chat.positions
            .iter()
            .find(|position| position.order != 0 && list(&position.list))
    };
    in_list(|list| matches!(list, enums::ChatList::Main))
        .or_else(|| in_list(|list| matches!(list, enums::ChatList::Archive)))
}

/// `me` is the account's own user id, which tells Saved Messages apart.
fn chat_preview(
    shared: &Shared,
    client_id: i32,
    account_id: &str,
    chat: types::Chat,
    me: i64,
) -> Option<ChatPreview> {
    let row = rights::row(shared, client_id, account_id, chat, me);
    // A chat with nothing to show and no place in a list (one left, or
    // never opened) is not a row.
    (!row.text.is_empty() || !row.draft.is_empty() || row.order != "0").then_some(row)
}

/// A chat as a list row, whatever it holds, without what the account may
/// write in it: [`rights::row`] says that too.
fn chat_row(account_id: &str, chat: types::Chat, me: i64) -> ChatPreview {
    let kind = chat_kind(&chat.r#type, me);
    // A secret chat stands beside the usual one with the same person, so its
    // name has the lock Telegram's apps draw.
    let title = match chat.r#type {
        enums::ChatType::Secret(_) => format!("🔒 {}", chat_title(&chat, &kind)),
        _ => chat_title(&chat, &kind),
    };
    let one = one_of(&chat.r#type, chat.id);
    let position = list_position(&chat);
    let (pinned, archived, order) = position.map_or((false, false, 0), |position| {
        (
            position.is_pinned,
            matches!(position.list, enums::ChatList::Archive),
            position.order,
        )
    });
    let muted = chat.notification_settings.mute_for > 0;
    let folders = chat
        .positions
        .iter()
        .filter_map(|position| match &position.list {
            enums::ChatList::Folder(folder) if position.order != 0 => Some(folder.chat_folder_id),
            _ => None,
        })
        .collect();
    let (photo, mini) = chat.photo.map_or((None, None), |photo| {
        (
            Some(photo.small.id),
            photo.minithumbnail.map(|thumb| thumb.data),
        )
    });
    let draft = chat.draft_message.map(draft_text).unwrap_or_default();
    // A forum opens to its topics unless the account chose to see it as
    // messages (Saved Messages' topics are the profile's).
    let forum = chat.view_as_topics && kind == ChatKind::Group;
    let thread = chat
        .last_message
        .as_ref()
        .and_then(|last| threads::thread_name(last.topic_id.as_ref()))
        .filter(|_| forum);
    let label = chat
        .last_message
        .as_ref()
        .is_some_and(|last| is_label(&last.content));
    // "Ann joined Telegram": her account's news, in a chat nobody began.
    let service_line = chat
        .last_message
        .as_ref()
        .is_some_and(|last| matches!(last.content, MessageContent::MessageContactRegistered));
    let shared = chat
        .last_message
        .as_ref()
        .is_some_and(|last| !last.is_outgoing && message_from_td(last.clone()).is_shared());
    let (text, date, receipt) = match chat.last_message {
        Some(last) => {
            let receipt = receipt(last.is_outgoing, last.id, chat.last_read_outbox_message_id);
            let message = message_from_td(last);
            // Spoilers stay veiled in the list, as in Telegram.
            (
                rich::veiled(&message.text, &message.entities),
                message.date,
                receipt,
            )
        }
        None => (String::new(), 0, Receipt::None),
    };
    ChatPreview {
        id: format!("{account_id}:{}", chat.id),
        text,
        label,
        by: None,
        by_id: String::new(),
        date,
        unread: chat.unread_count.max(0),
        unread_at_least: false,
        receipt,
        draft,
        photo,
        mini,
        title,
        kind,
        pinned,
        archived,
        order: order.to_string(),
        muted,
        folders,
        marked_unread: chat.is_marked_as_unread,
        read_outbox: chat.last_read_outbox_message_id.to_string(),
        auto_delete: chat.message_auto_delete_time,
        can_delete_for_all: chat.can_be_deleted_for_all_users,
        forum,
        thread,
        scheduled: chat.has_scheduled_messages,
        mentions: chat.unread_mention_count.max(0),
        carriage: None,
        closed: None,
        read_inbox: chat.last_read_inbox_message_id.to_string(),
        reactions: chat.unread_reaction_count.max(0),
        badge: None,
        sim: None,
        encrypted: false,
        bot: false,
        mute_for_good: false,
        service_line,
        shared,
        thread_name: None,
        one,
    }
}

/// What a chat is for every member. TDLib's id of a group, small or large,
/// and of a channel is the same for all; a secret chat is this device's.
pub(crate) fn one_of(kind: &enums::ChatType, chat_id: i64) -> Option<One> {
    match kind {
        enums::ChatType::Private(chat) => One::with(chat.user_id.to_string()),
        enums::ChatType::Secret(_) => None,
        enums::ChatType::BasicGroup(_) | enums::ChatType::Supergroup(_) => {
            One::group(chat_id.to_string())
        }
    }
}

/// The text of a draft. Drafts this client cannot edit (voice and video
/// notes, rich messages) read as no draft.
fn draft_text(draft: types::DraftMessage) -> String {
    match draft.content {
        enums::DraftMessageContent::Text(content) => content.text.text,
        _ => String::new(),
    }
}

fn message_from_td(message: types::Message) -> Message {
    let comments = comments_of(&message);
    let extras = extras::extras_of(&message);
    // What is drawn as a card, a checklist or a post needs no line.
    let drawn = extras.as_deref().is_some_and(extras::are_it);
    let service =
        service::event_of(&message.content, &sender_ref(&message.sender_id)).filter(|_| !drawn);
    let unshown = service::unshown(&message.content)
        .filter(|_| !drawn)
        .map(str::to_owned);
    let destruct = message
        .self_destruct_type
        .as_ref()
        .map(|kind| media::Destruct {
            after: match kind {
                enums::MessageSelfDestructType::Timer(timer) => timer.self_destruct_time,
                enums::MessageSelfDestructType::Immediately => 0,
            },
            left: message.self_destruct_in.ceil() as i32,
        });
    let media = media::media_from_content(&message.content).map(|media| match destruct {
        Some(destruct) => Media {
            secret: true,
            destruct: Some(destruct),
            ..media
        },
        None => media,
    });
    let sending = message.sending_state.map(|state| match state {
        enums::MessageSendingState::Pending(_) => Sending::Pending,
        // Shown to the user under the message, never logged: TDLib's own
        // words say more than a code ("Can't open file", a flood wait).
        enums::MessageSendingState::Failed(failed) => Sending::Failed {
            retry: failed.can_retry,
            error: failed.error.message.chars().take(160).collect(),
        },
    });
    let reply = match &message.reply_to {
        // Of a message in a chat others cannot see (a private one, answered
        // in a group) Telegram gives no id, only whose it is and its text.
        Some(enums::MessageReplyTo::Message(reply))
            if reply.message_id != 0
                || reply.quote.is_some()
                || reply.origin.is_some()
                || reply.content.is_some() =>
        {
            let known = reply.message_id != 0;
            Some(Reply {
                message_id: if known {
                    reply.message_id.to_string()
                } else {
                    String::new()
                },
                chat_id: if !known || reply.chat_id == message.chat_id {
                    String::new()
                } else {
                    reply.chat_id.to_string()
                },
                sender: reply
                    .origin
                    .as_ref()
                    .map(|origin| match origin_name(origin) {
                        // `enrich` finds the name: by the message, or by this.
                        name if name.is_empty() && !known => origin_source(origin),
                        name => name,
                    })
                    .unwrap_or_default(),
                sender_id: reply.origin.as_ref().map(origin_source).unwrap_or_default(),
                // A reply to another chat carries that message's content.
                text: reply
                    .quote
                    .as_ref()
                    .map(|quote| rich::veiled(&quote.text.text, &rich::entities(&quote.text)))
                    .filter(|text| !text.trim().is_empty())
                    .or_else(|| reply.content.clone().map(rich::preview_text))
                    .unwrap_or_default(),
                // Telegram itself quotes the whole of a message from elsewhere.
                label: reply.quote.is_none() && reply.content.as_ref().is_some_and(is_label),
                quoted: reply
                    .quote
                    .as_ref()
                    .is_some_and(|quote| quote.is_manual && !quote.text.text.trim().is_empty()),
            })
        }
        // The message replied to is gone (deleted for everyone): TDLib keeps
        // the reply but no id. Telegram's apps still quote it, as deleted.
        Some(enums::MessageReplyTo::Message(reply))
            if reply.chat_id == 0 || reply.chat_id == message.chat_id =>
        {
            Some(Reply {
                message_id: String::new(),
                chat_id: String::new(),
                sender: String::new(),
                sender_id: String::new(),
                text: DELETED_REPLY.to_owned(),
                label: true,
                quoted: false,
            })
        }
        // An answer to a story: the story is no message to go to.
        Some(enums::MessageReplyTo::Story(_)) => Some(Reply {
            message_id: String::new(),
            chat_id: String::new(),
            sender: String::new(),
            sender_id: String::new(),
            text: STORY_REPLY.to_owned(),
            label: true,
            quoted: false,
        }),
        _ => None,
    };
    // The chat's auto-delete timer, counted from when the message was sent.
    let expires = (message.auto_delete_in > 0.0)
        .then(|| places::now().saturating_add(message.auto_delete_in.ceil() as i32));
    let forward = message.forward_info.as_ref().map(origin::forward_of);
    let reactions = message
        .interaction_info
        .as_ref()
        .map(reactions_of)
        .unwrap_or_default();
    let mut told = Message {
        id: message.id.to_string(),
        media,
        sending,
        sender: Some(Sender {
            id: sender_ref(&message.sender_id),
            name: String::new(),
        }),
        reply,
        forward,
        album: (message.media_album_id != 0).then(|| message.media_album_id.to_string()),
        silent: false,
        edited: message.edit_date > 0,
        reactions,
        earlier: Vec::new(),
        deleted: false,
        expired: false,
        expires,
        pinned: message.is_pinned,
        thread: threads::thread_name(message.topic_id.as_ref()),
        comments,
        poll: polls::poll_of(&message.content),
        location: places::location_of(&message.content, message.edit_date.max(message.date)),
        contacts: places::contacts_of(&message.content),
        link_preview: link_preview::link_preview_of(&message.content),
        link_media: None,
        carriage: None,
        shared: matches!(message.content, MessageContent::MessageStory(_)),
        service,
        unshown,
        views: message
            .interaction_info
            .as_ref()
            .filter(|_| message.is_channel_post)
            .map(|info| info.view_count)
            .filter(|views| *views > 0),
        author: Some(message.author_signature.clone()).filter(|name| !name.is_empty()),
        scheduled: schedule::scheduled_of(message.scheduling_state.as_ref()),
        entities: rich::content_entities(&message.content),
        typed: None,
        big_emoji: rich::big_emoji(&message.content),
        label: is_label(&message.content),
        text: content_text(message.content),
        outgoing: message.is_outgoing,
        date: message.date,
        extras,
    };
    // Again with the names, once `enrich` knows them.
    told.tell("");
    told
}

/// A channel post's comments: TDLib gives a post its replies' count only
/// when the channel has a discussion group.
fn comments_of(message: &types::Message) -> Option<i32> {
    message
        .is_channel_post
        .then(|| message.interaction_info.as_ref()?.reply_info.as_ref())
        .flatten()
        .map(|replies| replies.reply_count.max(0))
}

/// `user:<id>` or `chat:<id>`, as `Sender::id` names an author.
pub(crate) fn sender_ref(sender: &enums::MessageSender) -> String {
    match sender {
        enums::MessageSender::User(user) => format!("user:{}", user.user_id),
        enums::MessageSender::Chat(chat) => format!("chat:{}", chat.chat_id),
    }
}

/// The name a message origin already carries: only a hidden user's.
fn origin_name(origin: &enums::MessageOrigin) -> String {
    match origin {
        enums::MessageOrigin::HiddenUser(hidden) => hidden.sender_name.clone(),
        _ => String::new(),
    }
}

/// Whose name `enrich` looks up for an origin.
fn origin_source(origin: &enums::MessageOrigin) -> String {
    match origin {
        enums::MessageOrigin::User(user) => format!("user:{}", user.sender_user_id),
        enums::MessageOrigin::HiddenUser(_) => String::new(),
        enums::MessageOrigin::Chat(chat) => format!("chat:{}", chat.sender_chat_id),
        enums::MessageOrigin::Channel(channel) => format!("chat:{}", channel.chat_id),
    }
}

/// A message's emoji and custom emoji reactions; paid ones are left out.
fn reactions_of(info: &types::MessageInteractionInfo) -> Vec<Reaction> {
    info.reactions
        .as_ref()
        .map(|reactions| {
            reactions
                .reactions
                .iter()
                .filter_map(|reaction| match &reaction.r#type {
                    enums::ReactionType::Emoji(emoji) => Some(Reaction {
                        emoji: emoji.emoji.clone(),
                        count: reaction.total_count,
                        chosen: reaction.is_chosen,
                        custom: None,
                    }),
                    enums::ReactionType::CustomEmoji(custom) => Some(Reaction {
                        emoji: String::new(),
                        count: reaction.total_count,
                        chosen: reaction.is_chosen,
                        custom: Some(custom.custom_emoji_id.to_string()),
                    }),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Text for a message body. Media without text is labelled by its kind, the
/// same words the web chat list uses.
fn content_text(content: MessageContent) -> String {
    // Media shows its caption when it has one, else a label.
    let labelled = |caption: types::FormattedText, label: &str| {
        if caption.text.trim().is_empty() {
            label.to_owned()
        } else {
            caption.text
        }
    };
    let or = |text: String, label: &str| {
        if text.trim().is_empty() {
            label.to_owned()
        } else {
            text
        }
    };
    match content {
        MessageContent::MessageText(text) => text.text.text,
        MessageContent::MessageAnimatedEmoji(animated) => animated.emoji,
        MessageContent::MessagePhoto(photo) => labelled(photo.caption, "Photo"),
        MessageContent::MessageVideo(video) => labelled(video.caption, "Video"),
        MessageContent::MessageAnimation(gif) => labelled(gif.caption, "GIF"),
        MessageContent::MessageSticker(sticker) => or(sticker.sticker.emoji, "Sticker"),
        MessageContent::MessageVoiceNote(_) => "Voice message".into(),
        MessageContent::MessageVideoNote(_) => "Video message".into(),
        MessageContent::MessageAudio(audio) => {
            let title = or(audio.audio.title, &audio.audio.file_name);
            or(title, "Audio file")
        }
        MessageContent::MessageDocument(document) => {
            let name = or(document.document.file_name, "File");
            labelled(document.caption, &name)
        }
        MessageContent::MessageContact(_) => "Contact".into(),
        MessageContent::MessageLocation(_) => "Location".into(),
        MessageContent::MessageLiveLocation(_) => "Live location".into(),
        MessageContent::MessageVenue(venue) => or(venue.venue.title, "Location"),
        MessageContent::MessagePoll(poll) => or(poll.poll.question.text, "Poll"),
        MessageContent::MessageGame(game) => or(game.game.title, "Game"),
        MessageContent::MessageDice(dice) => or(dice.emoji, "🎲"),
        MessageContent::MessageContactRegistered => "joined Telegram".into(),
        MessageContent::MessageExpiredPhoto => "Photo has expired".into(),
        MessageContent::MessageExpiredVideo => "Video has expired".into(),
        MessageContent::MessageExpiredVideoNote => "Video message has expired".into(),
        MessageContent::MessageExpiredVoiceNote => "Voice message has expired".into(),
        MessageContent::MessageCall(call) => match call.discard_reason {
            enums::CallDiscardReason::Missed | enums::CallDiscardReason::Declined => {
                "Missed call".into()
            }
            _ => "Call".into(),
        },
        // A kind this client cannot show: what it says, else its name. A
        // service message has no text of its own: `Message::tell` gives it
        // words, once names are known.
        content => match extras::label(&content) {
            label if label.is_empty() => service::said(&content)
                .or(service::unshown(&content))
                .unwrap_or_default()
                .to_owned(),
            label => label,
        },
    }
}

/// Whether [`content_text`] says what a message is, as nobody wrote anything
/// in it.
fn is_label(content: &MessageContent) -> bool {
    let empty = |text: &str| text.trim().is_empty();
    match content {
        MessageContent::MessageText(_) | MessageContent::MessageAnimatedEmoji(_) => false,
        MessageContent::MessagePhoto(photo) => empty(&photo.caption.text),
        MessageContent::MessageVideo(video) => empty(&video.caption.text),
        MessageContent::MessageAnimation(gif) => empty(&gif.caption.text),
        MessageContent::MessageDocument(document) => empty(&document.caption.text),
        MessageContent::MessageAudio(audio) => empty(&audio.audio.title),
        MessageContent::MessageVenue(venue) => empty(&venue.venue.title),
        MessageContent::MessagePoll(poll) => empty(&poll.poll.question.text),
        MessageContent::MessageGame(game) => empty(&game.game.title),
        MessageContent::MessageRichMessage(_) => {
            matches!(extras::label(content).as_str(), "" | "Post")
        }
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    /// Nothing the other side sees is handed to TDLib without a connection.
    #[tokio::test]
    async fn what_the_other_side_sees_waits_for_a_connection() {
        use std::time::Duration;
        let soon = Duration::from_millis(300);
        assert!(super::stands(|| true, soon).await);
        assert!(!super::stands(|| false, soon).await);
        let looks = std::cell::Cell::new(0);
        let later = || looks.replace(looks.get() + 1) > 1;
        assert!(super::stands(later, Duration::from_secs(5)).await);
    }

    use super::{
        apply_authorization, apply_parameter_response, apply_refreshed_phase, chat_kind,
        chat_tdlib_id, content_text, database_root_from, phase_from_authorization, public_error,
        publish, publish_authorization, require_desktop_authorized, send_parameters,
        silence_tdlib_logs, valid_account_id, Account, AuthStep, Chat, ChatKind, Client, Phase,
        Reach, Shared, Slot,
    };
    use super::{receipt, ChatPreview, Receipt};
    use std::path::Path;
    use std::sync::Mutex;
    use std::time::Duration;
    use tdlib_rs::enums::{AuthorizationState, ChatType, MessageContent};
    use tdlib_rs::types::{self, AuthorizationStateWaitOtherDeviceConfirmation};

    fn test_shared() -> Shared {
        Shared::new()
    }

    fn insert_slot(shared: &Shared, client_id: i32, phase: Phase, parameters_sent: bool) {
        let (tx, _rx) = tokio::sync::watch::channel(phase);
        shared.slots.lock().expect("slots").insert(
            client_id,
            Slot {
                root: Path::new("/tmp").to_path_buf(),
                directory: Path::new("/tmp/crm-chat-tdlib-test").to_path_buf(),
                api_id: 1,
                api_hash: "0123456789abcdef0123456789abcdef".into(),
                phase: tx,
                generation: 0,
                parameters_sent,
                closed: false,
            },
        );
    }

    /// A downloaded link's video as the player asks for it: of the client
    /// itself, which must not ask TDLib for a file it does not know.
    #[test]
    fn a_links_video_is_given_by_pieces() {
        const CLIENT: i32 = 1_000_001;
        let root = std::env::temp_dir().join(format!("crm-chat-link-{}", std::process::id()));
        let path = super::kept::kept_path(&root.join("acct"), -77);
        std::fs::create_dir_all(path.parent().expect("folder")).expect("folder");
        std::fs::write(&path, b"0123456789").expect("file");
        let shared = test_shared();
        insert_slot(&shared, CLIENT, Phase::Ready, true);
        shared
            .ids
            .lock()
            .expect("ids")
            .insert("acct".into(), CLIENT);
        let client = Client {
            root: root.clone(),
            shared: std::sync::Arc::new(shared),
            _runtime: None,
        };
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .expect("runtime");
        let piece = runtime
            .block_on(async {
                let asked = client.file_piece("acct", -77, 2, 4);
                tokio::time::timeout(Duration::from_secs(10), asked).await
            })
            .expect("answered without TDLib")
            .expect("a piece");
        assert_eq!((piece.bytes, piece.total), (b"2345".to_vec(), 10));
        std::fs::remove_dir_all(&root).expect("cleanup");
    }

    fn slot_phase(shared: &Shared, client_id: i32) -> Phase {
        shared
            .slots
            .lock()
            .expect("slots")
            .get(&client_id)
            .expect("slot")
            .phase
            .borrow()
            .clone()
    }

    struct PayloadLog {
        lines: Mutex<Vec<String>>,
    }

    impl log::Log for PayloadLog {
        fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
            metadata.level() <= log::Level::Warn
        }

        fn log(&self, record: &log::Record<'_>) {
            if self.enabled(record.metadata()) {
                self.lines
                    .lock()
                    .expect("log")
                    .push(record.args().to_string());
            }
        }

        fn flush(&self) {}
    }

    static PAYLOAD_LOG: PayloadLog = PayloadLog {
        lines: Mutex::new(Vec::new()),
    };

    #[test]
    fn authorization_updates_move_the_phase_from_qr_to_ready() {
        let shared = test_shared();
        let client_id = 7;
        insert_slot(&shared, client_id, Phase::Opening, true);
        // ensure() drops the watch receiver, and poll does not subscribe.
        // The slot must still end at Ready.
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .expect("runtime");
        runtime.block_on(async {
            apply_authorization(
                &shared,
                client_id,
                AuthorizationState::WaitOtherDeviceConfirmation(
                    AuthorizationStateWaitOtherDeviceConfirmation {
                        link: "tg://login?token=abc".into(),
                    },
                ),
            )
            .await;
            assert!(matches!(
                slot_phase(&shared, client_id),
                Phase::WaitQr(ref link) if link == "tg://login?token=abc"
            ));
            apply_authorization(&shared, client_id, AuthorizationState::Ready).await;
            let finished = tokio::time::timeout(
                Duration::from_millis(200),
                send_parameters(&shared, client_id),
            )
            .await;
            assert!(
                finished.is_ok(),
                "a second setTdlibParameters must not be sent"
            );
        });
        assert!(matches!(slot_phase(&shared, client_id), Phase::Ready));
        assert!(matches!(
            phase_from_authorization(AuthorizationState::Ready),
            Phase::Ready
        ));
    }

    /// A login that wants an e-mail address, or the code sent to one, is
    /// asked for it: only an account that does not exist yet is sent to an
    /// official app.
    #[test]
    fn a_login_by_email_asks_for_the_address_and_its_code() {
        let step = |state: AuthorizationState| {
            let client = client_with_slot(77, phase_from_authorization(state));
            tokio::runtime::Runtime::new()
                .expect("runtime")
                .block_on(client.step_from_phase("a", 77))
        };
        let email = AuthorizationState::WaitEmailAddress(
            types::AuthorizationStateWaitEmailAddress::default(),
        );
        assert_eq!(step(email), Ok(AuthStep::Email { id: "a".into() }));
        let code = AuthorizationState::WaitEmailCode(types::AuthorizationStateWaitEmailCode {
            allow_apple_id: false,
            allow_google_id: false,
            code_info: types::EmailAddressAuthenticationCodeInfo {
                email_address_pattern: "a***@example.com".into(),
                length: 6,
            },
            email_address_reset_state: None,
        });
        assert_eq!(
            step(code),
            Ok(AuthStep::EmailCode {
                id: "a".into(),
                address: "a***@example.com".into(),
            })
        );
        let premium = AuthorizationState::WaitPremiumPurchase(
            types::AuthorizationStateWaitPremiumPurchase::default(),
        );
        assert!(step(premium).expect_err("Premium").contains("Premium"));
    }

    fn client_with_slot(client_id: i32, phase: Phase) -> Client {
        let shared = test_shared();
        insert_slot(&shared, client_id, phase, true);
        Client {
            root: Path::new("/tmp/crm-chat-tdlib-test").to_path_buf(),
            shared: std::sync::Arc::new(shared),
            _runtime: None,
        }
    }

    fn advance(client: &Client, client_id: i32, phase: Phase) {
        let mut slots = client.shared.slots.lock().expect("slots");
        publish_authorization(slots.get_mut(&client_id).expect("slot"), phase);
    }

    #[tokio::test]
    async fn a_submitted_code_waits_for_the_next_authorization_state() {
        let client = client_with_slot(4, Phase::Opening);
        advance(&client, 4, Phase::WaitCode);
        assert_eq!(client.generation(4), 1);
        let seen = client.phase(4);
        let generation = client.generation(4);
        let mut waiting = std::pin::pin!(client.step_after_request("acct", 4, seen));
        tokio::select! {
            biased;
            step = &mut waiting => {
                panic!("returned the code step it was answering: {step:?}")
            }
            _ = tokio::task::yield_now() => {}
        }
        // A poll that re-reads WaitCode is not a new state, and neither is a
        // generation bump that leaves the phase in place.
        if let Some(slot) = client.shared.slots.lock().expect("slots").get_mut(&4) {
            apply_refreshed_phase(&slot.phase, Phase::WaitCode);
            publish_authorization(slot, Phase::WaitCode);
        }
        assert_eq!(client.generation(4), generation + 1);
        assert!(matches!(client.phase(4), Phase::WaitCode));
        tokio::select! {
            biased;
            step = &mut waiting => {
                panic!("a same-phase generation bump finished the wait: {step:?}")
            }
            _ = tokio::task::yield_now() => {}
        }
        advance(&client, 4, Phase::WaitPassword(String::new()));
        let step = tokio::time::timeout(Duration::from_millis(500), waiting)
            .await
            .expect("timed out after the phase changed")
            .expect("step");
        assert_eq!(
            step,
            AuthStep::Password {
                id: "acct".to_owned(),
                hint: String::new(),
            }
        );
    }

    #[tokio::test]
    async fn a_missed_authorization_update_does_not_wait_out_the_timeout() {
        let client = client_with_slot(6, Phase::WaitCode);
        let seen = client.phase(6);
        let generation = client.generation(6);
        if let Some(slot) = client.shared.slots.lock().expect("slots").get(&6) {
            apply_refreshed_phase(&slot.phase, Phase::WaitPassword(String::new()));
        }
        assert_eq!(client.generation(6), generation);
        let step = tokio::time::timeout(
            Duration::from_millis(200),
            client.step_after_request("acct", 6, seen),
        )
        .await
        .expect("missed update hung until the timeout")
        .expect("step");
        assert_eq!(
            step,
            AuthStep::Password {
                id: "acct".to_owned(),
                hint: String::new(),
            }
        );
    }

    #[tokio::test]
    async fn a_new_qr_link_is_a_new_generation() {
        let qr = |link: &str| {
            AuthorizationState::WaitOtherDeviceConfirmation(
                AuthorizationStateWaitOtherDeviceConfirmation {
                    link: link.to_owned(),
                },
            )
        };
        let client = client_with_slot(5, Phase::Opening);
        apply_authorization(&client.shared, 5, qr("tg://login?token=first")).await;
        let seen = client.phase(5);
        let mut waiting = std::pin::pin!(client.step_after_request("acct", 5, seen));
        tokio::select! {
            biased;
            step = &mut waiting => {
                panic!("returned the existing QR without a new generation: {step:?}")
            }
            _ = tokio::task::yield_now() => {}
        }
        apply_authorization(&client.shared, 5, qr("tg://login?token=second")).await;
        let step = tokio::time::timeout(Duration::from_secs(2), waiting)
            .await
            .expect("timed out after the new generation")
            .expect("step");
        assert_eq!(
            step,
            AuthStep::Qr {
                id: "acct".to_owned(),
                link: "tg://login?token=second".to_owned(),
            }
        );
    }

    #[test]
    fn desktop_authorized_shape_is_a_nested_account() {
        let account = Account {
            id: "account-1".to_owned(),
            title: "Telegram account".to_owned(),
            network: crate::Network::Telegram,
            chats: vec![
                Chat {
                    id: "account-1:7".to_owned(),
                    title: "Ada".to_owned(),
                    kind: ChatKind::Dialog,
                },
                Chat {
                    id: "account-1:8".to_owned(),
                    title: "Team".to_owned(),
                    kind: ChatKind::Group,
                },
                Chat {
                    id: "account-1:9".to_owned(),
                    title: "News".to_owned(),
                    kind: ChatKind::Channel,
                },
            ],
            user: "7".to_owned(),
            handle: "@ada".to_owned(),
            reach: Reach::by_username("ada"),
            added: 1,
        };
        require_desktop_authorized(&account).unwrap();
        let value = serde_json::to_value(AuthStep::Authorized {
            account: account.clone(),
        })
        .unwrap();
        assert_eq!(value["_tag"], "Authorized");
        assert!(value.get("id").is_none());
        assert_eq!(value["account"]["id"], "account-1");
        assert_eq!(value["account"]["chats"][0]["kind"], "Dialog");
        assert_eq!(value["account"]["chats"][1]["kind"], "Group");
        assert_eq!(value["account"]["chats"][2]["kind"], "Channel");
    }

    #[test]
    fn a_duplicate_parameter_error_does_not_replace_qr_or_ready() {
        let shared = test_shared();
        let client_id = 9;
        insert_slot(
            &shared,
            client_id,
            Phase::WaitQr("tg://login?token=abc".into()),
            true,
        );
        let error = || Err(public_error(tdlib_error("Unexpected setTdlibParameters")));
        apply_parameter_response(&shared, client_id, error());
        assert!(matches!(
            slot_phase(&shared, client_id),
            Phase::WaitQr(ref link) if link == "tg://login?token=abc"
        ));
        publish(
            &shared
                .slots
                .lock()
                .expect("slots")
                .get(&client_id)
                .expect("slot")
                .phase,
            Phase::Ready,
        );
        apply_parameter_response(&shared, client_id, error());
        assert!(matches!(slot_phase(&shared, client_id), Phase::Ready));
        publish(
            &shared
                .slots
                .lock()
                .expect("slots")
                .get(&client_id)
                .expect("slot")
                .phase,
            Phase::Opening,
        );
        apply_parameter_response(&shared, client_id, error());
        assert!(matches!(
            slot_phase(&shared, client_id),
            Phase::Failed(ref message) if message == "REQUEST_FAILED"
        ));
    }

    #[test]
    fn classifies_the_chat_kinds() {
        let supergroup = |is_channel| {
            ChatType::Supergroup(types::ChatTypeSupergroup {
                supergroup_id: 1,
                is_channel,
            })
        };
        assert_eq!(
            chat_kind(&ChatType::Private(types::ChatTypePrivate { user_id: 1 }), 7),
            ChatKind::Dialog
        );
        // The private chat with oneself is Saved Messages.
        assert_eq!(
            chat_kind(&ChatType::Private(types::ChatTypePrivate { user_id: 7 }), 7),
            ChatKind::Saved
        );
        assert_eq!(
            chat_kind(
                &ChatType::BasicGroup(types::ChatTypeBasicGroup { basic_group_id: 1 }),
                7
            ),
            ChatKind::Group
        );
        assert_eq!(chat_kind(&supergroup(false), 7), ChatKind::Group);
        assert_eq!(chat_kind(&supergroup(true), 7), ChatKind::Channel);
    }

    #[test]
    fn message_text_and_media_labels() {
        // Decoded from TDLib's JSON shape, the same path real responses take.
        let content = |json: &str| -> MessageContent {
            serde_json::from_str(json).expect("TDLib message content")
        };
        let text = content(
            r#"{"@type":"messageText","text":{"@type":"formattedText","text":"hello","entities":[]}}"#,
        );
        assert_eq!(content_text(text), "hello");
        let contact = content(
            r#"{"@type":"messageContact","contact":{"@type":"contact","phone_number":"","first_name":"","last_name":"","vcard":"","user_id":0}}"#,
        );
        assert_eq!(content_text(contact), "Contact");
        let joined = content(r#"{"@type":"messageContactRegistered"}"#);
        assert_eq!(content_text(joined), "joined Telegram");
        let expired = content(r#"{"@type":"messageExpiredPhoto"}"#);
        assert_eq!(content_text(expired), "Photo has expired");
        let service = content(r#"{"@type":"messageChatDeletePhoto"}"#);
        assert_eq!(content_text(service), "");
        // What somebody wrote is never the app's own words, whatever it says.
        let text = content(
            r#"{"@type":"messageText","text":{"@type":"formattedText","text":"Photo","entities":[]}}"#,
        );
        assert!(!super::is_label(&text));
        assert!(super::is_label(&content(
            r#"{"@type":"messageExpiredPhoto"}"#
        )));
    }

    #[test]
    fn preview_receipts_follow_the_read_outbox_marker() {
        assert_eq!(receipt(false, 42, 100), Receipt::None);
        assert_eq!(receipt(true, 42, 41), Receipt::Sent);
        assert_eq!(receipt(true, 42, 42), Receipt::Read);
    }

    #[test]
    fn chat_preview_serializes_for_the_web_chat_list() {
        let preview = ChatPreview {
            id: "acct:7".into(),
            text: "see you".into(),
            label: false,
            by: None,
            by_id: String::new(),
            date: 1_700_000_000,
            unread: 2,
            unread_at_least: false,
            receipt: Receipt::Read,
            draft: "call me".into(),
            photo: None,
            mini: None,
            title: "Ann".into(),
            kind: ChatKind::Dialog,
            pinned: true,
            archived: false,
            order: "9223372036854775807".into(),
            muted: false,
            folders: vec![3],
            marked_unread: true,
            read_outbox: "42".into(),
            auto_delete: 86_400,
            can_delete_for_all: true,
            forum: false,
            thread: None,
            scheduled: false,
            mentions: 1,
            carriage: None,
            closed: None,
            read_inbox: String::new(),
            reactions: 0,
            badge: None,
            sim: None,
            encrypted: false,
            bot: false,
            mute_for_good: false,
            service_line: false,
            shared: false,
            thread_name: None,
            one: None,
        };
        assert_eq!(
            serde_json::to_value(&preview).unwrap(),
            serde_json::json!({
                "id": "acct:7", "text": "see you", "date": 1_700_000_000,
                "unread": 2, "receipt": "read", "draft": "call me",
                "title": "Ann", "kind": "Dialog", "pinned": true,
                "mentions": 1,
                "archived": false, "order": "9223372036854775807", "muted": false,
                "folders": [3], "markedUnread": true, "readOutbox": "42",
                "autoDelete": 86_400, "canDeleteForAll": true
            })
        );
    }

    #[test]
    fn an_answer_to_a_message_of_a_private_chat_shows_whose_and_what() {
        let answer = |reply: serde_json::Value| {
            let message: types::Message = serde_json::from_value(serde_json::json!({
                "@type": "message", "id": 3_145_728, "chat_id": 7,
                "sender_id": {"@type": "messageSenderUser", "user_id": 42},
                "is_outgoing": false, "is_pinned": false, "is_from_offline": false,
                "can_be_saved": true, "has_timestamped_media": false,
                "is_channel_post": false, "is_paid_star_suggested_post": false,
                "is_paid_gram_suggested_post": false, "contains_unread_mention": false,
                "contains_unread_poll_votes": false,
                "date": 1_700_000_000, "edit_date": 0, "unread_reactions": [],
                "reply_to": reply,
                "self_destruct_in": 0.0, "auto_delete_in": 0.0, "via_bot_user_id": 0,
                "sender_business_bot_user_id": 0, "sender_boost_count": 0,
                "sender_tag": "", "paid_message_star_count": 0, "author_signature": "",
                "media_album_id": "0", "effect_id": "0", "summary_language_code": "",
                "content": {"@type": "messageText",
                    "text": {"@type": "formattedText", "text": "hi", "entities": []}},
                "ephemeral_message_id": 0, "chat_instance": "0"
            }))
            .expect("TDLib message");
            super::message_from_td(message).reply.expect("a reply")
        };
        let unknown = |manual: bool| {
            serde_json::json!({"@type": "messageReplyToMessage",
                "chat_id": 0, "message_id": 0, "checklist_task_id": 0,
                "poll_option_id": "", "origin_send_date": 1_700_000_000,
                "origin": {"@type": "messageOriginUser", "sender_user_id": 5},
                "quote": {"@type": "textQuote", "position": 0, "is_manual": manual,
                    "rich_texts": [],
                    "text": {"@type": "formattedText", "text": "asked", "entities": []}}})
        };
        let whole = answer(unknown(false));
        // No message to go to; `enrich` turns the sender into a name.
        assert_eq!(
            (whole.message_id.as_str(), whole.chat_id.as_str()),
            ("", "")
        );
        assert_eq!(
            (whole.sender.as_str(), whole.text.as_str()),
            ("user:5", "asked")
        );
        assert!(!whole.quoted);
        assert!(answer(unknown(true)).quoted);
        let gone = answer(serde_json::json!({"@type": "messageReplyToMessage",
            "chat_id": 7, "message_id": 0, "checklist_task_id": 0,
            "poll_option_id": "", "origin_send_date": 0}));
        assert_eq!(gone.text, super::DELETED_REPLY);
    }

    #[test]
    fn messages_carry_reply_forward_album_and_reactions() {
        let message: types::Message = serde_json::from_value(serde_json::json!({
            "@type": "message", "id": 3_145_728, "chat_id": 7,
            "sender_id": {"@type": "messageSenderUser", "user_id": 42},
            "is_outgoing": false, "is_pinned": false, "is_from_offline": false,
            "can_be_saved": true, "has_timestamped_media": false,
            "is_channel_post": false, "is_paid_star_suggested_post": false,
            "is_paid_gram_suggested_post": false, "contains_unread_mention": false,
            "contains_unread_poll_votes": false,
            "date": 1_700_000_000, "edit_date": 1_700_000_100,
            "forward_info": {"@type": "messageForwardInfo",
                "origin": {"@type": "messageOriginHiddenUser", "sender_name": "Bob"},
                "date": 1, "public_service_announcement_type": ""},
            "interaction_info": {"@type": "messageInteractionInfo", "view_count": 0,
                "forward_count": 0, "reactions": {"@type": "messageReactions",
                "reactions": [{"@type": "messageReaction",
                    "type": {"@type": "reactionTypeEmoji", "emoji": "👍"},
                    "total_count": 2, "is_chosen": true, "recent_sender_ids": []}],
                "are_tags": false, "paid_reactors": [], "can_get_added_reactions": false}},
            "unread_reactions": [],
            "reply_to": {"@type": "messageReplyToMessage", "chat_id": 7,
                "message_id": 2_097_152, "checklist_task_id": 0, "poll_option_id": "",
                "origin_send_date": 0},
            "self_destruct_in": 0.0, "auto_delete_in": 0.0, "via_bot_user_id": 0,
            "sender_business_bot_user_id": 0, "sender_boost_count": 0,
            "sender_tag": "", "paid_message_star_count": 0, "author_signature": "",
            "media_album_id": "99", "effect_id": "0", "summary_language_code": "",
            "content": {"@type": "messageText",
                "text": {"@type": "formattedText", "text": "hi", "entities": []}},
            "ephemeral_message_id": 0, "chat_instance": "0"
        }))
        .expect("TDLib message");
        let parsed = super::message_from_td(message);
        assert_eq!(
            parsed.sender.map(|sender| sender.id).as_deref(),
            Some("user:42")
        );
        assert_eq!(
            parsed.reply.map(|reply| (reply.message_id, reply.chat_id)),
            Some(("2097152".to_owned(), String::new()))
        );
        assert_eq!(
            parsed.forward.map(|forward| forward.from).as_deref(),
            Some("Bob")
        );
        assert_eq!(parsed.album.as_deref(), Some("99"));
        assert!(parsed.edited);
        assert_eq!(
            parsed.reactions,
            [super::Reaction {
                emoji: "👍".into(),
                count: 2,
                chosen: true,
                custom: None,
            }]
        );
    }

    #[test]
    fn database_root_is_under_the_desktop_data_dir() {
        assert_eq!(
            database_root_from(Path::new("/data")),
            Path::new("/data/app.crmchat.desktop/tdlib")
        );
    }

    #[test]
    fn account_ids_cannot_escape_the_data_dir() {
        assert!(valid_account_id("account-1").is_ok());
        assert!(valid_account_id("../secret").is_err());
        assert!(valid_account_id("").is_err());
    }

    #[test]
    fn chat_ids_are_namespaced_by_the_local_account() {
        assert_eq!(chat_tdlib_id("one", "one:42").unwrap(), 42);
        assert!(chat_tdlib_id("one", "one:nope").is_err());
    }

    #[test]
    fn log_silence_is_typed_and_runs_before_a_client() {
        silence_tdlib_logs().expect("TDLib accepted both synchronous log calls");
    }

    #[test]
    fn a_failed_open_releases_the_receiver_flag() {
        let blocker =
            std::env::temp_dir().join(format!("crm-chat-open-blocker-{}", std::process::id()));
        let _ = std::fs::remove_file(&blocker);
        std::fs::write(&blocker, b"x").expect("blocker");
        let root = blocker.join("tdlib");
        let first = match Client::open(root.clone()) {
            Ok(_) => panic!("open succeeded"),
            Err(error) => error,
        };
        let second = match Client::open(root) {
            Ok(_) => panic!("open succeeded"),
            Err(error) => error,
        };
        let _ = std::fs::remove_file(&blocker);
        assert_ne!(first, "TDLib receiver is already running");
        assert_ne!(second, "TDLib receiver is already running");
        assert_eq!(first, "could not create the TDLib directory");
        assert_eq!(second, "could not create the TDLib directory");
    }

    #[test]
    fn unknown_tdlib_payloads_are_dropped_without_their_contents() {
        let _ = log::set_logger(&PAYLOAD_LOG);
        log::set_max_level(log::LevelFilter::Warn);
        let canary = "CANARY-api_hash-phone-code-password";
        let payloads = [
            "not-json",
            r#"{"@type":"updateNope","@client_id":1,"text":"CANARY-api_hash-phone-code-password"}"#,
            r#"{"@type":"updateAuthorizationState","authorization_state":{"@type":"authorizationStateReady"},"text":"CANARY-api_hash-phone-code-password"}"#,
            r#"{"@extra":"CANARY-api_hash-phone-code-password","@type":"ok"}"#,
        ];
        for payload in payloads {
            assert!(payload.contains(canary) || payload == "not-json");
            assert!(tdlib_rs::decode_incoming(payload).is_none());
        }
        let ready = tdlib_rs::decode_incoming(
            r#"{"@type":"updateAuthorizationState","@client_id":4,"authorization_state":{"@type":"authorizationStateReady"}}"#,
        )
        .expect("ready update");
        assert_eq!(ready.1, 4);
        assert!(matches!(
            ready.0,
            tdlib_rs::enums::Update::AuthorizationState(_)
        ));
        let logged = PAYLOAD_LOG.lines.lock().expect("log lines");
        assert!(logged.iter().all(|line| !line.contains(canary)));
    }

    fn tdlib_error(message: &str) -> types::Error {
        types::Error {
            code: 400,
            message: message.into(),
        }
    }

    #[test]
    fn errors_keep_telegram_codes_and_drop_free_text() {
        assert_eq!(
            public_error(tdlib_error("PHONE_CODE_INVALID")),
            "PHONE_CODE_INVALID"
        );
        assert_eq!(
            public_error(tdlib_error("phone +1 secret")),
            "REQUEST_FAILED"
        );
        assert_eq!(public_error(tdlib_error("")), "REQUEST_FAILED");
    }
}
