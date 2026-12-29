//! The browser window Google's own check (BotGuard) runs in for Google
//! Messages (`crates/gmessages/src/check.rs`).
//!
//! At a login the person is there, and the check looks at just that: whether
//! somebody sees the page and has touched it. So it runs on Messages for web
//! itself, in the login window, which stays open for it ([`hold`]): the window
//! says what it is for, and the result is made once they have clicked in the
//! page. Nothing here clicks for them, or tells the page that they did.
//!
//! A renewal comes by itself, with nobody asked: the same in a window of its
//! own, that is on screen for the seconds it takes and leaves the person where
//! they are. That is the weaker way: the check sees that nobody touched it.
//!
//! On the desktop the browser is the one the account logged in to Google in,
//! whose profile the network keeps (`crates/gmessages/src/profile.rs`), brought
//! up to the newest cookies. On Android it is a clean one with those cookies.
//! Like a login's, the window has none of the shell's commands and goes to
//! Google only.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use crm_chat_gmessages::{CheckPage, CheckState, CheckWindow, Checked, NoCheck};
use crm_chat_network::{async_trait, BrowserIdentity};

use crate::login_window::{Device, Kept, LoginPage, LoginWindow};

/// The window with nobody asked. Its page is the check's ([`CheckPage::pages`]).
pub(crate) const PAGE: LoginPage = LoginPage {
    label: "googlemessages-check-login-",
    title: "Google's check",
    page: "about:blank",
    sites: &["google.com"],
};

/// The window for the person, where the login's own is not there any more.
pub(crate) const FOR_PERSON: LoginPage = LoginPage {
    label: "googlemessages-click-login-",
    title: "Click once in Google's page",
    page: "about:blank",
    sites: crate::trait_login::GOOGLE_MESSAGES.sites,
};

/// What the window says above the page.
#[cfg(target_os = "linux")]
const WHAT_FOR: &str = "One more step: Google checks here that a person is logging in. Click once on an empty place in the page below. The window then closes by itself. Do not pair or scan anything on this page: CRM Chat does that.";

/// How long a page may take to be there before the next one is tried.
const PAGE_WAIT: Duration = Duration::from_secs(12);
/// How long the check may take on it.
const CHECK_WAIT: Duration = Duration::from_secs(40);
/// How long the person may take to click.
const PERSON_WAIT: Duration = Duration::from_secs(5 * 60);
const LOOK: Duration = Duration::from_millis(500);

static APP: OnceLock<tauri::AppHandle> = OnceLock::new();

/// The app has windows from now on.
pub(crate) fn start(app: &tauri::AppHandle) {
    let _ = APP.set(app.clone());
}

/// The login windows that stay open for the check: which login's is of which
/// browser profile.
#[cfg(target_os = "linux")]
static HELD: std::sync::Mutex<Vec<(std::path::PathBuf, String)>> =
    std::sync::Mutex::new(Vec::new());

/// The login window of `id`, of the browser `profile`, is left open for the
/// check once the login at Google is through.
#[cfg(target_os = "linux")]
pub(crate) fn hold(profile: &std::path::Path, id: &str) {
    let mut held = HELD
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    held.retain(|(of, _)| of != profile);
    held.push((profile.to_owned(), id.to_owned()));
}

/// The login window left open for the check of `page`, if it still is.
#[cfg(target_os = "linux")]
fn held(app: &tauri::AppHandle, page: &CheckPage) -> Option<(LoginPage, String)> {
    let profile = page.profile.as_ref().filter(|_| page.person)?;
    let mut held = HELD
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let at = held.iter().position(|(of, _)| of == profile)?;
    let (_, id) = held.swap_remove(at);
    let login = crate::trait_login::GOOGLE_MESSAGES;
    let open = LoginWindow::get(app, &login, &id).ok().flatten();
    open.map(|_| (login, id))
}

pub(crate) struct Windows;

#[async_trait]
impl CheckWindow for Windows {
    async fn check(&self, page: CheckPage) -> Result<Checked, NoCheck> {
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
pub fn self_test(data: std::path::PathBuf, how: crm_chat_gmessages::Try) -> String {
    use std::sync::{Arc, Mutex};
    use tauri::RunEvent;

    const NOT_RUN: &str = "FAIL code=none stage=no-window";
    // Two browsers in one profile would spoil it.
    if !tauri::async_runtime::block_on(crate::bus::alone(&data, &[])) {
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
                let outcome = crm_chat_gmessages::self_test(&root, Arc::new(Windows), how).await;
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

/// A window at work on a check.
struct Shown {
    window: LoginWindow,
    login: LoginPage,
    id: String,
    /// What the page said last of how the check stands.
    #[cfg(target_os = "linux")]
    said: std::sync::Arc<std::sync::Mutex<Option<String>>>,
}

#[cfg(target_os = "linux")]
impl Shown {
    /// The login's window, or a new one, with the script to run in its pages.
    /// By WebKit's own way to give a page a script and hear from it: one that
    /// the app evaluates counts as a gesture of the person's, which the check
    /// would then see though nobody was there.
    fn new(app: &tauri::AppHandle, page: &CheckPage) -> Result<Self, String> {
        let there = held(app, page);
        let kept = there.is_some();
        let (login, id) = there.unwrap_or_else(|| (page_for(page), next()));
        if !kept {
            open(app, &login, &id, page)?;
        }
        let window = LoginWindow::get(app, &login, &id)?.ok_or("its window did not open")?;
        let said = std::sync::Arc::default();
        let shown = Self {
            window,
            login,
            id,
            said: std::sync::Arc::clone(&said),
        };
        let ready = || {
            let window = &shown.window;
            if kept {
                window.take_cookies(page.cookies.clone())?;
            }
            window.run_in_pages(
                crm_chat_gmessages::CHECK_LISTENER,
                &page.script,
                "https://messages.google.com/*",
                move |news| *said.lock().expect("no holder panics") = Some(news),
            )?;
            if page.person {
                window.say(FOR_PERSON.title, WHAT_FOR)?;
            }
            window.go(page.pages()[0])
        };
        if let Err(error) = ready() {
            shown.window.close();
            return Err(error);
        }
        Ok(shown)
    }

    fn look(&self) -> Result<Option<CheckState>, String> {
        let said = self.said.lock().expect("no holder panics");
        Ok(said
            .as_deref()
            .and_then(|news| serde_json::from_str(news).ok()))
    }

    fn go(&self, url: &str) -> Result<(), String> {
        self.window.go(url)?;
        *self.said.lock().expect("no holder panics") = None;
        Ok(())
    }
}

/// Elsewhere the script is evaluated in the page, again and again.
#[cfg(not(target_os = "linux"))]
impl Shown {
    fn new(app: &tauri::AppHandle, page: &CheckPage) -> Result<Self, String> {
        let (mut login, id) = (page_for(page), next());
        login.page = page.pages()[0];
        open(app, &login, &id, page)?;
        let window = LoginWindow::get(app, &login, &id)?.ok_or("its window did not open")?;
        Ok(Self { window, login, id })
    }

    fn look(&self, page: &CheckPage) -> Result<Option<CheckState>, String> {
        let said = crate::login_window::ask::<Option<CheckState>>(&self.window, &page.script)?;
        Ok(said.flatten())
    }

    fn go(&self, url: &str) -> Result<(), String> {
        self.window.go(url)
    }
}

fn next() -> String {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    COUNT.fetch_add(1, Ordering::Relaxed).to_string()
}

fn page_for(page: &CheckPage) -> LoginPage {
    if page.person {
        FOR_PERSON
    } else {
        PAGE
    }
}

fn open(
    app: &tauri::AppHandle,
    login: &LoginPage,
    id: &str,
    page: &CheckPage,
) -> Result<(), String> {
    let device = Device {
        user: String::new(),
        cookies: page.cookies.clone(),
    };
    let kept = page.profile.clone().map(|profile| Kept {
        profile,
        without: &[],
    });
    login.open_kept(app, id, Some(device), kept)?;
    login.expect(id, None);
    Ok(())
}

fn run(app: &tauri::AppHandle, page: &CheckPage) -> Result<Checked, NoCheck> {
    let shown = Shown::new(app, page)?;
    let checked = watch(app, &shown, page);
    shown.window.close();
    checked
}

fn watch(app: &tauri::AppHandle, shown: &Shown, page: &CheckPage) -> Result<Checked, NoCheck> {
    let look = || {
        if LoginWindow::get(app, &shown.login, &shown.id)?.is_none() {
            let why = "its window was closed before it was through".to_owned();
            return Err(if page.person {
                NoCheck::Person(why)
            } else {
                NoCheck::Window(why)
            });
        }
        #[cfg(target_os = "linux")]
        return Ok(shown.look()?);
        #[cfg(not(target_os = "linux"))]
        Ok(shown.look(page)?)
    };
    let (state, on) = follow(page, look, |url| shown.go(url), std::thread::sleep)?;
    let window = &shown.window;
    let mut cookies = Vec::new();
    for site in &page.cookie_sites {
        let found = window.cookies(&format!("https://{site}/"))?;
        cookies.extend(found.into_iter().map(crate::trait_login::cookie));
    }
    // This one is evaluated in the page: only now that the result is there.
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
        page: on,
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

/// Looks until the check is over, and answers which page it was on. A page
/// that does not come, or where the check fails, gives its place to the next
/// one; not once the person has been asked to click, which they are once.
fn follow(
    page: &CheckPage,
    look: impl Fn() -> Result<Option<CheckState>, NoCheck>,
    go: impl Fn(&str) -> Result<(), String>,
    wait: impl Fn(Duration),
) -> Result<(CheckState, &'static str), NoCheck> {
    let [mut on, second] = page.pages();
    let mut next = Some(second);
    // How the page before ended: a window may still say so for a moment.
    let mut left = None;
    let (mut waited, mut begun, mut asked, mut waits) = (Duration::ZERO, false, false, false);
    loop {
        let looked = Instant::now();
        let state = look()?.filter(|state| left.as_ref() != Some(state));
        let mut leave = false;
        if let Some(state) = state {
            if state.over() {
                if asked || next.is_none() || !state.may_run_elsewhere() {
                    return Ok((state, on));
                }
                left = Some(state);
                leave = true;
            } else if !begun || state.waits() != waits {
                (begun, waits, waited) = (true, state.waits(), Duration::ZERO);
                asked |= waits;
            }
        }
        let limit = match (begun, waits) {
            (false, _) => PAGE_WAIT,
            (true, false) => CHECK_WAIT,
            (true, true) => PERSON_WAIT,
        };
        if leave || waited >= limit {
            if waits {
                return Err(NoCheck::Person("nobody clicked in its window".to_owned()));
            }
            let Some(page) = next.take().filter(|_| !asked) else {
                return match left {
                    Some(state) if !begun => Ok((state, on)),
                    _ if begun => Err("it took too long".into()),
                    _ => Err("Google's page did not open. Its login may have ended".into()),
                };
            };
            go(page)?;
            on = page;
            (begun, waited) = (false, Duration::ZERO);
        }
        wait(LOOK);
        waited += LOOK + looked.elapsed();
    }
}

#[cfg(all(test, target_os = "linux"))]
#[path = "google_check_tests.rs"]
mod made_up_google;

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    fn state(name: &str) -> CheckState {
        let (state, step) = name.split_once(' ').unwrap_or((name, ""));
        serde_json::from_value(serde_json::json!({ "state": state, "step": step }))
            .expect("a state")
    }

    fn check(person: bool) -> CheckPage {
        CheckPage {
            cookies: Vec::new(),
            profile: None,
            cookie_sites: Vec::new(),
            script: String::new(),
            person,
        }
    }

    type End = Result<(CheckState, &'static str), NoCheck>;

    /// Follows windows that answer in turn, on the first page and on the
    /// second, the last one for good. Answers how it ended, how often it went
    /// on to the second page, and how often it looked.
    fn followed(person: bool, first: &[&str], second: &[&str]) -> (End, usize, usize) {
        let (count, at, went) = (Cell::new(0), Cell::new(0), Cell::new(0));
        let look = || {
            count.set(count.get() + 1);
            let looks = if went.get() == 0 { first } else { second };
            let name = looks[at.replace(at.get() + 1).min(looks.len() - 1)];
            Ok((!name.is_empty()).then(|| state(name)))
        };
        let page = check(person);
        let go = |url: &str| {
            assert_eq!(url, page.pages()[1]);
            at.set(0);
            went.set(went.get() + 1);
            Ok(())
        };
        let end = follow(&page, look, go, |_| {});
        (end, went.get(), count.get())
    }

    #[test]
    fn a_check_is_followed_to_its_end() {
        let [real, data] = check(true).pages();
        let (end, went, looks) = followed(true, &["", "busy", "waiting", "busy", "done"], &[]);
        assert_eq!((end, went, looks), (Ok((state("done"), real)), 0, 5));
        // Where it fails, on the other page; without a login, nowhere.
        let (end, went, _) = followed(true, &["busy", "failed load"], &["busy", "done"]);
        assert_eq!((end, went), (Ok((state("done"), data)), 1));
        let (end, went, _) = followed(true, &["failed account"], &[]);
        assert_eq!((end, went), (Ok((state("failed account"), real)), 0));
        // The window may still show the page it leaves.
        let (end, went, _) = followed(false, &["failed run"], &["failed run", "busy", "done"]);
        assert!(end.is_ok_and(|(end, _)| end == state("done")) && went == 1);
        let (end, went, _) = followed(false, &["failed run"], &["failed run"]);
        assert!(end.is_ok_and(|(end, _)| end == state("failed run")) && went == 1);
        // The person is asked to click once.
        let (end, went, _) = followed(true, &["waiting", "failed run"], &[]);
        assert_eq!((end, went), (Ok((state("failed run"), real)), 0));
    }

    #[test]
    fn a_page_that_does_not_show_gives_way_to_the_next_and_then_it_ends() {
        let text = |end: End| match end.unwrap_err() {
            NoCheck::Window(why) => why,
            NoCheck::Person(why) => panic!("nobody was asked: {why}"),
        };
        let (end, went, looks) = followed(false, &[""], &[""]);
        assert!(text(end).contains("did not open"));
        assert!(went == 1 && looks < 60, "{looks}");
        let (end, went, looks) = followed(false, &["busy"], &["busy"]);
        assert!(text(end).contains("too long"));
        assert!(went == 1 && looks < 180, "{looks}");
        let (end, went, _) = followed(true, &["waiting", "busy"], &[]);
        assert!(text(end).contains("too long") && went == 0);
    }

    #[test]
    fn a_person_who_does_not_click_ends_it() {
        let (end, went, looks) = followed(true, &["busy", "waiting"], &[]);
        assert!(matches!(end, Err(NoCheck::Person(why)) if why.contains("nobody clicked")));
        assert!(went == 0 && looks > 500, "{looks}");
    }

    #[test]
    fn the_window_goes_to_google_only_and_says_what_browser_it_is() {
        for (login, person) in [(&PAGE, false), (&FOR_PERSON, true)] {
            for page in check(person).pages() {
                assert!(login.allows(&page.parse().expect("url")));
            }
            let other = "https://google.com.example.org/".parse().expect("url");
            assert!(!login.allows(&other));
            assert_eq!(login.takes_the_person(), person);
            assert!(!login.asks_for_desktop_site());
        }
        assert!(crate::trait_login::GOOGLE_MESSAGES.takes_the_person());
        assert!(!crate::trait_login::GOOGLE_MESSAGES.owns("googlemessages-check-login-0"));
    }
}
