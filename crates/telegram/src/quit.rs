//! Quitting while TDLib runs. At exit TDLib's C++ statics are destroyed, and
//! the program crashes when the receive thread, which belongs to this crate,
//! is still in `td_receive`, or when a client is still open (TDLib then
//! destroys a scheduler whose thread still runs). So a hook that runs before
//! them has the receive thread close every client and end.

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
        // Without the hook, quitting is as it was.
        let _ = unsafe { atexit(end_receiver) };
    });
}

pub(crate) fn keep(receiver: JoinHandle<()>) {
    if let Ok(mut slot) = RECEIVER.lock() {
        *slot = Some(receiver);
    }
}

pub(crate) fn quitting() -> bool {
    QUITTING.load(Ordering::SeqCst)
}

/// The clients TDLib has open, as the receive thread sees them: each one's
/// first update is about its login.
#[derive(Default)]
pub(crate) struct Open(HashSet<i32>);

impl Open {
    pub(crate) fn see(&mut self, (update, client_id): &(Update, i32)) {
        match update {
            Update::AuthorizationState(state)
                if matches!(state.authorization_state, AuthorizationState::Closed) =>
            {
                self.0.remove(client_id);
            }
            _ => {
                self.0.insert(*client_id);
            }
        }
    }

    /// Closes them. What TDLib still says goes nowhere: to the rest of the
    /// app a closed client would look like a logout, and a request that is
    /// cut off like a failed one.
    pub(crate) fn close(mut self) {
        for client_id in &self.0 {
            tdlib_rs::send_close(*client_id);
        }
        let begun = Instant::now();
        while !self.0.is_empty() && begun.elapsed() < LIMIT {
            if let Some(client_id) = tdlib_rs::receive_payload(0.1).as_deref().and_then(closed) {
                self.0.remove(&client_id);
            }
        }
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

extern "C" fn end_receiver() {
    QUITTING.store(true, Ordering::SeqCst);
    let Some(receiver) = RECEIVER.lock().ok().and_then(|mut slot| slot.take()) else {
        return;
    };
    tdlib_rs::wake_receive();
    let begun = Instant::now();
    while !receiver.is_finished() {
        if begun.elapsed() > LIMIT {
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    let _ = receiver.join();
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
