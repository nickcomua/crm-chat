//! Where ghost mode is on, for a client that may tell the other side
//! something later than it was asked to: it waited for a connection, was
//! asked to slow down, or tried again. Whoever asks goes by ghost mode as it
//! is then, so only what is late has to ask again, and does so here.

use std::collections::HashMap;
use std::future::Future;
use std::pin::pin;
use std::sync::{Mutex, MutexGuard};
use std::task::{Poll, Waker};
use std::time::{Duration, Instant};

use crate::GhostRules;

/// Until then what is told is not late. Ghost mode turned off and a chat read
/// at once reach a client in either order, and that read is to be told.
const AT_ONCE: Duration = Duration::from_secs(2);

/// The rules of a network's accounts ([`Network::ghosts`]).
///
/// [`Network::ghosts`]: crate::Network::ghosts
#[derive(Default)]
pub struct Ghosts(Mutex<State>);

#[derive(Default)]
struct State {
    /// As this device kept them, for an account not told of any yet.
    kept: Option<GhostRules>,
    /// By account, and how often it was told.
    told: HashMap<String, (GhostRules, u64)>,
    /// How often all were told at once.
    renewed: u64,
    /// Who tells something now, to be woken when the rules change.
    telling: HashMap<u64, Waker>,
    next: u64,
}

/// When something was asked for ([`Ghosts::asked`]).
#[derive(Debug, Clone, Copy)]
pub struct Asked {
    at: Instant,
    told: (u64, u64),
}

impl Ghosts {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(|poison| poison.into_inner())
    }

    /// The rules of account `id` from now on.
    pub fn set(&self, id: &str, rules: GhostRules) {
        let telling = {
            let mut state = self.state();
            let times = state.told.get(id).map_or(0, |(_, times)| *times);
            state.told.insert(id.to_owned(), (rules, times + 1));
            std::mem::take(&mut state.telling)
        };
        telling.into_values().for_each(Waker::wake);
    }

    /// The rules of every account from now on, one that is opened later too.
    pub fn renew(&self, rules: GhostRules) {
        let telling = {
            let mut state = self.state();
            state.told.clear();
            state.kept = Some(rules);
            state.renewed += 1;
            std::mem::take(&mut state.telling)
        };
        telling.into_values().for_each(Waker::wake);
    }

    /// The rules this device kept, before any account connects.
    pub fn keep(&self, rules: GhostRules) {
        self.state().kept = Some(rules);
    }

    fn rules(&self, id: &str) -> Option<GhostRules> {
        let state = self.state();
        let told = state.told.get(id).map(|(rules, _)| rules);
        told.or(state.kept.as_ref()).cloned()
    }

    /// Whether ghost mode is on in a chat now, by its whole id. Off while
    /// nobody told of any rules.
    pub fn on(&self, id: &str, chat_id: &str) -> bool {
        self.rules(id).is_some_and(|rules| rules(chat_id))
    }

    /// Whether ghost mode is on for the whole of account `id`; `None` while
    /// nobody told of any rules.
    pub fn everywhere(&self, id: &str) -> Option<bool> {
        // As in a chat no rule names.
        self.rules(id).map(|rules| rules(&format!("{id}:")))
    }

    /// Something is to be told now in account `id`.
    pub fn asked(&self, id: &str) -> Asked {
        let state = self.state();
        Asked {
            at: Instant::now(),
            told: (
                state.renewed,
                state.told.get(id).map_or(0, |(_, times)| *times),
            ),
        }
    }

    /// Whether what was asked for then is late by now, and ghost mode is on
    /// in the chat: it is not to be told any more.
    pub fn holds(&self, asked: Asked, id: &str, chat_id: &str) -> bool {
        let late = asked.at.elapsed() >= AT_ONCE || self.asked(id).told != asked.told;
        late && self.on(id, chat_id)
    }

    /// Tells the other side something in a chat; `None` when ghost mode came
    /// on there first. `telling` is dropped then, wherever it waits, so it
    /// must tell nothing from a task of its own.
    pub async fn during<T>(
        &self,
        id: &str,
        chat_id: &str,
        telling: impl Future<Output = T>,
    ) -> Option<T> {
        let asked = self.asked(id);
        let place = {
            let mut state = self.state();
            state.next += 1;
            Place(self, state.next)
        };
        let mut telling = pin!(telling);
        std::future::poll_fn(|context| {
            // Before the rules are looked at: a change after that wakes this.
            let waker = context.waker().clone();
            self.state().telling.insert(place.1, waker);
            if self.holds(asked, id, chat_id) {
                return Poll::Ready(None);
            }
            telling.as_mut().poll(context).map(Some)
        })
        .await
    }
}

struct Place<'a>(&'a Ghosts, u64);

impl Drop for Place<'_> {
    fn drop(&mut self) {
        self.0.state().telling.remove(&self.1);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    use super::*;

    fn one(chat: &'static str) -> GhostRules {
        Arc::new(move |id| id == chat)
    }

    #[test]
    fn what_was_kept_holds_until_an_account_is_told() {
        let ghosts = Ghosts::default();
        assert!(!ghosts.on("a", "a:1"));
        assert_eq!(ghosts.everywhere("a"), None);
        ghosts.keep(Arc::new(|chat| chat != "a:2"));
        assert!(ghosts.on("a", "a:1") && !ghosts.on("a", "a:2"));
        assert_eq!(ghosts.everywhere("a"), Some(true));
        ghosts.set("a", one("a:2"));
        assert!(!ghosts.on("a", "a:1") && ghosts.on("a", "a:2"));
        assert_eq!(ghosts.everywhere("a"), Some(false));
        assert_eq!(ghosts.everywhere("b"), Some(true));
    }

    #[tokio::test]
    async fn what_waits_is_not_told_once_ghost_mode_comes_on() {
        let ghosts = Arc::new(Ghosts::default());
        ghosts.set("a", one("a:9"));
        for (rules, goes) in [(one("a:2"), true), (one("a:1"), false)] {
            let told = Arc::new(AtomicBool::new(false));
            let (open, connected) = tokio::sync::oneshot::channel::<()>();
            let telling = tokio::spawn({
                let (ghosts, told) = (ghosts.clone(), told.clone());
                async move {
                    let work = async {
                        let _ = connected.await;
                        told.store(true, Ordering::SeqCst);
                    };
                    ghosts.during("a", "a:1", work).await
                }
            });
            tokio::task::yield_now().await;
            ghosts.set("a", rules);
            tokio::task::yield_now().await;
            let _ = open.send(());
            assert_eq!(telling.await.expect("over").is_some(), goes);
            assert_eq!(told.load(Ordering::SeqCst), goes);
        }
        assert!(ghosts.state().telling.is_empty());
    }

    #[tokio::test]
    async fn what_is_said_of_all_accounts_holds_for_each_and_for_what_waits() {
        let ghosts = Ghosts::default();
        ghosts.keep(Arc::new(|_| false));
        ghosts.set("a", one("a:9"));
        let (open, connected) = tokio::sync::oneshot::channel::<()>();
        for id in ["a", "never told"] {
            assert!(!ghosts.on(id, "a:1"));
        }
        let waits = ghosts.during("never told", "a:1", connected);
        let changes = async {
            tokio::task::yield_now().await;
            ghosts.renew(one("a:1"));
        };
        assert!(tokio::join!(waits, changes).0.is_none());
        drop(open);
        for id in ["a", "never told", "new"] {
            assert!(ghosts.on(id, "a:1") && !ghosts.on(id, "a:9"));
        }
    }

    #[tokio::test]
    async fn what_is_told_at_once_goes_by_who_asked() {
        // Turned off, and read at once: the rules come after.
        let ghosts = Ghosts::default();
        ghosts.set("a", one("a:1"));
        assert_eq!(ghosts.during("a", "a:1", async { 1 }).await, Some(1));
        // But not what waited meanwhile, though nothing changed.
        let work = tokio::time::sleep(AT_ONCE + Duration::from_millis(100));
        assert!(ghosts.during("a", "a:1", work).await.is_none());
    }
}
