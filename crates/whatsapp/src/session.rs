//! The running connection: whatsapp-rust's client in the background, its
//! events applied to this client's store in arrival order and passed on as
//! [`Update`]s.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock, Weak};
use std::time::Duration;

use tokio::sync::mpsc;
use whatsapp_rust::pair_code::PairCodeOptions;
use whatsapp_rust::prelude::{
    Bot, BotHandle, Client, Event, EventHandler, EventInterest, EventKind, Jid, SqliteStore,
};
use whatsapp_rust::wacore::store::DevicePropsOverride;
use whatsapp_rust::waproto::whatsapp::device_props::PlatformType;

use crate::model::{Account, Connection, LoginStep, Update};
use crate::store::Store;
use crate::{ids, live, qr, Error, Options};

/// whatsapp-rust's session (keys, device, app state), in the account's
/// directory.
pub const SESSION_DB: &str = "session.db";
/// What SQLite may keep beside a database, itself included.
pub const DB_SUFFIXES: [&str; 4] = ["", "-wal", "-shm", "-journal"];
/// This client's chats and messages.
pub const MESSAGES_DB: &str = "messages.db";
/// The current login QR code.
pub const QR_PNG: &str = "qr.png";
/// The store's mark of a login WhatsApp ended.
const LOGGED_OUT: &str = "loggedOut";

/// What the phone lists this device as (Settings → Linked devices). It is
/// what WhatsApp Web in Chrome on Linux registers, so the session looks
/// like the official web client; whatsapp-rust's own default is an
/// `os` of "rust" on an unknown platform. It is sent when linking, so a
/// change here shows only on devices linked after it.
fn device_props() -> DevicePropsOverride {
    DevicePropsOverride::new()
        .with_os("Linux")
        .with_platform_type(PlatformType::CHROME)
}

/// whatsapp-rust's client on a session, not connected yet: the only place
/// one is made, for a login, a saved session and an account a push woke.
async fn bot(
    backend: SqliteStore,
    events: Forward,
    pair_phone: Option<&str>,
) -> Result<Bot, Error> {
    let http = crate::transport::ChromeHttpClient::new()
        .map_err(|err| Error::Io(format!("HTTP client: {err}")))?;
    let mut builder = Bot::builder()
        .with_backend(backend)
        .with_transport_factory(crate::transport::ChromeTransportFactory::new())
        .with_http_client(http)
        .with_device_props(device_props())
        .with_presence_policy(crate::presence::POLICY)
        .with_event_handler(events);
    if let Some(phone) = pair_phone {
        builder = builder.with_pair_code(PairCodeOptions {
            phone_number: phone.to_owned(),
            ..Default::default()
        });
    }
    builder.build().await.map_err(wa_error)
}

/// The account's own JIDs and name.
#[derive(Debug, Clone, Default)]
pub struct Own {
    pub pn: Option<Jid>,
    pub lid: Option<Jid>,
    pub name: String,
}

impl Own {
    pub fn jids(&self) -> Vec<&Jid> {
        self.pn.iter().chain(self.lid.iter()).collect()
    }

    pub fn account(&self) -> Option<Account> {
        let pn = self.pn.as_ref()?;
        Some(Account {
            id: ids::bare(pn).to_string(),
            lid: self.lid.as_ref().map(|lid| ids::bare(lid).to_string()),
            name: self.name.clone(),
            phone: ids::phone(pn),
        })
    }
}

struct Running {
    handle: BotHandle,
    pump: tokio::task::JoinHandle<()>,
    /// Looks at the clock for the account's limits.
    watch: tokio::task::JoinHandle<()>,
}

pub struct Inner {
    pub dir: PathBuf,
    pub options: Options,
    pub store: Store,
    updates: mpsc::UnboundedSender<Update>,
    running: tokio::sync::Mutex<Option<Running>>,
    client: RwLock<Option<Arc<Client>>>,
    own: RwLock<Own>,
    /// WhatsApp ended the login (kept in the store): the session is not tried
    /// again, the chats stay.
    logged_out: AtomicBool,
    /// Groups whose subject was asked for in this session.
    asked: Mutex<HashSet<String>>,
    /// Per chat, the time up to which another device of the account read it
    /// (its `read-self` receipt), for messages that arrive after the receipt
    /// that covers them: the offline queue can hand over the receipt first.
    read_elsewhere: Mutex<HashMap<String, ReadElsewhere>>,
    /// What the server acknowledged of what this account sent.
    pub(crate) acks: Arc<Acks>,
    /// Per file, the download writing it now: a second ask for the same
    /// file waits for it, then finds the file whole.
    downloads: Mutex<HashMap<PathBuf, Weak<tokio::sync::Mutex<()>>>>,
    /// Held while the messages written offline go out (`outbox`).
    pub(crate) outbox: tokio::sync::Mutex<()>,
    /// The people whose presence this client subscribed to.
    watched: Mutex<HashSet<String>>,
    /// Abouts and group descriptions asked for lately.
    pub(crate) asked_for: crate::bio::Asked,
    /// The last presence each subscribed person sent: online, and when
    /// last seen (Unix seconds) when they share it.
    presences: Mutex<HashMap<String, (bool, Option<i64>)>>,
    /// Whether this account itself shows online.
    pub(crate) presence: crate::presence::Presence,
    /// What WhatsApp allows the account for the moment.
    pub(crate) limits: crate::limits::Limits,
    /// The questions about pictures on their way.
    pub(crate) pictures: crate::pictures::Pictures,
    pub(crate) cards: crate::cards::Cards,
    pub(crate) calls: crate::service::Calls,
    /// For those a group could not take in: the invites to send them.
    pub(crate) invites: crate::rooms::Invites,
    /// The channel open on the page.
    pub(crate) open_channel: crate::channels::Open,
    /// Which reactions the channels opened take.
    pub(crate) channel_takes: crate::channels::Rules,
    /// Group subjects and channel names were fetched since the last start.
    titles_fetched: AtomicBool,
}

/// How far another device of the account read a chat: the messages its
/// `read-self` receipts named, and the latest such receipt's time.
#[derive(Debug, Default)]
pub(crate) struct ReadElsewhere {
    ids: HashSet<String>,
    at: i64,
}

impl ReadElsewhere {
    fn read(&mut self, ids: &[String], ts: i64) {
        self.ids.extend(ids.iter().cloned());
        self.at = self.at.max(ts);
    }

    /// Named by a receipt, or sent before one (strictly: a message of the
    /// receipt's own second may have come after the read).
    fn covers(&self, id: &str, ts: i64) -> bool {
        self.ids.contains(id) || ts < self.at
    }
}

/// The server's answer to a sent message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Ack {
    /// The nack code when the server refused the message.
    pub refused: Option<String>,
    /// When the server took it (Unix seconds): the time the other side sees.
    pub at: Option<i64>,
}

/// How many acknowledged message ids are kept for a send to find.
const ACKS_KEPT: usize = 256;

/// The server's acknowledgements of the messages this account sent, newest
/// last, kept for a while: a send waits for its own, which may come before
/// it starts waiting.
#[derive(Default)]
pub(crate) struct Acks {
    /// By message id.
    seen: Mutex<std::collections::VecDeque<(String, Ack)>>,
    came: tokio::sync::Notify,
}

impl Acks {
    fn take(&self, ack: &whatsapp_rust::wacore::types::events::ServerAck) {
        if ack.class.as_deref() != Some("message") {
            return;
        }
        let mut seen = self
            .seen
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if seen.len() >= ACKS_KEPT {
            seen.pop_front();
        }
        seen.push_back((
            ack.id.clone(),
            Ack {
                refused: ack.error.clone(),
                at: ack.timestamp.map(|at| at.as_secs()),
            },
        ));
        drop(seen);
        self.came.notify_waiters();
    }

    fn find(&self, id: &str) -> Option<Ack> {
        self.seen
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .iter()
            .rev()
            .find(|(seen, _)| seen == id)
            .map(|(_, ack)| ack.clone())
    }

    /// Waits up to `limit` for the server's answer to message `id`; `None`
    /// when none came.
    pub(crate) async fn wait(&self, id: &str, limit: Duration) -> Option<Ack> {
        let deadline = tokio::time::Instant::now() + limit;
        loop {
            let came = self.came.notified();
            if let Some(answer) = self.find(id) {
                return Some(answer);
            }
            if tokio::time::timeout_at(deadline, came).await.is_err() {
                return self.find(id);
            }
        }
    }
}

pub fn store_error(error: rusqlite::Error) -> Error {
    Error::Store(error.to_string())
}

/// Keeps in the closed account in `dir` whether WhatsApp ended its login.
pub fn keep_logged_out(dir: &std::path::Path, logged_out: bool) -> Result<(), Error> {
    Store::open(&dir.join(MESSAGES_DB))
        .and_then(|store| {
            store.write(|db| {
                db.set_meta("linked", if logged_out { "" } else { "1" })?;
                db.set_meta(LOGGED_OUT, if logged_out { "1" } else { "" })
            })
        })
        .map_err(store_error)
}

fn wa_error(error: impl std::fmt::Display) -> Error {
    Error::WhatsApp(error.to_string())
}

impl Inner {
    pub fn new(
        dir: PathBuf,
        options: Options,
        updates: mpsc::UnboundedSender<Update>,
    ) -> Result<Self, Error> {
        std::fs::create_dir_all(&dir).map_err(|error| Error::Io(error.to_string()))?;
        let store = Store::open(&dir.join(MESSAGES_DB)).map_err(store_error)?;
        let logged_out = store
            .read(|db| db.meta(LOGGED_OUT))
            .map_err(store_error)?
            .is_some_and(|logged_out| !logged_out.is_empty());
        Ok(Self {
            dir,
            options,
            store,
            updates,
            running: tokio::sync::Mutex::new(None),
            client: RwLock::new(None),
            own: RwLock::new(Own::default()),
            logged_out: AtomicBool::new(logged_out),
            asked: Mutex::new(HashSet::new()),
            titles_fetched: AtomicBool::new(false),
            read_elsewhere: Mutex::new(HashMap::new()),
            acks: Arc::new(Acks::default()),
            downloads: Mutex::new(HashMap::new()),
            outbox: tokio::sync::Mutex::new(()),
            watched: Mutex::new(HashSet::new()),
            asked_for: crate::bio::Asked::default(),
            presences: Mutex::new(HashMap::new()),
            presence: crate::presence::Presence::default(),
            limits: crate::limits::Limits::default(),
            pictures: crate::pictures::Pictures::default(),
            cards: crate::cards::cards(),
            calls: crate::service::Calls::default(),
            invites: crate::rooms::Invites::default(),
            open_channel: crate::channels::Open::default(),
            channel_takes: crate::channels::Rules::default(),
        })
    }

    /// Another device read chat `chat_id`: the messages `ids`, at `ts`
    /// (Unix seconds).
    pub(crate) fn read_elsewhere(&self, chat_id: &str, ids: &[String], ts: i64) {
        self.read_elsewhere
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .entry(chat_id.to_owned())
            .or_default()
            .read(ids, ts);
    }

    /// Whether incoming message `id` of `ts` in chat `chat_id` was already
    /// read on another device.
    pub(crate) fn was_read_elsewhere(&self, chat_id: &str, id: &str, ts: i64) -> bool {
        self.read_elsewhere
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .get(chat_id)
            .is_some_and(|read| read.covers(id, ts))
    }

    /// Notes a chat whose person's presence is subscribed to; false when it
    /// already was.
    pub(crate) fn watch(&self, chat_id: &str) -> bool {
        self.watched
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .insert(chat_id.to_owned())
    }

    /// Keeps the presence a person (their chat) sent.
    pub(crate) fn saw_presence(&self, chat_id: &str, online: bool, last_seen: Option<i64>) {
        self.presences
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .insert(chat_id.to_owned(), (online, last_seen));
    }

    /// The last presence a person (their chat) sent.
    pub(crate) fn presence_of(&self, chat_id: &str) -> Option<(bool, Option<i64>)> {
        self.presences
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .get(chat_id)
            .copied()
    }

    /// Forgets a subscription that did not go through.
    pub(crate) fn unwatch(&self, chat_id: &str) {
        self.watched
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .remove(chat_id);
    }

    /// The lock a download of the file at `path` holds while it writes it.
    pub(crate) fn download_lock(&self, path: &std::path::Path) -> Arc<tokio::sync::Mutex<()>> {
        let mut downloads = self
            .downloads
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        downloads.retain(|_, lock| lock.strong_count() > 0);
        if let Some(lock) = downloads.get(path).and_then(Weak::upgrade) {
            return lock;
        }
        let lock = Arc::new(tokio::sync::Mutex::new(()));
        downloads.insert(path.to_owned(), Arc::downgrade(&lock));
        lock
    }

    /// Tells the page what a message shows besides its text now, if the
    /// message is here.
    pub(crate) fn tell_extras(&self, chat: &str, message: &str) -> Result<(), Error> {
        let shown = self
            .store
            .read(|db| {
                let (Some(chat), Some(row)) = (db.chat(chat)?, db.message(chat, message)?) else {
                    return Ok(None);
                };
                crate::view::message(db, &row, chat.kind).map(Some)
            })
            .map_err(store_error)?;
        if let Some(message) = shown {
            self.emit(Update::Extras {
                message: Box::new(message),
            });
        }
        Ok(())
    }

    pub fn emit(&self, update: Update) {
        // A dropped receiver means the caller stopped listening; the store
        // still has everything.
        let _ = self.updates.send(update);
    }

    pub fn own(&self) -> Own {
        self.own
            .read()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }

    fn set_own(&self, own: Own) {
        *self
            .own
            .write()
            .unwrap_or_else(|poison| poison.into_inner()) = own;
    }

    /// Keeps the account's new name.
    pub(crate) fn renamed(&self, name: &str) -> Result<(), Error> {
        let mut own = self.own();
        name.clone_into(&mut own.name);
        self.keep_own(&own)?;
        self.set_own(own);
        Ok(())
    }

    /// Whether WhatsApp ended this account's login.
    pub fn logged_out(&self) -> bool {
        self.logged_out.load(Ordering::Relaxed)
    }

    pub fn client(&self) -> Result<Arc<Client>, Error> {
        if self.logged_out() {
            return Err(Error::LoggedOut);
        }
        self.client
            .read()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
            .ok_or(Error::NotLoggedIn)
    }

    /// Starts whatsapp-rust on the session in the account's directory. A
    /// linked session connects; a new one shows QR codes (and a pairing
    /// code when [`Options::pair_phone`] is set). One WhatsApp logged out does
    /// not connect: it is who it was, with its chats.
    pub async fn start(self: &Arc<Self>) -> Result<(), Error> {
        let mut running = self.running.lock().await;
        if running.is_some() {
            return Ok(());
        }
        if self.logged_out() {
            self.set_own(self.kept_own()?);
            self.emit(Update::Connection(Connection::LoggedOut {
                reason: "logged out before".into(),
            }));
            return Ok(());
        }
        // From here on it is the real WhatsApp. A unit test once asked it for
        // a pairing code.
        if cfg!(test) {
            return Err(Error::Io("a unit test reaches no network".into()));
        }
        self.titles_fetched.store(false, Ordering::Relaxed);
        self.load_limits()?;
        let path = self.dir.join(SESSION_DB);
        let path = path
            .to_str()
            .ok_or_else(|| Error::Io(format!("not a UTF-8 path: {}", path.display())))?;
        let backend = SqliteStore::open(path).await.map_err(wa_error)?;
        let (events, receiver) = mpsc::unbounded_channel();
        let linked = self
            .store
            .read(|db| db.meta("linked"))
            .map_err(store_error)?
            .is_some_and(|linked| !linked.is_empty());
        let pair_phone = self.options.pair_phone.as_deref().filter(|_| !linked);
        let bot = bot(backend, Forward(events, self.acks.clone()), pair_phone).await?;
        let client = bot.client();
        self.set_own(Own {
            pn: client.pn(),
            lid: client.lid(),
            name: client.push_name(),
        });
        *self
            .client
            .write()
            .unwrap_or_else(|poison| poison.into_inner()) = Some(client.clone());
        let handle = bot.spawn();
        let pump = tokio::spawn(pump(Arc::downgrade(self), client, receiver));
        *running = Some(Running {
            handle,
            pump,
            watch: tokio::spawn(crate::limits::watch(Arc::downgrade(self))),
        });
        Ok(())
    }

    /// Stops the connection; the session stays on disk.
    pub async fn stop(&self) {
        let running = self.running.lock().await.take();
        *self
            .client
            .write()
            .unwrap_or_else(|poison| poison.into_inner()) = None;
        if let Some(running) = running {
            running.watch.abort();
            let _report = running.handle.shutdown().await;
            running.pump.abort();
            // Nothing of the old connection is written once this returns.
            let _ = running.pump.await;
        }
    }

    /// Unlinks this device from the phone and forgets the session.
    pub async fn logout(&self) -> Result<(), Error> {
        // WhatsApp has unlinked it already when it logged it out.
        if !self.logged_out() {
            let _report = self.client()?.logout().await;
        }
        self.stop().await;
        self.forget_session()
    }

    /// Deletes the session database: the next start shows QR codes.
    pub fn forget_session(&self) -> Result<(), Error> {
        for suffix in DB_SUFFIXES {
            let path = self.dir.join(format!("{SESSION_DB}{suffix}"));
            match std::fs::remove_file(&path) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(Error::Io(format!("{}: {error}", path.display()))),
            }
        }
        // The chats stay: linking the same account again keeps them.
        self.store
            .write(|db| {
                db.set_meta("linked", "")?;
                db.set_meta(LOGGED_OUT, "")
            })
            .map_err(store_error)?;
        self.logged_out.store(false, Ordering::Relaxed);
        self.set_own(Own::default());
        Ok(())
    }

    /// Whether a group's subject was already asked for in this session;
    /// marks it asked.
    pub fn first_ask(&self, group: &str) -> bool {
        self.asked
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .insert(group.to_owned())
    }

    /// A group's subject may be asked for once more: this account was
    /// brought into it, and may have been in it before under another name.
    pub fn ask_again(&self, group: &str) {
        self.asked
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .remove(group);
    }

    async fn on_event(self: &Arc<Self>, client: &Arc<Client>, event: Arc<Event>) {
        let result = match &*event {
            Event::PairingQrCode(code) => self.on_qr(&code.code, code.timeout),
            Event::PairingCode(code) => {
                self.emit(Update::Login(LoginStep::PairCode {
                    code: code.code.clone(),
                    expires_in: code.timeout.as_secs(),
                }));
                Ok(())
            }
            Event::PairingCodeRefresh(_) => {
                self.request_pair_code(client);
                Ok(())
            }
            Event::PairingCodeError(error) => {
                self.emit(Update::Login(LoginStep::Failed {
                    error: format!(
                        "WhatsApp gave no code for this number. Check it, or use the QR code. ({})",
                        error.error
                    ),
                }));
                Ok(())
            }
            Event::PairingQrCodesExhausted(_) => {
                self.remove_qr();
                self.emit(Update::Login(LoginStep::QrExpired));
                Ok(())
            }
            Event::PairSuccess(paired) => {
                self.on_paired(&paired.id, &paired.lid, &paired.business_name)
            }
            Event::PairError(error) => {
                self.emit(Update::Login(LoginStep::Failed {
                    error: error.error.clone(),
                }));
                Ok(())
            }
            Event::Connected(_) => self.on_connected(client),
            Event::Disconnected(_)
            | Event::LoggedOut(_)
            | Event::StreamReplaced(_)
            | Event::TemporaryBan(_)
            | Event::ClientOutdated(_)
            | Event::ConnectFailure(_) => self
                .on_connection(&event)
                .and(self.limits_disconnected(&event)),
            Event::ReachoutTimelockUpdate(update) => {
                self.on_time_lock(&update.state, crate::view::now())
            }
            Event::SelfPushNameUpdated(name) => {
                let kept = self.renamed(&name.new_name);
                self.tell_presence_later(client);
                kept
            }
            Event::HistorySync(_) => self.on_history(event.clone()).await,
            _ => live::apply(self, client, &event),
        };
        if let Err(error) = result {
            log::warn!("whatsapp: {error}");
        }
    }

    /// What became of the connection. whatsapp-rust connects again by itself
    /// after a drop or when the server is busy; it gives up on the rest.
    pub(crate) fn on_connection(&self, event: &Event) -> Result<(), Error> {
        let connection = match event {
            // The end of a connection that was logged out is no news.
            Event::Disconnected(_) if self.logged_out() => return Ok(()),
            Event::Disconnected(_) => Connection::Reconnecting,
            Event::LoggedOut(logged_out) => {
                let kept = self.end_login();
                self.emit(Update::Connection(Connection::LoggedOut {
                    reason: format!("{:?}", logged_out.reason),
                }));
                return kept;
            }
            Event::StreamReplaced(_) => Connection::Replaced,
            Event::TemporaryBan(ban) => Connection::Banned {
                reason: format!("{:?} for {} s", ban.code, ban.expire.as_secs()),
            },
            Event::ClientOutdated(_) => Connection::Outdated,
            // A busy server is tried again, and its `Disconnected` says so.
            Event::ConnectFailure(failure) if !failure.reason.should_reconnect() => {
                Connection::Refused {
                    reason: format!("{:?}", failure.reason),
                }
            }
            _ => return Ok(()),
        };
        self.emit(Update::Connection(connection));
        Ok(())
    }

    /// The session is dead: later starts show the account as it is kept here.
    /// A login given up before it linked leaves no account to show.
    fn end_login(&self) -> Result<(), Error> {
        let own = self.own();
        let was_linked = own.pn.is_some();
        self.logged_out.store(was_linked, Ordering::Relaxed);
        self.keep_own(&own)?;
        self.store
            .write(|db| {
                db.set_meta("linked", "")?;
                db.set_meta(LOGGED_OUT, if was_linked { "1" } else { "" })
            })
            .map_err(store_error)
    }

    /// Keeps who the account is beside its chats.
    fn keep_own(&self, own: &Own) -> Result<(), Error> {
        self.store
            .write(|db| {
                if let Some(pn) = &own.pn {
                    db.set_meta("account", &ids::bare(pn).to_string())?;
                }
                if let Some(lid) = &own.lid {
                    db.set_meta("lid", &ids::bare(lid).to_string())?;
                }
                if !own.name.is_empty() {
                    db.set_meta("name", &own.name)?;
                }
                Ok(())
            })
            .map_err(store_error)
    }

    fn kept_own(&self) -> Result<Own, Error> {
        self.store
            .read(|db| {
                let jid = |key| db.meta(key).map(|id| id.as_deref().and_then(ids::parse));
                Ok(Own {
                    pn: jid("account")?,
                    lid: jid("lid")?,
                    name: db.meta("name")?.unwrap_or_default(),
                })
            })
            .map_err(store_error)
    }

    fn on_qr(&self, code: &str, timeout: Duration) -> Result<(), Error> {
        let png = self.dir.join(QR_PNG);
        qr::write_png(code, &png).map_err(Error::Io)?;
        self.emit(Update::Login(LoginStep::Qr {
            link: code.to_owned(),
            png,
            expires_in: timeout.as_secs(),
        }));
        Ok(())
    }

    fn remove_qr(&self) {
        let _ = std::fs::remove_file(self.dir.join(QR_PNG));
    }

    fn request_pair_code(self: &Arc<Self>, client: &Arc<Client>) {
        let Some(phone) = self.options.pair_phone.clone() else {
            return;
        };
        let client = client.clone();
        // The new code arrives as `PairingCode`, a failure as
        // `PairingCodeError`.
        tokio::spawn(async move {
            let _ = client
                .pair_with_code(PairCodeOptions {
                    phone_number: phone,
                    ..Default::default()
                })
                .await;
        });
    }

    fn on_paired(&self, id: &Jid, lid: &Jid, name: &str) -> Result<(), Error> {
        self.remove_qr();
        let own = Own {
            pn: Some(ids::bare(id)),
            lid: Some(ids::bare(lid)),
            name: name.to_owned(),
        };
        self.remember_account(&own)?;
        self.set_own(own.clone());
        // Another account's limits are gone; this one was linked with its
        // phone.
        self.load_limits()?;
        self.saw_phone(crate::view::now())?;
        if let Some(account) = own.account() {
            self.emit(Update::Login(LoginStep::LoggedIn { account }));
        }
        Ok(())
    }

    /// Records which account this directory holds. Another account than
    /// the one before means the old chats are not this account's: they go.
    fn remember_account(&self, own: &Own) -> Result<(), Error> {
        let Some(pn) = &own.pn else {
            return Ok(());
        };
        let id = ids::bare(pn).to_string();
        self.store
            .write(|db| {
                if db.meta("account")?.is_some_and(|old| old != id) {
                    db.clear()?;
                }
                db.set_meta("linked", "1")?;
                db.set_meta(LOGGED_OUT, "")?;
                if let Some(lid) = &own.lid {
                    db.set_alias(&lid.user, &pn.user)?;
                }
                Ok(())
            })
            .map_err(store_error)?;
        self.logged_out.store(false, Ordering::Relaxed);
        self.keep_own(own)
    }

    /// As if this account had linked and connected.
    #[cfg(test)]
    pub(crate) fn link_for_test(&self, pn: &str, name: &str) {
        let own = Own {
            pn: ids::parse(pn),
            lid: None,
            name: name.to_owned(),
        };
        self.remember_account(&own).expect("remembers");
        self.set_own(own);
    }

    fn on_connected(self: &Arc<Self>, client: &Arc<Client>) -> Result<(), Error> {
        let own = Own {
            pn: client.pn(),
            lid: client.lid(),
            name: client.push_name(),
        };
        self.remember_account(&own)?;
        self.set_own(own);
        self.emit(Update::Connection(Connection::Ready));
        self.limits_connected(crate::view::now())?;
        self.tell_presence_later(client);
        crate::push::on_connected(self, client);
        crate::outbox::flush_later(self);
        self.offer_missed_pictures()?;
        if self.titles_fetched.swap(true, Ordering::Relaxed) {
            return Ok(());
        }
        // Group subjects and channel names: one request each, as WhatsApp
        // Web makes after connecting.
        let inner = self.clone();
        let client = client.clone();
        tokio::spawn(async move {
            if let Err(error) = live::refresh_titles(&inner, &client).await {
                log::warn!("whatsapp: chat titles: {error}");
            }
            if let Err(error) = inner.read_lists(&client).await {
                log::warn!("whatsapp: lists: {error}");
            }
        });
        Ok(())
    }

    async fn on_history(self: &Arc<Self>, event: Arc<Event>) -> Result<(), Error> {
        let inner = self.clone();
        let own = self.own();
        let applied = tokio::task::spawn_blocking(move || {
            let Event::HistorySync(lazy) = &*event else {
                return Ok(None);
            };
            let Some(history) = lazy.get() else {
                return Err(Error::WhatsApp(
                    "a history sync chunk did not decode".into(),
                ));
            };
            crate::history::apply(&inner.store, &own, history).map(Some)
        })
        .await
        .map_err(|error| Error::WhatsApp(error.to_string()))??;
        if let Some(applied) = applied {
            // Only the phone sends these.
            self.saw_phone(crate::view::now())?;
            for removed in applied.removed {
                self.emit(Update::ChatRemoved { chat_id: removed });
            }
            self.emit(Update::History {
                chats: applied.chats,
                messages: applied.messages,
                progress: applied.progress,
            });
        }
        Ok(())
    }
}

/// Passes whatsapp-rust's events to [`pump`], in the order they come. It
/// runs on whatsapp-rust's dispatch path, so it only queues.
struct Forward(mpsc::UnboundedSender<Arc<Event>>, Arc<Acks>);

impl EventHandler for Forward {
    fn handle_event(&self, event: Arc<Event>) {
        // At once, not through the pump: a send waits for it.
        if let Event::ServerAck(ack) = &*event {
            self.1.take(ack);
            return;
        }
        let _ = self.0.send(event);
    }

    fn interest(&self) -> EventInterest {
        EventInterest::of(&[
            EventKind::Connected,
            EventKind::Disconnected,
            EventKind::PairSuccess,
            EventKind::PairError,
            EventKind::LoggedOut,
            EventKind::PairingQrCode,
            EventKind::PairingCode,
            EventKind::PairingCodeRefresh,
            EventKind::PairingCodeError,
            EventKind::PairingQrCodesExhausted,
            EventKind::ClientOutdated,
            EventKind::ConnectFailure,
            EventKind::Messages,
            EventKind::Receipt,
            EventKind::GroupUpdate,
            EventKind::ClearChatUpdate,
            EventKind::IncomingCall,
            EventKind::MissedCall,
            EventKind::CallEndedElsewhere,
            EventKind::CallLogSync,
            EventKind::CallLogHistory,
            EventKind::ContactUpdate,
            EventKind::PictureUpdate,
            EventKind::SelfPushNameUpdated,
            EventKind::PinUpdate,
            EventKind::MuteUpdate,
            EventKind::StarUpdate,
            EventKind::ArchiveUpdate,
            EventKind::MarkChatAsReadUpdate,
            EventKind::DeleteChatUpdate,
            EventKind::HistorySync,
            EventKind::StreamReplaced,
            EventKind::TemporaryBan,
            EventKind::ReachoutTimelockUpdate,
            EventKind::ServerAck,
            EventKind::ChatPresence,
            EventKind::Presence,
        ])
    }
}

async fn pump(
    inner: Weak<Inner>,
    client: Arc<Client>,
    mut events: mpsc::UnboundedReceiver<Arc<Event>>,
) {
    while let Some(event) = events.recv().await {
        let Some(inner) = inner.upgrade() else {
            break;
        };
        inner.on_event(&client, event).await;
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use whatsapp_rust::wacore::types::events::ServerAck;

    use super::{bot, mpsc, Ack, Acks, Arc, Forward, ReadElsewhere, SqliteStore};
    use whatsapp_rust::wacore::time::Timestamp;

    #[test]
    fn a_read_elsewhere_covers_what_it_named_and_what_came_before_it() {
        let mut read = ReadElsewhere::default();
        assert!(!read.covers("a", 0), "nothing read yet");
        read.read(&["named".to_owned()], 100);
        assert!(read.covers("named", 100));
        assert!(read.covers("older", 99));
        assert!(!read.covers("same second", 100), "may have come after");
        assert!(!read.covers("newer", 101));
        read.read(&[], 50);
        assert!(
            read.covers("older", 99),
            "an earlier receipt moves nothing back"
        );
    }

    /// whatsapp-rust's own default announces the account online at every
    /// connect, which stops the person's phone from notifying.
    #[tokio::test]
    async fn no_client_announces_the_account_online_by_itself() {
        for phone in [None, Some("15550000000")] {
            let backend = SqliteStore::open("file:crm_chat_policy?mode=memory&cache=shared")
                .await
                .expect("opens");
            let (events, _receiver) = mpsc::unbounded_channel();
            let bot = bot(backend, Forward(events, Arc::default()), phone)
                .await
                .expect("builds");
            assert_eq!(
                bot.client().presence_policy(),
                whatsapp_rust::features::PresencePolicy::Manual
            );
        }
    }

    fn ack(id: &str, class: &str, error: Option<&str>) -> ServerAck {
        ServerAck::builder()
            .id(id.to_owned())
            .class(class.to_owned())
            .maybe_error(error.map(str::to_owned))
            .maybe_timestamp(Timestamp::from_secs(1_700_000_000))
            .build()
    }

    fn answer(refused: Option<&str>) -> Option<Ack> {
        Some(Ack {
            refused: refused.map(str::to_owned),
            at: Some(1_700_000_000),
        })
    }

    #[tokio::test]
    async fn a_send_finds_its_ack_whenever_it_came() {
        let acks = Acks::default();
        acks.take(&ack("early", "message", None));
        acks.take(&ack("refused", "message", Some("479")));
        acks.take(&ack("receipt", "receipt", None));
        let wait = Duration::from_millis(50);
        assert_eq!(acks.wait("early", wait).await, answer(None));
        assert_eq!(acks.wait("refused", wait).await, answer(Some("479")));
        assert_eq!(acks.wait("receipt", wait).await, None, "not a message's");
        assert_eq!(acks.wait("never", wait).await, None);
        let acks = std::sync::Arc::new(acks);
        let later = acks.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(20)).await;
            later.take(&ack("late", "message", None));
        });
        assert_eq!(
            acks.wait("late", Duration::from_secs(5)).await,
            answer(None)
        );
    }
}
