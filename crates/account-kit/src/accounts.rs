//! The accounts of one network: on disk, logging in, and running.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crm_chat_core as core;
use crm_chat_core::{AuthStep, Connection, LiveEvent, Said, Sending, Talk, Talked, Upload};
use crm_chat_network::pace::{self, Pacer};
use crm_chat_network::renewal;
use crm_chat_network::typed::{mention_names, typed};
use crm_chat_network::{
    news::News, paste, Error, Ghosts, LoginMethod, Markup, Result, WindowLogin,
};
use tokio::sync::{watch, Notify};
use tokio::task::JoinHandle;

use crate::files::{self, failed, BASE64};
use crate::guard::Guard;
use crate::hub::Hub;
use crate::model::{part_id, Chat, Media, Message, Reply};
use crate::outbox::Outbox;
use crate::protocol::{
    Client, DeleteScope, End, Identity, LoginDesk, OutFile, Outgoing, Protocol, Shown,
};

/// Marks a directory as an account: its [`Identity`].
pub const ACCOUNT_FILE: &str = "account.json";

const PAGE: usize = 50;
/// The pages read to find out what was said in a chat: one nobody answered
/// is short, and the rest stays shown.
const TALK_PAGES: usize = 3;
const UPDATES_TIMEOUT: Duration = Duration::from_secs(25);
/// How long a login may take to show its first step.
const FIRST_STEP: Duration = Duration::from_secs(60);
/// How long opening a chat waits for the network before it shows what this
/// device has.
const FRESH_WAIT: Duration = Duration::from_secs(6);
const HISTORY_WAIT: Duration = Duration::from_secs(30);
const LOGOUT_WAIT: Duration = Duration::from_secs(15);
const CLOSE_WAIT: Duration = Duration::from_secs(5);
/// A connection that held this long starts the waits over.
const HELD: Duration = Duration::from_secs(60);
const LONGEST_WAIT: Duration = Duration::from_secs(60);
/// The same where nothing answered ([`End::Unreached`]): a network that comes
/// back is noticed within half a minute, also where nobody tells of it.
const UNREACHED_WAIT: Duration = Duration::from_secs(24);

/// The wait before try number `tries` (from 1): 1 s doubling to `longest`, a
/// quarter of it random so clients do not come back all at once.
fn backoff(tries: u32, longest: Duration) -> Duration {
    let full = Duration::from_secs(1 << tries.saturating_sub(1).min(6)).min(longest);
    let mut random = [0u8; 1];
    let _ = getrandom::fill(&mut random);
    full.mul_f64(0.75 + 0.25 * f64::from(random[0]) / 255.0)
}

/// An account that is open.
pub(crate) struct Live {
    pub hub: Hub,
    pub client: Arc<dyn Client>,
    kick: Arc<Notify>,
    /// The account's push address is another now ([`crate::push`]).
    pub(crate) push_changed: Arc<Notify>,
    pacer: Arc<Pacer>,
    task: JoinHandle<()>,
    pub outbox: Outbox,
    /// Chats whose newest messages were fetched on this connection.
    fresh: Arc<Mutex<HashSet<String>>>,
    /// One download of a file at a time.
    files: Mutex<HashMap<i32, Arc<tokio::sync::Mutex<()>>>>,
}

struct Login {
    shown: watch::Receiver<Option<Shown>>,
    task: JoinHandle<Result<Identity>>,
}

/// What the page shows of a login under way.
fn step(id: &str, shown: Shown) -> AuthStep {
    let id = id.to_owned();
    match shown {
        Shown::Qr(link) => AuthStep::Qr { id, link },
        Shown::Emoji(emoji) => AuthStep::Emoji { id, emoji },
    }
}

/// A network's accounts, each in a directory of `root`.
pub struct Accounts<P> {
    pub(crate) protocol: Arc<P>,
    root: PathBuf,
    live: Mutex<HashMap<String, Arc<Live>>>,
    logins: Mutex<HashMap<String, Login>>,
    /// Why each login that ended without an account did, until it is begun
    /// again or given up: the page keeps asking.
    failed: Mutex<HashMap<String, Error>>,
    /// The accounts the person logs in again for, by the login's id.
    again: Mutex<HashMap<String, String>>,
    /// The logins that are to work beside the network's website.
    beside: Mutex<HashSet<String>>,
    /// The logins that renewed an account here, by the id each had.
    renewed: Mutex<HashMap<String, String>>,
    /// Where ghost mode is on, also in accounts not open yet.
    pub(crate) ghosts: Arc<Ghosts>,
    /// Counts what happened in any account (`Network::news`).
    pub(crate) news: Arc<News>,
    /// Opening, logging in and out happen one at a time.
    gate: tokio::sync::Mutex<()>,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// Account ids name directories.
pub(crate) fn valid_id(id: &str) -> Result<()> {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    if id.is_empty() || id.len() > 100 || !id.chars().all(plain) {
        return Err(Error::new("Not an account"));
    }
    Ok(())
}

/// The network's id of a chat the page names (`<account>:<chat>`).
pub(crate) fn local<'a>(id: &str, chat_id: &'a str) -> Result<&'a str> {
    chat_id
        .strip_prefix(id)
        .and_then(|rest| rest.strip_prefix(':'))
        .filter(|chat| !chat.is_empty())
        .ok_or_else(|| Error::new("Not a chat of this account"))
}

/// Holds an account still while its network wants the person first
/// ([`End::ActionRequired`]), also over restarts of the app.
async fn hold(hub: &Hub, kick: &Notify, pacer: &Pacer, network: &str) {
    let Some(page) = pacer.look(|pace, _| Some(pace.action()?.page.clone())) else {
        return;
    };
    hub.trouble_at(&pace::action_text(network), Some(page));
    hub.set_connection(Connection::ActionRequired);
    while let Some(wait) = pacer.look(pace::Pace::look_in) {
        if wait.is_zero() {
            // Whoever kicked until here is answered by the look that begins
            // now; left over, the kick would end it to begin another.
            tokio::select! {
                biased;
                () = kick.notified() => {}
                () = std::future::ready(()) => {}
            }
            pacer.change(|pace, _| pace.look_begins());
            return;
        }
        // A kick is a changed network, or the person's word, which has made
        // the wait zero.
        tokio::select! {
            () = tokio::time::sleep(wait) => {}
            () = kick.notified() => {}
        }
    }
}

/// Keeps an account connected until its login ends.
async fn drive(
    client: Arc<dyn Client>,
    hub: Hub,
    kick: Arc<Notify>,
    push_changed: Arc<Notify>,
    fresh: Arc<Mutex<HashSet<String>>>,
    pacer: Arc<Pacer>,
    network: &'static str,
) {
    let mut cut = hub.cut().subscribe();
    let mut tries = 0;
    loop {
        hold(&hub, &kick, &pacer, network).await;
        hub.set_connection(Connection::Connecting);
        lock(&fresh).clear();
        let began = Instant::now();
        let mut longest = LONGEST_WAIT;
        let end = tokio::select! {
            biased;
            Ok(_) = cut.wait_for(|cut| *cut) => Some(End::Unreached("no network".to_owned())),
            end = client.run() => Some(end),
            () = kick.notified() => None,
            () = crate::push::register(client.as_ref(), hub.dir(), &push_changed) => None,
        };
        if matches!(end, Some(End::Unreached(_))) {
            longest = UNREACHED_WAIT;
        }
        match end {
            None => {
                tries = 0;
                continue;
            }
            Some(End::LoggedOut) => {
                hub.set_connection(Connection::LoggedOut);
                return;
            }
            Some(End::Refused(why)) => {
                hub.trouble(&why);
                hub.set_connection(Connection::Refused);
                return;
            }
            Some(End::ActionRequired { page }) => {
                pacer.change(|pace, now| pace.stop(now, &page));
                tries = 0;
                continue;
            }
            Some(End::Lost(why) | End::Unreached(why)) => {
                tracing::debug!("connection lost: {why}");
                pacer.change(|pace, now| {
                    if pace.action().is_some() {
                        pace.look_failed(now);
                    }
                });
                hub.set_connection(Connection::WaitingForNetwork);
            }
        }
        tries = if began.elapsed() > HELD { 1 } else { tries + 1 };
        tokio::select! {
            () = tokio::time::sleep(backoff(tries, longest)) => {}
            () = kick.notified() => tries = 0,
        }
    }
}

impl<P: Protocol> Accounts<P> {
    pub fn new(root: impl Into<PathBuf>, protocol: P) -> Self {
        Self {
            protocol: Arc::new(protocol),
            root: root.into(),
            live: Mutex::default(),
            logins: Mutex::default(),
            failed: Mutex::default(),
            again: Mutex::default(),
            beside: Mutex::default(),
            renewed: Mutex::default(),
            ghosts: Arc::default(),
            news: Arc::default(),
            gate: tokio::sync::Mutex::default(),
        }
    }

    pub(crate) fn dir(&self, id: &str) -> Result<PathBuf> {
        valid_id(id)?;
        Ok(self.root.join(id))
    }

    pub(crate) fn live(&self, id: &str) -> Result<Arc<Live>> {
        valid_id(id)?;
        lock(&self.live)
            .get(id)
            .cloned()
            .ok_or_else(|| Error::new("The account is not logged in"))
    }

    /// The accounts kept on this device.
    fn saved(&self) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(&self.root) else {
            return Vec::new();
        };
        let mut ids: Vec<String> = entries
            .flatten()
            .filter(|entry| entry.path().join(ACCOUNT_FILE).is_file())
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|id| valid_id(id).is_ok())
            .collect();
        ids.sort();
        ids
    }

    async fn start(&self, id: &str) -> Result<Arc<Live>> {
        if let Ok(live) = self.live(id) {
            return Ok(live);
        }
        let dir = self.dir(id)?;
        files::clear_leftovers(&dir);
        let identity: Identity = files::read_json(&dir, ACCOUNT_FILE)?
            .ok_or_else(|| Error::new("The account is not logged in"))?;
        let hub = Hub::open(id, &dir, identity)?;
        hub.go_by(&self.ghosts)?;
        if self.protocol.features().drops_lines {
            hub.drops_lines();
        }
        hub.tells(&self.news);
        let protocol = Arc::clone(&self.protocol);
        let user = protocol.user(&dir, hub.identity());
        hub.knows_same(move |chat| protocol.one(&user, chat));
        let _ = std::fs::remove_dir_all(dir.join("parts"));
        let client = self.protocol.open(&dir, hub.clone()).await?;
        let kick = Arc::new(Notify::new());
        let push_changed = Arc::new(Notify::new());
        let fresh = Arc::default();
        let pacer = Arc::new(Pacer::open(&dir, pace::wall_clock()));
        hub.watch_action(Arc::clone(&pacer));
        let network = self.protocol.network().title();
        let task = tokio::spawn(drive(
            client.clone(),
            hub.clone(),
            kick.clone(),
            Arc::clone(&push_changed),
            Arc::clone(&fresh),
            Arc::clone(&pacer),
            network,
        ));
        let client: Arc<dyn Client> = Arc::new(Guard {
            client,
            pacer: Arc::clone(&pacer),
            network,
        });
        let live = Arc::new(Live {
            outbox: Outbox::new(client.clone(), hub.clone()),
            hub,
            client,
            kick,
            push_changed,
            pacer,
            task,
            fresh,
            files: Mutex::default(),
        });
        lock(&self.live).insert(id.to_owned(), live.clone());
        Ok(live)
    }

    fn account(&self, id: &str, live: &Live) -> Result<core::Account> {
        let mut rows: Vec<Chat> = live.hub.chats()?;
        rows.retain(crate::model::Chat::listed);
        rows.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| a.id.cmp(&b.id)));
        Ok(core::Account {
            id: id.to_owned(),
            title: live.hub.title().to_owned(),
            network: self.protocol.network(),
            chats: rows
                .into_iter()
                .map(|chat| core::Chat {
                    id: format!("{id}:{}", chat.id),
                    kind: chat.kind(),
                    title: chat.title,
                })
                .collect(),
            user: self.protocol.user(live.hub.dir(), live.hub.identity()),
            handle: live.hub.reach().handle(),
            reach: live.hub.reach(),
            added: renewal::added(live.hub.dir()),
        })
    }

    // The contract's calls (`network.rs` hands them on).

    pub async fn restore(&self) -> Result<Vec<core::Account>> {
        let _gate = self.gate.lock().await;
        self.finish_renewals();
        let mut accounts = Vec::new();
        for id in self.saved() {
            // One broken account does not hide the others.
            match self.start(&id).await {
                Ok(live) => accounts.push(self.account(&id, &live)?),
                Err(error) => tracing::warn!("an account did not open: {error}"),
            }
        }
        Ok(accounts)
    }

    pub async fn load_account(&self, id: &str) -> Result<core::Account> {
        let _gate = self.gate.lock().await;
        if self.live(id).is_err() {
            self.finish_renewals();
        }
        let live = self.start(id).await?;
        self.account(id, &live)
    }

    /// Renewals the app's end cut short: a session on its way out comes
    /// back, and one that was replaced is ended.
    fn finish_renewals(&self) {
        let Ok(entries) = std::fs::read_dir(&self.root) else {
            return;
        };
        for entry in entries.flatten() {
            if let Err(error) = crate::renewal::swap_back(&entry.path()) {
                tracing::warn!("a replaced login did not come back: {error}");
            }
            let replaced = entry.path().join(crate::renewal::REPLACED);
            if replaced.is_dir() {
                self.end_replaced(replaced);
            }
        }
    }

    /// The account of `user` that the login `login` renews.
    fn renews(&self, login: &str, user: &str) -> Option<String> {
        let kept = self.saved().into_iter().filter_map(|id| {
            let dir = self.dir(&id).ok()?;
            let identity = files::read_json::<Identity>(&dir, ACCOUNT_FILE).ok()??;
            let works = self.live(&id).is_ok_and(|live| {
                !matches!(
                    live.hub.state().connection,
                    Connection::LoggedOut | Connection::Refused
                )
            });
            Some(renewal::Kept {
                user: self.protocol.user(&dir, &identity),
                works,
                added: renewal::added(&dir),
                id,
            })
        });
        renewal::renews(kept, login, user).or_else(|| self.again_for(login))
    }

    /// The account the person says the login `login` is for, where the
    /// account does not know its user: their word is all there is.
    fn again_for(&self, login: &str) -> Option<String> {
        let id = lock(&self.again).get(login).cloned()?;
        let dir = self.dir(&id).ok()?;
        let identity = files::read_json::<Identity>(&dir, ACCOUNT_FILE).ok()??;
        (id != login && self.protocol.user(&dir, &identity).is_empty()).then_some(id)
    }

    pub fn logs_in_again(&self, id: &str, account: &str) {
        lock(&self.again).insert(id.to_owned(), account.to_owned());
    }

    pub fn logs_in_beside(&self, id: &str, beside: bool) {
        let mut all = lock(&self.beside);
        if beside {
            all.insert(id.to_owned());
        } else {
            all.remove(id);
        }
    }

    /// Forgets the login `id`, and what is known of how it went.
    fn give_up(&self, id: &str) {
        if let Some(login) = lock(&self.logins).remove(id) {
            login.task.abort();
        }
        lock(&self.failed).remove(id);
    }

    /// Puts the finished login `login` in the place of account `id`'s. One
    /// that does not open leaves the account the session it had.
    async fn renew(&self, login: &str, id: &str) -> Result<Arc<Live>> {
        let (dir, from) = (self.dir(id)?, self.dir(login)?);
        let old = lock(&self.live).remove(id);
        if let Some(old) = old {
            Self::stop(&old).await;
        }
        let pushes_to = crate::push::push_address(&dir);
        let opened = match crate::renewal::swap(&dir, &from) {
            Ok(()) => {
                crate::push::carry(&dir, pushes_to);
                self.start(id).await
            }
            Err(error) => Err(failed("The new login could not be saved", error)),
        };
        let live = match opened {
            Ok(live) => live,
            Err(error) => {
                crate::renewal::swap_back(&dir)
                    .map_err(|error| failed("The old login could not be kept", error))?;
                let _ = self.start(id).await;
                let _ = std::fs::remove_dir_all(from);
                return Err(error);
            }
        };
        match crate::renewal::settle(&dir) {
            Ok(replaced) => self.end_replaced(replaced),
            Err(error) => tracing::warn!("a replaced login stays for now: {error}"),
        }
        let _ = std::fs::remove_dir_all(from);
        lock(&self.renewed).insert(login.to_owned(), id.to_owned());
        Ok(live)
    }

    /// Ends the session in `replaced` at the network where that is its own
    /// ([`Protocol::ends_replaced`]), and forgets it. One the network does
    /// not answer for is tried again when the app next starts; one it
    /// refuses to end stays in the person's list of devices.
    fn end_replaced(&self, replaced: PathBuf) {
        let protocol = Arc::clone(&self.protocol);
        tokio::spawn(async move {
            if protocol.ends_replaced() {
                let end = async {
                    let identity = files::read_json(&replaced, ACCOUNT_FILE)?
                        .ok_or_else(|| Error::new("it is not whole"))?;
                    let hub = Hub::open("replaced", &replaced, identity)?;
                    protocol.open(&replaced, hub).await?.logout().await
                };
                match tokio::time::timeout(LOGOUT_WAIT, end).await {
                    Ok(Ok(())) => {}
                    Ok(Err(error)) => {
                        // Perhaps the network ended it before.
                        tracing::warn!("ending a replaced login failed: {error}");
                    }
                    Err(_) => return,
                }
            }
            let _ = std::fs::remove_dir_all(replaced);
        });
    }

    async fn stop(live: &Live) {
        live.task.abort();
        live.outbox.stop();
        live.hub.close();
        // What it was writing is written before another login moves in, or the
        // folder goes.
        let ended = async {
            while !live.task.is_finished() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        let _ = tokio::time::timeout(CLOSE_WAIT, ended).await;
        let _ = tokio::time::timeout(CLOSE_WAIT, live.client.close()).await;
    }

    pub async fn close(&self) {
        let _gate = self.gate.lock().await;
        for (_, login) in lock(&self.logins).drain() {
            login.task.abort();
        }
        let open: Vec<_> = lock(&self.live).drain().collect();
        for (_, live) in open {
            Self::stop(&live).await;
        }
    }

    /// Ends the login at the network when it can be reached, and forgets the
    /// account here either way.
    pub async fn logout(&self, id: &str) -> Result<()> {
        let dir = self.dir(id)?;
        let _gate = self.gate.lock().await;
        self.give_up(id);
        lock(&self.again).remove(id);
        lock(&self.beside).remove(id);
        let live = lock(&self.live).remove(id);
        if let Some(live) = live {
            match tokio::time::timeout(LOGOUT_WAIT, live.client.logout()).await {
                Ok(Ok(())) => {}
                Ok(Err(error)) => tracing::warn!("logging out at the network failed: {error}"),
                Err(_) => tracing::warn!("logging out at the network took too long"),
            }
            Self::stop(&live).await;
        }
        match std::fs::remove_dir_all(&dir) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                Err(failed("The account's files could not be removed", error))
            }
            _ => Ok(()),
        }
    }

    pub async fn begin_login(&self, id: &str, method: LoginMethod) -> Result<AuthStep> {
        let dir = self.dir(id)?;
        if self.live(id).is_ok() || dir.join(ACCOUNT_FILE).exists() {
            return Err(Error::new("This account is already logged in"));
        }
        self.give_up(id);
        lock(&self.renewed).remove(id);
        // What an unfinished login left is of no use.
        let _ = std::fs::remove_dir_all(&dir);
        if method == LoginMethod::Window {
            if self.protocol.login_page().is_none() {
                return Err(Error::new("This network has no login window"));
            }
            return Ok(AuthStep::Window { id: id.to_owned() });
        }
        if let (LoginMethod::Keys { keys }, Some(wanted)) = (&method, self.protocol.pasted()) {
            let login = wanted.login(keys)?;
            return self
                .finish_window(id, login)
                .await?
                .ok_or_else(|| paste::refused(wanted.name));
        }
        files::private_dir(&dir)?;
        let (sender, mut shown) = watch::channel(None);
        let desk = LoginDesk {
            dir,
            shown: sender,
            beside: lock(&self.beside).contains(id),
        };
        let protocol = Arc::clone(&self.protocol);
        // On its own, so it goes on between polls.
        let task = tokio::spawn(async move { protocol.login(method, desk).await });
        lock(&self.logins).insert(
            id.to_owned(),
            Login {
                shown: shown.clone(),
                task,
            },
        );
        // Until the code is there, or the login has ended (its desk dropped).
        let _ = tokio::time::timeout(FIRST_STEP, shown.wait_for(Option::is_some)).await;
        self.poll(id).await
    }

    pub async fn poll(&self, id: &str) -> Result<AuthStep> {
        valid_id(id)?;
        let _gate = self.gate.lock().await;
        let renewed = lock(&self.renewed).get(id).cloned();
        let id = renewed.as_deref().unwrap_or(id);
        if let Ok(live) = self.live(id) {
            return Ok(AuthStep::Authorized {
                account: self.account(id, &live)?,
            });
        }
        let done = {
            let mut logins = lock(&self.logins);
            let Some(login) = logins.get(id) else {
                return if let Some(error) = lock(&self.failed).get(id) {
                    Err(error.clone())
                } else if self.protocol.login_page().is_some() {
                    Ok(AuthStep::Window { id: id.to_owned() })
                } else {
                    Err(Error::new("This login has ended. Start it again"))
                };
            };
            // A login that ended drops its desk just before its task is done.
            let ended = login.task.is_finished() || login.shown.has_changed().is_err();
            if !ended {
                let shown = login.shown.borrow().clone();
                return match shown {
                    Some(shown) => Ok(step(id, shown)),
                    None => Err(Error::new("The network did not answer. Try again")),
                };
            }
            logins.remove(id)
        };
        let Some(login) = done else {
            return Err(Error::new("This login has ended. Start it again"));
        };
        let identity = login
            .task
            .await
            .unwrap_or_else(|_| Err(Error::new("The login stopped. Start it again")));
        let finished = match identity {
            Ok(identity) => self.finish(id, &identity).await,
            Err(error) => Err(error),
        };
        if let Err(error) = &finished {
            lock(&self.failed).insert(id.to_owned(), error.clone());
            // A session that came of nothing is not kept.
            let dir = self.dir(id)?;
            if !dir.join(ACCOUNT_FILE).exists() {
                let _ = std::fs::remove_dir_all(dir);
            }
        }
        finished
    }

    /// The session is saved: the account opens, or the one of the same user
    /// is renewed.
    async fn finish(&self, id: &str, identity: &Identity) -> Result<AuthStep> {
        let dir = self.dir(id)?;
        files::write_json(&dir, ACCOUNT_FILE, identity)?;
        let renewed = self.renews(id, &self.protocol.user(&dir, identity));
        let live = match &renewed {
            Some(kept) => self.renew(id, kept).await?,
            None => self.start(id).await?,
        };
        lock(&self.again).remove(id);
        lock(&self.beside).remove(id);
        let id = renewed.as_deref().unwrap_or(id);
        Ok(AuthStep::Authorized {
            account: self.account(id, &live)?,
        })
    }

    pub async fn finish_window(&self, id: &str, login: WindowLogin) -> Result<Option<AuthStep>> {
        let dir = self.dir(id)?;
        let _gate = self.gate.lock().await;
        let renewed = lock(&self.renewed).get(id).cloned();
        let id = renewed.as_deref().unwrap_or(id);
        if let Ok(live) = self.live(id) {
            return Ok(Some(AuthStep::Authorized {
                account: self.account(id, &live)?,
            }));
        }
        if self.protocol.window_is_done(&login) {
            // A second look at the same window changes nothing.
            if let Some(login) = lock(&self.logins).get(id) {
                let shown = login.shown.borrow().clone();
                return Ok(shown.map(|shown| step(id, shown)));
            }
            // Nor does it try again what failed: that is for the person, who
            // begins anew.
            if let Some(error) = lock(&self.failed).get(id) {
                return Err(error.clone());
            }
            files::private_dir(&dir)?;
            let waiting = Shown::Emoji(String::new());
            let (sender, shown) = watch::channel(Some(waiting.clone()));
            let desk = LoginDesk {
                dir,
                shown: sender,
                beside: lock(&self.beside).contains(id),
            };
            let protocol = Arc::clone(&self.protocol);
            let task = tokio::spawn(async move { protocol.after_window(login, desk).await });
            lock(&self.logins).insert(id.to_owned(), Login { shown, task });
            return Ok(Some(step(id, waiting)));
        }
        match self.protocol.finish_window(&dir, login).await? {
            Some(identity) => self.finish(id, &identity).await.map(Some),
            None => Ok(None),
        }
    }

    pub async fn connection(&self, id: &str) -> Result<Connection> {
        Ok(self.live(id)?.hub.state().connection)
    }

    /// Connects anew: the old connection may be dead without knowing it.
    pub async fn network_changed(&self, id: &str) -> Result<()> {
        self.live(id)?.kick.notify_one();
        Ok(())
    }

    /// Takes the network from the account, or gives it back, without telling
    /// it: no connection is made meanwhile, so nothing comes in and what is
    /// written is held.
    #[cfg(any(test, feature = "testing"))]
    pub(crate) async fn lose_network(&self, id: &str, lost: bool) -> Result<()> {
        let live = self.live(id)?;
        live.hub.cut().send_replace(lost);
        if lost {
            // Only then is what is written held.
            let mut connection = live.hub.connection();
            let gone = connection.wait_for(|now| *now == Connection::WaitingForNetwork);
            let _ = tokio::time::timeout(Duration::from_secs(5), gone).await;
        }
        Ok(())
    }

    /// The person wants the account connected now, or did what the network
    /// asked on its own site.
    pub async fn try_again(&self, id: &str) -> Result<()> {
        let live = self.live(id)?;
        live.pacer.change(|pace, _| pace.person_asks());
        live.kick.notify_one();
        Ok(())
    }

    pub async fn chat_previews(&self, id: &str) -> Result<Vec<core::ChatPreview>> {
        self.rows(id, false)
    }

    /// The chat list; with the contacts nothing was said with yet when `all`.
    pub(crate) fn rows(&self, id: &str, all: bool) -> Result<Vec<core::ChatPreview>> {
        let live = self.live(id)?;
        let state = live.hub.state();
        let mut rows = Vec::new();
        for chat in state.store.chats()? {
            if chat.listed() || (all && !chat.left && !chat.request) {
                rows.push(live.hub.preview(&state, &chat)?);
            }
        }
        rows.sort_by_key(|row| std::cmp::Reverse((row.pinned, row.date)));
        Ok(rows)
    }

    pub async fn updates(&self, id: &str, first: bool) -> Result<Vec<LiveEvent>> {
        self.live(id)?.hub.next(first, UPDATES_TIMEOUT).await
    }

    fn show(live: &Live, messages: &[Message]) -> Result<Vec<core::Message>> {
        let state = live.hub.state();
        messages
            .iter()
            .map(|message| live.hub.shown(&state, message))
            .collect()
    }

    pub async fn messages(
        &self,
        id: &str,
        chat_id: &str,
        before: Option<&str>,
    ) -> Result<Vec<core::Message>> {
        let live = self.live(id)?;
        let chat = local(id, chat_id)?;
        let before = match before {
            Some(before) => match live.hub.find_message(chat, before)? {
                Some(message) => Some(message),
                None => return Ok(Vec::new()),
            },
            None => None,
        };
        let page = |live: &Live| {
            let at = before.as_ref().map(|m| (m.at, m.id.as_str()));
            live.hub.state().store.page(chat, at, PAGE)
        };
        if before.is_none() {
            // The first look on this connection asks the network for what
            // came while this device was away; without it, what is kept.
            let ready = live.hub.state().connection == Connection::Ready;
            if ready && !lock(&live.fresh).contains(chat) {
                let fetched =
                    tokio::time::timeout(FRESH_WAIT, live.client.history(chat, None)).await;
                if matches!(fetched, Ok(Ok(_))) {
                    lock(&live.fresh).insert(chat.to_owned());
                }
            }
        }
        let mut found = page(&live)?;
        let ended = format!("history-end/{chat}");
        if found.len() < PAGE && live.hub.kept(&ended).is_none() {
            let oldest = found.first().or(before.as_ref()).cloned();
            if oldest.is_some() {
                let older =
                    tokio::time::timeout(HISTORY_WAIT, live.client.history(chat, oldest.as_ref()))
                        .await;
                match older {
                    Ok(Ok(true)) => {}
                    Ok(Ok(false)) => live.hub.keep(&ended, "1")?,
                    // Scrolling up with nothing kept says why nothing comes.
                    Ok(Err(error)) if found.is_empty() => return Err(error),
                    Err(_) if found.is_empty() => {
                        return Err(Error::new("The network did not answer"))
                    }
                    _ => {}
                }
                found = page(&live)?;
            }
        }
        Self::show(&live, &found)
    }

    /// What was said in a chat (`Network::talk`): its history is read back to
    /// the start, but no further than a few pages.
    pub async fn talk(&self, id: &str, chat_id: &str) -> Result<Talked> {
        if !self.protocol.features().whole_history {
            return Ok(Talk::Unknown.into());
        }
        let live = self.live(id)?;
        let chat = local(id, chat_id)?;
        let mut oldest: Option<String> = None;
        for _ in 0..TALK_PAGES {
            let here = self.talk_here(&live, chat)?;
            if here.talk != Talk::Unknown {
                return Ok(here);
            }
            let page = self.messages(id, chat_id, oldest.as_deref()).await?;
            match page.into_iter().next().map(|message| message.id) {
                Some(first) if oldest.as_ref() != Some(&first) => oldest = Some(first),
                _ => break,
            }
        }
        self.talk_here(&live, chat)
    }

    fn talk_here(&self, live: &Live, chat: &str) -> Result<Talked> {
        let here = {
            let state = live.hub.state();
            // One deleted here was an answer all the same.
            if state.store.wrote_and_deleted(chat)? {
                return Ok(Talk::Answered.into());
            }
            state.store.newest_first(chat)?
        };
        let ended = live.hub.kept(&format!("history-end/{chat}")).is_some();
        let asked = lock(&live.fresh).contains(chat);
        if here.is_empty() && asked && self.protocol.features().drops_lines {
            return Ok(Talk::Service.into());
        }
        let shown = Self::show(live, &here)?;
        Ok(Talked::of(
            shown.iter().map(|message| Said::of(message, |_| true)),
            ended,
        ))
    }

    pub async fn messages_around(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
    ) -> Result<Vec<core::Message>> {
        let live = self.live(id)?;
        let chat = local(id, chat_id)?;
        let middle = live
            .hub
            .find_message(chat, message)?
            .ok_or_else(|| Error::new("This message is not on this device"))?;
        let at = (middle.at, middle.id.as_str());
        let mut around = live.hub.state().store.page(chat, Some(at), PAGE / 2)?;
        let after = live.hub.state().store.page_after(chat, at, PAGE / 2)?;
        around.push(middle);
        around.extend(after);
        Self::show(&live, &around)
    }

    pub async fn messages_after(
        &self,
        id: &str,
        chat_id: &str,
        after: &str,
    ) -> Result<Vec<core::Message>> {
        let live = self.live(id)?;
        let chat = local(id, chat_id)?;
        let Some(after) = live.hub.find_message(chat, after)? else {
            return Ok(Vec::new());
        };
        let found = live
            .hub
            .state()
            .store
            .page_after(chat, (after.at, &after.id), PAGE)?;
        Self::show(&live, &found)
    }

    /// The messages the page names; one not held is an error.
    pub(crate) fn wanted(live: &Live, chat: &str, ids: &[String]) -> Result<Vec<Message>> {
        ids.iter()
            .map(|id| {
                live.hub
                    .find_message(chat, id)?
                    .ok_or_else(|| Error::new("The message is not there any more"))
            })
            .collect()
    }

    /// The people of a chat this device has names for.
    pub(crate) async fn members(live: &Live, chat: &str) -> Result<Vec<core::Sender>> {
        if let Some(mut members) = live.client.members(chat).await? {
            members.retain(|person| !person.name.is_empty());
            return Ok(members);
        }
        let state = live.hub.state();
        let mut members = Vec::new();
        for person in state.store.senders(chat)? {
            let name = state.store.name(&person)?.unwrap_or_default();
            if !name.is_empty() {
                members.push(core::Sender {
                    id: format!("user:{person}"),
                    name,
                });
            }
        }
        Ok(members)
    }

    /// A typed text as [`Outgoing`] has it: the marks out of it where the
    /// network takes them so, and the people it names in a group found.
    pub(crate) async fn typed(
        &self,
        live: &Live,
        chat: &str,
        text: &str,
    ) -> Result<(String, Vec<core::Entity>)> {
        let features = self.protocol.features();
        if features.markup != Markup::Signal {
            return Ok((text.to_owned(), Vec::new()));
        }
        let (text, mut entities) = typed(text);
        let group = live.hub.find_chat(chat)?.is_some_and(|row| row.group);
        if features.mentions && group && text.contains('@') {
            let people = Self::members(live, chat).await?;
            mention_names(&text, &mut entities, &people);
        }
        Ok((text, entities))
    }

    /// Sends one message: a text, a file with its caption, or an album,
    /// which has a row for each of its files. Answers the rows.
    pub(crate) async fn send(
        &self,
        live: &Live,
        chat: &str,
        draft: Draft,
    ) -> Result<Vec<core::Message>> {
        let Draft {
            text,
            entities,
            reply_to,
            files,
            forwarded,
            contacts,
            poll,
            once,
        } = draft;
        let mut row = live
            .hub
            .find_chat(chat)?
            .ok_or_else(|| Error::new("Not a chat of this account"))?;
        let reply = match reply_to {
            Some(id) => Self::wanted(live, chat, &[id])?.pop(),
            None => None,
        };
        if reply.as_ref().is_some_and(|m| m.sending.is_some()) {
            return Err(Error::new("That message has not been sent yet"));
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(0));
        let local = format!("local-{}", files::random_hex(16));
        let mut messages = vec![Message {
            id: local.clone(),
            chat: chat.to_owned(),
            // Never above a message already there, whatever the clocks say.
            at: now.max(row.date + 1),
            outgoing: true,
            sender: live.hub.me().to_owned(),
            text,
            entities,
            reply: reply.as_ref().map(|to| Reply {
                id: to.id.clone(),
                sender: to.sender.clone(),
                text: to.summary(),
            }),
            album: (files.len() > 1).then(|| local.clone()),
            forwarded,
            contacts,
            poll,
            once,
            sending: Some(Sending::Pending),
            ..Message::default()
        }];
        for (index, file) in files.iter().enumerate() {
            let media = Some(keep_sent(&live.hub, &part_id(&local, index), file)?);
            if index == 0 {
                messages[0].media = media;
            } else {
                messages.push(messages[0].part(index, media));
            }
        }
        {
            let mut state = live.hub.state();
            row.draft.clear();
            row.quiet = false;
            row.read_in = row.read_in.max(messages[0].at);
            row.unread = 0;
            state.store.put_chat(&row)?;
            for message in &messages {
                state.store.put_message(message)?;
            }
            live.hub.refresh(&mut state, chat)?;
        }
        let outgoing = outgoing(&messages[0], reply, files);
        live.outbox.send(messages, outgoing).await
    }

    pub async fn send_message(
        &self,
        id: &str,
        chat_id: &str,
        text: &str,
        reply_to: Option<&str>,
    ) -> Result<core::Message> {
        let live = self.live(id)?;
        let text = text.trim();
        if text.is_empty() {
            return Err(Error::new("There is nothing to send"));
        }
        let chat = local(id, chat_id)?;
        let (text, entities) = self.typed(&live, chat, text).await?;
        let draft = Draft {
            text,
            entities,
            reply_to: reply_to.map(str::to_owned),
            ..Draft::default()
        };
        self.send(&live, chat, draft).await.and_then(first)
    }

    pub async fn send_media(
        &self,
        id: &str,
        chat_id: &str,
        upload: Upload,
    ) -> Result<core::Message> {
        let live = self.live(id)?;
        let chat = local(id, chat_id)?;
        let features = self.protocol.features();
        if !features.sendable.contains(&upload.kind) {
            return Err(Error::new("This kind of file cannot be sent here"));
        }
        let once = match upload.self_destruct {
            None => false,
            Some(0) if features.view_once => true,
            Some(_) => return Err(Error::new("Files cannot be sent to be seen once here")),
        };
        // A sticker's is its emoji, which nobody wrote.
        let caption = if upload.kind == core::MediaKind::Sticker {
            String::new()
        } else {
            upload.caption.clone()
        };
        let reply_to = upload.reply_to.clone();
        let files = vec![self.out_file(&live, upload)?];
        let (text, entities) = self.typed(&live, chat, caption.trim()).await?;
        let draft = Draft {
            text,
            entities,
            reply_to,
            files,
            once,
            ..Draft::default()
        };
        self.send(&live, chat, draft).await.and_then(first)
    }

    /// Several files as one message, under the first one's caption.
    pub async fn send_album(
        &self,
        id: &str,
        chat_id: &str,
        uploads: Vec<Upload>,
    ) -> Result<Vec<core::Message>> {
        let live = self.live(id)?;
        let chat = local(id, chat_id)?;
        let features = self.protocol.features();
        if uploads.is_empty() || uploads.len() > features.album {
            return Err(Error::new("This many files cannot be sent together here"));
        }
        if uploads
            .iter()
            .any(|one| !features.sendable.contains(&one.kind))
        {
            return Err(Error::new("This kind of file cannot be sent here"));
        }
        let captioned = uploads.iter().find(|one| !one.caption.trim().is_empty());
        let caption = captioned.map_or_else(String::new, |one| one.caption.trim().to_owned());
        let reply_to = uploads[0].reply_to.clone();
        let mut files = Vec::with_capacity(uploads.len());
        for upload in uploads {
            files.push(self.out_file(&live, upload)?);
        }
        let (text, entities) = self.typed(&live, chat, &caption).await?;
        let draft = Draft {
            text,
            entities,
            reply_to,
            files,
            ..Draft::default()
        };
        self.send(&live, chat, draft).await
    }

    /// An upload's file as a network takes it: its bytes from the part the
    /// page streamed (gone afterwards) or the upload itself, within the
    /// network's limit.
    pub(crate) fn out_file(&self, live: &Live, upload: Upload) -> Result<OutFile> {
        let features = self.protocol.features();
        let bytes = match &upload.part {
            Some(part) => {
                let path = part_path(live, part)?;
                let bytes = std::fs::read(&path)
                    .map_err(|error| failed("The file could not be read", error))?;
                let _ = std::fs::remove_file(&path);
                bytes
            }
            None => files::decode(&upload.data)?,
        };
        if bytes.is_empty() {
            return Err(Error::new("The file is empty"));
        }
        if let Some(limit) = features.upload_limit {
            if bytes.len() as u64 > limit {
                return Err(Error::new(format!(
                    "The file is too big: at most {} MB here",
                    limit / 1_000_000
                )));
            }
        }
        let thumb = match &upload.thumbnail {
            Some(thumb) => Some((files::decode(&thumb.data)?, thumb.width, thumb.height)),
            None => None,
        };
        let file = OutFile {
            kind: upload.kind,
            mime: files::mime_of(&upload.name, upload.kind).to_owned(),
            name: files::safe_name(&upload.name),
            bytes,
            width: upload.width,
            height: upload.height,
            duration: upload.duration,
            waveform: unpack_waveform(&upload.waveform),
            thumb,
            source: serde_json::Value::Null,
        };
        Ok(file)
    }

    /// The files of `messages`, to send again: fetched where they are not
    /// here yet.
    pub(crate) async fn out_files(
        &self,
        live: &Live,
        messages: &[Message],
    ) -> Result<Vec<OutFile>> {
        let mut files = Vec::new();
        for media in messages.iter().filter_map(|message| message.media.as_ref()) {
            let path = self.path_of(live, media.file).await?;
            let source = live.hub.file_source(media.file)?;
            let sticker = media.kind == core::MediaKind::Sticker;
            files.push(OutFile {
                kind: media.kind,
                name: media.name.clone(),
                mime: media.mime.clone(),
                bytes: std::fs::read(path)
                    .map_err(|error| failed("The file could not be read", error))?,
                width: media.width,
                height: media.height,
                duration: media.duration,
                waveform: media.waveform.clone(),
                thumb: None,
                source: source.filter(|_| sticker).unwrap_or_default(),
            });
        }
        Ok(files)
    }

    /// Sends failed messages again, from what was kept of them.
    pub async fn resend(&self, id: &str, chat_id: &str, message_ids: &[String]) -> Result<()> {
        let live = self.live(id)?;
        let chat = local(id, chat_id)?;
        let mut again: Vec<Vec<Message>> = Vec::new();
        for message in Self::wanted(&live, chat, message_ids)? {
            let taken = again.iter().flatten().any(|known| known.id == message.id);
            if !message.failed() || taken {
                continue;
            }
            // An album goes whole.
            again.push(match &message.album {
                None => vec![message],
                Some(album) => live.hub.state().store.album(chat, album)?,
            });
        }
        for mut messages in again {
            // Before it is asked for: the network may say that it went out
            // before the asking has come back.
            let before = messages.clone();
            for message in &mut messages {
                message.sending = Some(Sending::Pending);
                live.hub.message(message.clone(), None)?;
            }
            let files = match live.client.resend(&messages[0]).await {
                Ok(true) => continue,
                Ok(false) => self.out_files(&live, &messages).await,
                Err(error) => Err(error),
            };
            let files = match files {
                Ok(files) => files,
                Err(error) => {
                    for message in before {
                        let now = live.hub.find_message(chat, &message.id)?;
                        if now.is_some_and(|now| now.sending == Some(Sending::Pending)) {
                            live.hub.message(message, None)?;
                        }
                    }
                    return Err(error);
                }
            };
            {
                let mut state = live.hub.state();
                for message in &messages {
                    state.store.put_message(message)?;
                }
                live.hub.refresh(&mut state, chat)?;
            }
            let first = &messages[0];
            let reply = match &first.reply {
                Some(reply) => live.hub.find_message(chat, &reply.id)?,
                None => None,
            };
            let outgoing = outgoing(first, reply, files);
            live.outbox.send(messages, outgoing).await?;
        }
        Ok(())
    }

    pub async fn mark_read(&self, id: &str, chat_id: &str, ids: &[String]) -> Result<()> {
        let live = self.live(id)?;
        let chat = local(id, chat_id)?;
        let Some(row) = live.hub.find_chat(chat)? else {
            return Ok(());
        };
        let mut read: Vec<Message> = Vec::new();
        for id in ids {
            read.extend(live.hub.find_message(chat, id)?);
        }
        read.retain(|message| !message.outgoing);
        read.sort_by(|a, b| (a.at, &a.id).cmp(&(b.at, &b.id)));
        let Some(newest) = read.last().cloned() else {
            return Ok(());
        };
        if newest.at <= row.read_in && row.unread == 0 {
            return Ok(());
        }
        read.retain(|message| message.at > row.read_in);
        live.hub.chat(chat, |row| {
            row.read_in = row.read_in.max(newest.at);
            row.unread = 0;
        })?;
        live.outbox.read(chat, newest, read, false).await
    }

    pub async fn react(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
        emoji: &str,
        add: bool,
    ) -> Result<()> {
        let live = self.live(id)?;
        let chat = local(id, chat_id)?;
        let message = Self::sent(&live, chat, message_id)?;
        live.client.react(&message, emoji, add).await?;
        live.hub
            .reaction(chat, message_id, live.hub.me(), add.then_some(emoji))
    }

    /// A message the network has.
    pub(crate) fn sent(live: &Live, chat: &str, message_id: &str) -> Result<Message> {
        let message = Self::wanted(live, chat, &[message_id.to_owned()])?
            .pop()
            .ok_or_else(|| Error::new("The message is not there any more"))?;
        if message.sending.is_some() {
            return Err(Error::new("That message has not been sent yet"));
        }
        Ok(message)
    }

    pub async fn edit_message(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
        text: &str,
    ) -> Result<core::Message> {
        let live = self.live(id)?;
        let chat = local(id, chat_id)?;
        let message = Self::sent(&live, chat, message_id)?;
        let text = text.trim();
        if !message.outgoing {
            return Err(Error::new("Only your own messages can be edited"));
        }
        if text.is_empty() && message.media.is_none() {
            return Err(Error::new("There is nothing to send"));
        }
        let (text, entities) = self.typed(&live, chat, text).await?;
        live.client.edit(&message, &text, &entities).await?;
        live.hub.edited(chat, message_id, &text, entities)?;
        let edited = Self::sent(&live, chat, message_id)?;
        let state = live.hub.state();
        live.hub.shown(&state, &edited)
    }

    pub async fn delete_messages(
        &self,
        id: &str,
        chat_id: &str,
        ids: &[String],
        everyone: bool,
    ) -> Result<()> {
        let live = self.live(id)?;
        let chat = local(id, chat_id)?;
        // One that never went out, or whose timer ran out, is only here.
        let (here, sent): (Vec<_>, Vec<_>) = Self::wanted(&live, chat, ids)?
            .into_iter()
            .partition(|message| message.sending.is_some() || message.expired);
        if !sent.is_empty() {
            let scope = self.protocol.features().delete;
            if everyone && !scope.is_some_and(DeleteScope::for_all) {
                return Err(Error::new(
                    "Messages cannot be deleted for everyone on this network",
                ));
            }
            let own_only = scope == Some(DeleteScope::Own);
            let others = sent.iter().any(|message| !message.outgoing);
            let may = everyone && others && live.client.may_delete_others(chat).await?;
            if (everyone || own_only) && others && !may {
                return Err(Error::new(
                    "Only your own messages can be deleted for everyone",
                ));
            }
            live.client.delete(&sent, everyone).await?;
        }
        let ids: Vec<String> = here.into_iter().chain(sent).map(|m| m.id).collect();
        live.hub.deleted(chat, &ids)
    }

    pub async fn set_draft(&self, id: &str, chat_id: &str, text: &str) -> Result<()> {
        let live = self.live(id)?;
        let chat = local(id, chat_id)?;
        if live.hub.find_chat(chat)?.is_none() {
            return Err(Error::new("Not a chat of this account"));
        }
        live.hub.chat(chat, |row| row.draft = text.to_owned())
    }

    // Files.

    /// A file's path on this device, fetched first when it is not here.
    pub(crate) async fn path_of(&self, live: &Live, file_id: i32) -> Result<PathBuf> {
        let row = live
            .hub
            .state()
            .store
            .file_row(file_id)?
            .ok_or_else(|| Error::new("No such file"))?;
        let path = live.hub.file_path(file_id, &row.name);
        if path.is_file() {
            return Ok(path);
        }
        let one = lock(&live.files).entry(file_id).or_default().clone();
        let _one = one.lock().await;
        if path.is_file() {
            return Ok(path);
        }
        let bytes = {
            let bar = Arc::new(live.hub.download_bar(file_id));
            let far = Arc::new(move |done, total| bar.tell(done, total));
            live.client.download_told(&row.source, far).await?
        };
        write_file(live.hub.dir(), &path, &bytes)?;
        if let Err(error) = live.hub.measured(file_id, &bytes) {
            tracing::warn!("a voice message's length was not kept: {error}");
        }
        Ok(path)
    }

    pub async fn file_path(&self, id: &str, file_id: i32) -> Result<String> {
        let live = self.live(id)?;
        let path = self.path_of(&live, file_id).await?;
        path.into_os_string()
            .into_string()
            .map_err(|_| Error::new("The file's path is not text"))
    }

    pub async fn file(&self, id: &str, file_id: i32) -> Result<String> {
        use base64::Engine;
        let live = self.live(id)?;
        let path = self.path_of(&live, file_id).await?;
        let bytes = tokio::fs::read(path)
            .await
            .map_err(|error| failed("The file could not be read", error))?;
        Ok(BASE64.encode(bytes))
    }

    pub async fn upload_part(
        &self,
        id: &str,
        part: Option<&str>,
        offset: u64,
        data: &str,
    ) -> Result<String> {
        use std::io::{Seek, SeekFrom, Write};
        let live = self.live(id)?;
        let bytes = files::decode(data)?;
        let limit = self.protocol.features().upload_limit;
        if limit.is_some_and(|limit| offset.saturating_add(bytes.len() as u64) > limit) {
            return Err(Error::new("The file is too big to send here"));
        }
        let name = part.map_or_else(|| files::random_hex(32), str::to_owned);
        let path = part_path(&live, &name)?;
        crm_chat_network::whole::make_inside(live.hub.dir(), &live.hub.dir().join("parts"))
            .map_err(|error| failed("The file could not be kept", error))?;
        let write = || -> std::io::Result<()> {
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create(part.is_none())
                .truncate(false)
                .open(&path)?;
            file.seek(SeekFrom::Start(offset))?;
            file.write_all(&bytes)
        };
        write().map_err(|error| failed("The file could not be kept", error))?;
        Ok(name)
    }

    pub async fn upload_abort(&self, id: &str, part: &str) -> Result<()> {
        let live = self.live(id)?;
        let _ = std::fs::remove_file(part_path(&live, part)?);
        Ok(())
    }
}

fn part_path(live: &Live, part: &str) -> Result<PathBuf> {
    if part.len() != 32 || !part.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(Error::new("No such upload"));
    }
    Ok(live.hub.dir().join("parts").join(part))
}

/// Writes a file at `path` in `account`'s folder. An account that was
/// removed meanwhile does not come back with it.
pub(crate) fn write_file(account: &Path, path: &Path, bytes: &[u8]) -> Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    crm_chat_network::whole::make_inside(account, dir)
        .map_err(|error| failed("The file could not be kept", error))?;
    // Its own name: the page and the client may fetch one file at once.
    let tmp = path.with_extension(format!("{}.part", files::random_hex(8)));
    std::fs::write(&tmp, bytes)
        .and_then(|()| std::fs::rename(&tmp, path))
        .map_err(|error| failed("The file could not be kept", error))
}

/// What goes out: a text, a file with its caption, an album or a contact.
#[derive(Default)]
pub(crate) struct Draft {
    pub text: String,
    pub entities: Vec<core::Entity>,
    pub reply_to: Option<String>,
    pub files: Vec<OutFile>,
    pub forwarded: bool,
    pub contacts: Vec<core::Contact>,
    pub poll: Option<crate::polls::Ballot>,
    /// The file is to be seen once.
    pub once: bool,
}

/// A message as the network takes it, from its first row and its files.
pub(crate) fn outgoing(first: &Message, reply: Option<Message>, files: Vec<OutFile>) -> Outgoing {
    let mut files = files.into_iter();
    Outgoing {
        chat: first.chat.clone(),
        local: first.id.clone(),
        text: first.text.clone(),
        entities: first.entities.clone(),
        forwarded: first.forwarded,
        once: first.once,
        contacts: first.contacts.clone(),
        poll: first.poll.clone(),
        reply,
        file: files.next(),
        more: files.collect(),
    }
}

/// The only row of a message that is no album.
pub(crate) fn first(rows: Vec<core::Message>) -> Result<core::Message> {
    let row = rows.into_iter().next();
    row.ok_or_else(|| Error::new("Nothing was sent"))
}

/// Keeps a file being sent, so it shows at once and can be sent again.
fn keep_sent(hub: &Hub, local: &str, file: &OutFile) -> Result<Media> {
    let number = hub.file(local, &file.name, &file.source)?;
    write_file(
        hub.dir(),
        &hub.file_path(number, &files::safe_name(&file.name)),
        &file.bytes,
    )?;
    let thumb = match &file.thumb {
        None => None,
        Some((bytes, _, _)) => {
            let thumb = hub.file(
                &format!("{local}/thumb"),
                "thumb.jpg",
                &serde_json::Value::Null,
            )?;
            write_file(hub.dir(), &hub.file_path(thumb, "thumb.jpg"), bytes)?;
            Some(thumb)
        }
    };
    Ok(Media {
        kind: file.kind,
        file: number,
        thumb,
        mini: None,
        width: file.width,
        height: file.height,
        duration: file.duration,
        name: file.name.clone(),
        mime: file.mime.clone(),
        size: i64::try_from(file.bytes.len()).unwrap_or(0),
        waveform: file.waveform.clone(),
    })
}

/// The page's packed waveform (base64 of 5-bit samples, lowest bit first)
/// as one 0–31 value a sample.
fn unpack_waveform(packed: &str) -> Vec<u8> {
    files::decode(packed).map_or_else(
        |_| Vec::new(),
        |bytes| crm_chat_core::waveform_samples(&bytes),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_ids_cannot_leave_the_root() {
        for bad in ["", "..", "a/b", "a\\b", "a:b", "."] {
            assert!(valid_id(bad).is_err(), "{bad:?}");
        }
        assert!(valid_id("signal-1f_2").is_ok());
    }

    #[test]
    fn chats_belong_to_their_account() {
        assert_eq!(local("a", "a:space/x:1").unwrap(), "space/x:1");
        assert!(local("a", "ab:c").is_err() && local("a", "a:").is_err());
    }

    #[test]
    fn waits_grow_to_a_minute() {
        assert!(backoff(1, LONGEST_WAIT) <= Duration::from_secs(1));
        assert!(backoff(3, LONGEST_WAIT) >= Duration::from_secs(3));
        for tries in [7, 30, u32::MAX] {
            assert!((45..=60).contains(&backoff(tries, LONGEST_WAIT).as_secs()));
            assert!((18..=24).contains(&backoff(tries, UNREACHED_WAIT).as_secs()));
        }
    }

    #[test]
    fn a_waveform_unpacks_as_telegram_packs_it() {
        use base64::Engine;
        // Samples 1, 31, 0: 00001 11111 00000 from the lowest bit up.
        let packed = BASE64.encode([0b1110_0001, 0b0000_0011]);
        assert_eq!(unpack_waveform(&packed), [1, 31, 0]);
        assert!(unpack_waveform("").is_empty());
    }

    /// Account `a`, connected, taken out of its accounts with `task` as what
    /// it runs.
    async fn running(root: &Path, task: JoinHandle<()>) -> Arc<Live> {
        crate::fake::Server::save(root, "a");
        let accounts = crate::fake::Server::default().accounts(root);
        accounts.restore().await.unwrap();
        let mut live = lock(&accounts.live).remove("a").unwrap();
        let place = Arc::get_mut(&mut live).expect("no one else has it");
        std::mem::replace(&mut place.task, task).abort();
        live
    }

    fn root() -> PathBuf {
        std::env::temp_dir().join(format!("crm-chat-stop-{}", files::random_hex(8)))
    }

    #[tokio::test(start_paused = true)]
    async fn stopping_waits_for_what_the_account_was_doing() {
        /// Says that the task is over.
        struct Over(Arc<std::sync::atomic::AtomicBool>);
        impl Drop for Over {
            fn drop(&mut self) {
                self.0.store(true, std::sync::atomic::Ordering::SeqCst);
            }
        }
        let root = root();
        let over = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let end = Over(over.clone());
        let task = tokio::spawn(async move {
            let _end = end;
            std::future::pending::<()>().await;
        });
        let live = running(&root, task).await;
        assert!(!over.load(std::sync::atomic::Ordering::SeqCst));
        let began = tokio::time::Instant::now();
        Accounts::<crate::fake::Fake>::stop(&live).await;
        assert!(over.load(std::sync::atomic::Ordering::SeqCst));
        assert!(began.elapsed() < CLOSE_WAIT, "no longer than it takes");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn stopping_gives_up_on_what_does_not_end() {
        let root = root();
        // On a thread of its own, in the middle of something that no abort
        // reaches.
        let busy = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .build()
            .unwrap();
        let (began, wait_began) = std::sync::mpsc::channel();
        let (end, wait_end) = std::sync::mpsc::channel::<()>();
        let task = busy.spawn(async move {
            began.send(()).unwrap();
            let _ = wait_end.recv();
        });
        wait_began.recv().unwrap();
        let live = running(&root, task).await;
        let asked = tokio::time::Instant::now();
        Accounts::<crate::fake::Fake>::stop(&live).await;
        assert!(!live.task.is_finished());
        assert!((CLOSE_WAIT..CLOSE_WAIT * 2).contains(&asked.elapsed()));
        end.send(()).unwrap();
        busy.shutdown_background();
        std::fs::remove_dir_all(root).unwrap();
    }
}
