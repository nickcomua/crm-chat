//! The file a login's cookies are kept in.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use crm_chat_account_kit::files::private_dir;
use crm_chat_network::{whole, Error, Result};
use tokio::time::Instant;

use crate::session::Session;

/// Changed cookies are written at most this often.
const SAVE_EVERY: Duration = Duration::from_secs(60);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A login's cookies, and the file they are saved in.
pub struct Keeper {
    session: Mutex<Session>,
    /// Where the session is saved; `None` while a login is not through.
    place: Option<(PathBuf, &'static str)>,
    turn: Mutex<Turn>,
    /// The file is another login's now ([`Keeper::close`]).
    closed: AtomicBool,
}

#[derive(Default)]
struct Turn {
    saved: Option<Instant>,
    /// A save is to come once the pause is over.
    waiting: bool,
}

impl Keeper {
    pub fn new(session: Session, place: Option<(PathBuf, &'static str)>) -> Arc<Self> {
        Arc::new(Self {
            session: Mutex::new(session),
            place,
            turn: Mutex::default(),
            closed: AtomicBool::new(false),
        })
    }

    pub fn session(&self) -> MutexGuard<'_, Session> {
        lock(&self.session)
    }

    /// Writes the cookies as they are now.
    pub fn save(&self) -> Result<()> {
        let Some((dir, file)) = &self.place else {
            return Ok(());
        };
        whole::write_newest(&dir.join(file), || {
            if self.closed.load(Ordering::SeqCst) {
                return None;
            }
            // Where this fails, so does the write, and says why.
            let _ = private_dir(dir);
            Some(self.session().bytes())
        })
        .map_err(|error| Error::new(format!("Could not save the account: {error}")))
    }

    /// Writes the cookies a last time. Answers that are still on their way
    /// change no file after this: a new login may be in it by then, or the
    /// account be removed.
    pub fn close(&self) -> Result<()> {
        let saved = self.save();
        self.closed.store(true, Ordering::SeqCst);
        saved
    }

    /// An answer changed the cookies. They are written now, or once a minute
    /// has passed since the last time: one save for all that change until
    /// then. One that fails is tried again a minute later. To be called in a
    /// tokio runtime.
    pub fn changed(self: &Arc<Self>) {
        if self.place.is_none() || self.closed.load(Ordering::SeqCst) {
            return;
        }
        let pause = {
            let mut turn = lock(&self.turn);
            if turn.waiting {
                return;
            }
            let pause = turn
                .saved
                .map_or(Duration::ZERO, |at| SAVE_EVERY.saturating_sub(at.elapsed()));
            turn.waiting = true;
            pause
        };
        if pause.is_zero() && self.save_in_turn() {
            return;
        }
        let pause = if pause.is_zero() { SAVE_EVERY } else { pause };
        // A login that is dropped, never closed, came to nothing: its cookies
        // are not kept alive for this.
        tokio::spawn(save_later(Arc::downgrade(self), pause));
    }

    /// Whether the cookies are saved now.
    fn save_in_turn(&self) -> bool {
        {
            // What changes from here on asks for a save of its own.
            let mut turn = lock(&self.turn);
            turn.waiting = false;
            turn.saved = Some(Instant::now());
        }
        let Err(error) = self.save() else {
            return true;
        };
        tracing::warn!("the login's cookies were not saved: {error}");
        // Another change may have asked for one meanwhile.
        std::mem::replace(&mut lock(&self.turn).waiting, true)
    }
}

async fn save_later(keeper: Weak<Keeper>, mut pause: Duration) {
    loop {
        tokio::time::sleep(pause).await;
        let Some(keeper) = keeper.upgrade() else {
            return;
        };
        if keeper.closed.load(Ordering::SeqCst) || keeper.save_in_turn() {
            return;
        }
        pause = SAVE_EVERY;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signed_in(value: &str) -> Session {
        let login = crm_chat_network::WindowLogin {
            url: "https://a.example/".into(),
            cookies: vec![crm_chat_network::WindowCookie {
                name: "token".into(),
                value: value.into(),
                domain: "a.example".into(),
                path: "/".into(),
                expires: None,
                secure: true,
                http_only: true,
            }],
            identity: crm_chat_network::BrowserIdentity {
                user_agent: String::new(),
                client_hints: Vec::new(),
                accept_language: String::new(),
                time_zone: String::new(),
            },
            stored: Default::default(),
            late: false,
        };
        Session::new(login, &["a.example"])
    }

    fn folder(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("crm-chat-keeper-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn token(session: &Session) -> String {
        let url = "https://a.example/".parse().unwrap();
        session.get(&url, "token").unwrap().to_owned()
    }

    fn saved(dir: &std::path::Path) -> String {
        token(&Session::load(dir).unwrap())
    }

    fn keeper(value: &str, dir: &std::path::Path) -> Arc<Keeper> {
        Keeper::new(signed_in(value), Some((dir.to_owned(), crate::FILE)))
    }

    /// As an answer renews the cookie.
    fn renew(kept: &Keeper, value: &str) {
        let url = "https://a.example/".parse().unwrap();
        let cookie = format!("token={value}; Path=/; Secure");
        kept.session().take(&url, &cookie);
    }

    /// With a folder here, no save works.
    fn taken(dir: &std::path::Path) -> PathBuf {
        dir.join(format!("session.json.{}.tmp", std::process::id()))
    }

    #[test]
    fn saves_side_by_side_all_work_and_the_newest_cookies_stay() {
        let dir = folder("many");
        let kept = keeper("0", &dir);
        std::thread::scope(|scope| {
            for thread in 0..8 {
                let kept = &kept;
                scope.spawn(move || {
                    for turn in 0..10 {
                        renew(kept, &format!("{thread}-{turn}"));
                        kept.save().expect("saved");
                    }
                });
            }
        });
        assert_eq!(saved(&dir), token(&kept.session()));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_failed_save_leaves_the_login_that_was_there() {
        let dir = folder("fails");
        let kept = keeper("old", &dir);
        kept.save().unwrap();
        std::fs::create_dir(taken(&dir)).unwrap();
        renew(&kept, "renewed");
        let error = kept.save().unwrap_err().to_string();
        assert!(!error.contains("renewed"), "{error}");
        assert_eq!(saved(&dir), "old");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn after_the_last_save_a_late_answer_changes_no_file() {
        let dir = folder("closed");
        let kept = keeper("old", &dir);
        kept.close().unwrap();
        assert_eq!(saved(&dir), "old");
        signed_in("new").save(&dir).unwrap();
        kept.save().unwrap();
        assert_eq!(saved(&dir), "new");
        std::fs::remove_dir_all(&dir).unwrap();
        kept.save().unwrap();
        assert!(!dir.exists(), "a removed account does not come back");
    }

    async fn seconds(seconds: u64) {
        tokio::time::sleep(Duration::from_secs(seconds)).await;
    }

    #[tokio::test(start_paused = true)]
    async fn cookies_renewed_soon_after_a_save_are_saved_when_the_minute_is_over() {
        let dir = folder("later");
        let kept = keeper("0", &dir);
        let change = |value: &str| {
            renew(&kept, value);
            kept.changed();
        };
        change("1");
        assert_eq!(saved(&dir), "1", "the first at once");
        seconds(10).await;
        change("2");
        seconds(20).await;
        change("3");
        seconds(29).await;
        assert_eq!(saved(&dir), "1", "not yet");
        seconds(2).await;
        assert_eq!(saved(&dir), "3", "the newest, and nobody asked again");
        // The pause counts from that save.
        change("4");
        seconds(58).await;
        assert_eq!(saved(&dir), "3");
        seconds(3).await;
        assert_eq!(saved(&dir), "4");
        // A normal stop does not wait for it, and nothing is saved after.
        change("5");
        kept.close().unwrap();
        assert_eq!(saved(&dir), "5");
        std::fs::remove_dir_all(&dir).unwrap();
        change("6");
        seconds(200).await;
        assert!(!dir.exists());
    }

    #[tokio::test(start_paused = true)]
    async fn a_save_that_fails_is_made_up_for_and_a_dropped_login_saves_no_more() {
        let dir = folder("again");
        let kept = keeper("0", &dir);
        kept.save().unwrap();
        std::fs::create_dir(taken(&dir)).unwrap();
        renew(&kept, "1");
        kept.changed();
        seconds(90).await;
        assert_eq!(saved(&dir), "0");
        std::fs::remove_dir(taken(&dir)).unwrap();
        seconds(60).await;
        assert_eq!(saved(&dir), "1");
        renew(&kept, "2");
        kept.changed();
        // Dropped while its save waits.
        seconds(1).await;
        drop(kept);
        seconds(200).await;
        assert_eq!(saved(&dir), "1");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
