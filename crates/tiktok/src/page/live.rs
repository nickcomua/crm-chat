//! One open account: the task that keeps it up to date, and what the page
//! asks of it.

use std::collections::{BTreeMap, HashMap};
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock, Weak};
use std::time::Duration;

use crm_chat_core as core;
use crm_chat_network::{news::News, renewal};
use tokio::sync::{mpsc, Notify};
use tokio::time::Instant;

use super::state::{self, now_ms, page_id, server_id, From, State, Step, Viewer};
use super::{plain, FILES, LOGGED_OUT};
use crate::im::{md5_hex, Conversation, Im, Message, Photo, INBOX_GROUPS, INBOX_MAIN};
use crate::people::{self, Person};
use crate::push::{Event, Push};
use crate::session::{write_private, Domains, Me};
use crate::web::Web;
use crate::{login, Error, Result, Session};

/// The most inbox pages read at a start.
const INBOX_PAGES: usize = 20;
/// How many messages a page of history asks for, as TikTok's page does.
const PAGE: i32 = 20;
const SHOWN: usize = 50;
/// How often an older page is asked for when one holds nothing to show.
const OLDER_TRIES: usize = 5;
/// How often a person TikTok did not name is asked about again.
const NAME_TRIES: u8 = 3;

type Later<T> = Pin<Box<dyn Future<Output = T> + Send>>;
type Greet = dyn Fn(Arc<Im>) -> Later<Result<(Me, Domains)>> + Send + Sync;
type Listen = dyn Fn(Arc<Im>) -> Later<Result<mpsc::UnboundedReceiver<Event>>> + Send + Sync;

/// `base`, give or take: the pause before a look at TikTok nobody asked for
/// one by one, never the same twice, so the looks do not come at a
/// machine's even beat. Between 0.8 and 1.6 times `base`, as Discord's
/// `paced`.
pub(crate) fn paced(base: Duration) -> Duration {
    let random = getrandom::u32().expect("the system random source failed");
    base.mul_f64(0.8 + 0.8 * f64::from(random) / f64::from(u32::MAX))
}

/// How often TikTok is asked.
#[derive(Debug, Clone)]
pub struct Pace {
    /// Between two looks at the inbox.
    pub refresh: Duration,
    /// The same once the push socket has shown that it delivers messages.
    pub pushed: Duration,
    /// After a failure: doubled each time, from the first up to the last.
    pub retry_first: Duration,
    pub retry_last: Duration,
    /// Between two pages of one answer.
    pub between_pages: Duration,
}

/// What an account talks to besides its IM host; tests bring their own.
pub struct Site {
    pub people: String,
    /// Who is logged in, as the messages page says it. Also renews the
    /// cookies the IM host wants.
    pub greet: Box<Greet>,
    /// Opens the push socket. The channel ends with the socket.
    pub listen: Box<Listen>,
    pub pace: Pace,
}

impl Site {
    pub fn tiktok() -> Site {
        Site {
            people: people::SITE.into(),
            greet: Box::new(|im| Box::pin(async move { login::whoami(im.web()).await })),
            listen: Box::new(|im| Box::pin(listen(im))),
            pace: Pace {
                refresh: Duration::from_secs(60),
                pushed: Duration::from_secs(300),
                retry_first: Duration::from_secs(5),
                retry_last: Duration::from_secs(300),
                between_pages: Duration::from_secs(1),
            },
        }
    }
}

async fn listen(im: Arc<Im>) -> Result<mpsc::UnboundedReceiver<Event>> {
    let mut push = Push::connect(&im).await?;
    let (said, heard) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        loop {
            tokio::select! {
                () = said.closed() => return,
                next = push.next() => match next {
                    Ok(Some(event)) => if said.send(event).is_err() { return },
                    Ok(None) => return,
                    Err(error) => {
                        tracing::info!("tiktok: push socket: {error}");
                        return;
                    }
                },
            }
        }
    });
    Ok(heard)
}

/// A picture the page has been told of, by file id (its place in the list).
#[derive(Debug, Clone, PartialEq, Eq)]
enum File {
    Photo {
        chat: String,
        message: i64,
        thumbnail: bool,
    },
    Avatar {
        user: i64,
        url: String,
    },
}

impl File {
    /// Its name on disk, the same in every run: file ids start over with the
    /// app, the files stay.
    fn name(&self) -> String {
        match self {
            File::Photo {
                message,
                thumbnail: false,
                ..
            } => format!("{message}-photo"),
            File::Photo {
                message,
                thumbnail: true,
                ..
            } => format!("{message}-thumbnail"),
            File::Avatar { user, url } => {
                // Signed addresses differ from run to run in their query.
                let address = url.split('?').next().unwrap_or_default();
                format!("{user}-avatar-{}", md5_hex(address.as_bytes()))
            }
        }
    }
}

/// Why a message was not sent, in plain words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub step: Step,
    /// TikTok holds the whole account back: what is already waiting to be
    /// sent would only count as more attempts.
    holds_account: bool,
}

pub fn refusal(error: &Error) -> Refusal {
    let refused = |text: &str, retry: bool, holds_account: bool| Refusal {
        step: Step::Failed {
            error: text.into(),
            retry,
            unknown: false,
        },
        holds_account,
    };
    let unknown = |text: &str| Refusal {
        step: Step::Failed {
            error: text.into(),
            retry: true,
            unknown: true,
        },
        holds_account: false,
    };
    match error {
        Error::Verification(_) => refused(
            "TikTok wants you to verify this account. Open TikTok and confirm it is you, then press Retry here",
            true,
            true,
        ),
        Error::Refused { message, .. } if message.contains("sending_ban") => refused(
            "TikTok has blocked this account from sending messages. Open TikTok to see why and for how long",
            false,
            true,
        ),
        Error::Refused { code, .. } => match code {
            1 => refused("this account is not in the chat", false, false),
            2 => refused("TikTok does not let this account write in this chat", false, false),
            3 => refused("TikTok's filter refused it as against its Community Guidelines", false, false),
            4 => refused("TikTok's filter hides it from the other person", false, false),
            5 => refused("the other person has blocked this account", false, false),
            code => refused(&format!("TikTok refused it (code {code})"), false, false),
        },
        Error::LoggedOut => {
            refused("TikTok logged this account out. Log in again under Accounts", false, true)
        }
        Error::Http(error) if error.is_connect() => refused("there is no connection to TikTok", true, false),
        Error::Http(_) => unknown("TikTok did not answer, so it may have arrived. Check before you press Retry"),
        _ => unknown("TikTok gave an answer this app does not understand, so it may have arrived"),
    }
}

pub struct Live {
    id: String,
    /// Counts what happened in any account.
    news: Arc<News>,
    dir: PathBuf,
    site: Arc<Site>,
    im: RwLock<Arc<Im>>,
    session: Mutex<Session>,
    state: Mutex<State>,
    files: Mutex<Vec<File>>,
    events: Mutex<Vec<core::LiveEvent>>,
    pub notify: Notify,
    connection: Mutex<core::Connection>,
    task: Mutex<Option<tokio::task::JoinHandle<()>>>,
    /// Asks the task to look at the inbox now.
    look: Arc<Notify>,
    /// One message goes out at a time, in order. Holds the last refusal that
    /// was about the whole account, and when it came.
    sending: tokio::sync::Mutex<Option<(i64, Step)>>,
    /// How often each person was asked about in this run.
    asked: Mutex<HashMap<i64, u8>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn client(session: &Session) -> Result<Im> {
    let web = Arc::new(Web::new(session.browser.clone(), session.cookies.clone())?);
    Ok(Im::new(web, session.me.clone(), session.domains.clone()).with_guard(session.guard.clone()))
}

impl Live {
    /// Opens the account in `dir` as it was kept, and starts the task that
    /// connects it, unless TikTok has logged it out.
    pub fn open(id: &str, dir: PathBuf, site: Arc<Site>, news: Arc<News>) -> Result<Arc<Live>> {
        let session = Session::load(&dir)?;
        let logged_out = dir.join(LOGGED_OUT).is_file();
        let live = Arc::new(Live {
            id: id.to_owned(),
            news,
            im: RwLock::new(Arc::new(client(&session)?)),
            state: Mutex::new(State::load(&dir)),
            session: Mutex::new(session),
            dir,
            site,
            files: Mutex::default(),
            events: Mutex::default(),
            notify: Notify::new(),
            connection: Mutex::new(if logged_out {
                core::Connection::LoggedOut
            } else {
                core::Connection::Connecting
            }),
            task: Mutex::default(),
            look: Arc::default(),
            sending: tokio::sync::Mutex::default(),
            asked: Mutex::default(),
        });
        if !logged_out {
            *lock(&live.task) = Some(tokio::spawn(keep_up(Arc::downgrade(&live))));
        }
        Ok(live)
    }

    pub async fn stop(&self) {
        let task = lock(&self.task).take();
        if let Some(task) = task {
            task.abort();
            let _ = task.await;
        }
    }

    fn im(&self) -> Arc<Im> {
        self.im
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// This account's TikTok user id.
    pub fn me(&self) -> i64 {
        self.im().my_id()
    }

    pub fn state(&self) -> core::Connection {
        *lock(&self.connection)
    }

    /// Asks the task to look at TikTok now (the device's network may have
    /// changed), instead of at its next turn.
    pub fn look_now(&self) {
        self.look.notify_one();
    }

    /// The client, for what only TikTok can do.
    fn client(&self) -> std::result::Result<Arc<Im>, String> {
        match self.state() {
            core::Connection::LoggedOut => Err(plain(&Error::LoggedOut)),
            _ => Ok(self.im()),
        }
    }

    pub fn events(&self) -> Vec<core::LiveEvent> {
        std::mem::take(&mut *lock(&self.events))
    }

    fn push(&self, events: Vec<core::LiveEvent>) {
        if !events.is_empty() {
            let news = events.iter().any(crm_chat_network::news::is_news);
            lock(&self.events).extend(events);
            self.notify.notify_one();
            if news {
                self.news.raise();
            }
        }
    }

    fn connection(&self, state: core::Connection) {
        if std::mem::replace(&mut *lock(&self.connection), state) != state {
            self.push(vec![core::LiveEvent::Connection { state }]);
        }
    }

    /// Writes the chats. An account that was just removed has no directory
    /// left, and gets none back.
    pub fn save(&self) {
        let state = lock(&self.state);
        if let Err(error) = state.save(&self.dir) {
            tracing::warn!("tiktok: keeping the chats: {error}");
        }
    }

    fn file_id(&self, file: File) -> i32 {
        let mut files = lock(&self.files);
        let at = files
            .iter()
            .position(|known| *known == file)
            .unwrap_or_else(|| {
                files.push(file);
                files.len() - 1
            });
        i32::try_from(at).unwrap_or(i32::MAX)
    }

    /// Runs `work` on the chats, as the page sees them.
    fn with<T>(&self, work: impl FnOnce(&mut State, &Viewer) -> T) -> T {
        let photo = |chat: &str, message: i64, thumbnail: bool| {
            self.file_id(File::Photo {
                chat: chat.to_owned(),
                message,
                thumbnail,
            })
        };
        let avatar = |user: i64, url: &str| {
            self.file_id(File::Avatar {
                user,
                url: url.to_owned(),
            })
        };
        let viewer = Viewer {
            account: &self.id,
            me: self.im().my_id(),
            photo: &photo,
            avatar: &avatar,
        };
        work(&mut lock(&self.state), &viewer)
    }

    pub fn account(&self) -> core::Account {
        let me = self.im().me().clone();
        let user = me.user_id;
        let handle = if me.unique_id.is_empty() {
            String::new()
        } else {
            format!("@{}", me.unique_id)
        };
        let me = Person {
            nickname: me.nickname,
            unique_id: me.unique_id,
            ..Person::default()
        };
        core::Account {
            id: self.id.clone(),
            title: me.name().unwrap_or_else(|| "TikTok".into()),
            network: core::Network::TikTok,
            chats: self.with(|state, viewer| state.chats(viewer)),
            user,
            handle,
            added: renewal::added(&self.dir),
        }
    }

    /// The account as a login is weighed against it.
    pub fn kept(&self) -> renewal::Kept {
        renewal::Kept {
            id: self.id.clone(),
            user: self.im().me().user_id.clone(),
            works: self.state() != core::Connection::LoggedOut,
            added: renewal::added(&self.dir),
        }
    }

    pub fn previews(&self) -> Vec<core::ChatPreview> {
        self.with(|state, viewer| state.previews(viewer))
    }

    /// The messages here holding `query` (`State::search`).
    pub fn search(
        &self,
        chat: Option<&str>,
        query: &str,
        sender: Option<&str>,
    ) -> Vec<core::FoundMessage> {
        self.with(|state, viewer| {
            let sender = match sender {
                None => None,
                Some("me") => Some(viewer.me),
                Some(sender) => match sender.strip_prefix("user:").unwrap_or(sender).parse() {
                    Ok(sender) => Some(sender),
                    Err(_) => return Vec::new(),
                },
            };
            state.search(viewer, chat, query, sender)
        })
    }

    pub fn writers(&self, chat: &str, query: &str) -> Vec<core::Sender> {
        self.with(|state, viewer| state.writers(viewer.me, chat, query))
    }

    /// Someone from the chats, as TikTok named them.
    pub fn person(&self, user: i64) -> Option<core::Person> {
        self.with(|state, viewer| state.person(viewer, user))
    }

    /// Who a private chat is with.
    pub fn person_of_chat(&self, chat: &str) -> Option<core::Person> {
        self.with(|state, viewer| {
            state
                .peer_of(viewer.me, chat)
                .and_then(|user| state.person(viewer, user))
        })
    }

    pub fn members(&self, chat: &str) -> Option<core::MemberPage> {
        self.with(|state, viewer| state.members(viewer, chat))
    }

    /// The row of the private chat with `user`, when there is one.
    pub fn person_chat(&self, user: i64) -> Option<core::ChatPreview> {
        self.with(|state, viewer| {
            let chat = state.chat_with(viewer.me, user)?.to_owned();
            state.preview(viewer, &chat)
        })
    }

    pub fn profile_photo(&self, user: i64) -> Option<core::Message> {
        self.with(|state, viewer| state.profile_photo(viewer, user))
    }

    pub fn knows(&self, chat: &str, message: i64) -> bool {
        lock(&self.state)
            .chats
            .get(chat)
            .is_some_and(|chat| chat.find(message).is_some())
    }

    fn conversation(&self, chat: &str) -> std::result::Result<Conversation, String> {
        let state = lock(&self.state);
        Ok(state
            .chats
            .get(chat)
            .ok_or("This chat is not in the inbox")?
            .info
            .clone())
    }

    fn find(&self, chat: &str, message: i64) -> std::result::Result<Message, String> {
        let state = lock(&self.state);
        let found = state.chats.get(chat).and_then(|chat| chat.find(message));
        Ok(found.ok_or("This message is not loaded")?.clone())
    }

    fn take(&self, messages: Vec<Message>, from: From) {
        let events = self.with(|state, viewer| state.take(viewer, messages, from));
        self.push(events);
    }
}

// Keeping up to date.

/// Looks at the inbox now and then and listens to the push socket meanwhile.
/// Ends when TikTok has ended the login, or with `live`.
async fn keep_up(live: Weak<Live>) {
    let Some((pace, look)) = live
        .upgrade()
        .map(|live| (live.site.pace.clone(), live.look.clone()))
    else {
        return;
    };
    let mut greeted = false;
    let mut wait = pace.retry_first;
    let mut socket: Option<mpsc::UnboundedReceiver<Event>> = None;
    let mut socket_wait = pace.refresh;
    let mut socket_at = Instant::now();
    // Whether a message has ever come over this socket.
    let mut delivers = false;
    loop {
        let next = {
            let Some(live) = live.upgrade() else {
                return;
            };
            match live.refresh(&mut greeted).await {
                Ok(()) => {
                    live.connection(core::Connection::Ready);
                    wait = pace.retry_first;
                    if socket.is_none() && Instant::now() >= socket_at {
                        match (live.site.listen)(live.im()).await {
                            Ok(opened) => socket = Some(opened),
                            Err(error) => {
                                tracing::info!("tiktok: push socket: {error}");
                                socket_at = Instant::now() + socket_wait;
                                socket_wait =
                                    (socket_wait * 2).min(pace.retry_last.max(pace.refresh));
                            }
                        }
                    }
                    paced(if delivers { pace.pushed } else { pace.refresh })
                }
                Err(Error::LoggedOut) => {
                    // Later starts do not try this login again either.
                    if let Err(error) = write_private(&live.dir, LOGGED_OUT, b"") {
                        tracing::warn!("tiktok: {error}");
                    }
                    live.connection(core::Connection::LoggedOut);
                    return;
                }
                Err(error) => {
                    tracing::warn!("tiktok: {error}");
                    live.connection(core::Connection::WaitingForNetwork);
                    let now = wait;
                    wait = (wait * 2).min(pace.retry_last);
                    now
                }
            }
        };
        let next = Instant::now() + next;
        loop {
            tokio::select! {
                () = tokio::time::sleep_until(next) => break,
                () = look.notified() => {
                    // Asked for, but never in a rush.
                    tokio::time::sleep(pace.retry_first.min(next - Instant::now())).await;
                    break;
                }
                event = async { socket.as_mut().expect("guarded").recv().await }, if socket.is_some() => {
                    let Some(live) = live.upgrade() else {
                        return;
                    };
                    match event {
                        Some(event) => {
                            delivers |= matches!(event, Event::Message(_));
                            live.apply(event);
                        }
                        None => {
                            socket = None;
                            socket_at = Instant::now() + pace.refresh;
                            socket_wait = pace.refresh;
                            // What it would have said is read from the inbox.
                            if std::mem::take(&mut delivers) {
                                look.notify_one();
                            }
                        }
                    }
                }
            }
        }
    }
}

impl Live {
    /// One look at TikTok. `LoggedOut` only when both the inbox and the
    /// messages page say the login is over.
    async fn refresh(&self, greeted: &mut bool) -> Result<()> {
        let first = !*greeted;
        let mut page_says_out = None;
        if first {
            match (self.site.greet)(self.im()).await {
                Ok((me, domains)) => {
                    page_says_out = Some(false);
                    self.renew(me, domains);
                }
                // The page may be a check or a notice: the inbox decides.
                Err(error @ (Error::LoggedOut | Error::Protocol(_))) => {
                    tracing::warn!("tiktok: messages page: {error}");
                    page_says_out = Some(matches!(error, Error::LoggedOut));
                }
                Err(error) => return Err(error),
            }
        }
        let im = self.im();
        let mut cursor = 0;
        for page in 0..INBOX_PAGES {
            let inbox = match im.inbox_of(INBOX_MAIN, cursor).await {
                Err(Error::LoggedOut) => {
                    let out = match page_says_out {
                        Some(out) => out,
                        None => {
                            matches!((self.site.greet)(im.clone()).await, Err(Error::LoggedOut))
                        }
                    };
                    return Err(if out {
                        Error::LoggedOut
                    } else {
                        Error::Protocol("the inbox says logged out, the page does not".into())
                    });
                }
                // The first page is enough to go on with.
                Err(error) if page > 0 => {
                    tracing::warn!("tiktok: older chats: {error}");
                    break;
                }
                inbox => inbox?,
            };
            let more = first && inbox.has_more && inbox.next_cursor != cursor;
            cursor = inbox.next_cursor;
            self.take_inbox(inbox);
            if !more {
                break;
            }
            tokio::time::sleep(paced(self.site.pace.between_pages)).await;
        }
        *greeted = true;
        // Not every account has groups on the web: that is no failure. They
        // are looked at again only where there are some.
        let has_groups = lock(&self.state)
            .chats
            .values()
            .any(|chat| chat.info.inbox_type == INBOX_GROUPS);
        if first || has_groups {
            match im.inbox_of(INBOX_GROUPS, 0).await {
                Ok(mut inbox) => {
                    for info in &mut inbox.conversations {
                        info.inbox_type = INBOX_GROUPS;
                    }
                    self.take_inbox(inbox);
                }
                Err(error) => tracing::info!("tiktok: groups: {error}"),
            }
        }
        self.names(&im).await;
        self.save();
        self.save_session(&im);
        Ok(())
    }

    fn take_inbox(&self, inbox: crate::im::Inbox) {
        let events = self.with(|state, viewer| {
            let changed = state.take_chats(inbox.conversations);
            let mut events = state.take(viewer, inbox.messages, From::Inbox);
            events.extend(state.rows(viewer, &changed));
            events
        });
        self.push(events);
    }

    /// Uses what the messages page says of the account from here on.
    fn renew(&self, mut me: Me, domains: Domains) {
        let im = self.im();
        if me.nickname.is_empty() && me.user_id == im.me().user_id {
            me = im.me().clone();
        }
        if me != *im.me() || domains != *im.domains() {
            let guard = lock(&self.session).guard.clone();
            let renewed = Im::new(im.web().clone(), me, domains).with_guard(guard);
            *self.im.write().unwrap_or_else(PoisonError::into_inner) = Arc::new(renewed);
        }
    }

    /// Keeps the cookies TikTok turned over.
    fn save_session(&self, im: &Im) {
        let mut session = lock(&self.session);
        let mut now = session.clone();
        now.cookies = im.web().jar();
        now.me = im.me().clone();
        now.domains = im.domains().clone();
        if now != *session {
            let written = serde_json::to_vec_pretty(&now).map_err(Error::from);
            match written.and_then(|bytes| write_private(&self.dir, crate::session::FILE, &bytes)) {
                Ok(()) => *session = now,
                Err(error) => tracing::warn!("tiktok: keeping the session: {error}"),
            }
        }
    }

    /// Asks who the people in the chats are: everyone once per run, as names
    /// and pictures change, and the ones TikTok did not name a few times.
    async fn names(&self, im: &Im) {
        let wanted: Vec<i64> = {
            let state = lock(&self.state);
            let mut asked = lock(&self.asked);
            let wanted: Vec<i64> = state
                .people_in_chats(im.my_id())
                .into_iter()
                .filter(|id| {
                    let tries = asked.get(id).copied().unwrap_or(0);
                    tries
                        < if state.people.contains_key(id) {
                            1
                        } else {
                            NAME_TRIES
                        }
                })
                .take(people::BATCH)
                .collect();
            for id in &wanted {
                *asked.entry(*id).or_default() += 1;
            }
            wanted
        };
        if wanted.is_empty() {
            return;
        }
        match people::profiles(im.web(), &self.site.people, &wanted).await {
            Ok(found) => {
                let events = self.with(|state, viewer| {
                    let mut new = false;
                    for (id, person) in found {
                        new |= state.people.insert(id, person.clone()) != Some(person);
                    }
                    let all = state.chats.keys().cloned().collect();
                    if new {
                        state.rows(viewer, &all)
                    } else {
                        Vec::new()
                    }
                });
                self.push(events);
            }
            Err(error) => tracing::warn!("tiktok: people's names: {error}"),
        }
    }

    /// One thing the push socket said.
    fn apply(&self, event: Event) {
        let me = self.im().my_id();
        match event {
            Event::Message(message) => {
                let known = lock(&self.state)
                    .chats
                    .contains_key(&message.conversation_id);
                if known {
                    self.take(vec![*message], From::Push);
                    self.save();
                } else {
                    // A new chat: the inbox says what it is.
                    self.look.notify_one();
                }
            }
            Event::Reactions {
                conversation_id,
                client_id,
                server_id,
                reactions,
            } => {
                let changed = {
                    let state = lock(&self.state);
                    state.chats.get(&conversation_id).and_then(|chat| {
                        let named = |m: &&Message| {
                            (!client_id.is_empty() && m.client_id == client_id)
                                || m.server_id == server_id
                        };
                        chat.messages.values().rev().find(named).cloned()
                    })
                };
                if let Some(mut message) = changed {
                    message.reactions = reactions;
                    self.take(vec![message], From::History);
                }
            }
            Event::Read {
                conversation_id,
                user_id,
                index,
            } => {
                self.read(&conversation_id, user_id == me, index);
            }
            Event::Typing { conversation_id } => {
                self.push(vec![core::LiveEvent::Activity(core::ChatActivity {
                    chat_id: format!("{}:{conversation_id}", self.id),
                    sender_id: String::new(),
                    name: String::new(),
                    action: core::Activity::Typing,
                })]);
            }
            Event::Other { .. } => {}
        }
    }

    /// A chat was read up to `index`, by this account or by the other side.
    fn read(&self, chat: &str, here: bool, index: i64) {
        let events = self.with(|state, viewer| {
            let Some(known) = state.chats.get_mut(chat) else {
                return Vec::new();
            };
            if here {
                known.info.read_index = known.info.read_index.max(index);
                let read = known.info.read_index;
                let unread = known
                    .messages
                    .range(read.saturating_add(1)..)
                    .filter(|(_, m)| m.sender != viewer.me);
                known.info.unread = known
                    .info
                    .unread
                    .min(i64::try_from(unread.count()).unwrap_or(i64::MAX));
            } else if index > known.other_read {
                known.other_read = index;
            } else {
                return Vec::new();
            }
            state.rows(viewer, &[chat.to_owned()].into())
        });
        self.push(events);
    }
}

// What the page asks for.

type Answer<T> = std::result::Result<T, String>;

impl Live {
    pub async fn messages(
        self: &Arc<Self>,
        chat: &str,
        before: Option<&str>,
    ) -> Answer<Vec<core::Message>> {
        let before = match before {
            None => None,
            // Only a message the page was given names an older page.
            Some(before) => match server_id(before).and_then(|id| self.find(chat, id).ok()) {
                Some(message) => Some(message.index),
                None => return Ok(Vec::new()),
            },
        };
        let kept = |from: Option<i64>| {
            self.with(|state, viewer| {
                let from = from.unwrap_or_else(|| state.back(chat, before, SHOWN));
                state.page(viewer, chat, from, before)
            })
        };
        let page = kept(None);
        if self.state() != core::Connection::Ready && !page.is_empty()
            || self.state() == core::Connection::LoggedOut
        {
            return Ok(page);
        }
        let conversation = self.conversation(chat)?;
        match self.history(&conversation, before).await {
            Ok(from) => {
                if before.is_none() && conversation.kind == 1 {
                    let live = self.clone();
                    tokio::spawn(async move { live.read_positions(&conversation).await });
                }
                Ok(kept(Some(from)))
            }
            Err(error) => {
                tracing::warn!("tiktok: history: {error}");
                if page.is_empty() {
                    Err(plain(&error))
                } else {
                    Ok(page)
                }
            }
        }
    }

    /// Reads a page of history in. Returns the position it starts at.
    async fn history(&self, conversation: &Conversation, before: Option<i64>) -> Result<i64> {
        let im = self.im();
        let mut anchor = before.unwrap_or(0);
        let mut oldest = before.unwrap_or(i64::MAX);
        for _ in 0..OLDER_TRIES {
            let page = im.history(conversation, anchor, PAGE).await?;
            let more = page.has_more && page.next_cursor != anchor;
            anchor = page.next_cursor;
            oldest = page
                .messages
                .iter()
                .map(|m| m.index)
                .min()
                .unwrap_or(oldest)
                .min(oldest);
            self.take(page.messages, From::History);
            let found = !self
                .with(|state, viewer| state.page(viewer, &conversation.id, oldest, before))
                .is_empty();
            if found || !more {
                break;
            }
            tokio::time::sleep(paced(self.site.pace.between_pages)).await;
        }
        Ok(oldest)
    }

    async fn read_positions(&self, conversation: &Conversation) {
        let im = self.im();
        match im.read_positions(conversation).await {
            Ok(positions) => {
                let other = positions
                    .into_iter()
                    .filter(|(user, _)| *user != im.my_id())
                    .map(|(_, index)| index)
                    .max();
                if let Some(index) = other {
                    self.read(&conversation.id, false, index);
                }
            }
            Err(error) => tracing::info!("tiktok: read positions: {error}"),
        }
    }

    /// Puts a message in line to be sent and answers it as on its way.
    pub fn queue(
        self: &Arc<Self>,
        chat: &str,
        text: &str,
        reply_to: Option<i64>,
    ) -> Answer<core::Message> {
        self.conversation(chat)?;
        let message = self.with(|state, viewer| {
            let unsent = state.queue(chat, text, reply_to);
            state.unsent_message(viewer, &unsent)
        });
        self.save();
        self.send_next();
        Ok(message)
    }

    /// Puts a failed message in line again: only when the person asks.
    pub fn resend(self: &Arc<Self>, message: &str) -> Answer<()> {
        {
            let mut state = lock(&self.state);
            let at = state
                .unsent
                .iter()
                .position(|unsent| {
                    unsent.id.to_string() == message && matches!(unsent.step, Step::Failed { .. })
                })
                .ok_or("This message is no longer waiting to be sent")?;
            let mut unsent = state.unsent.remove(at);
            unsent.step = Step::Pending;
            unsent.created = now_ms();
            state.unsent.push(unsent);
        }
        self.save();
        self.send_next();
        Ok(())
    }

    /// Forgets a message that was not sent.
    pub fn drop_unsent(&self, message: &str) {
        lock(&self.state)
            .unsent
            .retain(|unsent| unsent.id.to_string() != message || unsent.step == Step::Pending);
        self.save();
    }

    /// Sends the message that has waited longest, once, in the background.
    fn send_next(self: &Arc<Self>) {
        let live = self.clone();
        tokio::spawn(async move {
            let mut held = live.sending.lock().await;
            let next = lock(&live.state)
                .unsent
                .iter()
                .find(|unsent| unsent.step == Step::Pending)
                .cloned();
            let Some(unsent) = next else {
                return;
            };
            let step = match &*held {
                Some((at, step)) if *at >= unsent.created => step.clone(),
                _ => match live.send(&unsent).await {
                    Ok(sent) => Step::Sent {
                        server_id: sent.server_id,
                        client_id: sent.client_id,
                    },
                    Err(error) => {
                        // The raw answer names the account: only its kind is logged.
                        let refusal = refusal(&error);
                        tracing::warn!("tiktok: a message was not sent: {:?}", refusal.step);
                        if refusal.holds_account {
                            *held = Some((now_ms(), refusal.step.clone()));
                        }
                        if matches!(refusal.step, Step::Failed { unknown: true, .. })
                            || matches!(error, Error::LoggedOut)
                        {
                            live.look.notify_one();
                        }
                        refusal.step
                    }
                },
            };
            live.sent(unsent.id, step);
        });
    }

    async fn send(&self, unsent: &state::Unsent) -> Result<crate::im::Sent> {
        if self.state() == core::Connection::LoggedOut {
            return Err(Error::LoggedOut);
        }
        let missing = |_| Error::NotFound("the chat".into());
        let conversation = self.conversation(&unsent.chat).map_err(missing)?;
        let quoted = unsent
            .reply_to
            .map(|id| self.find(&unsent.chat, id))
            .transpose()
            .map_err(missing)?;
        self.im()
            .send_text(&conversation, &unsent.text, quoted.as_ref())
            .await
    }

    /// Notes how a message went and tells the page.
    fn sent(&self, id: i64, step: Step) {
        let events = self.with(|state, viewer| {
            // The inbox or the socket may have shown it meanwhile.
            let Some(at) = state.unsent.iter().position(|unsent| unsent.id == id) else {
                return Vec::new();
            };
            let unsent = &mut state.unsent[at];
            unsent.step = step;
            let unsent = unsent.clone();
            let chat_id = viewer.chat_id(&unsent.chat);
            let old_id = id.to_string();
            let message = state.unsent_message(viewer, &unsent);
            vec![match unsent.step {
                Step::Failed { .. } => core::LiveEvent::SendFailed {
                    chat_id,
                    old_id,
                    message,
                },
                _ => core::LiveEvent::Sent {
                    chat_id,
                    old_id,
                    message,
                },
            }]
        });
        self.push(events);
        self.save();
    }

    /// Deletes messages from this account's side of a chat.
    /// Makes a group of this account and `members`; kept with the chats.
    /// Answers its conversation id. The list shows it once it has a
    /// message.
    pub async fn create_group(&self, name: &str, members: &[i64]) -> Answer<String> {
        let im = self.client()?;
        let made = im
            .create_group(name, members)
            .await
            .map_err(|e| plain(&e))?;
        let id = made.id.clone();
        self.with(|state, _| state.take_chats(vec![made]));
        self.save();
        Ok(id)
    }

    /// Leaves a group (`dissolve`: ends it for everyone, its owner only);
    /// it goes from the chats.
    pub async fn leave_group(&self, chat: &str, dissolve: bool) -> Answer<()> {
        let im = self.client()?;
        let conversation = self.conversation(chat)?;
        if conversation.kind != crate::im::CONVERSATION_GROUP {
            return Err("This chat is not a group".into());
        }
        if dissolve {
            im.dissolve(&conversation).await.map_err(|e| plain(&e))?;
        } else {
            im.leave(&conversation).await.map_err(|e| plain(&e))?;
        }
        self.with(|state, _| state.chats.remove(chat));
        self.save();
        Ok(())
    }

    pub async fn delete(&self, chat: &str, messages: &[i64]) -> Answer<()> {
        if messages.is_empty() {
            return Ok(());
        }
        let im = self.client()?;
        let conversation = self.conversation(chat)?;
        for id in messages {
            im.delete(&conversation, *id).await.map_err(|e| plain(&e))?;
            let events = self.with(|state, viewer| {
                if let Some(chat) = state.chats.get_mut(chat) {
                    chat.messages.retain(|_, m| m.server_id != *id);
                }
                let mut events = vec![core::LiveEvent::Deleted {
                    chat_id: viewer.chat_id(chat),
                    message_ids: vec![page_id(*id)],
                    kept: Vec::new(),
                    expired: Vec::new(),
                }];
                events.extend(state.rows(viewer, &[chat.to_owned()].into()));
                events
            });
            self.push(events);
        }
        self.save();
        Ok(())
    }

    pub async fn mark_read(&self, chat: &str, messages: &[i64]) -> Answer<()> {
        let conversation = self.conversation(chat)?;
        let newest = messages
            .iter()
            .filter_map(|id| self.find(chat, *id).ok())
            .map(|m| m.index)
            .max();
        let Some(index) =
            newest.filter(|index| *index > conversation.read_index || conversation.unread > 0)
        else {
            return Ok(());
        };
        self.client()?
            .mark_read(&conversation, index)
            .await
            .map_err(|e| plain(&e))?;
        self.read(chat, true, index);
        Ok(())
    }

    pub async fn react(&self, chat: &str, message: i64, emoji: &str, add: bool) -> Answer<()> {
        let im = self.client()?;
        let conversation = self.conversation(chat)?;
        let mut message = self.find(chat, message)?;
        let name = state::reaction_name(emoji);
        let me = im.my_id();
        let mine = |m: &Message, name: &str| {
            m.reactions
                .get(name)
                .is_some_and(|users| users.contains(&me))
        };
        if !add && !mine(&message, name) {
            return Err("The double-tap heart can only be taken back in TikTok itself".into());
        }
        im.react(&conversation, &message, add.then_some(name))
            .await
            .map_err(|e| plain(&e))?;
        // One emoji reaction per person; the double-tap heart is kept apart.
        let mut now: BTreeMap<String, Vec<i64>> = message.reactions;
        for (_, users) in now.iter_mut().filter(|(name, _)| *name != "love") {
            users.retain(|user| *user != me);
        }
        now.retain(|_, users| !users.is_empty());
        if add {
            now.entry(name.to_owned()).or_default().push(me);
        }
        message.reactions = now;
        self.take(vec![message], From::History);
        Ok(())
    }

    /// Where a picture is on this device, downloading it first.
    pub async fn file_path(&self, file_id: i32) -> Answer<String> {
        let file = usize::try_from(file_id)
            .ok()
            .and_then(|at| lock(&self.files).get(at).cloned());
        let file = file.ok_or("FILE_NOT_FOUND")?;
        let dir = self.dir.join(FILES);
        let path = dir.join(file.name());
        if !path.is_file() {
            let im = self.client()?;
            let bytes = match &file {
                File::Avatar { url, .. } => im.web().fetch_bytes(url, Vec::new()).await,
                File::Photo {
                    chat,
                    message,
                    thumbnail,
                } => {
                    match im.download(&self.photo(chat, *message)?, *thumbnail).await {
                        Ok(bytes) => Ok(bytes),
                        // The addresses run out: the history has fresh ones.
                        Err(error) => {
                            tracing::info!("tiktok: photo, asking for a fresh address: {error}");
                            match self.renew_photo(chat, *message).await {
                                Some(photo) => im.download(&photo, *thumbnail).await,
                                None => Err(error),
                            }
                        }
                    }
                }
            };
            let bytes = bytes.map_err(|e| plain(&e))?;
            crm_chat_network::whole::make_inside(&self.dir, &dir).map_err(|e| e.to_string())?;
            // Whole or not at all: what is at `path` is served as it is.
            write_private(&dir, &file.name(), &bytes).map_err(|e| e.to_string())?;
        }
        Ok(path.to_string_lossy().into_owned())
    }

    fn photo(&self, chat: &str, message: i64) -> Answer<Photo> {
        self.find(chat, message)?
            .photo
            .ok_or_else(|| "FILE_NOT_FOUND".into())
    }

    async fn renew_photo(&self, chat: &str, message: i64) -> Option<Photo> {
        let old = self.find(chat, message).ok()?;
        let conversation = self.conversation(chat).ok()?;
        let page = self
            .im()
            .history(&conversation, old.index.saturating_add(1), PAGE)
            .await
            .ok()?;
        self.take(page.messages, From::History);
        self.photo(chat, message)
            .ok()
            .filter(|photo| Some(photo) != old.photo.as_ref())
    }
}
