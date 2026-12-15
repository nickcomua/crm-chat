//! The running connection: whatsapp-rust's client in the background, its
//! events applied to this client's store in arrival order and passed on as
//! [`Update`]s.

use std::collections::HashSet;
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
/// This client's chats and messages.
pub const MESSAGES_DB: &str = "messages.db";
/// The current login QR code.
pub const QR_PNG: &str = "qr.png";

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
}

pub struct Inner {
    pub dir: PathBuf,
    pub options: Options,
    pub store: Store,
    updates: mpsc::UnboundedSender<Update>,
    running: tokio::sync::Mutex<Option<Running>>,
    client: RwLock<Option<Arc<Client>>>,
    own: RwLock<Own>,
    /// Groups whose subject was asked for in this session.
    asked: Mutex<HashSet<String>>,
    /// Group subjects and channel names were fetched since the last start.
    titles_fetched: AtomicBool,
}

pub fn store_error(error: rusqlite::Error) -> Error {
    Error::Store(error.to_string())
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
        Ok(Self {
            dir,
            options,
            store,
            updates,
            running: tokio::sync::Mutex::new(None),
            client: RwLock::new(None),
            own: RwLock::new(Own::default()),
            asked: Mutex::new(HashSet::new()),
            titles_fetched: AtomicBool::new(false),
        })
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

    pub fn client(&self) -> Result<Arc<Client>, Error> {
        self.client
            .read()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
            .ok_or(Error::NotLoggedIn)
    }

    /// Starts whatsapp-rust on the session in the account's directory. A
    /// linked session connects; a new one shows QR codes (and a pairing
    /// code when [`Options::pair_phone`] is set).
    pub async fn start(self: &Arc<Self>) -> Result<(), Error> {
        let mut running = self.running.lock().await;
        if running.is_some() {
            return Ok(());
        }
        self.titles_fetched.store(false, Ordering::Relaxed);
        let path = self.dir.join(SESSION_DB);
        let path = path
            .to_str()
            .ok_or_else(|| Error::Io(format!("not a UTF-8 path: {}", path.display())))?;
        let backend = SqliteStore::open(path).await.map_err(wa_error)?;
        let (events, receiver) = mpsc::unbounded_channel();
        let mut builder = Bot::builder()
            .with_backend(backend)
            .with_device_props(device_props())
            .with_event_handler(Forward(events));
        let linked = self
            .store
            .read(|db| db.meta("linked"))
            .map_err(store_error)?
            .is_some_and(|linked| !linked.is_empty());
        if let (Some(phone), false) = (&self.options.pair_phone, linked) {
            builder = builder.with_pair_code(PairCodeOptions {
                phone_number: phone.clone(),
                ..Default::default()
            });
        }
        let bot = builder.build().await.map_err(wa_error)?;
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
        *running = Some(Running { handle, pump });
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
            let _report = running.handle.shutdown().await;
            running.pump.abort();
        }
    }

    /// Unlinks this device from the phone and forgets the session.
    pub async fn logout(&self) -> Result<(), Error> {
        let client = self.client()?;
        let _report = client.logout().await;
        self.stop().await;
        self.forget_session()
    }

    /// Deletes the session database: the next start shows QR codes.
    pub fn forget_session(&self) -> Result<(), Error> {
        for suffix in ["", "-wal", "-shm", "-journal"] {
            let path = self.dir.join(format!("{SESSION_DB}{suffix}"));
            match std::fs::remove_file(&path) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(Error::Io(format!("{}: {error}", path.display()))),
            }
        }
        // The chats stay: linking the same account again keeps them.
        self.store
            .write(|db| db.set_meta("linked", ""))
            .map_err(store_error)?;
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
                    error: error.error.clone(),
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
            Event::Disconnected(_) => {
                self.emit(Update::Connection(Connection::Reconnecting));
                Ok(())
            }
            Event::LoggedOut(logged_out) => {
                self.emit(Update::Connection(Connection::LoggedOut {
                    reason: format!("{:?}", logged_out.reason),
                }));
                // The session is dead: the next start links anew.
                self.store
                    .write(|db| db.set_meta("linked", ""))
                    .map_err(store_error)
            }
            Event::StreamReplaced(_) => {
                self.emit(Update::Connection(Connection::Replaced));
                Ok(())
            }
            Event::TemporaryBan(ban) => {
                self.emit(Update::Connection(Connection::Banned {
                    reason: format!("{:?} for {} s", ban.code, ban.expire.as_secs()),
                }));
                Ok(())
            }
            Event::ClientOutdated(_) => {
                self.emit(Update::Connection(Connection::LoggedOut {
                    reason: "WhatsApp says this client version is outdated".into(),
                }));
                Ok(())
            }
            Event::SelfPushNameUpdated(name) => {
                let mut own = self.own();
                own.name = name.new_name.clone();
                self.set_own(own);
                Ok(())
            }
            Event::HistorySync(_) => self.on_history(event.clone()).await,
            _ => live::apply(self, client, &event),
        };
        if let Err(error) = result {
            log::warn!("whatsapp: {error}");
        }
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
                db.set_meta("account", &id)?;
                db.set_meta("linked", "1")?;
                if let Some(lid) = &own.lid {
                    db.set_meta("lid", &ids::bare(lid).to_string())?;
                    db.set_alias(&lid.user, &pn.user)?;
                }
                Ok(())
            })
            .map_err(store_error)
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
struct Forward(mpsc::UnboundedSender<Arc<Event>>);

impl EventHandler for Forward {
    fn handle_event(&self, event: Arc<Event>) {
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
            EventKind::Messages,
            EventKind::Receipt,
            EventKind::GroupUpdate,
            EventKind::ContactUpdate,
            EventKind::SelfPushNameUpdated,
            EventKind::PinUpdate,
            EventKind::MuteUpdate,
            EventKind::ArchiveUpdate,
            EventKind::MarkChatAsReadUpdate,
            EventKind::DeleteChatUpdate,
            EventKind::HistorySync,
            EventKind::StreamReplaced,
            EventKind::TemporaryBan,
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
