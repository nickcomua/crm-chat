//! The browser window Google's own check (BotGuard) runs in for Google
//! Messages (`crates/gmessages/src/check.rs`): a login window of the app
//! (`login_window.rs`) on a page of messages.google.com, with the account's
//! cookies, that nobody has to do anything in. It is hidden on the desktop;
//! on Android it covers the app for the seconds it takes.
//!
//! Like a login's, the window has none of the shell's commands, goes to
//! Google only and keeps nothing.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use crm_chat_gmessages::{CheckPage, CheckState, CheckWindow, Checked, CHECK_PAGES};
use crm_chat_network::{async_trait, BrowserIdentity, WindowCookie};

use crate::login_window::{self, Device, LoginPage, LoginWindow};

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

fn run(app: &tauri::AppHandle, page: &CheckPage) -> Result<Checked, String> {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let id = COUNT.fetch_add(1, Ordering::Relaxed).to_string();
    let device = Device {
        user: String::new(),
        cookies: page.cookies.iter().map(set_cookie).collect(),
    };
    PAGE.open(app, &id, Some(device))?;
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

/// A kept cookie, for the window.
fn set_cookie(cookie: &WindowCookie) -> tauri::webview::Cookie<'static> {
    let mut set = tauri::webview::Cookie::build((cookie.name.clone(), cookie.value.clone()))
        .path(cookie.path.clone())
        .secure(cookie.secure)
        .http_only(cookie.http_only);
    // Android sets each on the page it opens, so the page's own need none;
    // some (`__Host-…`) may name none.
    let own = PAGE.page[8..].starts_with(&format!("{}/", cookie.domain));
    if !(cfg!(target_os = "android") && own) {
        set = set.domain(cookie.domain.clone());
    }
    if let Some(at) = cookie
        .expires
        .and_then(|at| time::OffsetDateTime::from_unix_timestamp(at).ok())
    {
        set = set.expires(at);
    }
    set.build()
}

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
        assert!(PAGE.hidden() && !PAGE.asks_for_desktop_site());
        assert!(!crate::trait_login::GOOGLE_MESSAGES.hidden());
        assert!(!crate::trait_login::GOOGLE_MESSAGES.owns("googlemessages-check-login-0"));
    }

    #[test]
    fn the_accounts_cookies_go_to_their_own_places() {
        let kept = WindowCookie {
            name: "SID".into(),
            value: "x".into(),
            domain: ".google.com".into(),
            path: "/".into(),
            expires: Some(4_000_000_000),
            secure: true,
            http_only: true,
        };
        let set = set_cookie(&kept);
        assert_eq!(set.domain(), Some("google.com"));
        assert!(set.to_string().contains("google.com"));
        assert_eq!((set.secure(), set.http_only()), (Some(true), Some(true)));
        assert!(set.expires_datetime().is_some());
    }
}
