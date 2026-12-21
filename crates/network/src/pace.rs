//! How often an account may start over with its network, and when it has to
//! hold still: the part of a network's manners that has to survive a
//! restart of the app.
//!
//! **Full reload.** For the networks this app speaks to as a web page
//! (Instagram, Messenger), starting over means loading that page: an
//! authenticated document with fresh tokens, and the first sync behind it.
//! A socket that dropped does not need one. An account in good health loads
//! its page about once a day, so [`RELOAD_EVERY`] is an hour: long enough
//! that no failure of ours loads it more than 24 times a day, short enough
//! that a broken account is back within the hour. (The public configuration
//! template of the Meta bridges has the same hour.) A page the server did
//! not hand out may be asked for sooner, ever more rarely.
//!
//! **Required action.** When the network wants the person to do something
//! on its own site first (a checkpoint, a consent page, a verification),
//! the account sends nothing until it has looked again: after
//! [`LOOK_FIRST`], doubled each time up to [`LOOK_LAST`], or at once when
//! the person says it is done. This app never answers such a page.
//!
//! What a person does themselves (a login, "try again") waits for nothing.
//!
//! [`Pace`] is only the arithmetic, on Unix seconds; [`Pacer`] keeps it in
//! a file of the account's directory.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};

/// The least time between two full reloads the app makes by itself.
pub const RELOAD_EVERY: Duration = Duration::from_secs(60 * 60);
/// After a reload the server answered with something else than the page:
/// doubled each time, up to `RELOAD_EVERY`.
pub const RELOAD_RETRY: Duration = Duration::from_secs(5 * 60);
/// How long a loaded page may be used by new connections. A page is a tab
/// left open; its tokens go stale after about a day.
pub const PAGE_LASTS: Duration = Duration::from_secs(24 * 60 * 60);
/// When a required action is first looked at again, and at the rarest.
pub const LOOK_FIRST: Duration = Duration::from_secs(5 * 60);
pub const LOOK_LAST: Duration = Duration::from_secs(20 * 60 * 60);

/// In the account's folder.
pub const FILE: &str = "pace.json";

/// Something the person has to do on the network's own site.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Action {
    /// The network's page to do it on.
    pub page: String,
    /// How often the app has looked whether it is done.
    looks: u32,
    /// When it looks again, in Unix seconds.
    look_at: i64,
}

/// What the person is told while `network` waits for them on its own site.
pub fn action_text(network: &str) -> String {
    format!(
        "{network} wants you to confirm something on its own site. This account is paused until \
         that is done: nothing is sent or received."
    )
}

/// What a command answers meanwhile.
pub fn paused_text(network: &str) -> String {
    format!("This account is paused: {network} wants you to confirm something on its own site.")
}

/// What an account did last, and may do next. Times are Unix seconds.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Pace {
    /// The last full reload the server answered.
    loaded_at: Option<i64>,
    /// How many of them in a row did not bring the page.
    failures: u32,
    /// When a refused login was last given its one more full reload.
    doubted_at: Option<i64>,
    action: Option<Action>,
    /// How often the app had looked at the last action when it was over,
    /// and when that was.
    looked: Option<(u32, i64)>,
}

fn seconds(duration: Duration) -> i64 {
    i64::try_from(duration.as_secs()).unwrap_or(i64::MAX)
}

/// `first`, doubled `times` times, at most `last`.
fn doubled(first: Duration, times: u32, last: Duration) -> Duration {
    first
        .checked_mul(1 << times.min(20))
        .map_or(last, |wait| wait.min(last))
}

/// How long until `at`, at most `most`: a clock that was set back must not
/// make an account wait for the old date.
fn left(at: i64, now: i64, most: Duration) -> Duration {
    Duration::from_secs(u64::try_from(at - now).unwrap_or(0)).min(most)
}

impl Pace {
    /// How long the next full reload has to wait.
    pub fn reload_in(&self, now: i64) -> Duration {
        let Some(loaded_at) = self.loaded_at else {
            return Duration::ZERO;
        };
        let every = match self.failures {
            0 => RELOAD_EVERY,
            failures => doubled(RELOAD_RETRY, failures - 1, RELOAD_EVERY),
        };
        left(loaded_at + seconds(every), now, every)
    }

    /// The server answered a full reload: with the page (`whole`), or with
    /// something else.
    pub fn reloaded(&mut self, now: i64, whole: bool) {
        self.loaded_at = Some(now);
        self.failures = if whole { 0 } else { self.failures + 1 };
    }

    /// The network turned the login down. Whether to make sure with one
    /// more full reload, which then waits for nothing; `false` when that
    /// was done within the hour: the login is over.
    pub fn doubt_logout(&mut self, now: i64) -> bool {
        let doubted = self
            .doubted_at
            .is_some_and(|at| (0..seconds(RELOAD_EVERY)).contains(&(now - at)));
        if !doubted {
            self.doubted_at = Some(now);
            self.loaded_at = None;
        }
        !doubted
    }

    /// The network wants the person to do something at `page`: found just
    /// now, for the first time or again. One that comes back within a day
    /// was not over: the looks go on getting rarer, or an answer that only
    /// seemed right would bring the first pause back each time.
    pub fn stop(&mut self, now: i64, page: &str) {
        let came_back = self
            .looked
            .take()
            .filter(|(_, at)| (0..seconds(PAGE_LASTS)).contains(&(now - at)))
            .map(|(looks, _)| looks);
        let looks = self.action.as_ref().map(|action| action.looks);
        let looks = looks.or(came_back).map_or(0, |looks| looks + 1);
        self.action = Some(Action {
            page: page.to_owned(),
            looks,
            look_at: now + seconds(doubled(LOOK_FIRST, looks, LOOK_LAST)),
        });
    }

    /// Looking again reached nobody: the next look does not count as one
    /// more.
    pub fn look_failed(&mut self, now: i64) {
        if let Some(action) = &mut self.action {
            action.look_at = now + seconds(LOOK_FIRST);
        }
    }

    pub fn action(&self) -> Option<&Action> {
        self.action.as_ref()
    }

    /// How long until the app looks whether the action is done.
    pub fn look_in(&self, now: i64) -> Option<Duration> {
        let action = self.action.as_ref()?;
        Some(left(action.look_at, now, LOOK_LAST))
    }

    /// The network answers as it should again: nothing is asked of the
    /// person.
    pub fn go_on(&mut self, now: i64) {
        if let Some(action) = self.action.take() {
            self.looked = Some((action.looks, now));
        }
    }

    /// The person wants it now: "try again", or "it is done".
    pub fn person_asks(&mut self) {
        self.loaded_at = None;
        if let Some(action) = &mut self.action {
            action.look_at = 0;
        }
    }
}

/// The time in Unix seconds; a test's own.
pub type Clock = Arc<dyn Fn() -> i64 + Send + Sync>;

/// The device's clock.
pub fn wall_clock() -> Clock {
    Arc::new(|| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, seconds)
    })
}

/// An account's [`Pace`], kept in its directory.
pub struct Pacer {
    path: PathBuf,
    clock: Clock,
    pace: Mutex<Pace>,
}

impl Pacer {
    /// The pace kept in the account's directory; a new one when there is
    /// none.
    pub fn open(dir: &Path, clock: Clock) -> Self {
        let path = dir.join(FILE);
        let pace = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Self {
            path,
            clock,
            pace: Mutex::new(pace),
        }
    }

    pub fn now(&self) -> i64 {
        (self.clock)()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Pace> {
        self.pace
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    /// The pace as it stands, and the time.
    pub fn look<T>(&self, read: impl FnOnce(&Pace, i64) -> T) -> T {
        read(&self.lock(), self.now())
    }

    /// Changes the pace, and writes it when it changed.
    pub fn change<T>(&self, change: impl FnOnce(&mut Pace, i64) -> T) -> T {
        let mut pace = self.lock();
        let before = pace.clone();
        let answer = change(&mut pace, self.now());
        if *pace != before {
            // What cannot be written still holds until the app ends.
            let _ = self.write(&pace);
        }
        answer
    }

    /// Whole or not at all, and for this user only: the address of a
    /// required action may say whose it is.
    fn write(&self, pace: &Pace) -> std::io::Result<()> {
        use std::io::Write;
        let bytes = serde_json::to_vec(pace).expect("a pace serializes");
        let part = self.path.with_extension("tmp");
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        options.open(&part)?.write_all(&bytes)?;
        std::fs::rename(&part, &self.path)
    }

    /// Forgets everything, for a new login.
    pub fn reset(&self) {
        self.change(|pace, _| *pace = Pace::default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: i64 = 3_600;

    #[test]
    fn a_page_is_loaded_once_an_hour_at_most() {
        let mut pace = Pace::default();
        assert_eq!(pace.reload_in(1_000), Duration::ZERO);
        pace.reloaded(1_000, true);
        assert_eq!(pace.reload_in(1_000), RELOAD_EVERY);
        assert_eq!(pace.reload_in(1_000 + HOUR - 1), Duration::from_secs(1));
        assert_eq!(pace.reload_in(1_000 + HOUR), Duration::ZERO);
        // A clock set back does not make it wait for the old date.
        assert_eq!(pace.reload_in(-1_000_000), RELOAD_EVERY);
        // The person does not wait.
        pace.person_asks();
        assert_eq!(pace.reload_in(1_000), Duration::ZERO);
    }

    #[test]
    fn a_page_that_did_not_come_is_asked_for_ever_more_rarely() {
        let mut pace = Pace::default();
        let mut waits = Vec::new();
        for _ in 0..6 {
            pace.reloaded(0, false);
            waits.push(pace.reload_in(0).as_secs() / 60);
        }
        assert_eq!(waits, [5, 10, 20, 40, 60, 60]);
        pace.reloaded(0, true);
        assert_eq!(pace.reload_in(0), RELOAD_EVERY);
    }

    #[test]
    fn a_refused_login_is_checked_once_an_hour() {
        let mut pace = Pace::default();
        pace.reloaded(1_000, true);
        assert!(pace.doubt_logout(1_001));
        assert_eq!(pace.reload_in(1_001), Duration::ZERO);
        pace.reloaded(1_002, true);
        assert!(!pace.doubt_logout(1_003));
        assert!(pace.doubt_logout(1_001 + HOUR));
    }

    #[test]
    fn a_required_action_is_looked_at_from_5_minutes_to_20_hours() {
        let mut pace = Pace::default();
        assert_eq!(pace.look_in(0), None);
        let mut minutes = Vec::new();
        for _ in 0..10 {
            pace.stop(0, "https://example.org/check");
            minutes.push(pace.look_in(0).unwrap().as_secs() / 60);
        }
        assert_eq!(minutes, [5, 10, 20, 40, 80, 160, 320, 640, 1200, 1200]);
        assert_eq!(pace.action().unwrap().page, "https://example.org/check");
        pace.look_failed(0);
        assert_eq!(pace.look_in(0), Some(LOOK_FIRST));
        pace.person_asks();
        assert_eq!(pace.look_in(1), Some(Duration::ZERO));
        // Still asked for: the pauses go on from where they were.
        pace.stop(0, "https://example.org/check");
        assert_eq!(pace.look_in(0), Some(LOOK_LAST));
        pace.go_on(0);
        assert_eq!(pace.look_in(0), None);
        // It is back within the day, so it was not over.
        pace.stop(HOUR, "https://example.org/check");
        assert_eq!(pace.look_in(HOUR), Some(LOOK_LAST));
        pace.go_on(HOUR);
        pace.stop(30 * HOUR, "https://example.org/check");
        assert_eq!(pace.look_in(30 * HOUR), Some(LOOK_FIRST));
    }

    #[test]
    fn it_survives_a_restart() {
        let dir = std::env::temp_dir().join(format!("crm-chat-pace-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let clock: Clock = Arc::new(|| 500);
        let pacer = Pacer::open(&dir, clock.clone());
        pacer.change(|pace, now| {
            pace.reloaded(now, true);
            pace.stop(now, "https://example.org/check");
        });
        let again = Pacer::open(&dir, clock.clone());
        assert_eq!(again.look(Pace::reload_in), RELOAD_EVERY);
        assert_eq!(again.look(Pace::look_in), Some(LOOK_FIRST));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dir.join(FILE)).unwrap().permissions();
            assert_eq!(mode.mode() & 0o777, 0o600);
        }
        again.reset();
        let new = Pacer::open(&dir, clock);
        assert_eq!(new.look(|pace, _| pace.clone()), Pace::default());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
