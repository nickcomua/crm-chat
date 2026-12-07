//! The places the client touches an async runtime: timers, the TDLib
//! receive loop, and file access.
//!
//! Native builds use tokio: a runtime with timers, and a thread that blocks
//! in `td_receive`. The browser build (wasm32-unknown-emscripten) has one
//! thread that must never block, so timers are JS `setTimeout` promises and
//! the receive loop is a local task that drains TDLib without waiting.
//!
//! In the browser TDLib's files live in the Origin Private File System
//! (WasmFS OPFS backend). Its operations are asynchronous, and the module
//! suspends on them through JSPI. Only code on a stack entered through the
//! `crm_run_suspendable` export may suspend, so `td_receive` and every file
//! access run as [`blocking`] tasks on such a stack.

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
pub(crate) use web::{spawn_local, spawn_receiver};

#[cfg(target_os = "emscripten")]
pub use web::{blocking, run_suspendable_task};

/// Runs file access. Native builds call `work` directly.
#[cfg(not(target_os = "emscripten"))]
pub(crate) async fn blocking<T>(work: impl FnOnce() -> T) -> T {
    work()
}

#[cfg(target_os = "emscripten")]
pub use web::Busy;

#[cfg(target_os = "emscripten")]
pub(crate) use web::set_transfers;

/// How many files TDLib is moving. Native builds wait in `td_receive`, so
/// they need not know.
#[cfg(not(target_os = "emscripten"))]
pub(crate) fn set_transfers(_active: usize) {}

#[cfg(target_os = "emscripten")]
mod web {
    use super::{Duration, Elapsed, Future};
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_name = setTimeout)]
        fn set_timeout(handler: &js_sys::Function, milliseconds: i32) -> JsValue;

        /// Defined by the module's pre-js (crates/telegram-web): calls the
        /// `crm_run_suspendable` export, wrapped by JSPI, with `task`, one task
        /// at a time, and resolves when it returns.
        #[wasm_bindgen(js_name = crmRunSuspendable)]
        fn run_suspendable(task: u32) -> js_sys::Promise;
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

    pub(crate) fn spawn_local(future: impl Future<Output = ()> + 'static) {
        wasm_bindgen_futures::spawn_local(future);
    }

    type Task = Box<dyn FnOnce()>;
    type Outcome<T> = std::thread::Result<T>;

    thread_local! {
        static TASKS: RefCell<HashMap<u32, Task>> = RefCell::new(HashMap::new());
        static NEXT_TASK: Cell<u32> = const { Cell::new(0) };
    }

    /// Runs task `task` queued by [`blocking`]. The `crm_run_suspendable`
    /// export of crates/telegram-web calls this on a stack that may suspend.
    pub fn run_suspendable_task(task: u32) {
        let work = TASKS.with(|tasks| tasks.borrow_mut().remove(&task));
        if let Some(work) = work {
            work();
        }
    }

    /// Runs `work` on a stack that may suspend on the file system, and
    /// resolves with its result. Tasks run one at a time, in order.
    pub async fn blocking<T: 'static>(work: impl FnOnce() -> T + 'static) -> T {
        let result = Rc::new(RefCell::new(None));
        let slot = Rc::clone(&result);
        let task = NEXT_TASK.with(|next| {
            let task = next.get().wrapping_add(1);
            next.set(task);
            task
        });
        TASKS.with(|tasks| {
            tasks.borrow_mut().insert(
                task,
                Box::new(move || {
                    // A panic must not unwind out of the extern "C" export; it
                    // is resumed in the awaiting task instead.
                    let outcome: Outcome<T> =
                        std::panic::catch_unwind(std::panic::AssertUnwindSafe(work));
                    *slot.borrow_mut() = Some(outcome);
                }),
            );
        });
        let finished = wasm_bindgen_futures::JsFuture::from(run_suspendable(task)).await;
        let output = result.borrow_mut().take();
        match (finished, output) {
            (Ok(_), Some(Ok(output))) => output,
            (Ok(_), Some(Err(panic))) => std::panic::resume_unwind(panic),
            // The export trapped; the module cannot continue.
            _ => wasm_bindgen::throw_str("TDLib task failed"),
        }
    }

    /// Longest gap between drains while the page waits on nothing. TDLib's
    /// own timeout covers timers and a queued request wakes the loop at once;
    /// socket data has no wake-up hook here, so this bounds the latency of
    /// updates that arrive unasked (a new message).
    const MAX_IDLE: f64 = 1.0;
    /// Longest gap while a page command waits on TDLib (a download, a send):
    /// its answer arrives over the socket in many replies (a file in parts),
    /// so drain often.
    const MAX_BUSY: f64 = 0.02;

    static IN_FLIGHT: AtomicUsize = AtomicUsize::new(0);
    static TRANSFERS: AtomicUsize = AtomicUsize::new(0);

    /// How many files TDLib is uploading or downloading. A big file goes in
    /// many parts, each a network round trip, and an upload keeps going
    /// after the command that started it has returned: while any file moves
    /// the loop drains as often as while a command waits.
    pub(crate) fn set_transfers(active: usize) {
        TRANSFERS.store(active, Ordering::SeqCst);
    }

    /// Held while a page command runs; the receive loop drains faster then.
    pub struct Busy;

    impl Busy {
        pub fn start() -> Self {
            IN_FLIGHT.fetch_add(1, Ordering::SeqCst);
            Busy
        }
    }

    impl Drop for Busy {
        fn drop(&mut self) {
            IN_FLIGHT.fetch_sub(1, Ordering::SeqCst);
        }
    }

    thread_local! {
        /// Notified when a request is queued for TDLib.
        static REQUEST_QUEUED: Rc<tokio::sync::Notify> = Rc::new(tokio::sync::Notify::new());
    }

    fn request_queued() {
        REQUEST_QUEUED.with(|queued| queued.notify_one());
    }
    /// Drain at most this many payloads before yielding to the browser.
    const BATCH: usize = 64;

    /// Runs `handle` for every TDLib payload, forever, on the JS event loop.
    pub(crate) fn spawn_receiver(handle: impl FnMut(String) + 'static) {
        let handle = Rc::new(RefCell::new(handle));
        // Without this, each request would wait out the loop's sleep: a chat
        // list read one `getChat` at a time cost ~30 ms per chat.
        tdlib_rs::set_send_waker(request_queued);
        let queued = REQUEST_QUEUED.with(Rc::clone);
        wasm_bindgen_futures::spawn_local(async move {
            loop {
                let handle = Rc::clone(&handle);
                let drained = blocking(move || {
                    tdlib_rs::flush_sends();
                    let mut drained = 0;
                    while drained < BATCH {
                        let Some(payload) = tdlib_rs::receive_payload(0.0) else {
                            break;
                        };
                        (handle.borrow_mut())(payload);
                        drained += 1;
                    }
                    drained
                })
                .await;
                let cap = if IN_FLIGHT.load(Ordering::SeqCst) > 0
                    || TRANSFERS.load(Ordering::SeqCst) > 0
                {
                    MAX_BUSY
                } else {
                    MAX_IDLE
                };
                let wait = if drained == BATCH {
                    0.0
                } else {
                    tdlib_rs::main_timeout().clamp(0.0, cap) * 1000.0
                };
                tokio::select! {
                    () = sleep(Duration::from_millis(wait as u64)) => {}
                    () = queued.notified() => {}
                }
            }
        });
    }
}
