//! A chat's whole history on this device.
//!
//! "Go to the first message" pages a chat's history back to its start with
//! `getChatHistory`, which keeps every page in TDLib's message database
//! (`use_message_database` is on, see `send_parameters`), and returns the
//! first message's id. The page then jumps there and pages forward from that
//! database as it scrolls; it never holds the whole history.
//!
//! The background download (a setting) does the same for every chat of an
//! account, main list and Archive, one chat at a time and slowly, and later
//! looks again for what arrived since. A chat's own load pauses it.
//!
//! Nothing here marks anything read: `getChatHistory`, `getChat`,
//! `getChats`, `loadChats` and `searchChatMessages` do not, and `openChat`
//! and `viewMessages` are never called.
//!
//! What is downloaded is kept per chat under the account's `backfill/`
//! directory (`Walk`): the newest and oldest message reached, and whether the
//! oldest is the chat's first. A later walk resumes from there, also after a
//! restart.

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tdlib_rs::{enums, functions, types};

use super::{
    chat_kind, chat_tdlib_id, chat_title, public_error, rt, Client, LiveEvent, Phase, Shared,
    SERVER_ID_STEP,
};
use crate::rt::blocking;

/// Messages per request: getChatHistory's maximum. A page Telegram serves
/// is one `messages.getHistory` whatever its size, so the largest page is
/// the fewest requests.
const PAGE: i32 = 100;
/// A page answered faster than this came from TDLib's database, not from
/// Telegram: no pause after it.
const LOCAL: Duration = Duration::from_millis(60);
/// The pause after a page Telegram served, for "Go to the first message"
/// (someone is waiting) and for the background download.
const FOREGROUND_PACE: Duration = Duration::from_millis(250);
const BACKGROUND_PACE: Duration = Duration::from_secs(2);
/// The longest the pause grows to after flood waits.
const MAX_PACE: Duration = Duration::from_secs(30);
/// Server pages without a flood wait before the pause halves again.
const CALM_PAGES: u32 = 20;
/// Failures that may pass (a dropped connection, a Telegram hiccup) are
/// tried again this many times, waiting 2, 4, 8… seconds.
const RETRIES: u32 = 6;
/// Between two chats of the background download that used the network.
const BETWEEN_CHATS: Duration = Duration::from_secs(3);
/// Once a pass is through every chat, the next one starts after this.
const PASS_EVERY: Duration = Duration::from_secs(30 * 60);
/// While a chat's own load runs, the background download looks this often
/// whether it may go on.
const PAUSED_POLL: Duration = Duration::from_secs(1);
/// Where a walk got to is written at most this often while it runs.
const SAVE_EVERY: Duration = Duration::from_secs(2);
/// Sleeps wake this often to see whether they were stopped.
const STOP_POLL: Duration = Duration::from_millis(500);
/// Chats per list the background download takes, at most (TDLib's own
/// limit when it lists every chat).
const MAX_CHATS: i32 = 10_000;

/// What is downloaded of one chat: every message from `oldest` to `newest`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Walk {
    pub newest: i64,
    pub oldest: i64,
    /// `oldest` is the chat's first message.
    pub complete: bool,
    /// Messages counted on the way, for progress.
    pub count: u64,
}

/// Where a page leads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Next {
    /// Page on from this message.
    Page(i64),
    /// The walk reached the message it was to stop at.
    Until,
    /// Nothing is older: the start of the chat.
    Start,
}

/// Paging back through a chat's history: where the next page starts and
/// what the pages brought. Pure, so the paging rules are tested alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Walker {
    /// The next page starts here (0: at the newest message).
    pub from: i64,
    /// Stop on reaching this message or an older one (0: the start).
    until: i64,
    /// Messages the pages brought (not counting `until` and older).
    pub loaded: u64,
    /// The newest message Telegram has (a server id) among those seen.
    pub newest: i64,
    /// The oldest message seen; `i64::MAX` before any.
    pub oldest: i64,
}

impl Walker {
    pub fn new(from: i64, until: i64) -> Self {
        Self {
            from,
            until,
            loaded: 0,
            newest: 0,
            // Paging from a message: it is known, only older ones count.
            oldest: if from == 0 { i64::MAX } else { from },
        }
    }

    /// Takes one page's message ids. TDLib may answer with fewer than asked
    /// (what it had at hand), with the message the page started from, or
    /// with messages already seen: only older ones count, and a page with
    /// none means the start of the chat.
    pub fn page(&mut self, ids: &[i64]) -> Next {
        let floor = self.oldest;
        let older = ids
            .iter()
            .copied()
            .filter(|&id| id > 0 && id < floor)
            .collect::<Vec<_>>();
        let Some(&oldest) = older.iter().min() else {
            return Next::Start;
        };
        let counted = older.iter().filter(|&&id| id > self.until).count();
        self.loaded += u64::try_from(counted).unwrap_or(0);
        if let Some(&newest) = older.iter().filter(|&&id| id % SERVER_ID_STEP == 0).max() {
            self.newest = self.newest.max(newest);
        }
        self.oldest = oldest;
        if self.until != 0 && oldest <= self.until {
            return Next::Until;
        }
        self.from = page_from(oldest);
        Next::Page(self.from)
    }

    /// The oldest message seen, if any.
    pub fn first(&self) -> Option<i64> {
        (self.oldest != i64::MAX && self.oldest > 0).then_some(self.oldest)
    }
}

/// Where the page after one ending at `oldest` starts. A message still being
/// sent has a temporary id (not a multiple of 2^20), from which history
/// returns nothing; the page starts at the last real id below it.
fn page_from(oldest: i64) -> i64 {
    oldest - oldest.rem_euclid(SERVER_ID_STEP)
}

/// How long Telegram asked to wait: TDLib's "Too Many Requests: retry after
/// N" (429, once its own waiting gave up) or a raw `FLOOD_WAIT_N`.
pub(crate) fn retry_after(error: &types::Error) -> Option<Duration> {
    let message = error.message.as_str();
    let seconds = message
        .strip_prefix("FLOOD_WAIT_")
        .or_else(|| message.rsplit_once("retry after ").map(|(_, rest)| rest))
        .and_then(|rest| rest.trim().parse::<u64>().ok());
    match seconds {
        Some(seconds) => Some(Duration::from_secs(seconds.clamp(1, 24 * 60 * 60))),
        // A 429 without a number: wait a while anyway.
        None => (error.code == 429).then(|| Duration::from_secs(10)),
    }
}

/// What to do about a failed page.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Trouble {
    /// Wait this long, then ask again.
    Flood(Duration),
    /// May pass: try again a few times.
    Passing,
    /// Will not pass (no access, no such chat): stop.
    Lasting,
}

fn trouble(error: &types::Error) -> Trouble {
    if let Some(wait) = retry_after(error) {
        return Trouble::Flood(wait);
    }
    match error.code {
        400 | 401 | 403 | 404 | 406 => Trouble::Lasting,
        _ => Trouble::Passing,
    }
}

/// The pauses between pages: none after one TDLib had locally, `pace` after
/// one Telegram served. A flood wait doubles `pace` (up to `MAX_PACE`), and
/// calm pages bring it back down.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Pacer {
    base: Duration,
    pace: Duration,
    calm: u32,
    failures: u32,
}

impl Pacer {
    pub fn new(base: Duration) -> Self {
        Self {
            base,
            pace: base,
            calm: 0,
            failures: 0,
        }
    }

    /// The pause after a page that took `elapsed` to come.
    pub fn after_page(&mut self, elapsed: Duration) -> Duration {
        self.failures = 0;
        if elapsed < LOCAL {
            return Duration::ZERO;
        }
        self.calm += 1;
        if self.calm >= CALM_PAGES && self.pace > self.base {
            self.pace = (self.pace / 2).max(self.base);
            self.calm = 0;
        }
        self.pace
    }

    /// Telegram asked to wait `retry`: how long to wait (a second more), and
    /// slower from now on.
    pub fn flooded(&mut self, retry: Duration) -> Duration {
        self.calm = 0;
        self.pace = (self.pace * 2).clamp(self.base, MAX_PACE.max(self.base));
        retry + Duration::from_secs(1)
    }

    /// A failure that may pass: how long to wait before asking again, or
    /// `None` once it has failed too often.
    pub fn failed(&mut self) -> Option<Duration> {
        self.failures += 1;
        (self.failures <= RETRIES).then(|| Duration::from_secs(1 << self.failures.min(6)))
    }
}

/// Why a walk ended early.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Halt {
    /// Cancelled, switched off, or paused for a chat's own load.
    Stopped,
    /// Telegram refused (an error code).
    Failed(String),
}

type Check = Box<dyn Fn() -> bool + Send + Sync>;
type Report = Box<dyn Fn(Progress) + Send + Sync>;

/// What a walk reports as it goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Progress {
    /// Messages of the chat downloaded so far.
    Loaded(u64),
    /// Waiting this long, as Telegram asked.
    Waiting(Duration),
}

/// One walker of chats: its pace, what stops it and where it reports.
struct Job {
    client_id: i32,
    pacer: Pacer,
    /// The pause owed before the next request.
    owed: Duration,
    /// A page came from Telegram since this was last cleared.
    network: bool,
    stop: Check,
    report: Report,
}

impl Job {
    fn new(client_id: i32, pace: Duration, stop: Check, report: Report) -> Self {
        Self {
            client_id,
            pacer: Pacer::new(pace),
            owed: Duration::ZERO,
            network: false,
            stop,
            report,
        }
    }

    /// Sleeps, waking now and then to see whether the job was stopped.
    async fn sleep(&self, duration: Duration) -> Result<(), Halt> {
        let until = Instant::now() + duration;
        loop {
            if (self.stop)() {
                return Err(Halt::Stopped);
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(());
            }
            rt::sleep(left.min(STOP_POLL)).await;
        }
    }

    /// One page of history from `from` back (message ids), paced, waiting
    /// out flood waits and trying again after failures that may pass.
    async fn fetch(&mut self, chat_id: i64, from: i64) -> Result<Vec<i64>, Halt> {
        let owed = std::mem::take(&mut self.owed);
        self.sleep(owed).await?;
        loop {
            if (self.stop)() {
                return Err(Halt::Stopped);
            }
            let started = Instant::now();
            let response =
                functions::get_chat_history(chat_id, from, 0, PAGE, false, self.client_id).await;
            match response {
                Ok(enums::Messages::Messages(page)) => {
                    self.owed = self.pacer.after_page(started.elapsed());
                    self.network |= !self.owed.is_zero();
                    return Ok(page.messages.iter().flatten().map(|m| m.id).collect());
                }
                Err(error) => match trouble(&error) {
                    Trouble::Flood(retry) => {
                        let wait = self.pacer.flooded(retry);
                        crate::diag!("history: Telegram asked to wait {} s", retry.as_secs());
                        (self.report)(Progress::Waiting(wait));
                        self.sleep(wait).await?;
                        (self.report)(Progress::Waiting(Duration::ZERO));
                    }
                    Trouble::Passing => match self.pacer.failed() {
                        Some(wait) => self.sleep(wait).await?,
                        None => return Err(Halt::Failed(public_error(error))),
                    },
                    Trouble::Lasting => return Err(Halt::Failed(public_error(error))),
                },
            }
        }
    }

    /// Pages back from where `walk` got to until the chat's first message,
    /// keeping `walk` (on disk too) as it goes. Returns the first message,
    /// or `None` for a chat with no messages.
    async fn walk_to_start(
        &mut self,
        account_dir: &Path,
        chat_id: i64,
        walk: &mut Walk,
    ) -> Result<Option<i64>, Halt> {
        if walk.complete && walk.oldest != 0 {
            return Ok(Some(walk.oldest));
        }
        let fresh = walk.oldest == 0;
        let mut walker = Walker::new(if fresh { 0 } else { walk.oldest }, 0);
        let base = walk.count;
        let mut saved = Instant::now();
        loop {
            let ids = match self.fetch(chat_id, walker.from).await {
                Ok(ids) => ids,
                Err(halt) => {
                    if walk.oldest != 0 {
                        save(account_dir, chat_id, walk).await;
                    }
                    return Err(halt);
                }
            };
            let next = walker.page(&ids);
            if let Some(oldest) = walker.first() {
                walk.oldest = oldest;
            }
            if fresh {
                walk.newest = walk.newest.max(walker.newest);
            }
            walk.count = base + walker.loaded;
            (self.report)(Progress::Loaded(walk.count));
            match next {
                Next::Page(_) => {
                    if saved.elapsed() >= SAVE_EVERY {
                        save(account_dir, chat_id, walk).await;
                        saved = Instant::now();
                    }
                }
                Next::Start | Next::Until => {
                    if walk.oldest == 0 {
                        // No messages yet: nothing to remember.
                        return Ok(None);
                    }
                    walk.complete = true;
                    save(account_dir, chat_id, walk).await;
                    return Ok(Some(walk.oldest));
                }
            }
        }
    }

    /// Pages from the newest message back to what `walk` already has: what
    /// arrived since it was downloaded, and any gap TDLib left (a long time
    /// offline). Nothing to do for a chat not walked yet.
    async fn top_up(
        &mut self,
        account_dir: &Path,
        chat_id: i64,
        walk: &mut Walk,
        last: i64,
    ) -> Result<(), Halt> {
        if walk.newest == 0 || last <= walk.newest {
            return Ok(());
        }
        let mut walker = Walker::new(0, walk.newest);
        loop {
            let ids = self.fetch(chat_id, walker.from).await?;
            match walker.page(&ids) {
                Next::Page(_) => (self.report)(Progress::Loaded(walk.count + walker.loaded)),
                Next::Until => {
                    walk.newest = walk.newest.max(walker.newest);
                    walk.count += walker.loaded;
                    save(account_dir, chat_id, walk).await;
                    return Ok(());
                }
                Next::Start => {
                    // What was downloaded is gone (the history was cleared):
                    // what is there now is the whole chat.
                    *walk = Walk {
                        newest: walker.newest,
                        oldest: walker.first().unwrap_or(0),
                        complete: walker.first().is_some(),
                        count: walker.loaded,
                    };
                    save(account_dir, chat_id, walk).await;
                    return Ok(());
                }
            }
        }
    }
}

/// Loads running and the background downloads, per TDLib client.
#[derive(Default)]
pub struct Registry {
    /// "Go to the first message" loads, by client and chat: cancel flags.
    loads: HashMap<(i32, i64), Arc<AtomicBool>>,
    /// Each client's background download, while it runs: its stop flag.
    background: HashMap<i32, Arc<AtomicBool>>,
    /// Each client's background download as last reported.
    status: HashMap<i32, LiveEvent>,
}

impl Registry {
    fn loading(&self, client_id: i32) -> bool {
        self.loads.keys().any(|(client, _)| *client == client_id)
    }
}

/// Stops all a client downloads here (its background download and its
/// first-message loads), as when its account logs out.
pub(crate) fn stop_client(shared: &Shared, client_id: i32) {
    let mut registry = registry(shared);
    if let Some(flag) = registry.background.remove(&client_id) {
        flag.store(true, Ordering::SeqCst);
    }
    registry.status.remove(&client_id);
    for ((client, _), flag) in &registry.loads {
        if *client == client_id {
            flag.store(true, Ordering::SeqCst);
        }
    }
}

fn registry(shared: &Shared) -> std::sync::MutexGuard<'_, Registry> {
    shared.backfill.lock().expect("backfill")
}

/// Takes a load out of the registry when it ends, however it ends, unless a
/// newer load of the same chat replaced it.
struct LoadGuard {
    shared: Arc<Shared>,
    key: (i32, i64),
    flag: Arc<AtomicBool>,
}

impl Drop for LoadGuard {
    fn drop(&mut self) {
        let mut registry = registry(&self.shared);
        if registry
            .loads
            .get(&self.key)
            .is_some_and(|flag| Arc::ptr_eq(flag, &self.flag))
        {
            registry.loads.remove(&self.key);
        }
    }
}

fn walk_path(account_dir: &Path, chat_id: i64) -> PathBuf {
    account_dir.join("backfill").join(format!("{chat_id}.json"))
}

// File access goes through `blocking`: in the browser the account directory
// is the Origin Private File System, touched only on a stack that can
// suspend.

/// The first message a chat still has when `first` was its first one: itself,
/// or the one that came after it once it was deleted. `None`: nothing found
/// there, the chat is to be walked again.
async fn first_left(client_id: i32, chat_id: i64, first: i64) -> Result<Option<i64>, String> {
    functions::get_chat(chat_id, client_id)
        .await
        .map_err(public_error)?;
    match functions::get_message(chat_id, first, client_id).await {
        Err(error) if error.code == 404 || error.message.contains("not found") => {}
        // There, or not to be told now: what is known stays.
        _ => return Ok(Some(first)),
    }
    let enums::Messages::Messages(page) =
        functions::get_chat_history(chat_id, first, 1 - PAGE, PAGE, false, client_id)
            .await
            .map_err(public_error)?;
    let ids = page.messages.iter().flatten().map(|message| message.id);
    Ok(next_first(ids, first))
}

/// The oldest of `ids` that is newer than `gone`.
fn next_first(ids: impl Iterator<Item = i64>, gone: i64) -> Option<i64> {
    ids.filter(|id| *id > gone).min()
}

/// What was downloaded of a chat, if anything.
async fn load(account_dir: &Path, chat_id: i64) -> Option<Walk> {
    let path = walk_path(account_dir, chat_id);
    let text = blocking(move || std::fs::read_to_string(path).ok()).await?;
    serde_json::from_str(&text).ok()
}

async fn save(account_dir: &Path, chat_id: i64, walk: &Walk) {
    let path = walk_path(account_dir, chat_id);
    let Ok(text) = serde_json::to_string(walk) else {
        return;
    };
    let account = account_dir.to_owned();
    blocking(move || {
        if let Some(parent) = path.parent() {
            let _ = crm_chat_network::whole::make_inside(&account, parent);
        }
        let _ = std::fs::write(path, text);
    })
    .await;
}

/// Whether a client is logged in and open.
fn ready(shared: &Shared, client_id: i32) -> bool {
    shared
        .slots
        .lock()
        .expect("slots")
        .get(&client_id)
        .is_some_and(|slot| matches!(*slot.phase.borrow(), Phase::Ready))
}

/// The newest message of a chat, as TDLib knows it.
async fn last_message(chat_id: i64, client_id: i32) -> Result<(i64, types::Chat), String> {
    let enums::Chat::Chat(chat) = functions::get_chat(chat_id, client_id)
        .await
        .map_err(public_error)?;
    Ok((chat.last_message.as_ref().map_or(0, |last| last.id), chat))
}

/// How many messages Telegram says a chat has (approximately): a search
/// with no words and no filter (`messages.search`, one message asked), whose
/// `total_count` is the chat's. 0 when it does not say (a secret chat).
async fn total_count(chat_id: i64, client_id: i32) -> u64 {
    match functions::search_chat_messages(
        chat_id,
        None,
        String::new(),
        None,
        0,
        0,
        1,
        None,
        client_id,
    )
    .await
    {
        Ok(enums::FoundChatMessages::FoundChatMessages(found)) => {
            u64::try_from(found.total_count).unwrap_or(0)
        }
        Err(_) => 0,
    }
}

/// Every chat of the account: the main list, then the Archive.
async fn all_chats(client_id: i32) -> Vec<i64> {
    let mut chats = Vec::new();
    let mut seen = HashSet::new();
    for list in [enums::ChatList::Main, enums::ChatList::Archive] {
        // getChats loads the list from Telegram until it has this many or
        // the whole list.
        if let Ok(enums::Chats::Chats(found)) =
            functions::get_chats(Some(list), MAX_CHATS, client_id).await
        {
            chats.extend(found.chat_ids.into_iter().filter(|id| seen.insert(*id)));
        }
    }
    chats
}

/// Reports the background download's state to the page, and keeps it for a
/// page that asks again (after a reload).
fn background_status(shared: &Shared, client_id: i32, event: LiveEvent) {
    registry(shared).status.insert(client_id, event.clone());
    crate::live::report(shared, client_id, event);
}

#[cfg(not(target_os = "emscripten"))]
pub(crate) fn spawn(
    client: &Client,
    task: impl Future<Output = ()> + Send + 'static,
) -> Result<(), String> {
    client
        ._runtime
        .as_ref()
        .ok_or_else(|| "Telegram is not running".to_owned())?
        .spawn(task);
    Ok(())
}

#[cfg(target_os = "emscripten")]
pub(crate) fn spawn(
    _client: &Client,
    task: impl Future<Output = ()> + 'static,
) -> Result<(), String> {
    rt::spawn_local(task);
    Ok(())
}

impl Client {
    /// Downloads a chat's history back to its first message and returns
    /// that message's id (`None` for a chat with no messages). The page sees
    /// how far it got as `HistoryProgress` live events, with about how many
    /// messages the chat has. A chat downloaded before answers at once.
    /// `cancel_first_message` stops it ("CANCELLED"); where it got to is
    /// kept, and the next load goes on from there.
    pub async fn first_message(&self, id: &str, chat_id: &str) -> Result<Option<String>, String> {
        // A forum topic or comment thread: its own first message.
        if let Some(thread) = crate::threads::Thread::of(chat_id) {
            return self.thread_first(id, chat_id, thread).await;
        }
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let account_dir = self.root.join(id);
        let mut walk = load(&account_dir, td_chat_id).await.unwrap_or_default();
        if walk.complete && walk.oldest != 0 {
            // It may have been deleted since, or the whole chat with it.
            if let Some(first) = first_left(client_id, td_chat_id, walk.oldest).await? {
                if first != walk.oldest {
                    walk.oldest = first;
                    save(&account_dir, td_chat_id, &walk).await;
                }
                return Ok(Some(first.to_string()));
            }
            walk = Walk::default();
        }
        let flag = Arc::new(AtomicBool::new(false));
        let key = (client_id, td_chat_id);
        // A second load of the chat replaces the first, which stops.
        if let Some(old) = registry(&self.shared).loads.insert(key, Arc::clone(&flag)) {
            old.store(true, Ordering::SeqCst);
        }
        let _guard = LoadGuard {
            shared: Arc::clone(&self.shared),
            key,
            flag: Arc::clone(&flag),
        };
        // getChatHistory needs the chat in TDLib's memory; getChat loads it.
        functions::get_chat(td_chat_id, client_id)
            .await
            .map_err(public_error)?;
        let total = total_count(td_chat_id, client_id).await;
        let shared = Arc::clone(&self.shared);
        let chat = chat_id.to_owned();
        let waiting = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let loaded = Arc::new(std::sync::atomic::AtomicU64::new(walk.count));
        let report: Report = Box::new(move |progress| {
            match progress {
                Progress::Loaded(count) => loaded.store(count, Ordering::SeqCst),
                Progress::Waiting(wait) => waiting.store(wait.as_secs(), Ordering::SeqCst),
            }
            crate::live::report(
                &shared,
                client_id,
                LiveEvent::HistoryProgress {
                    chat_id: chat.clone(),
                    loaded: loaded.load(Ordering::SeqCst),
                    total,
                    wait: waiting.load(Ordering::SeqCst),
                },
            );
        });
        report(Progress::Loaded(walk.count));
        let stop_flag = Arc::clone(&flag);
        let stop: Check = Box::new(move || stop_flag.load(Ordering::SeqCst));
        let mut job = Job::new(client_id, FOREGROUND_PACE, stop, report);
        match job.walk_to_start(&account_dir, td_chat_id, &mut walk).await {
            Ok(first) => Ok(first.map(|first| first.to_string())),
            Err(Halt::Stopped) => Err("CANCELLED".into()),
            Err(Halt::Failed(error)) => Err(error),
        }
    }

    /// Stops a chat's `first_message` load, if one runs.
    pub async fn cancel_first_message(&self, id: &str, chat_id: &str) -> Result<(), String> {
        let client_id = self.client_id(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        if let Some(flag) = registry(&self.shared).loads.get(&(client_id, td_chat_id)) {
            flag.store(true, Ordering::SeqCst);
        }
        Ok(())
    }

    /// Starts or stops downloading every chat's history in the background
    /// (the setting "Download all chats in the background"). On while it
    /// runs, it reports where it is again (a reloaded page asks so).
    pub async fn set_background_download(&self, id: &str, on: bool) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let mut registry = registry(&self.shared);
        if !on {
            if let Some(flag) = registry.background.remove(&client_id) {
                flag.store(true, Ordering::SeqCst);
            }
            registry.status.remove(&client_id);
            return Ok(());
        }
        if registry.background.contains_key(&client_id) {
            let status = registry.status.get(&client_id).cloned();
            drop(registry);
            if let Some(status) = status {
                crate::live::report(&self.shared, client_id, status);
            }
            return Ok(());
        }
        let flag = Arc::new(AtomicBool::new(false));
        registry.background.insert(client_id, Arc::clone(&flag));
        drop(registry);
        let task = background(
            Arc::clone(&self.shared),
            self.root.join(id),
            client_id,
            flag,
        );
        spawn(self, task)
    }
}

/// Downloads every chat of a client's account, one at a time, until `stop`;
/// pauses while one of its chats loads for "Go to the first message".
async fn background(
    shared: Arc<Shared>,
    account_dir: PathBuf,
    client_id: i32,
    stop: Arc<AtomicBool>,
) {
    let status =
        |done: usize, total: usize, current: &str, wait: u64, finished: bool| LiveEvent::Backfill {
            done: u32::try_from(done).unwrap_or(u32::MAX),
            total: u32::try_from(total).unwrap_or(u32::MAX),
            current: current.to_owned(),
            wait,
            finished,
        };
    // Stopped, or paused while a chat's own load runs.
    let check = {
        let shared = Arc::clone(&shared);
        let stop = Arc::clone(&stop);
        Box::new(move || stop.load(Ordering::SeqCst) || registry(&shared).loading(client_id))
    };
    // A flood wait shows in Settings; the chat counts come per chat.
    let report: Report = {
        let shared = Arc::clone(&shared);
        Box::new(move |progress| {
            if let Progress::Waiting(wait) = progress {
                let mut registry = registry(&shared);
                if let Some(LiveEvent::Backfill { wait: shown, .. }) =
                    registry.status.get_mut(&client_id)
                {
                    *shown = wait.as_secs();
                }
                let event = registry.status.get(&client_id).cloned();
                drop(registry);
                if let Some(event) = event {
                    crate::live::report(&shared, client_id, event);
                }
            }
        })
    };
    let mut job = Job::new(client_id, BACKGROUND_PACE, check, report);
    let stopped = || stop.load(Ordering::SeqCst) || !ready(&shared, client_id);
    let me = shared
        .me
        .lock()
        .expect("me")
        .get(&client_id)
        .copied()
        .unwrap_or(0);
    'passes: loop {
        let chats = all_chats(client_id).await;
        let total = chats.len();
        let mut done = 0;
        background_status(&shared, client_id, status(done, total, "", 0, false));
        for chat_id in chats {
            loop {
                if stopped() {
                    break 'passes;
                }
                if registry(&shared).loading(client_id) {
                    rt::sleep(PAUSED_POLL).await;
                    continue;
                }
                let Ok((last, chat)) = last_message(chat_id, client_id).await else {
                    break;
                };
                let title = chat_title(&chat, &chat_kind(&chat.r#type, me));
                background_status(&shared, client_id, status(done, total, &title, 0, false));
                let mut walk = load(&account_dir, chat_id).await.unwrap_or_default();
                let result = match job.top_up(&account_dir, chat_id, &mut walk, last).await {
                    Ok(()) => job.walk_to_start(&account_dir, chat_id, &mut walk).await,
                    Err(halt) => Err(halt),
                };
                match result {
                    Ok(_) => {
                        done += 1;
                        break;
                    }
                    // Paused (or switched off, seen above): this chat again.
                    Err(Halt::Stopped) => {}
                    // Telegram refused this chat: on to the next.
                    Err(Halt::Failed(_)) => break,
                }
            }
            if std::mem::take(&mut job.network)
                && job.sleep(BETWEEN_CHATS).await.is_err()
                && stopped()
            {
                break 'passes;
            }
        }
        background_status(&shared, client_id, status(done, total, "", 0, true));
        let next = Instant::now() + PASS_EVERY;
        while Instant::now() < next {
            if stopped() {
                break 'passes;
            }
            rt::sleep(STOP_POLL.max(PAUSED_POLL)).await;
        }
    }
    let mut registry = registry(&shared);
    if registry
        .background
        .get(&client_id)
        .is_some_and(|flag| Arc::ptr_eq(flag, &stop))
    {
        registry.background.remove(&client_id);
        registry.status.remove(&client_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_deleted_first_message_is_followed_by_the_next() {
        assert_eq!(next_first([30, 25, 20, 10].into_iter(), 10), Some(20));
        assert_eq!(next_first([30, 25, 20, 5].into_iter(), 10), Some(20));
        assert_eq!(next_first([10].into_iter(), 10), None);
        assert_eq!(next_first(std::iter::empty(), 10), None);
    }

    const STEP: i64 = SERVER_ID_STEP;

    fn ids(range: std::ops::RangeInclusive<i64>) -> Vec<i64> {
        range.rev().map(|n| n * STEP).collect()
    }

    #[test]
    fn a_walk_pages_back_to_the_first_message() {
        let mut walker = Walker::new(0, 0);
        // The newest page; TDLib may answer short.
        assert_eq!(walker.page(&ids(8..=10)), Next::Page(8 * STEP));
        assert_eq!(walker.newest, 10 * STEP);
        // The page may repeat the message it started from.
        assert_eq!(walker.page(&ids(4..=8)), Next::Page(4 * STEP));
        assert_eq!(walker.page(&ids(1..=3)), Next::Page(STEP));
        assert_eq!(walker.page(&[]), Next::Start);
        assert_eq!(walker.loaded, 10);
        assert_eq!(walker.first(), Some(STEP));
    }

    #[test]
    fn a_page_of_only_known_messages_is_the_start() {
        let mut walker = Walker::new(5 * STEP, 0);
        assert_eq!(walker.page(&[5 * STEP]), Next::Start);
        assert_eq!(walker.loaded, 0);
        assert_eq!(walker.first(), Some(5 * STEP));
    }

    #[test]
    fn an_empty_chat_has_no_first_message() {
        let mut walker = Walker::new(0, 0);
        assert_eq!(walker.page(&[]), Next::Start);
        assert_eq!(walker.first(), None);
    }

    #[test]
    fn a_top_up_stops_at_what_was_downloaded() {
        let mut walker = Walker::new(0, 10 * STEP);
        assert_eq!(walker.page(&ids(12..=20)), Next::Page(12 * STEP));
        assert_eq!(walker.page(&ids(8..=11)), Next::Until);
        // Only the messages newer than the downloaded ones count.
        assert_eq!(walker.loaded, 10);
        assert_eq!(walker.newest, 20 * STEP);
    }

    #[test]
    fn a_message_being_sent_pages_on_from_the_real_id_below_it() {
        let mut walker = Walker::new(0, 0);
        let sending = 10 * STEP + 1;
        assert_eq!(walker.page(&[sending]), Next::Page(10 * STEP));
        // Its temporary id is not Telegram's newest.
        assert_eq!(walker.newest, 0);
    }

    #[test]
    fn flood_waits_are_read_from_tdlib_and_telegram() {
        let error = |code: i32, message: &str| types::Error {
            code,
            message: message.into(),
        };
        assert_eq!(
            retry_after(&error(429, "Too Many Requests: retry after 15")),
            Some(Duration::from_secs(15))
        );
        assert_eq!(
            retry_after(&error(420, "FLOOD_WAIT_7")),
            Some(Duration::from_secs(7))
        );
        assert_eq!(
            retry_after(&error(429, "Too Many Requests")),
            Some(Duration::from_secs(10))
        );
        assert_eq!(retry_after(&error(400, "CHANNEL_PRIVATE")), None);
        assert_eq!(trouble(&error(400, "CHANNEL_PRIVATE")), Trouble::Lasting);
        assert_eq!(trouble(&error(500, "Request aborted")), Trouble::Passing);
    }

    #[test]
    fn the_pace_slows_after_a_flood_wait_and_recovers() {
        let base = Duration::from_secs(2);
        let mut pacer = Pacer::new(base);
        // A page from TDLib's database: no pause.
        assert_eq!(pacer.after_page(Duration::from_millis(5)), Duration::ZERO);
        assert_eq!(pacer.after_page(Duration::from_millis(300)), base);
        // Wait what Telegram asked and a second, then go half as fast.
        assert_eq!(
            pacer.flooded(Duration::from_secs(20)),
            Duration::from_secs(21)
        );
        assert_eq!(pacer.after_page(Duration::from_millis(300)), 2 * base);
        for _ in 0..8 {
            pacer.flooded(Duration::from_secs(1));
        }
        assert_eq!(pacer.after_page(Duration::from_millis(300)), MAX_PACE);
        for _ in 0..CALM_PAGES {
            pacer.after_page(Duration::from_millis(300));
        }
        assert_eq!(pacer.after_page(Duration::from_millis(300)), MAX_PACE / 2);
    }

    #[test]
    fn passing_failures_wait_longer_each_time_then_give_up() {
        let mut pacer = Pacer::new(FOREGROUND_PACE);
        let waits = std::iter::from_fn(|| pacer.failed())
            .map(|wait| wait.as_secs())
            .collect::<Vec<_>>();
        assert_eq!(waits, [2, 4, 8, 16, 32, 64]);
        // A page that comes resets the count.
        pacer.after_page(Duration::ZERO);
        assert_eq!(pacer.failed(), Some(Duration::from_secs(2)));
    }

    #[test]
    fn progress_events_serialize_for_the_page() {
        let progress = LiveEvent::HistoryProgress {
            chat_id: "a:7".into(),
            loaded: 300,
            total: 1200,
            wait: 0,
        };
        assert_eq!(
            serde_json::to_value(&progress).unwrap(),
            serde_json::json!({"_tag": "HistoryProgress", "chatId": "a:7",
                "loaded": 300, "total": 1200, "wait": 0})
        );
        let background = LiveEvent::Backfill {
            done: 12,
            total: 340,
            current: "Ann".into(),
            wait: 0,
            finished: false,
        };
        assert_eq!(
            serde_json::to_value(&background).unwrap(),
            serde_json::json!({"_tag": "Backfill", "done": 12, "total": 340,
                "current": "Ann", "wait": 0, "finished": false})
        );
    }

    #[test]
    fn a_walk_is_kept_per_chat_and_read_back() {
        let dir = std::env::temp_dir().join(format!("crm-chat-backfill-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the account's folder");
        let walk = Walk {
            newest: 9 * STEP,
            oldest: STEP,
            complete: true,
            count: 9,
        };
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("runtime");
        runtime.block_on(async {
            assert_eq!(load(&dir, -100).await, None);
            save(&dir, -100, &walk).await;
            assert_eq!(load(&dir, -100).await, Some(walk));
        });
        let _ = std::fs::remove_dir_all(&dir);
    }
}
