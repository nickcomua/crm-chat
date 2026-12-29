//! Opens TDLib, keeps it busy and ends the program while the receive thread
//! still runs, as the app does when the person quits. For a loop that counts
//! how often that ends in a crash; no account, no network.
//! `exit_check <ms before the end> [asking] [late] [ending] [slow]`: with `asking`,
//! tasks ask TDLib without waiting for answers, as the app's timers do until its last
//! moment; with `late`, a client is made at the last moment; with `ending`, TDLib is ended first, as the app
//! does; with `slow`, the program takes 200 ms to end once TDLib's statics
//! are gone, as one with more to tidy does.
use std::ffi::{c_char, c_int, CStr};

unsafe extern "C" {
    fn atexit(hook: extern "C" fn()) -> c_int;
    fn td_set_log_message_callback(
        level: c_int,
        callback: Option<extern "C" fn(c_int, *const c_char)>,
    );
}

/// Runs after TDLib's statics are gone: what is registered first runs last.
extern "C" fn linger() {
    std::thread::sleep(std::time::Duration::from_millis(200));
}

/// What TDLib says before it aborts, and on which thread: one of its own has
/// the name of the thread that made it.
extern "C" fn fatal(_level: c_int, message: *const c_char) {
    use std::io::Write;
    let thread = std::fs::read_to_string("/proc/thread-self/comm").unwrap_or_default();
    let message = unsafe { CStr::from_ptr(message) }.to_string_lossy();
    let told = format!("fatal on {}: {}\n", thread.trim(), message.trim());
    let _ = std::io::stderr().write_all(told.as_bytes());
}

#[allow(clippy::disallowed_methods)]
fn main() {
    let has = |word: &str| std::env::args().any(|arg| arg == word);
    if has("slow") {
        unsafe { atexit(linger) };
    }
    unsafe { td_set_log_message_callback(0, Some(fatal)) };
    let wait = std::env::args().nth(1).and_then(|ms| ms.parse().ok());
    let asking = has("asking");
    let dir = std::env::temp_dir().join(format!("crm-chat-exit-{}", std::process::id()));
    let client = crm_chat_telegram::Client::open(dir.clone()).expect("opens");
    let busy = tdlib_rs::create_client();
    let runtime = tokio::runtime::Runtime::new().expect("a runtime");
    for _ in 0..4 {
        runtime.spawn(async move {
            loop {
                let answer = tdlib_rs::functions::get_option("version".into(), busy);
                if asking {
                    let _ = tokio::time::timeout(std::time::Duration::from_millis(1), answer).await;
                } else {
                    let _ = answer.await;
                }
            }
        });
    }
    std::thread::sleep(std::time::Duration::from_millis(wait.unwrap_or(50)));
    if has("late") {
        let late = tdlib_rs::create_client();
        runtime.spawn(tdlib_rs::functions::get_option("version".into(), late));
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let _ = std::fs::remove_dir_all(dir);
    std::mem::forget((client, runtime));
    // As the app does (desktop/src/lib.rs); without, the hook has to do.
    if has("ending") {
        crm_chat_telegram::quit::end();
    }
    std::process::exit(0);
}
