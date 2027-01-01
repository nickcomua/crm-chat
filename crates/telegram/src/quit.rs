//! Quitting while TDLib runs. At exit its C++ statics are destroyed, and TDLib
//! aborts the program, mostly without a word, when a client is still open, when
//! the receive thread, which belongs to this crate, is still in `td_receive`,
//! or when a request comes after that.
//!
//! So whoever quits calls `end` first, before `exit`: requests go nowhere from
//! then on, and the receive thread closes every client and ends.
//!
//! For a program that just exits there is a hook. It is only the second best:
//! TDLib makes some statics when a client first needs them, and what is made
//! after the hook is registered is destroyed before the hook runs, under the
//! clients it is about to close. So it is registered again with each client
//! that starts.

use std::collections::HashSet;
use std::os::raw::c_int;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, Once};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde_json::Value;
use tdlib_rs::enums::{AuthorizationState, Update};

/// Closing takes moments; quitting never waits longer.
const LIMIT: Duration = Duration::from_secs(3);

static QUITTING: AtomicBool = AtomicBool::new(false);
/// Whether the receive thread closed every client.
static ALL_CLOSED: AtomicBool = AtomicBool::new(false);
static RECEIVER: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);

unsafe extern "C" {
    fn atexit(hook: extern "C" fn()) -> c_int;
}

/// Before the receive thread starts. What is registered last runs first, so
/// TDLib's statics must exist by now: the wake makes them.
pub(crate) fn prepare() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        tdlib_rs::wake_receive();
        hook();
    });
}

/// Without the hook, quitting is as it was.
fn hook() {
    let _ = unsafe { atexit(at_exit) };
}

pub(crate) fn keep(receiver: JoinHandle<()>) {
    if let Ok(mut slot) = RECEIVER.lock() {
        *slot = Some(receiver);
    }
}

pub(crate) fn quitting() -> bool {
    QUITTING.load(Ordering::SeqCst)
}

/// The clients as the receive thread sees them. One that is not among the
/// closed may be open, also when it said nothing yet.
#[derive(Default)]
pub(crate) struct Clients {
    started: HashSet<i32>,
    closed: HashSet<i32>,
}

impl Clients {
    pub(crate) fn see(&mut self, (update, client_id): &(Update, i32)) {
        if self.started.insert(*client_id) {
            hook();
        }
        if let Update::AuthorizationState(state) = update {
            if matches!(state.authorization_state, AuthorizationState::Closed) {
                self.closed.insert(*client_id);
            }
        }
    }

    /// Closes all that may be open. What TDLib still says goes nowhere: to the rest of
    /// the app a closed client would look like a logout, and a request that is
    /// cut off like a failed one.
    pub(crate) fn close(self) {
        let mut open: HashSet<i32> = (1..=tdlib_rs::newest_client())
            .filter(|client_id| !self.closed.contains(client_id))
            .collect();
        for client_id in &open {
            tdlib_rs::send_close(*client_id);
        }
        let begun = Instant::now();
        while !open.is_empty() && begun.elapsed() < LIMIT {
            if let Some(client_id) = tdlib_rs::receive_payload(0.1).as_deref().and_then(closed) {
                open.remove(&client_id);
            }
        }
        ALL_CLOSED.store(open.is_empty(), Ordering::SeqCst);
    }
}

/// The client a payload says is closed.
fn closed(payload: &str) -> Option<i32> {
    let update: Value = serde_json::from_str(payload).ok()?;
    if update["authorization_state"]["@type"] != "authorizationStateClosed" {
        return None;
    }
    i32::try_from(update["@client_id"].as_i64()?).ok()
}

extern "C" fn at_exit() {
    end();
}

/// Ends TDLib in this program for good; to be called before `exit`. False when
/// a client did not close in time: then `exit` is not safe.
pub fn end() -> bool {
    QUITTING.store(true, Ordering::SeqCst);
    tdlib_rs::shut();
    let Some(receiver) = RECEIVER.lock().ok().and_then(|mut slot| slot.take()) else {
        return ALL_CLOSED.load(Ordering::SeqCst) || tdlib_rs::newest_client() == 0;
    };
    tdlib_rs::wake_receive();
    let begun = Instant::now();
    // Its own limit for the clients ends first.
    while !receiver.is_finished() {
        if begun.elapsed() > LIMIT + Duration::from_millis(500) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    receiver.join().is_ok() && ALL_CLOSED.load(Ordering::SeqCst)
}

#[cfg(test)]
mod tests {
    use super::closed;

    #[test]
    fn only_a_closed_client_counts_as_closed() {
        let state = |state: &str| {
            format!(
                r#"{{"@type":"updateAuthorizationState","authorization_state":{{"@type":"{state}"}},"@client_id":3}}"#
            )
        };
        assert_eq!(closed(&state("authorizationStateClosed")), Some(3));
        assert_eq!(closed(&state("authorizationStateClosing")), None);
        assert_eq!(closed(r#"{"@type":"ok","@client_id":3}"#), None);
        assert_eq!(closed("not JSON"), None);
    }
}
