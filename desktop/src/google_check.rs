//! The browser window Google's own check (BotGuard) runs in for Google
//! Messages (`crates/gmessages/src/check.rs`): a login window of the app
//! (`login_window.rs`) on a page of messages.google.com, that nobody has to do
//! anything in. It is on screen for the seconds it takes: over the app on
//! Android, beside it on the desktop. Out of sight, WebKit gives its page no
//! size at all, which no browser in use has.
//!
//! On the desktop it is a window of the very browser the account logged in to
//! Google in, whose profile the network keeps (`crates/gmessages/src/profile.rs`),
//! brought up to the newest cookies. On Android it is a clean one with those
//! cookies. Like a login's, the window has none of the shell's commands and
//! goes to Google only.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use crm_chat_gmessages::{CheckPage, CheckState, CheckWindow, Checked, CHECK_PAGES};
use crm_chat_network::{async_trait, BrowserIdentity};

use crate::login_window::{self, Device, Kept, LoginPage, LoginWindow};

pub(crate) const PAGE: LoginPage = LoginPage {
    label: "googlemessages-check-login-",
    title: "Google's check",
    page: CHECK_PAGES[0],
    sites: &["google.com"],
};

/// How long a page may take to be there before the next one is tried.
const PAGE_WAIT: Duration = Duration::from_secs(12);
/// How long the check may take on it.
const CHECK_WAIT: Duration = Duration::from_secs(40);
const LOOK: Duration = Duration::from_millis(500);

static APP: OnceLock<tauri::AppHandle> = OnceLock::new();

/// The app has windows from now on.
pub(crate) fn start(app: &tauri::AppHandle) {
    let _ = APP.set(app.clone());
}

pub(crate) struct Windows;

#[async_trait]
impl CheckWindow for Windows {
    async fn check(&self, page: CheckPage) -> Result<Checked, String> {
        let app = APP.get().ok_or("the app is not open")?;
        // The window answers from its own thread.
        tauri::async_runtime::spawn_blocking(move || run(app, &page))
            .await
            .map_err(|error| error.to_string())?
    }
}

/// Tries the login to Google kept in `data`, an app's data directory, in an
/// app that is only the window above (`examples/google-self-test.rs`).
#[cfg(target_os = "linux")]
pub fn self_test(data: std::path::PathBuf, mint_only: bool) -> String {
    use std::sync::{Arc, Mutex};
    use tauri::RunEvent;

    const NOT_RUN: &str = "FAIL code=none stage=no-window";
    // Two browsers in one profile would spoil it.
    if !tauri::async_runtime::block_on(crate::bus::alone(&data)) {
        return "FAIL code=none stage=the-app-is-open".to_owned();
    }
    let root = data.join(crate::kit_networks::GOOGLE_MESSAGES);
    let mut context = crate::context();
    context.config_mut().app.windows.clear();
    let said = Arc::new(Mutex::new(NOT_RUN.to_owned()));
    let says = Arc::clone(&said);
    let app = tauri::Builder::default()
        .setup(move |app| {
            start(app.handle());
            crate::webgl::guard(app);
            let app = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let outcome =
                    crm_chat_gmessages::self_test(&root, Arc::new(Windows), mint_only).await;
                *says.lock().expect("the outcome") = outcome.to_string();
                app.exit(0);
            });
            Ok(())
        })
        .build(context);
    let Ok(app) = app else {
        return NOT_RUN.to_owned();
    };
    app.run_return(|_, event| {
        // Its only window closes before the outcome is there.
        if let RunEvent::ExitRequested {
            code: None, api, ..
        } = event
        {
            api.prevent_exit();
        }
    });
    let said = said.lock().expect("the outcome").clone();
    said
}

fn run(app: &tauri::AppHandle, page: &CheckPage) -> Result<Checked, String> {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let id = COUNT.fetch_add(1, Ordering::Relaxed).to_string();
    let device = Device {
        user: String::new(),
        cookies: page.cookies.clone(),
    };
    let kept = page.profile.clone().map(|profile| Kept {
        profile,
        without: &[],
    });
    PAGE.open_kept(app, &id, Some(device), kept)?;
    let window = LoginWindow::get(app, &PAGE, &id)?.ok_or("its window did not open")?;
    PAGE.expect(&id, None);
    let checked = watch(&window, page);
    window.close();
    checked
}

fn watch(window: &LoginWindow, page: &CheckPage) -> Result<Checked, String> {
    let look = || login_window::ask::<Option<CheckState>>(window, &page.script);
    let go = |url: &str| {
        login_window::ask::<bool>(window, &crate::trait_login::go_script(url)).map(drop)
    };
    let state = follow(look, go, std::thread::sleep)?;
    let mut cookies = Vec::new();
    for site in &page.cookie_sites {
        let found = window.cookies(&format!("https://{site}/"))?;
        cookies.extend(found.into_iter().map(crate::trait_login::cookie));
    }
    let identity = crate::messenger_login::browser(window)?;
    Ok(Checked {
        state,
        cookies,
        identity: identity.map_or_else(unknown, |browser| BrowserIdentity {
            user_agent: browser.user_agent,
            client_hints: browser.client_hints,
            accept_language: browser.accept_language,
            time_zone: String::new(),
        }),
    })
}

fn unknown() -> BrowserIdentity {
    BrowserIdentity {
        user_agent: String::new(),
        client_hints: Vec::new(),
        accept_language: String::new(),
        time_zone: String::new(),
    }
}

/// Looks until the check is over. A page that does not come gives its place
/// to the next one; a check that has begun is not begun again elsewhere.
fn follow(
    look: impl Fn() -> Result<Option<Option<CheckState>>, String>,
    go: impl Fn(&str) -> Result<(), String>,
    wait: impl Fn(Duration),
) -> Result<CheckState, String> {
    let mut next = CHECK_PAGES[1..].iter();
    let (mut waited, mut begun) = (Duration::ZERO, false);
    loop {
        let asked = Instant::now();
        match look()?.flatten() {
            Some(state) if state.over() => return Ok(state),
            Some(_) if !begun => (begun, waited) = (true, Duration::ZERO),
            _ => {}
        }
        if waited >= if begun { CHECK_WAIT } else { PAGE_WAIT } {
            if begun {
                return Err("it took too long".to_owned());
            }
            let page = next
                .next()
                .ok_or("Google's page did not open. Its login may have ended")?;
            go(page)?;
            waited = Duration::ZERO;
        }
        wait(LOOK);
        waited += LOOK + asked.elapsed();
    }
}

#[cfg(all(test, target_os = "linux"))]
#[path = "google_check_tests.rs"]
mod made_up_google;

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;

    fn state(name: &str) -> CheckState {
        serde_json::from_value(serde_json::json!({ "state": name })).expect("a state")
    }

    /// Follows windows that answer `looks` in turn, the last one for good.
    /// Answers how it ended, the pages gone to, and how often it looked.
    fn followed(looks: &[Option<&str>]) -> (Result<CheckState, String>, Vec<String>, usize) {
        let (count, went) = (Cell::new(0), RefCell::new(Vec::new()));
        let look = || {
            let at = count.replace(count.get() + 1).min(looks.len() - 1);
            Ok(Some(looks[at].map(state)))
        };
        let go = |url: &str| {
            went.borrow_mut().push(url.to_owned());
            Ok(())
        };
        let end = follow(look, go, |_| {});
        (end, went.into_inner(), count.get())
    }

    #[test]
    fn a_check_is_followed_to_its_end() {
        let (end, went, looks) = followed(&[None, Some("busy"), Some("busy"), Some("done")]);
        assert_eq!((end, went.len(), looks), (Ok(state("done")), 0, 4));
        let (end, ..) = followed(&[Some("failed")]);
        assert_eq!(end, Ok(state("failed")));
    }

    #[test]
    fn a_page_that_does_not_show_gives_way_to_the_next_and_then_it_ends() {
        let (end, went, looks) = followed(&[None]);
        assert!(end.unwrap_err().contains("did not open"));
        assert_eq!(went, [CHECK_PAGES[1]]);
        assert!(looks < 60, "{looks}");
        let (end, went, looks) = followed(&[Some("busy")]);
        assert!(end.unwrap_err().contains("too long"));
        assert!(went.is_empty() && looks < 90, "{looks}");
    }

    #[test]
    fn the_window_goes_to_google_only_and_says_what_browser_it_is() {
        for page in CHECK_PAGES {
            assert!(PAGE.allows(&page.parse().expect("url")));
        }
        let other = "https://google.com.example.org/".parse().expect("url");
        assert!(!PAGE.allows(&other));
        assert!(!PAGE.takes_the_person() && !PAGE.asks_for_desktop_site());
        assert!(crate::trait_login::GOOGLE_MESSAGES.takes_the_person());
        assert!(!crate::trait_login::GOOGLE_MESSAGES.owns("googlemessages-check-login-0"));
    }
}
