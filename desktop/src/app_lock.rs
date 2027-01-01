//! The app lock (`web/src/appLock.ts`) as the desktop's notifications see it.
//! While the app is locked they say only that something came. The page says
//! how the lock stands; until it has, the app counts as locked, since it
//! opens shut, and whether words are hidden then is kept in `app-lock.json`.

use std::path::PathBuf;
use std::sync::Mutex;

use tauri::Manager;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct State {
    /// A lock is set, and names and text are not to show while it is shut.
    hides: bool,
    locked: bool,
}

static STATE: Mutex<State> = Mutex::new(State {
    hides: false,
    locked: true,
});

fn state<T>(work: impl FnOnce(&mut State) -> T) -> T {
    work(
        &mut STATE
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()),
    )
}

fn path(app: &tauri::AppHandle) -> Option<PathBuf> {
    Some(app.path().app_data_dir().ok()?.join("app-lock.json"))
}

/// Takes what was kept, before any notification.
pub(crate) fn start(app: &tauri::AppHandle) {
    let kept = path(app).and_then(|path| std::fs::read_to_string(path).ok());
    state(|state| state.hides = kept.as_deref().map(str::trim) == Some("true"));
}

/// The page's word on it, at its start and with each change.
#[tauri::command]
pub(crate) async fn desktop_lock_state(
    app: tauri::AppHandle,
    hides: bool,
    locked: bool,
) -> Result<(), String> {
    let before = state(|state| std::mem::replace(state, State { hides, locked }));
    if before.hides != hides {
        if let Some(path) = path(&app) {
            let kept = if hides { "true" } else { "false" };
            std::fs::write(path, kept)
                .map_err(|error| format!("Could not keep the lock's setting: {error}"))?;
        }
    }
    if hides && locked {
        #[cfg(feature = "mock-network")]
        crate::mock::words_hidden();
        #[cfg(target_os = "linux")]
        crate::bus::hide_words().await;
    }
    Ok(())
}

/// A notification's title and line: its own, or while the app is locked the
/// bare ones.
#[cfg_attr(
    not(any(target_os = "linux", feature = "mock-network")),
    allow(dead_code)
)]
pub(crate) fn words(opens: &str, title: &str, line: &str) -> (String, String) {
    said(state(|state| *state), opens, title, line)
}

/// Whether a notification may show whom it is from now.
#[cfg_attr(not(desktop), allow(dead_code))]
pub(crate) fn names() -> bool {
    state(|state| !(state.hides && state.locked))
}

fn said(state: State, opens: &str, title: &str, line: &str) -> (String, String) {
    if state.hides && state.locked {
        bare(opens)
    } else {
        (title.to_owned(), line.to_owned())
    }
}

/// That something came, and not from whom.
pub(crate) fn bare(opens: &str) -> (String, String) {
    let line = if opens.starts_with("reminder:") {
        "Reminder"
    } else {
        "New message"
    };
    ("CRM Chat".to_owned(), crate::language::say(line))
}

#[cfg(test)]
mod tests {
    use super::{said, State};

    #[test]
    fn a_locked_app_names_nobody() {
        let told = |title: &str, line: &str| (title.to_owned(), line.to_owned());
        let say = |hides, locked, opens| said(State { hides, locked }, opens, "Ann", "Hello");
        assert_eq!(say(true, true, "a:1"), told("CRM Chat", "New message"));
        assert_eq!(say(true, true, "reminder:3"), told("CRM Chat", "Reminder"));
        // Open, or the person chose to see them.
        assert_eq!(say(true, false, "a:1"), told("Ann", "Hello"));
        assert_eq!(say(false, true, "a:1"), told("Ann", "Hello"));
    }
}
