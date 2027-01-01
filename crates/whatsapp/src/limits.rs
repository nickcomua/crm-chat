//! What WhatsApp allows this account for the moment, and how long it lasts:
//!
//! - A **time lock**: WhatsApp keeps the account from starting new chats (or
//!   linked devices from sending at all) until a time it names. It tells
//!   the account's devices (`ReachoutTimelockUpdate`), and answers a message
//!   to a stranger with error 463 meanwhile. Until that time nothing it
//!   covers is sent from here: trying on is what makes such a lock longer.
//! - A **ban for a while** (`TemporaryBan`), which has an end too.
//! - The **phone**: WhatsApp drops linked devices once the phone has been
//!   away for 14 days. It does not tell them how long it has been, so this
//!   goes by the signs of the phone that come by themselves (its messages
//!   and receipts); nothing is asked for it. A phone that is online but
//!   unused gives none, so the warning says what is known and no more.
//!
//! The rules take the time as an argument; [`Limits`] keeps their state, and
//! the account's store keeps it over a restart.

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use whatsapp_rust::prelude::{Client, Event};
use whatsapp_rust::types::message::MessageSource;
use whatsapp_rust::ReachoutTimelock;

use crate::model::{ChatKind, Update};
use crate::session::{store_error, Inner};
use crate::store::Db;
use crate::{view, Error};

/// The store's keys.
const TIME_LOCK: &str = "time_lock";
const PHONE_SEEN: &str = "phone_seen";

const DAY: i64 = 24 * 60 * 60;
/// Warned from here on: two days are left to open the phone.
const PHONE_AWAY: i64 = 12 * DAY;
/// Still linked past WhatsApp's 14 days: the phone was online meanwhile,
/// without a sign of it here.
const PHONE_WAS_THERE: i64 = 15 * DAY;
/// How long after connecting the missed messages may take, which may hold a
/// sign of the phone.
const CATCHING_UP: i64 = 2 * 60;
/// How exactly the phone's last sign is kept.
const SEEN_STEP: i64 = 60 * 60;
/// How often the clock is looked at.
const LOOK: Duration = Duration::from_secs(60);
/// The nack of a message to a stranger during a time lock.
pub(crate) const STRANGER_REFUSED: &str = "463";
/// How long a refused message waits to learn of the lock behind it.
const ASK_WAIT: Duration = Duration::from_secs(10);

/// What a lock keeps the account from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scope {
    /// Writing to people who have not written to it.
    NewChats,
    /// Sending from linked devices, this one among them.
    Everything,
    /// Connecting at all.
    Ban,
}

/// A restriction and its end (Unix seconds).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TimeLock {
    pub scope: Scope,
    pub ends: i64,
}

impl TimeLock {
    /// The lock WhatsApp describes; `None` when none stands, or when it names
    /// no end (then its own refusals are all there is).
    fn told(state: &ReachoutTimelock, now: i64) -> Option<Self> {
        if state.is_active != Some(true) {
            return None;
        }
        let ends = state.time_enforcement_ends.as_deref()?.parse().ok()?;
        let scope = match state.enforcement_type.as_deref() {
            Some("RESTRICT_ALL_COMPANIONS") => Scope::Everything,
            _ => Scope::NewChats,
        };
        Some(Self { scope, ends }).filter(|lock| lock.stands(now))
    }

    fn stands(&self, now: i64) -> bool {
        now < self.ends
    }

    /// Whether it covers a message; `known`: the chat is one already going.
    fn covers(&self, known: bool) -> bool {
        self.scope != Scope::NewChats || !known
    }

    /// `end`: its end, as the person reads a time.
    fn sentence(&self, end: &str) -> String {
        match self.scope {
            Scope::NewChats => format!(
                "WhatsApp restricted this account until {end}: it can’t start new chats. \
                 Chats you already have still work."
            ),
            Scope::Everything => format!(
                "WhatsApp restricted this account until {end}: linked devices can’t send. \
                 Use your phone until then."
            ),
            Scope::Ban => format!("WhatsApp banned this account until {end}."),
        }
    }

    fn write(&self) -> String {
        let scope = match self.scope {
            Scope::NewChats => "new-chats",
            Scope::Everything => "everything",
            Scope::Ban => "ban",
        };
        format!("{scope} {}", self.ends)
    }

    fn read(kept: &str) -> Option<Self> {
        let (scope, ends) = kept.split_once(' ')?;
        Some(Self {
            scope: match scope {
                "new-chats" => Scope::NewChats,
                "everything" => Scope::Everything,
                "ban" => Scope::Ban,
                _ => return None,
            },
            ends: ends.parse().ok()?,
        })
    }
}

/// What the phone's last sign, `seen`, says at `now`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phone {
    Fine,
    Away {
        days: i64,
    },
    /// It must have been online since: counting starts over.
    WasThere,
}

fn phone(seen: i64, now: i64) -> Phone {
    match now - seen {
        away if away >= PHONE_WAS_THERE => Phone::WasThere,
        away if away >= PHONE_AWAY => Phone::Away { days: away / DAY },
        _ => Phone::Fine,
    }
}

fn phone_sentence(days: i64) -> String {
    format!(
        "No sign of the phone with this WhatsApp account for {days} days. Open WhatsApp on it: \
         after 14 days without it, WhatsApp logs linked devices out."
    )
}

/// A time as the person reads it, in their time zone.
fn clock(at: i64) -> String {
    chrono::DateTime::from_timestamp(at, 0)
        .map(|at| {
            at.with_timezone(&chrono::Local)
                .format("%-d %B, %H:%M")
                .to_string()
        })
        .unwrap_or_default()
}

/// One account's limits.
#[derive(Debug, Default)]
pub(crate) struct Limits {
    lock: Mutex<Option<TimeLock>>,
    /// The phone's last sign; 0 before the first.
    phone_seen: AtomicI64,
    /// When this connection came up; 0 while there is none.
    connected: AtomicI64,
    /// What the page was told last.
    told: Mutex<String>,
}

impl Limits {
    fn lock(&self) -> Option<TimeLock> {
        *self
            .lock
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    /// What the page shows now, '' for nothing.
    pub(crate) fn notice(&self) -> String {
        self.told
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }

    fn sentence(&self, now: i64) -> String {
        if let Some(lock) = self.lock().filter(|lock| lock.stands(now)) {
            return lock.sentence(&clock(lock.ends));
        }
        let connected = self.connected.load(Ordering::Relaxed);
        let seen = self.phone_seen.load(Ordering::Relaxed);
        if connected == 0 || now - connected < CATCHING_UP || seen == 0 {
            return String::new();
        }
        match phone(seen, now) {
            Phone::Away { days } => phone_sentence(days),
            Phone::Fine | Phone::WasThere => String::new(),
        }
    }
}

/// Whether a chat is one already going: a group or channel, a dialog the
/// other side wrote in, or one of the phone's whose messages are not here.
fn known(db: &Db<'_>, chat_id: &str) -> rusqlite::Result<bool> {
    Ok(match db.chat(chat_id)? {
        None => false,
        Some(chat) if chat.kind != ChatKind::Dialog => true,
        Some(chat) => chat.last_ts > 0 && db.answered(chat_id)?,
    })
}

impl Inner {
    /// Takes what the store kept: at the start, and once the account is
    /// known (another one's is gone by then).
    pub(crate) fn load_limits(&self) -> Result<(), Error> {
        let (lock, seen) = self
            .store
            .read(|db| Ok((db.meta(TIME_LOCK)?, db.meta(PHONE_SEEN)?)))
            .map_err(store_error)?;
        *self
            .limits
            .lock
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) =
            lock.as_deref().and_then(TimeLock::read);
        self.limits.phone_seen.store(
            seen.and_then(|seen| seen.parse().ok()).unwrap_or(0),
            Ordering::Relaxed,
        );
        Ok(())
    }

    fn set_time_lock(&self, lock: Option<TimeLock>) -> Result<(), Error> {
        *self
            .limits
            .lock
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = lock;
        let kept = lock.map(|lock| lock.write()).unwrap_or_default();
        self.store
            .write(|db| db.set_meta(TIME_LOCK, &kept))
            .map_err(store_error)
    }

    /// The phone gave a sign of itself at `at`.
    pub(crate) fn saw_phone(&self, at: i64) -> Result<(), Error> {
        let seen = self.limits.phone_seen.load(Ordering::Relaxed);
        if at < seen + SEEN_STEP {
            return Ok(());
        }
        self.limits.phone_seen.store(at, Ordering::Relaxed);
        self.store
            .write(|db| db.set_meta(PHONE_SEEN, &at.to_string()))
            .map_err(store_error)
    }

    /// Something of this account's came from `source`: the phone is its
    /// device 0.
    pub(crate) fn heard_from(&self, source: &MessageSource, at: i64) {
        if source.is_from_me && source.sender.device == 0 {
            if let Err(error) = self.saw_phone(at) {
                log::warn!("whatsapp: {error}");
            }
        }
    }

    /// Refuses what a time lock covers. `chat_id`: the chat written to;
    /// `None` for what makes a new one.
    pub(crate) fn may_send(&self, chat_id: Option<&str>) -> Result<(), Error> {
        self.may_send_at(chat_id, view::now())
    }

    /// Whether a message may go into a chat: a group may keep that for its
    /// admins, who still take reactions and votes from everyone.
    pub(crate) fn may_write(&self, chat_id: &str) -> Result<(), Error> {
        let room = self.store.read(|db| db.room(chat_id));
        let (quiet, place) = room.map_err(store_error)?;
        match crate::rooms::closed_in(chat_id, quiet, place) {
            Some(why) => Err(crate::rooms::refusal(why)),
            None => self.may_send(Some(chat_id)),
        }
    }

    fn may_send_at(&self, chat_id: Option<&str>, now: i64) -> Result<(), Error> {
        let Some(lock) = self.limits.lock().filter(|lock| lock.stands(now)) else {
            return Ok(());
        };
        let known = match chat_id {
            Some(chat_id) => self
                .store
                .read(|db| known(db, chat_id))
                .map_err(store_error)?,
            None => false,
        };
        if lock.covers(known) {
            return Err(Error::Restricted(lock.sentence(&clock(lock.ends))));
        }
        Ok(())
    }

    /// Looks at the clock: a lock that ended lets what waited go out, and
    /// the page hears what changed.
    pub(crate) fn look_at_limits(self: &Arc<Self>, now: i64) -> Result<(), Error> {
        if self.limits.lock().is_some_and(|lock| !lock.stands(now)) {
            self.set_time_lock(None)?;
            crate::outbox::flush_later(self);
        }
        let seen = self.limits.phone_seen.load(Ordering::Relaxed);
        if self.limits.connected.load(Ordering::Relaxed) != 0
            && (seen == 0 || phone(seen, now) == Phone::WasThere)
        {
            // Never seen: a session of before this was kept.
            self.saw_phone(now)?;
        }
        let sentence = self.limits.sentence(now);
        {
            let mut told = self
                .limits
                .told
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            if *told == sentence {
                return Ok(());
            }
            told.clone_from(&sentence);
        }
        self.emit(Update::Notice { text: sentence });
        Ok(())
    }

    /// The connection is up: a ban is over, whatever it said.
    pub(crate) fn limits_connected(self: &Arc<Self>, now: i64) -> Result<(), Error> {
        self.limits.connected.store(now, Ordering::Relaxed);
        if self
            .limits
            .lock()
            .is_some_and(|lock| lock.scope == Scope::Ban)
        {
            self.set_time_lock(None)?;
        }
        self.look_at_limits(now)
    }

    /// The connection ended.
    pub(crate) fn limits_disconnected(self: &Arc<Self>, event: &Event) -> Result<(), Error> {
        self.limits.connected.store(0, Ordering::Relaxed);
        let now = view::now();
        if let Event::TemporaryBan(ban) = event {
            let lasts = i64::try_from(ban.expire.as_secs()).unwrap_or(i64::MAX);
            self.set_time_lock(Some(TimeLock {
                scope: Scope::Ban,
                ends: now.saturating_add(lasts),
            }))?;
        }
        self.look_at_limits(now)
    }

    /// WhatsApp said how the account's time lock stands.
    pub(crate) fn on_time_lock(
        self: &Arc<Self>,
        state: &ReachoutTimelock,
        now: i64,
    ) -> Result<(), Error> {
        let lock = TimeLock::told(state, now);
        let lifted = lock.is_none() && self.limits.lock().is_some();
        self.set_time_lock(lock)?;
        if lifted {
            crate::outbox::flush_later(self);
        }
        self.look_at_limits(now)
    }

    /// A message to a stranger was refused ([`STRANGER_REFUSED`]): asks once
    /// whether a time lock is behind it, since its notice may have gone to a
    /// connection that was down. The lock's sentence when one stands.
    pub(crate) async fn ask_time_lock(self: &Arc<Self>, client: &Client) -> Option<Error> {
        let asked = tokio::time::timeout(ASK_WAIT, client.mex().fetch_reachout_timelock()).await;
        let applied = match asked {
            Ok(Ok(state)) => self.on_time_lock(&state, view::now()),
            Ok(Err(error)) => Err(Error::WhatsApp(error.to_string())),
            Err(_) => Err(Error::WhatsApp("no answer about a time lock".into())),
        };
        if let Err(error) = applied {
            log::warn!("whatsapp: {error}");
        }
        self.may_send(None).err()
    }
}

/// Keeps an eye on the clock while the account is open.
pub(crate) async fn watch(inner: Weak<Inner>) {
    loop {
        {
            let Some(inner) = inner.upgrade() else { return };
            if let Err(error) = inner.look_at_limits(view::now()) {
                log::warn!("whatsapp: {error}");
            }
            if let Err(error) = inner.expire(view::now()) {
                log::warn!("whatsapp: {error}");
            }
        }
        tokio::time::sleep(LOOK).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Receipt;
    use crate::store::MessageRow;
    use crate::Options;
    use tokio::sync::mpsc;

    const NOW: i64 = 1_800_000_000;
    const SAM: &str = "15552223333@s.whatsapp.net";
    const STRANGER: &str = "15554445555@s.whatsapp.net";

    fn state(active: bool, kind: &str, ends: Option<i64>) -> ReachoutTimelock {
        let mut state = ReachoutTimelock::default();
        state.is_active = Some(active);
        state.enforcement_type = Some(kind.into());
        state.time_enforcement_ends = ends.map(|at| at.to_string());
        state
    }

    struct Dir(std::path::PathBuf);

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn dir(name: &str) -> Dir {
        Dir(std::env::temp_dir().join(format!(
            "crm-chat-whatsapp-limits-{}-{name}",
            std::process::id()
        )))
    }

    fn open(dir: &Dir) -> (Arc<Inner>, mpsc::UnboundedReceiver<Update>) {
        let (updates, receiver) = mpsc::unbounded_channel();
        let inner = Inner::new(dir.0.clone(), Options::default(), updates).expect("opens");
        (Arc::new(inner), receiver)
    }

    fn row(chat: &str, id: &str, from_me: bool) -> MessageRow {
        MessageRow {
            chat: chat.into(),
            id: id.into(),
            sender: String::new(),
            from_me,
            ts: 10,
            receipt: Receipt::None,
            edited_text: None,
            deleted: false,
            server_id: None,
            body: vec![1],
        }
    }

    /// Sam wrote; the stranger was only written to; the old chat's messages
    /// are not here.
    fn chats(inner: &Inner) {
        inner
            .store
            .write(|db| {
                for (chat, kind, last_ts) in [
                    (SAM, ChatKind::Dialog, 10),
                    (STRANGER, ChatKind::Dialog, 10),
                    ("old@s.whatsapp.net", ChatKind::Dialog, 10),
                    ("new@s.whatsapp.net", ChatKind::Dialog, 0),
                    ("1@g.us", ChatKind::Group, 0),
                ] {
                    let (mut chat, _) = db.ensure_chat(chat, kind)?;
                    chat.last_ts = last_ts;
                    db.put_chat(&chat)?;
                }
                db.insert_message(&row(SAM, "a", false))?;
                db.insert_message(&row(SAM, "b", true))?;
                db.insert_message(&row(STRANGER, "c", true))
            })
            .expect("chats");
    }

    fn notices(receiver: &mut mpsc::UnboundedReceiver<Update>) -> Vec<String> {
        let mut notices = Vec::new();
        while let Ok(update) = receiver.try_recv() {
            if let Update::Notice { text } = update {
                notices.push(text);
            }
        }
        notices
    }

    #[test]
    fn a_lock_is_read_as_whatsapp_tells_it() {
        let lock = |state| TimeLock::told(&state, NOW);
        let ends = NOW + 60;
        assert_eq!(
            lock(state(true, "DEFAULT", Some(ends))),
            Some(TimeLock {
                scope: Scope::NewChats,
                ends
            })
        );
        assert_eq!(
            lock(state(true, "RESTRICT_ALL_COMPANIONS", Some(ends))).map(|lock| lock.scope),
            Some(Scope::Everything)
        );
        assert_eq!(lock(state(false, "DEFAULT", Some(ends))), None);
        assert_eq!(lock(state(true, "DEFAULT", Some(NOW))), None, "over");
        assert_eq!(lock(state(true, "DEFAULT", None)), None, "no end named");
        for scope in [Scope::NewChats, Scope::Everything, Scope::Ban] {
            let lock = TimeLock { scope, ends };
            assert_eq!(TimeLock::read(&lock.write()), Some(lock));
        }
        assert_eq!(TimeLock::read(""), None);
    }

    #[tokio::test]
    async fn nothing_a_lock_covers_is_sent_before_its_end() {
        let dir = dir("covers");
        let ends = NOW + 3600;
        {
            let (inner, mut receiver) = open(&dir);
            chats(&inner);
            assert!(inner.may_send_at(Some(STRANGER), NOW).is_ok());
            inner
                .on_time_lock(&state(true, "DEFAULT", Some(ends)), NOW)
                .expect("applies");
            let told = notices(&mut receiver);
            assert_eq!(told.len(), 1);
            assert!(told[0].contains(&clock(ends)), "{told:?}");
        }
        // It outlives a restart.
        let (inner, mut receiver) = open(&dir);
        inner.load_limits().expect("loads");
        for chat in [SAM, "old@s.whatsapp.net", "1@g.us"] {
            assert!(inner.may_send_at(Some(chat), NOW).is_ok(), "{chat}");
        }
        for chat in [Some(STRANGER), Some("new@s.whatsapp.net"), Some("x"), None] {
            assert!(
                matches!(
                    inner.may_send_at(chat, ends - 1),
                    Err(Error::Restricted(why)) if why.contains(&clock(ends))
                ),
                "{chat:?}"
            );
        }
        inner.look_at_limits(NOW).expect("looks");
        assert_eq!(notices(&mut receiver).len(), 1);
        assert!(inner.may_send_at(Some(STRANGER), ends).is_ok());
        inner.look_at_limits(ends).expect("looks");
        assert_eq!(notices(&mut receiver), [""], "the line goes at the end");

        inner
            .on_time_lock(&state(true, "RESTRICT_ALL_COMPANIONS", Some(ends)), NOW)
            .expect("applies");
        assert!(inner.may_send_at(Some(SAM), NOW).is_err());
        // Lifted early.
        inner
            .on_time_lock(&state(false, "DEFAULT", None), NOW)
            .expect("applies");
        assert!(inner.may_send_at(None, NOW).is_ok());
    }

    #[tokio::test]
    async fn a_ban_names_its_end_and_is_over_once_connected() {
        let dir = dir("ban");
        let (inner, mut receiver) = open(&dir);
        inner
            .set_time_lock(Some(TimeLock {
                scope: Scope::Ban,
                ends: NOW + 60,
            }))
            .expect("keeps");
        inner.look_at_limits(NOW).expect("looks");
        assert!(notices(&mut receiver)[0].contains(&clock(NOW + 60)));
        assert!(inner.may_send_at(Some("1@g.us"), NOW).is_err());
        inner.limits_connected(NOW).expect("connects");
        assert_eq!(notices(&mut receiver), [""]);
    }

    #[tokio::test]
    async fn a_phone_without_a_sign_for_twelve_days_is_warned_of() {
        let dir = dir("phone");
        let (inner, mut receiver) = open(&dir);
        // A session of before this was kept counts from its first look.
        inner.limits_connected(NOW).expect("connects");
        let day = |n: i64| NOW + n * DAY;
        inner.look_at_limits(day(12) - 1).expect("looks");
        assert!(notices(&mut receiver).is_empty());
        inner.look_at_limits(day(12)).expect("looks");
        let told = notices(&mut receiver);
        assert!(told[0].contains("12 days"), "{told:?}");
        inner.look_at_limits(day(12) + 60).expect("looks");
        assert!(notices(&mut receiver).is_empty(), "said once");
        // A sign of it ends the warning.
        inner.saw_phone(day(12) + 120).expect("sees");
        inner.look_at_limits(day(12) + 180).expect("looks");
        assert_eq!(notices(&mut receiver), [""]);
        // Linked for longer than WhatsApp allows without the phone.
        inner.look_at_limits(day(28)).expect("looks");
        assert!(notices(&mut receiver).is_empty());
        assert_eq!(inner.limits.phone_seen.load(Ordering::Relaxed), day(28));
        // Just connected: what was missed may still hold a sign.
        inner.limits_connected(day(41)).expect("connects");
        assert!(notices(&mut receiver).is_empty());
        inner.look_at_limits(day(41) + CATCHING_UP).expect("looks");
        assert!(notices(&mut receiver)[0].contains("13 days"));
    }

    #[tokio::test]
    async fn only_the_accounts_own_phone_is_a_sign_of_it() {
        let dir = dir("signs");
        let (inner, _receiver) = open(&dir);
        let from = |from_me: bool, device: u16| MessageSource {
            is_from_me: from_me,
            sender: whatsapp_rust::prelude::Jid::lid_device("777", device),
            ..MessageSource::default()
        };
        let seen = || inner.limits.phone_seen.load(Ordering::Relaxed);
        inner.heard_from(&from(false, 0), NOW);
        inner.heard_from(&from(true, 3), NOW);
        assert_eq!(seen(), 0);
        inner.heard_from(&from(true, 0), NOW);
        assert_eq!(seen(), NOW);
        inner.heard_from(&from(true, 0), NOW - DAY);
        assert_eq!(seen(), NOW, "an old one moves nothing back");
    }
}
