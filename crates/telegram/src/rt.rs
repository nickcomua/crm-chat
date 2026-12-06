//! The two places the client touches an async runtime: timers and the TDLib
//! receive loop.
//!
//! Native builds use tokio: a runtime with timers, and a thread that blocks
//! in `td_receive`. The browser build (wasm32-unknown-emscripten) has one
//! thread that must never block, so timers are JS `setTimeout` promises and
//! the receive loop is a local task that drains TDLib without waiting.

use std::future::Future;
use std::time::Duration;

/// The future did not finish in time.
pub(crate) struct Elapsed;

#[cfg(not(target_os = "emscripten"))]
pub(crate) async fn sleep(duration: Duration) {
    tokio::time::sleep(duration).await;
}

#[cfg(not(target_os = "emscripten"))]
pub(crate) async fn timeout<F: Future>(
    duration: Duration,
    future: F,
) -> Result<F::Output, Elapsed> {
    tokio::time::timeout(duration, future)
        .await
        .map_err(|_| Elapsed)
}

#[cfg(target_os = "emscripten")]
pub(crate) use web::{sleep, timeout};

#[cfg(target_os = "emscripten")]
pub(crate) use web::{set_receive_paused, spawn_local, spawn_receiver};

#[cfg(target_os = "emscripten")]
mod web {
    use super::{Duration, Elapsed, Future};
    use std::sync::atomic::{AtomicBool, Ordering};
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_name = setTimeout)]
        fn set_timeout(handler: &js_sys::Function, milliseconds: i32) -> JsValue;
    }

    pub(crate) async fn sleep(duration: Duration) {
        let milliseconds = i32::try_from(duration.as_millis()).unwrap_or(i32::MAX);
        let promise = js_sys::Promise::new(&mut |resolve, _reject| {
            set_timeout(&resolve, milliseconds);
        });
        let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
    }

    pub(crate) async fn timeout<F: Future>(
        duration: Duration,
        future: F,
    ) -> Result<F::Output, Elapsed> {
        tokio::select! {
            biased;
            output = future => Ok(output),
            () = sleep(duration) => Err(Elapsed),
        }
    }

    static PAUSED: AtomicBool = AtomicBool::new(false);

    /// Stops `td_receive` calls. The host pauses TDLib while it copies the
    /// database into IndexedDB, so no TDLib code runs during the copy.
    pub(crate) fn set_receive_paused(paused: bool) {
        PAUSED.store(paused, Ordering::SeqCst);
    }

    pub(crate) fn spawn_local(future: impl Future<Output = ()> + 'static) {
        wasm_bindgen_futures::spawn_local(future);
    }

    fn receive_paused() -> bool {
        PAUSED.load(Ordering::SeqCst)
    }

    /// Longest gap between drains. TDLib's own timeout covers timers; socket
    /// data has no wake-up hook here, so this bounds network latency.
    const MAX_IDLE: f64 = 25.0;
    /// Drain at most this many payloads before yielding to the browser.
    const BATCH: usize = 64;

    /// Runs `handle` for every TDLib payload, forever, on the JS event loop.
    pub(crate) fn spawn_receiver(mut handle: impl FnMut(String) + 'static) {
        wasm_bindgen_futures::spawn_local(async move {
            loop {
                if !receive_paused() {
                    for _ in 0..BATCH {
                        match tdlib_rs::receive_payload(0.0) {
                            Some(payload) => handle(payload),
                            None => break,
                        }
                    }
                }
                let wait = (tdlib_rs::main_timeout() * 1000.0).clamp(0.0, MAX_IDLE);
                sleep(Duration::from_millis(wait as u64)).await;
            }
        });
    }
}
