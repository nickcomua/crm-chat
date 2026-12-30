//! Reminders and snoozed chats (`crm_chat_core::LaterFile`) in the desktop
//! and Android shells. The page reads and changes them (`later`,
//! `later_change`). At a reminder's time the desktop shows a notification
//! of its own (`watch`); Android's alarm asks for the due ones
//! (`push.rs`, `dueReminders`; `Reminders.kt`). One that was missed while
//! the app was closed shows at the next start. Texts to send later go from
//! here too, while the app runs (`send_due`).

use std::path::Path;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use crm_chat_core::{Later, LaterChange, LaterFile, LaterSend, Reminder, SendOptions};
use crm_chat_share::Hub as _;
use tauri::Manager;

/// The clock, in Unix seconds. A test build can move it on
/// (`test_advance_clock`, `mock.rs`).
pub(crate) fn now() -> i64 {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|past| i64::try_from(past.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or_default();
    #[cfg(feature = "mock-network")]
    let now = now + crate::mock::CLOCK_AHEAD.load(std::sync::atomic::Ordering::SeqCst);
    now
}

fn file(app: &tauri::AppHandle) -> Result<LaterFile, String> {
    let data = app
        .path()
        .app_data_dir()
        .map_err(|_| "could not resolve the app's data directory".to_owned())?;
    Ok(LaterFile::new(&data))
}

/// What is put off on this device.
#[tauri::command]
pub(crate) async fn later(app: tauri::AppHandle) -> Result<Later, String> {
    file(&app)?.read(now())
}

/// Changes it; answers what is put off now.
#[tauri::command]
pub(crate) async fn later_change(
    app: tauri::AppHandle,
    change: LaterChange,
) -> Result<Later, String> {
    let later = file(&app)?.change(change, now())?;
    CHANGED.notify_one();
    SENDS_CHANGED.notify_one();
    Ok(later)
}

/// Wakes `watch`: a reminder was set or forgotten.
pub(crate) static CHANGED: tokio::sync::Notify = tokio::sync::Notify::const_new();

/// The chat (or `reminder:<id>`) of a clicked notification, until the page
/// takes it.
static NOTIFIED: Mutex<String> = Mutex::new(String::new());

/// What a clicked notification opens, once; "" when there is none.
/// (Android's page asks its own bridge, `takeChat`.)
#[tauri::command]
pub(crate) async fn take_notified_chat() -> String {
    std::mem::take(
        &mut *NOTIFIED
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()),
    )
}

/// How the page and the notifications name a reminder where they name a
/// chat (`takeNotifiedChat` in web/src/commands.ts, `Reminders.kt`).
pub(crate) fn token(reminder: &Reminder) -> String {
    format!("reminder:{}", reminder.id)
}

/// Remembers what was clicked and has the page take it.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn clicked(app: &tauri::AppHandle, what: String) {
    *NOTIFIED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = what;
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.eval("document.dispatchEvent(new CustomEvent('crm:notified-chat'))");
    }
}

/// The due reminders under `data`, marked fired, and when the next one is.
pub(crate) fn due(data: &Path) -> Result<(Vec<Reminder>, Option<i64>), String> {
    LaterFile::new(data).take_due(now())
}

/// [`due`] for `Reminders.kt`, in the words its notifications show.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) fn due_json(data: &Path) -> String {
    crate::language::start(data);
    match due(data) {
        Ok((due, next)) => {
            let due = due
                .iter()
                .map(|reminder| {
                    let (title, line) = words(reminder);
                    serde_json::json!({ "opens": token(reminder), "title": title, "line": line })
                })
                .collect::<Vec<_>>();
            match next {
                Some(next) => serde_json::json!({ "due": due, "next": next }),
                None => serde_json::json!({ "due": due }),
            }
        }
        Err(error) => serde_json::json!({ "error": error }),
    }
    .to_string()
}

/// Wakes `send_due`.
pub(crate) static SENDS_CHANGED: tokio::sync::Notify = tokio::sync::Notify::const_new();

/// Sends each text at its time, for as long as the app runs, on every
/// shell. A phone may stop an app that is not open: then the text is late,
/// and the list says that it was not sent.
pub(crate) async fn send_due(app: tauri::AppHandle) {
    let Ok(file) = file(&app) else {
        return;
    };
    if let Err(error) = file.stopped_sending() {
        eprintln!("send later: {error}");
    }
    loop {
        let next = match file.take_sends(now()) {
            Ok((due, next)) => {
                let any = !due.is_empty();
                for send in due {
                    let outcome = send_one(&app, &send).await;
                    if let Err(error) = file.sent(&send.id, outcome) {
                        eprintln!("send later: {error}");
                    }
                }
                if any {
                    look_again(&app);
                }
                next
            }
            Err(error) => {
                eprintln!("send later: {error}");
                None
            }
        };
        let wait = sleep_for(next, now());
        let _ = tokio::time::timeout(wait, SENDS_CHANGED.notified()).await;
    }
}

async fn send_one(app: &tauri::AppHandle, send: &LaterSend) -> Result<(), String> {
    let network = crate::share::Shell(app.clone())
        .network(&send.network)
        .map_err(String::from)?;
    network
        .send_message(
            &send.account,
            &send.chat_id,
            &send.text,
            None,
            &SendOptions::default(),
        )
        .await
        .map(|_| ())
        .map_err(String::from)
}

/// The page reads the list again.
fn look_again(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.eval("document.dispatchEvent(new CustomEvent('crm:later'))");
    }
}

/// The longest `watch` sleeps: a computer that slept wakes with its
/// monotonic clock behind, and a reminder then waits this long at most.
const LOOK_EVERY: i64 = 30;

/// Shows each reminder at its time, for as long as the app runs.
#[cfg(desktop)]
pub(crate) async fn watch(app: tauri::AppHandle) {
    let Ok(data) = app.path().app_data_dir() else {
        return;
    };
    loop {
        let next = match due(&data) {
            Ok((due, next)) => {
                for reminder in &due {
                    show(reminder).await;
                }
                if !due.is_empty() {
                    // The page lists them as due.
                    look_again(&app);
                }
                next
            }
            Err(error) => {
                eprintln!("reminders: {error}");
                None
            }
        };
        let wait = sleep_for(next, now());
        let _ = tokio::time::timeout(wait, CHANGED.notified()).await;
    }
}

/// How long to sleep until `next`: at least a moment, at most `LOOK_EVERY`.
fn sleep_for(next: Option<i64>, now: i64) -> std::time::Duration {
    let left = next.map_or(LOOK_EVERY, |at| (at - now).clamp(0, LOOK_EVERY));
    std::time::Duration::from_secs(u64::try_from(left).unwrap_or_default())
        .max(std::time::Duration::from_millis(200))
}

/// A reminder's title and line, as its notification says them.
#[cfg_attr(not(any(target_os = "linux", target_os = "android")), allow(dead_code))]
fn words(reminder: &Reminder) -> (String, String) {
    let line = if reminder.text.trim().is_empty() {
        crate::language::say("You asked to be reminded of this chat")
    } else {
        reminder.text.clone()
    };
    (
        format!("{}: {}", crate::language::say("Reminder"), reminder.title),
        line,
    )
}

#[cfg(desktop)]
async fn show(reminder: &Reminder) {
    #[cfg(feature = "mock-network")]
    crate::mock::reminded(reminder);
    #[cfg(target_os = "linux")]
    {
        let (title, line) = words(reminder);
        if let Err(error) = crate::bus::notify(&title, &line, &token(reminder), None).await {
            // It stays in the page's list, marked due.
            eprintln!("reminders: no notification: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{sleep_for, token, words};
    use crm_chat_core::Reminder;
    use std::time::Duration;

    fn reminder(text: &str) -> Reminder {
        Reminder {
            id: "r3".into(),
            account: "a".into(),
            chat_id: "a:1".into(),
            message_id: None,
            title: "Ann".into(),
            text: text.into(),
            at: 100,
            fired: false,
        }
    }

    #[test]
    fn the_watch_sleeps_until_the_next_and_never_long() {
        assert_eq!(sleep_for(Some(110), 100), Duration::from_secs(10));
        assert_eq!(sleep_for(Some(100_000), 100), Duration::from_secs(30));
        assert_eq!(sleep_for(None, 100), Duration::from_secs(30));
        assert_eq!(sleep_for(Some(90), 100), Duration::from_millis(200));
    }

    #[test]
    fn a_reminder_says_its_message_or_its_chat() {
        assert_eq!(
            words(&reminder("call me")),
            ("Reminder: Ann".into(), "call me".into())
        );
        assert_eq!(
            words(&reminder(" ")).1,
            "You asked to be reminded of this chat"
        );
        assert_eq!(token(&reminder("")), "reminder:r3");
    }
}
