//! A run's accounts ([`Run`]: one network, one dialog kind) and a
//! scenario's state ([`World`]): A through the trait, B and "A elsewhere"
//! through [`Peer`](crm_chat_network::peer::Peer), the live events each
//! account reported, and what the steps found.

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context as _, Result};
use crm_chat_core::{
    AuthStep, ChatKind, ChatPreview, Connection, ForumTopic, FoundChat, LinkTarget, LiveEvent,
    Message,
};
use crm_chat_network::notices::Shown;
use crm_chat_network::peer::{AccountPeer, Conversation};
use crm_chat_network::{Capabilities, DialogKind, Network};
use tokio::task::JoinHandle;

use crate::config::Config;
use crate::registry::Open;
use crate::sentence::{ChatRef, Kind, MsgRef, Named, Side};
use crate::text::Nonce;

/// How often a check looks again.
pub const POLL: Duration = Duration::from_millis(500);
/// A check's bound unless it says `within`.
pub const DEFAULT: Duration = Duration::from_secs(15);
/// How long a negative check must keep holding.
pub const QUIET: Duration = Duration::from_secs(10);
/// How long A may take to connect when a step waits for it.
pub const CONNECT: Duration = Duration::from_secs(60);
/// How long a message may take to reach the other side before it acts on
/// it (replies, reacts).
pub const ARRIVAL: Duration = Duration::from_secs(30);

/// Waits until `$body` (a block answering `anyhow::Result<T>`) is `Ok`,
/// looking again every [`POLL`], at most `$limit`; answers the last error.
#[macro_export]
macro_rules! eventually {
    ($limit:expr, $body:block) => {{
        let deadline = std::time::Instant::now() + $limit;
        loop {
            let result: anyhow::Result<_> = async { $body }.await;
            match result {
                Ok(value) => break Ok(value),
                Err(error) if std::time::Instant::now() >= deadline => break Err(error),
                Err(_) => tokio::time::sleep($crate::world::POLL).await,
            }
        }
    }};
}

/// A negative check: `$body` must come to hold within `$limit` and then
/// keep holding for [`QUIET`].
#[macro_export]
macro_rules! holds {
    ($limit:expr, $body:block) => {{
        let first: anyhow::Result<()> = $crate::eventually!($limit, $body);
        match first {
            Err(error) => Err(error),
            Ok(()) => {
                let end = std::time::Instant::now() + $crate::world::QUIET;
                loop {
                    if std::time::Instant::now() >= end {
                        break Ok(());
                    }
                    tokio::time::sleep($crate::world::POLL).await;
                    let again: anyhow::Result<()> = async { $body }.await;
                    if let Err(error) = again {
                        break Err(error.context("it held, then stopped holding"));
                    }
                }
            }
        }
    }};
}

/// [`holds!`] when `$negative`, else [`eventually!`].
#[macro_export]
macro_rules! check {
    ($negative:expr, $limit:expr, $body:block) => {{
        if $negative {
            $crate::holds!($limit, $body)
        } else {
            $crate::eventually!($limit, $body)
        }
    }};
}

/// Live events an account reported, with when they came.
pub type Log = Arc<Mutex<Vec<(Instant, LiveEvent)>>>;

/// Another account of the run: B, A's second session, the stranger.
#[derive(Clone)]
pub struct Other {
    pub network: Arc<dyn Network>,
    pub id: String,
    /// Its chat with A (B, the stranger), or A's chat with B (elsewhere).
    pub direct: Option<String>,
    /// Its name as A's account shows it.
    pub name: String,
}

/// One network and one dialog kind: the accounts the scenarios run on.
pub struct Run {
    pub network: String,
    pub kind: DialogKind,
    pub capabilities: Capabilities,
    pub config: Config,
    /// The network's directory under the test-accounts root.
    pub dir: PathBuf,
    pub samples: PathBuf,
    pub open: Open,
    pub a: Arc<dyn Network>,
    pub a_id: String,
    pub a_direct: String,
    pub b: Other,
    pub elsewhere: Option<Other>,
    pub third: Option<Other>,
    /// How long A may take to connect and list its chats ([`CONNECT`];
    /// less for the self-test, whose chats never come).
    pub connect: Duration,
    pub nonce: String,
    pub scenarios: AtomicUsize,
    /// The groups the run made for aliases no configuration names
    /// ([`crate::groups`]); shared by the network's runs.
    pub groups: Arc<crate::groups::Groups>,
    /// The forum the run made through `RunForums`, shared likewise.
    pub servers: Arc<crate::servers::Servers>,
    /// What B's account can do beyond the trait, and what the runs put up on
    /// it ([`crate::hands`]).
    pub hands: Option<Arc<dyn crate::hands::Hands>>,
    pub up: Arc<tokio::sync::Mutex<crate::hands::Up>>,
    /// A's first push address of the run, given again in each scenario:
    /// a network may limit how often an address is registered (Telegram's
    /// `registerDevice`), and one the session has needs no registering.
    pub push: std::sync::Mutex<Option<RunPush>>,
}

/// The run's push receiver and A's first address on it.
#[derive(Clone)]
pub struct RunPush {
    pub receiver: Arc<crm_chat_webpush::autopush::Receiver>,
    pub channel: crm_chat_webpush::autopush::Channel,
    pub keys: crm_chat_webpush::Keys,
}

/// A login in progress (the login scenarios).
pub struct Login {
    pub network: Arc<dyn Network>,
    pub id: String,
    pub dir: PathBuf,
    /// Every step the network answered, in order.
    pub steps: Vec<AuthStep>,
    /// The last answer: a step, or the error text.
    pub last: std::result::Result<AuthStep, String>,
    /// The phone number to log in with (the password account's, after
    /// "A's account has a password").
    pub phone: Option<String>,
    /// When the login began (Unix seconds): the code came after.
    pub begun: i32,
}

/// What the run's Web Push receiver got.
pub struct Received {
    /// Which of A's addresses (0: the first).
    pub address: usize,
    pub at: Instant,
    /// The decrypted text, or why it did not decrypt.
    pub payload: std::result::Result<String, String>,
    /// Applied to the notifier already.
    pub applied: bool,
}

/// A's push addresses and what came to them.
pub struct Push {
    pub receiver: Arc<crm_chat_webpush::autopush::Receiver>,
    pub addresses: Vec<(
        crm_chat_webpush::autopush::Channel,
        crm_chat_webpush::Keys,
        Instant,
    )>,
    pub received: Vec<Received>,
    /// The push the last "A gets a push" took.
    pub taken: Option<usize>,
}

/// A read mark that waits for A's network.
pub struct Reading {
    pub chat: String,
    pub ids: Vec<String>,
    pub told: JoinHandle<crm_chat_network::Result<()>>,
}

/// One scenario's state.
pub struct World {
    pub run: Arc<Run>,
    pub nonce: Nonce,
    pub a: Arc<dyn Network>,
    pub aid: String,
    pub online: bool,
    /// A lost its network ("A loses its network") and it has not come back
    /// yet: what A sends meanwhile stays unsent.
    pub network_lost: bool,
    /// What A read while its network was lost: the page waits for no read
    /// mark, and tells one that failed again once A is connected.
    pub reading: Vec<Reading>,
    /// What A sent and the network had not taken yet, with its chat.
    pub waiting: Mutex<Vec<(String, Message)>>,
    /// When A last came online (restore).
    pub online_at: Instant,
    /// What A had the moment `restore()` returned, before anything waited
    /// on the network: its connection then and its chat list then. "before
    /// A is connected" checks this, since a later look may find A already
    /// connected.
    pub restored: Option<(Connection, Vec<ChatPreview>)>,
    pub a_log: Log,
    a_pump: Option<JoinHandle<()>>,
    /// The chats A has open: incoming messages there are read at once.
    pub open: Arc<Mutex<HashSet<String>>>,
    pub b: Arc<AccountPeer>,
    pub b_other: Other,
    pub b_log: Log,
    b_pump: Option<JoinHandle<()>>,
    pub stranger: bool,
    /// Chats other than the chat with B that had a notification when A
    /// first came online in the scenario: the test account's own unread
    /// chats (strangers, spam), which the scenario does not touch. Counting
    /// A's notifications leaves them out.
    pub background: Option<HashSet<String>>,
    pub elsewhere: Option<Arc<AccountPeer>>,
    pub ghost: bool,
    /// B's own switch: always, never, or as `ghost` says.
    pub ghost_with_b: Option<bool>,
    /// Chats A turned ghost mode on in: it goes before both.
    pub ghost_here: HashSet<String>,
    /// B's chat, once this scenario has put B on the network's list of who
    /// never sees A online: taken off it again after.
    pub hidden_from_b: Option<String>,
    /// Chats A read in ghost mode, where only the page knows it did.
    pub read_here: HashSet<String>,
    /// B went offline (`B goes offline`): its session is closed, so what
    /// it has cannot be read, and nothing reaches it.
    pub b_offline: bool,
    /// Where each named text was sent in this scenario.
    pub sent_in: HashMap<String, ChatRef>,
    /// Where B sent each named text, as B names the chat.
    pub b_sent_in: HashMap<String, Conversation>,
    /// A's ids of named messages, once found: (chat, message).
    pub ids: Mutex<HashMap<String, (String, String)>>,
    /// The last history page A read of each chat, kept across a restart.
    pub kept: Mutex<HashMap<String, Vec<Message>>>,
    /// The bytes of the last file of each kind B and A sent.
    pub sent_bytes: HashMap<(Side, Kind), Vec<u8>>,
    /// A's media sends in flight.
    pub uploads: Vec<JoinHandle<()>>,
    /// When A began sending its last big file.
    pub upload_at: Instant,
    /// The app was started again while A's file went up, and the network had
    /// no message of it yet: the page keeps such a file, not the network.
    pub upload_unlisted: bool,
    /// When the last action started.
    pub action_at: Instant,
    /// When the last action returned (a push is counted from it).
    pub action_done: Instant,
    /// A was connected to catch up after a push (the shell wakes it).
    pub woken: bool,
    /// The app is closed and stays connected (`steps::closed`).
    pub closed: Option<crate::steps::closed::Closed>,
    /// When the scenario began (Unix seconds), to tell its messages from
    /// older ones.
    pub started: i32,
    /// A's messages in the chat with B before B last sent a file: what
    /// A receives is none of them, though it may be dated as close as one
    /// sent before the scenario began.
    pub before_media: HashSet<String>,
    pub found: Option<Vec<(String, Message)>>,
    pub found_chats: Option<Vec<FoundChat>>,
    /// A's contacts ("A has the contacts …"), and what the network found of
    /// them once asked.
    pub contacts: Vec<crm_chat_core::Contact>,
    pub contact_matches: Option<Vec<crm_chat_core::ContactMatch>>,
    /// The people A last looked for on the network found.
    pub people_found: Option<Vec<crm_chat_core::Person>>,
    /// B as A's account last showed them (people scenarios).
    pub b_person: Option<crm_chat_core::Person>,
    /// A deleted a chat in this scenario.
    pub chat_deleted: bool,
    /// A blocked B, their friend: whether the block ended the friendship,
    /// it is made again once B is unblocked (`steps::people::befriend_again`).
    pub was_friend: bool,
    /// B's texts that name A: each comes with A's name before it.
    pub names_a: HashSet<String>,
    /// The groups this scenario made (`A makes a group … with B`), by alias.
    pub made_groups: Vec<String>,
    /// What the rooms steps made (`steps::rooms`).
    pub room: crate::steps::rooms::Kept,
    pub translation: Option<String>,
    pub pages: Vec<Vec<Message>>,
    pub link: Option<std::result::Result<LinkTarget, String>>,
    pub first_message: Option<Option<String>>,
    pub login: Option<Login>,
    pub push: Option<Push>,
    pub shown: Shown,
    /// What the stories, photos and posts steps found (`steps::stories`).
    pub seen: crate::steps::stories::Seen,
    /// Steps run so far in this scenario.
    pub steps: usize,
}

impl std::fmt::Debug for World {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("World")
            .field("network", &self.run.network)
            .field("kind", &self.run.kind)
            .field("online", &self.online)
            .finish_non_exhaustive()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        for task in [self.a_pump.take(), self.b_pump.take()]
            .into_iter()
            .flatten()
        {
            task.abort();
        }
        for task in self.uploads.drain(..) {
            task.abort();
        }
    }
}

tokio::task_local! {
    /// The run whose scenarios are being run. It goes with their future, not
    /// with the process: of two runs at once each keeps to its own accounts.
    static CURRENT: Arc<Run>;
}

/// Runs `scenarios` (a cucumber run, which spawns no task) with their worlds
/// made for `run`.
pub async fn on_run<T>(run: Arc<Run>, scenarios: impl Future<Output = T>) -> T {
    CURRENT.scope(run, scenarios).await
}

impl cucumber::World for World {
    type Error = anyhow::Error;

    async fn new() -> Result<Self> {
        let run = CURRENT
            .try_with(Arc::clone)
            .map_err(|_| anyhow!("no run is set"))?;
        Self::for_run(run).await
    }
}

/// Waits, at most `limit`, until account `id` is connected: a network
/// whose `restore` connects behind the list (Instagram, Messenger) answers
/// its history only then. An account that does not connect is left to the
/// step that needs it to say so.
pub async fn ready(network: &dyn Network, id: &str, limit: Duration) {
    let _: Result<()> = eventually!(limit, {
        let state = network.connection(id).await?;
        // Waiting for the network, connecting or updating: not yet. Ready,
        // or a state that will not change by waiting: done.
        anyhow::ensure!(
            !matches!(
                state,
                Connection::WaitingForNetwork
                    | Connection::ConnectingToProxy
                    | Connection::Connecting
                    | Connection::Updating
            ),
            "{state:?}"
        );
        Ok(())
    });
}

pub fn peer(name: &str, other: &Other, mention: &str) -> AccountPeer {
    let mut peer = AccountPeer::new(name, other.network.clone(), other.id.clone());
    if let Some(direct) = &other.direct {
        peer = peer.with_direct(direct.clone());
    }
    if !mention.is_empty() {
        peer = peer.with_mention(mention);
    }
    peer
}

impl World {
    pub async fn for_run(run: Arc<Run>) -> Result<Self> {
        let number = run.scenarios.fetch_add(1, Ordering::SeqCst);
        let nonce = Nonce::new(&run.nonce, number);
        let b_other = run.b.clone();
        // B may have been left offline by the scenario before.
        let _ = b_other.network.restore().await;
        ready(b_other.network.as_ref(), &b_other.id, run.connect).await;
        let b = Arc::new(peer("B", &b_other, &run.config.mention));
        // A's second session is opened as B is: its network is one of its
        // own, which nothing else restores.
        if let Some(other) = &run.elsewhere {
            let _ = other.network.restore().await;
            ready(other.network.as_ref(), &other.id, run.connect).await;
            // A device in the background: it does not keep A online, which
            // the presence and ghost scenarios check.
            let _ = other.network.set_in_use(&other.id, false).await;
        }
        // A's client is the same through the run: the scenario before may have
        // left it in ghost mode, and what this one reads before `A is online`
        // (`fresh`) would only be hidden here, not read.
        if run.a.ghost() {
            let _ = run.a.set_ghost(&run.a_id, false).await;
        }
        let elsewhere = run
            .elsewhere
            .as_ref()
            .map(|other| Arc::new(peer("A elsewhere", other, "")));
        let mut world = Self {
            a: run.a.clone(),
            aid: run.a_id.clone(),
            online: false,
            network_lost: false,
            reading: Vec::new(),
            waiting: Mutex::default(),
            online_at: Instant::now(),
            restored: None,
            a_log: Log::default(),
            a_pump: None,
            open: Arc::default(),
            b,
            b_other,
            b_log: Log::default(),
            b_pump: None,
            stranger: false,
            background: None,
            elsewhere,
            ghost: false,
            ghost_with_b: None,
            ghost_here: HashSet::new(),
            hidden_from_b: None,
            read_here: HashSet::new(),
            b_offline: false,
            sent_in: HashMap::new(),
            b_sent_in: HashMap::new(),
            ids: Mutex::default(),
            kept: Mutex::default(),
            sent_bytes: HashMap::new(),
            uploads: Vec::new(),
            upload_at: Instant::now(),
            upload_unlisted: false,
            action_at: Instant::now(),
            action_done: Instant::now(),
            woken: false,
            closed: None,
            started: unix_now() - 5,
            before_media: HashSet::new(),
            found: None,
            found_chats: None,
            contacts: Vec::new(),
            contact_matches: None,
            people_found: None,
            b_person: None,
            chat_deleted: false,
            was_friend: false,
            names_a: HashSet::new(),
            made_groups: Vec::new(),
            room: Default::default(),
            translation: None,
            pages: Vec::new(),
            link: None,
            first_message: None,
            login: None,
            push: None,
            shown: Shown::default(),
            seen: Default::default(),
            steps: 0,
            run,
            nonce,
        };
        world.start_b_pump();
        Ok(world)
    }

    /// Follows B's live events (A's typing and status reach the peer so).
    pub fn start_b_pump(&mut self) {
        if let Some(task) = self.b_pump.take() {
            task.abort();
        }
        self.b_log = Log::default();
        self.b_pump = Some(pump(
            self.b_other.network.clone(),
            self.b_other.id.clone(),
            self.b_log.clone(),
            None,
            Some(self.b.clone()),
        ));
    }

    /// Follows A's live events; reads what comes in the open chats.
    pub fn start_a_pump(&mut self) {
        self.stop_a_pump();
        self.a_pump = Some(pump(
            self.a.clone(),
            self.aid.clone(),
            self.a_log.clone(),
            Some(self.open.clone()),
            None,
        ));
    }

    pub fn stop_a_pump(&mut self) {
        if let Some(task) = self.a_pump.take() {
            task.abort();
        }
    }

    pub fn has(&self, capability: &str) -> bool {
        self.run.capabilities.has(capability)
    }

    /// A text as sent in this scenario, its markers the network's own.
    pub fn tag(&self, text: &str) -> String {
        self.nonce.tag(&crate::text::marked(text, self.a.markup()))
    }

    /// Whether a network text is the scenario's `name`.
    pub fn is(&self, actual: &str, name: &str) -> bool {
        self.nonce.is(actual, &self.expand(name))
    }

    /// A text with the configured `:alias:` texts put in (a custom emoji).
    pub fn expand(&self, text: &str) -> String {
        self.run
            .config
            .aliases
            .iter()
            .filter(|(name, _)| name.starts_with(':'))
            .fold(text.to_owned(), |text, (name, real)| {
                text.replace(name.as_str(), real)
            })
    }

    /// What an alias names on this network: as configured, else the group
    /// the run made for it, else itself.
    pub fn alias(&self, name: &str) -> String {
        if self.run.config.aliases.contains_key(name) {
            return self.run.config.alias(name);
        }
        self.run
            .groups
            .title(name)
            .or_else(|| self.run.servers.title(name))
            .unwrap_or_else(|| name.to_owned())
    }

    /// B's name as A's account shows it; the stranger's when B is one.
    pub fn b_name(&self) -> &str {
        &self.b_other.name
    }

    /// A table's `from` names A or B (or a real name): whether a message
    /// with this sender and direction is from it.
    pub fn from_is(&self, from: &str, message: &Message) -> bool {
        match from {
            "A" => message.outgoing,
            "B" => {
                !message.outgoing
                    && message
                        .sender
                        .as_ref()
                        .is_none_or(|s| self.b_name().is_empty() || s.name == self.b_name())
            }
            name => message.sender.as_ref().is_some_and(|s| s.name == name),
        }
    }

    // A's chats.

    pub async fn previews(&self) -> Result<Vec<ChatPreview>> {
        Ok(self.a.chat_previews(&self.aid).await?)
    }

    /// Whether ghost mode is on in A's chat (`web/src/ghost.ts`): the chat's
    /// own switch goes before B's, and B's before Settings.
    pub async fn ghost_in(&self, chat_id: &str) -> bool {
        if self.ghost_here.contains(chat_id) {
            return true;
        }
        match self.ghost_with_b {
            Some(with_b)
                if self
                    .a_chat(&ChatRef::Direct)
                    .await
                    .is_ok_and(|id| id == chat_id) =>
            {
                with_b
            }
            _ => self.ghost,
        }
    }

    /// A's id of a chat.
    pub async fn a_chat(&self, chat: &ChatRef) -> Result<String> {
        match chat {
            ChatRef::Direct if self.stranger => {
                let name = self.b_name().to_owned();
                let mut rows = self.previews().await?;
                if let Some(requests) = self.a.requests() {
                    rows.extend(requests.message_requests(&self.aid).await?);
                }
                rows.into_iter()
                    .find(|row| row.title == name && row.kind == ChatKind::Dialog)
                    .map(|row| row.id)
                    .ok_or_else(|| anyhow!("A has no chat with the stranger {name:?}"))
            }
            // After a login the account id may differ from the run's.
            ChatRef::Direct => Ok(
                match self.run.a_direct.strip_prefix(self.run.a_id.as_str()) {
                    Some(rest) if self.aid != self.run.a_id => format!("{}{rest}", self.aid),
                    _ => self.run.a_direct.clone(),
                },
            ),
            ChatRef::Notes => {
                let saved = self
                    .a
                    .saved()
                    .ok_or_else(|| anyhow!("the network has no savedMessages"))?;
                Ok(saved.saved_messages(&self.aid).await?.id)
            }
            ChatRef::Group(alias) => self.titled(alias, &[ChatKind::Group]).await,
            ChatRef::Channel(alias) => self.titled(alias, &[ChatKind::Channel]).await,
            ChatRef::Topic { topic, forum } => {
                let forum_id = self.titled(forum, &[ChatKind::Group]).await?;
                topic_id(self.a.as_ref(), &self.aid, &forum_id, &self.alias(topic)).await
            }
        }
    }

    async fn titled(&self, alias: &str, kinds: &[ChatKind]) -> Result<String> {
        let title = self.alias(alias);
        self.previews()
            .await?
            .into_iter()
            .find(|row| row.title == title && kinds.contains(&row.kind))
            .map(|row| row.id)
            .ok_or_else(|| anyhow!("A has no chat titled {title:?}"))
    }

    /// A's row of a chat.
    pub async fn row(&self, chat: &ChatRef) -> Result<ChatPreview> {
        let id = self.a_chat(chat).await?;
        self.row_of(&id).await
    }

    pub async fn row_of(&self, id: &str) -> Result<ChatPreview> {
        self.previews()
            .await?
            .into_iter()
            .find(|row| row.id == id)
            .ok_or_else(|| anyhow!("chat {id} is not in A's chat list"))
    }

    /// A's newest page of a chat (kept for "before its history loads").
    /// While the network is lost and it cannot be read, what a page would
    /// still show: the lines it had, and what A wrote since.
    pub async fn history(&self, chat_id: &str) -> Result<Vec<Message>> {
        let page = match self.a.messages(&self.aid, chat_id, None).await {
            Ok(page) => page,
            Err(error) if self.network_lost => {
                let kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
                let mut page = kept.get(chat_id).cloned().unwrap_or_default();
                let waiting = self.waiting.lock().unwrap_or_else(|e| e.into_inner());
                page.extend(
                    waiting
                        .iter()
                        .filter(|(chat, _)| chat == chat_id)
                        .map(|(_, message)| message.clone()),
                );
                if page.is_empty() {
                    return Err(error.into());
                }
                return Ok(page);
            }
            Err(error) => return Err(error.into()),
        };
        self.kept
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(chat_id.to_owned(), page.clone());
        Ok(page)
    }

    /// The chat a message lives in: the one named, else where its text was
    /// sent, else the chat with B.
    pub fn chat_of(&self, message: &MsgRef) -> ChatRef {
        if let Some(chat) = &message.chat {
            return chat.clone();
        }
        match &message.what {
            Named::Text(text) => self.sent_in.get(text).cloned().unwrap_or(ChatRef::Direct),
            Named::Last(..) => ChatRef::Direct,
        }
    }

    /// The message at A, newest first: by the id found before, its text,
    /// or an earlier text (after an edit).
    pub async fn find(&self, message: &MsgRef) -> Result<(String, Message)> {
        let chat = self.chat_of(message);
        let chat_id = self.a_chat(&chat).await?;
        let history = self.history(&chat_id).await?;
        let found = self.pick(&chat_id, &history, message)?;
        if let Named::Text(text) = &message.what {
            self.ids
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(text.clone(), (chat_id.clone(), found.id.clone()));
        }
        Ok((chat_id, found))
    }

    /// [`find`](Self::find) for A acting on a message: B's message may still
    /// be on its way to A (a real network delivers in a second or two), and
    /// A's own still being sent, under an id the network replaces once it is
    /// (Telegram's): it is waited for, and taken as it is if it stays so.
    pub async fn find_arrived(&self, message: &MsgRef) -> Result<(String, Message)> {
        if !self.online || self.network_lost {
            // Offline, or without a network, what is being sent stays so:
            // nothing to wait for.
            return self.find(message).await;
        }
        let sent = crate::eventually!(ARRIVAL, {
            let (chat, found) = self.find(message).await?;
            anyhow::ensure!(
                found.sending != Some(crm_chat_core::Sending::Pending),
                "{:?} is still being sent",
                found.text
            );
            Ok((chat, found))
        });
        match sent {
            Ok(found) => Ok(found),
            Err(_) => self.find(message).await,
        }
    }

    /// Picks `message` out of a history page of `chat_id`.
    pub fn pick(&self, chat_id: &str, history: &[Message], message: &MsgRef) -> Result<Message> {
        match &message.what {
            Named::Text(text) => {
                let known = self
                    .ids
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get(text)
                    .filter(|(chat, _)| chat == chat_id)
                    .map(|(_, id)| id.clone());
                if let Some(id) = known {
                    if let Some(found) = history.iter().find(|m| m.id == id) {
                        return Ok(found.clone());
                    }
                }
                history
                    .iter()
                    .rev()
                    .find(|m| {
                        self.is(&m.text, text)
                            || self.names_a.contains(text) && m.text.ends_with(&self.tag(text))
                            || m.earlier.iter().any(|earlier| self.is(earlier, text))
                    })
                    .cloned()
                    .ok_or_else(|| anyhow!("no message {text:?} in chat {chat_id}"))
            }
            Named::Last(side, kind) => history
                .iter()
                .rev()
                .find(|m| m.outgoing == (*side == Side::A) && self.is_kind(m, *kind))
                .cloned()
                .ok_or_else(|| anyhow!("no {kind:?} from {side:?} in chat {chat_id}")),
        }
    }

    /// Whether a message is of a kind the scenarios name, as the network
    /// shows that kind.
    pub fn is_kind(&self, message: &Message, kind: Kind) -> bool {
        // A GIF of the network's own panel is a GIF even where one from the
        // phone comes as a video (Discord).
        let shown = [kind.media(), self.a.arrives_as(kind.media())];
        message.media.as_ref().is_some_and(|media| {
            shown.contains(&media.kind) && (kind != Kind::ViewOnce || media.secret)
        })
    }

    // B's side.

    /// B's (or the stranger's) conversation for a chat of A's.
    pub fn b_conversation(&self, chat: &ChatRef) -> Result<Conversation> {
        Ok(match chat {
            ChatRef::Direct => Conversation::Direct,
            ChatRef::Group(alias) => Conversation::Group(self.alias(alias)),
            ChatRef::Channel(alias) => Conversation::Channel(self.alias(alias)),
            ChatRef::Notes => Conversation::Notes,
            ChatRef::Topic { .. } => bail!("Peer has no forum topics"),
        })
    }

    /// B's id of a chat, for what `Peer` does not cover (topics,
    /// comments, paging).
    pub async fn b_chat(&self, chat: &ChatRef) -> Result<String> {
        let other = &self.b_other;
        let titled = |title: String, kind: ChatKind| async move {
            other
                .network
                .chat_previews(&other.id)
                .await?
                .into_iter()
                .find(|row| row.title == title && row.kind == kind)
                .map(|row| row.id)
                .ok_or_else(|| anyhow!("B has no chat titled {title:?}"))
        };
        match chat {
            ChatRef::Direct => other
                .direct
                .clone()
                .ok_or_else(|| anyhow!("B has no chat with A configured")),
            ChatRef::Group(alias) => titled(self.alias(alias), ChatKind::Group).await,
            ChatRef::Channel(alias) => titled(self.alias(alias), ChatKind::Channel).await,
            ChatRef::Notes => {
                let saved = other
                    .network
                    .saved()
                    .ok_or_else(|| anyhow!("the network has no savedMessages"))?;
                Ok(saved.saved_messages(&other.id).await?.id)
            }
            ChatRef::Topic { topic, forum } => {
                let forum_id = titled(self.alias(forum), ChatKind::Group).await?;
                topic_id(
                    other.network.as_ref(),
                    &other.id,
                    &forum_id,
                    &self.alias(topic),
                )
                .await
            }
        }
    }

    /// B's messages in a chat, oldest first.
    pub async fn b_messages(&self, chat: &ChatRef) -> Result<Vec<Message>> {
        match chat {
            ChatRef::Topic { .. } => {
                let id = self.b_chat(chat).await?;
                Ok(self
                    .b_other
                    .network
                    .messages(&self.b_other.id, &id, None)
                    .await?)
            }
            _ => {
                use crm_chat_network::peer::Peer;
                Ok(self.b.received(&self.b_conversation(chat)?).await?)
            }
        }
    }

    /// The message at B.
    pub async fn b_find(&self, message: &MsgRef) -> Result<Message> {
        let chat = self.chat_of(message);
        // What B sent where A has no chat (B's own notes) is looked for there.
        let notes = match &message.what {
            Named::Text(text) if message.chat.is_none() => {
                matches!(self.b_sent_in.get(text), Some(Conversation::Notes))
            }
            _ => false,
        };
        let messages = if notes {
            use crm_chat_network::peer::Peer;
            self.b.received(&Conversation::Notes).await?
        } else {
            self.b_messages(&chat).await?
        };
        match &message.what {
            Named::Text(text) => messages
                .iter()
                .rev()
                .find(|m| self.is(&m.text, text) || m.earlier.iter().any(|e| self.is(e, text)))
                .cloned()
                .ok_or_else(|| anyhow!("B has no message {text:?}")),
            Named::Last(side, kind) => messages
                .iter()
                .rev()
                // At B, B's own messages are the outgoing ones.
                .find(|m| m.outgoing == (*side == Side::B) && self.is_kind(m, *kind))
                .cloned()
                .ok_or_else(|| anyhow!("B has no {kind:?} from {side:?}")),
        }
    }

    /// The text `Peer` finds a message by: its text at the peer.
    pub async fn peer_text(&self, message: &MsgRef) -> Result<String> {
        Ok(self.b_find(message).await?.text)
    }

    // A's connection.

    /// `restore()` and the pump; `wait`: until `Ready`.
    pub async fn come_online(&mut self, wait: bool) -> Result<()> {
        let accounts = self.a.restore().await?;
        anyhow::ensure!(
            accounts.iter().any(|account| account.id == self.aid) || accounts.is_empty(),
            "restore() does not list A ({}): {:?}",
            self.aid,
            accounts.iter().map(|a| &a.id).collect::<Vec<_>>()
        );
        // Look at once, before the pump or a wait gives the client time to
        // connect.
        let state = self.a.connection(&self.aid).await?;
        let previews = self.previews().await?;
        self.restored = Some((state, previews));
        self.online = true;
        self.woken = false;
        self.online_at = Instant::now();
        self.note_connection().await;
        self.start_a_pump();
        if self.background.is_none() {
            self.background = Some(self.background_unread().await);
        }
        if wait {
            eventually!(self.run.connect, {
                let state = self.connection().await?;
                anyhow::ensure!(state == Connection::Ready, "A's connection is {state:?}");
                Ok(())
            })?;
        }
        Ok(())
    }

    /// The chats with a notification now (unread, not muted), but the
    /// chat with B: see [`World::background`].
    async fn background_unread(&self) -> HashSet<String> {
        let previews = self.a.chat_previews(&self.aid).await.unwrap_or_default();
        crm_chat_network::notices::unread(&previews)
            .into_iter()
            .map(|chat| chat.id.clone())
            .filter(|id| *id != self.run.a_direct)
            .collect()
    }

    /// The scenario writes in `chat`: its notifications count, however
    /// unread it was when A came online ([`World::background`]).
    pub async fn touches(&mut self, chat: &ChatRef) {
        if self.background.as_ref().is_none_or(HashSet::is_empty) {
            return;
        }
        if let Ok(id) = self.a_chat(chat).await {
            if let Some(background) = self.background.as_mut() {
                background.remove(&id);
            }
        }
    }

    pub async fn go_offline(&mut self) {
        self.stop_a_pump();
        self.a.close().await;
        self.online = false;
        self.network_lost = false;
        self.woken = false;
    }

    /// A's connection now, noted in the log.
    pub async fn connection(&self) -> Result<Connection> {
        let state = self.a.connection(&self.aid).await?;
        self.a_log
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push((Instant::now(), LiveEvent::Connection { state }));
        Ok(state)
    }

    async fn note_connection(&self) {
        let _ = self.connection().await;
    }

    /// A's live events since `since`.
    pub fn a_events(&self, since: Instant) -> Vec<LiveEvent> {
        self.a_log
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .filter(|(at, _)| *at >= since)
            .map(|(_, event)| event.clone())
            .collect()
    }

    pub fn b_events(&self, since: Instant) -> Vec<LiveEvent> {
        self.b_log
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .filter(|(at, _)| *at >= since)
            .map(|(_, event)| event.clone())
            .collect()
    }

    /// A sample file of a kind: the samples directory's, or made up.
    pub fn sample(&self, kind: Kind, seconds: Option<i32>) -> (String, Vec<u8>) {
        let name = match (kind, seconds) {
            (Kind::Voice, Some(n)) => format!("voice-{n}s.ogg"),
            _ => kind.sample().to_owned(),
        };
        let path = self.run.samples.join(&name);
        if let Ok(bytes) = std::fs::read(&path) {
            return (name, bytes);
        }
        if let (Kind::Voice, Some(_)) = (kind, seconds) {
            if let Ok(bytes) = std::fs::read(self.run.samples.join(kind.sample())) {
                return (kind.sample().to_owned(), bytes);
            }
        }
        let bytes = match kind {
            Kind::Photo | Kind::ViewOnce => crate::steps::a::COVER.to_vec(),
            _ => generated(64 * 1024, name.len() as u8),
        };
        (name, bytes)
    }
}

/// A forum topic's chat id: `<forum>~t<topic>` (`crates/telegram`'s
/// threads).
/// Whether a topic called `is` is the scenario's: Discord's channels have
/// no capitals and no spaces.
pub fn same_topic(is: &str, wanted: &str) -> bool {
    let plain = |name: &str| {
        let words: Vec<_> = name.split_whitespace().collect();
        words.join("-").to_lowercase()
    };
    is == wanted || plain(is) == plain(wanted)
}

/// The topic of that very name, else one the network writes otherwise.
pub fn named_topic<'a>(topics: &'a [ForumTopic], name: &str) -> Option<&'a ForumTopic> {
    let exact = topics.iter().find(|topic| topic.info.name == name);
    exact.or_else(|| {
        topics
            .iter()
            .find(|topic| same_topic(&topic.info.name, name))
    })
}

pub async fn topic_id(network: &dyn Network, id: &str, forum: &str, topic: &str) -> Result<String> {
    let forums = network
        .forums()
        .ok_or_else(|| anyhow!("the network has no forums"))?;
    let page = forums.forum_topics(id, forum, None).await?;
    named_topic(&page.topics, topic)
        .map(|t| format!("{forum}~t{}", t.info.id))
        .ok_or_else(|| anyhow!("the forum {forum} has no topic {topic:?}"))
}

/// Bytes of a given size that differ per run (so a network cannot
/// deduplicate them with an earlier upload).
pub fn generated(size: usize, seed: u8) -> Vec<u8> {
    let mut salt = [0u8; 8];
    let _ = getrandom::fill(&mut salt);
    (0..size)
        .map(|i| {
            salt[i % 8]
                .wrapping_add(seed)
                .wrapping_add((i / 8) as u8)
                .wrapping_mul(31)
        })
        .collect()
}

/// `size` generated bytes as a file of `kind`: a video (round or GIF too)
/// is an MP4 container (an `ftyp` box, then one `mdat` box holding the
/// rest), as a network that takes only MP4 as video (WhatsApp) wants it;
/// anything else is the bytes as they are.
pub fn generated_media(kind: crate::sentence::Kind, size: usize) -> Vec<u8> {
    use crate::sentence::Kind;
    let mut bytes = generated(size, kind as u8);
    if matches!(kind, Kind::Video | Kind::Round | Kind::Gif) && size >= 32 {
        let mdat = u32::try_from(size - 24).unwrap_or(u32::MAX);
        let mut header = Vec::with_capacity(32);
        header.extend_from_slice(&24u32.to_be_bytes());
        header.extend_from_slice(b"ftypisom\0\0\x02\0isommp42");
        header.extend_from_slice(&mdat.to_be_bytes());
        header.extend_from_slice(b"mdat");
        bytes[..32].copy_from_slice(&header);
    }
    bytes
}

/// A 1×1 PNG.
pub const TINY_PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0xf0,
    0x1f, 0x00, 0x05, 0x00, 0x01, 0xff, 0x89, 0x99, 0x3d, 0x1d, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

/// Follows an account's `updates`: logs every event, hands them to the
/// peer (`observe`), and reads incoming messages in the open chats as the
/// page does (`markOpenRead`): every message it has there, the oldest first,
/// each time one comes.
fn pump(
    network: Arc<dyn Network>,
    id: String,
    log: Log,
    open: Option<Arc<Mutex<HashSet<String>>>>,
    peer: Option<Arc<AccountPeer>>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut first = true;
        let mut shown: HashMap<String, Vec<String>> = HashMap::new();
        loop {
            match network.updates(&id, first).await {
                Ok(events) => {
                    first = false;
                    let now = Instant::now();
                    if let Some(peer) = &peer {
                        peer.observe(&events);
                    }
                    if let Some(open) = &open {
                        let chats = open.lock().unwrap_or_else(|e| e.into_inner()).clone();
                        for event in &events {
                            if let LiveEvent::Message { chat_id, message } = event {
                                if !message.outgoing && chats.contains(chat_id) {
                                    let ids = shown.entry(chat_id.clone()).or_default();
                                    ids.push(message.id.clone());
                                    let newest = &ids[ids.len().saturating_sub(100)..];
                                    let _ = network.mark_read(&id, chat_id, newest).await;
                                }
                            }
                        }
                    }
                    if events.is_empty() {
                        // A network that answers at once with nothing.
                        tokio::time::sleep(Duration::from_millis(200)).await;
                    }
                    log.lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .extend(events.into_iter().map(|event| (now, event)));
                }
                Err(_) => tokio::time::sleep(Duration::from_secs(1)).await,
            }
        }
    })
}

/// Waits for a connection-ish thing with a context.
pub async fn within<T>(
    limit: Duration,
    what: &str,
    work: impl std::future::Future<Output = Result<T>>,
) -> Result<T> {
    tokio::time::timeout(limit, work)
        .await
        .with_context(|| format!("{what} took longer than {limit:?}"))?
}

/// Now, in Unix seconds.
pub fn unix_now() -> i32 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i32)
        .unwrap_or_default()
}
