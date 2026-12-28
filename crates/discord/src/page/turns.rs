//! When a chat's newest page of history may be read unasked (`rows`): one
//! look at a time over all the accounts, each account in its turn, never the
//! same pause twice, and none while nobody can see the app.
//!
//! The first few after a start fill the rows on the screen, as fast as
//! somebody goes from chat to chat. The rest are looked at now and then.

use std::sync::Mutex;
use std::time::Duration;

use tokio::sync::{watch, MutexGuard};
use tokio::time::Instant;

use super::paced;

/// The pause before each of the first looks ([`paced`]).
const QUICK_SPACING: Duration = Duration::from_millis(if cfg!(test) { 50 } else { 1_500 });
/// The pause before each later one: from a minute and a half to three.
const SLOW_SPACING: Duration = Duration::from_millis(if cfg!(test) { 400 } else { 112_500 });

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Pace {
    Quick,
    Slow,
}

pub(super) struct Turns {
    /// The app is on the screen.
    shown: watch::Sender<bool>,
    /// The last look of any account.
    last: Mutex<Option<Instant>>,
    /// Held by the account whose turn it is, the others waiting in line. One
    /// that has just started does not wait for another's slow ones.
    quick: tokio::sync::Mutex<()>,
    slow: tokio::sync::Mutex<()>,
}

impl Default for Turns {
    fn default() -> Self {
        Self {
            shown: watch::Sender::new(true),
            last: Mutex::default(),
            quick: tokio::sync::Mutex::default(),
            slow: tokio::sync::Mutex::default(),
        }
    }
}

impl Turns {
    pub(super) fn set_hidden(&self, hidden: bool) {
        self.shown.send_replace(!hidden);
    }

    /// Waits for a look's turn, which lasts until what is returned is dropped.
    pub(super) async fn next(&self, pace: Pace) -> MutexGuard<'_, ()> {
        let (line, spacing) = match pace {
            Pace::Quick => (&self.quick, QUICK_SPACING),
            Pace::Slow => (&self.slow, SLOW_SPACING),
        };
        let turn = line.lock().await;
        let pause = paced(spacing);
        let mut shown = self.shown.subscribe();
        loop {
            // The sender is `self`'s: it is there.
            let _ = shown.wait_for(|shown| *shown).await;
            // Nor at the very moment the app comes back.
            let soonest = Instant::now() + paced(QUICK_SPACING);
            let due = self
                .last()
                .map_or(soonest, |last| soonest.max(last + pause));
            tokio::select! {
                () = tokio::time::sleep_until(due) => {}
                _ = shown.wait_for(|shown| !*shown) => continue,
            }
            let mut last = self.last.lock().expect("turns lock");
            // Another account looked meanwhile, at the other pace.
            if last.is_some_and(|last| last + pause > Instant::now()) {
                continue;
            }
            *last = Some(Instant::now());
            return turn;
        }
    }

    fn last(&self) -> Option<Instant> {
        *self.last.lock().expect("turns lock")
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::super::tests::block_on;
    use super::*;

    type Looks = Arc<Mutex<Vec<(char, Instant)>>>;

    fn account(turns: &Arc<Turns>, looks: &Looks, name: char, pace: Pace, times: usize) {
        let (turns, looks) = (Arc::clone(turns), Arc::clone(looks));
        tokio::spawn(async move {
            for _ in 0..times {
                let _turn = turns.next(pace).await;
                looks.lock().unwrap().push((name, Instant::now()));
            }
        });
    }

    async fn after(looks: &Looks, count: usize) -> Vec<(char, Instant)> {
        for _ in 0..2_000 {
            let seen = looks.lock().unwrap().clone();
            if seen.len() >= count {
                return seen;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("no {count} looks");
    }

    #[test]
    fn two_accounts_take_turns_at_the_pace_of_one() {
        block_on(async {
            for (pace, spacing) in [(Pace::Quick, QUICK_SPACING), (Pace::Slow, SLOW_SPACING)] {
                let (turns, looks) = (Arc::new(Turns::default()), Looks::default());
                account(&turns, &looks, 'a', pace, 3);
                account(&turns, &looks, 'b', pace, 3);
                let seen = after(&looks, 6).await;
                for two in seen.windows(2) {
                    assert_ne!(two[0].0, two[1].0);
                    // A few milliseconds between the turn and its note here.
                    let least = spacing.mul_f64(0.8) - Duration::from_millis(20);
                    assert!(two[1].1 - two[0].1 >= least);
                }
            }
        });
    }

    /// Nor does the slow one come right after a quick one.
    #[test]
    fn an_account_that_starts_does_not_wait_for_the_slow_one() {
        block_on(async {
            let (turns, looks) = (Arc::new(Turns::default()), Looks::default());
            account(&turns, &looks, 'z', Pace::Quick, 1);
            after(&looks, 1).await;
            account(&turns, &looks, 'a', Pace::Slow, 1);
            tokio::time::sleep(Duration::from_millis(20)).await;
            account(&turns, &looks, 'b', Pace::Quick, 2);
            let seen = after(&looks, 4).await;
            let names: String = seen.iter().map(|(name, _)| *name).collect();
            assert_eq!(names, "zbba");
            assert!(seen[3].1 - seen[2].1 >= Duration::from_millis(300));
        });
    }

    #[test]
    fn nothing_is_looked_at_while_the_app_is_hidden() {
        block_on(async {
            let (turns, looks) = (Arc::new(Turns::default()), Looks::default());
            account(&turns, &looks, 'a', Pace::Quick, 1);
            after(&looks, 1).await;
            // It leaves the screen while one waits for its turn.
            account(&turns, &looks, 'a', Pace::Slow, 2);
            tokio::time::sleep(Duration::from_millis(100)).await;
            turns.set_hidden(true);
            tokio::time::sleep(SLOW_SPACING * 3).await;
            assert_eq!(looks.lock().unwrap().len(), 1);
            let back = Instant::now();
            turns.set_hidden(false);
            let seen = after(&looks, 3).await;
            assert!(seen[1].1 - back >= QUICK_SPACING.mul_f64(0.8));
            assert!(seen[2].1 - seen[1].1 >= Duration::from_millis(300));
        });
    }
}
