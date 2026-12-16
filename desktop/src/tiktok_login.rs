//! TikTok's login: TikTok's own login page in a window of its own.
//!
//! As Messenger's (`messenger_login.rs`): the window has none of the shell's
//! commands, may only show TikTok's pages (`allows`, asked by the
//! `stay-local` plugin in `lib.rs`) and keeps nothing on this device. TikTok
//! runs its identity check in it when it wants one. Once the person is in,
//! the window's cookies become the account's session, with the browser's own
//! identity and the key TikTok's page signs sent messages with.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use crm_chat_core::AuthStep;
use crm_chat_tiktok::Guard;
use crm_chat_tiktok::page::{Accounts, WindowLogin};
use crm_chat_tiktok::web::{Browser, Jar};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use tauri::{Manager, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::messenger_login::{Browser as Identity, IDENTITY};

const LOGIN_PAGE: &str = "https://www.tiktok.com/login";
const SITE: &str = "https://www.tiktok.com/";
const LABEL: &str = "tiktok-login-";
/// How long the window may take to answer a question.
const ANSWER_WAIT: Duration = Duration::from_secs(5);
/// How long a logged-in page may take to store its signing key. Without one
/// the account's messages go out unsigned.
const KEY_WAIT: Duration = Duration::from_secs(20);
/// Looks for the values under `WANTED` in the page's databases. The search
/// is asynchronous and an evaluated script is not waited for, so the first
/// call starts it and each later one answers what it found (then looks again
/// while something is missing).
const STORED: &str = r#"((wanted) => {
  const at = '__crmChatLogin';
  const state = window[at] || (window[at] = { found: wanted.map(() => null), busy: false });
  const done = (request) => new Promise((ok, no) => {
    request.onsuccess = () => ok(request.result);
    request.onerror = () => no(request.error);
  });
  if (!state.busy && state.found.includes(null)) {
    state.busy = true;
    (async () => {
      for (const { name } of await indexedDB.databases()) {
        const db = await done(indexedDB.open(name));
        for (const store of db.objectStoreNames) {
          for (let i = 0; i < wanted.length; i++) {
            const objects = db.transaction(store).objectStore(store);
            const value = await done(objects.get(wanted[i])).catch(() => null);
            const text = typeof value === 'string' ? value : value && value.value;
            if (typeof text === 'string') state.found[i] = text;
          }
        }
        db.close();
      }
    })().catch(() => {}).finally(() => { state.busy = false; });
  }
  return { timeZone: Intl.DateTimeFormat().resolvedOptions().timeZone || '', found: state.found };
})(WANTED)"#;

/// The logins that are open, or ended without an account.
static LOGINS: Mutex<Option<HashMap<String, Login>>> = Mutex::new(None);

#[derive(Debug, Clone, PartialEq)]
enum Login {
    /// The person got in at this time; the page's key is waited for.
    In(Instant),
    /// Why it ended, for the page's next poll.
    Failed(String),
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Stored {
    time_zone: String,
    found: Vec<Option<String>>,
}

fn label(id: &str) -> String {
    format!("{LABEL}{id}")
}

/// Whether a window is a TikTok login.
pub(crate) fn is_login(label: &str) -> bool {
    label.starts_with(LABEL)
}

/// The pages a login window may show: TikTok's. Its login, captcha and
/// identity check are all its own pages; "Continue with Google" and the like
/// are other sites', and Google refuses such a window anyway.
pub(crate) fn allows(url: &Url) -> bool {
    if url.scheme() == "about" {
        return true;
    }
    url.scheme() == "https"
        && url.host_str().is_some_and(|host| {
            host.strip_suffix("tiktok.com")
                .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
        })
}

/// Whether the window has left the login and its checks.
fn past_login(url: &Url) -> bool {
    allows(url)
        && url.scheme() == "https"
        && !["/login", "/signup", "/passport"]
            .iter()
            .any(|step| url.path().starts_with(step))
}

/// The window's TikTok cookies.
fn jar(cookies: Vec<tauri::webview::Cookie<'static>>) -> Jar {
    let mut jar = Jar::default();
    for cookie in cookies {
        let expires = cookie.expires_datetime().map(|at| at.unix_timestamp());
        let domain = cookie.domain().unwrap_or("tiktok.com");
        jar.insert(domain, cookie.name(), cookie.value(), expires);
    }
    jar
}

/// Asks the window's page. `None` when it does not answer, as between two
/// pages. Waits for the window's thread, so never call it on that thread.
fn ask<T: DeserializeOwned>(window: &WebviewWindow, script: &str) -> Result<Option<T>, String> {
    let (said, hears) = std::sync::mpsc::channel();
    window
        .eval_with_callback(script, move |json| {
            let _ = said.send(json);
        })
        .map_err(|error| error.to_string())?;
    let answer = hears.recv_timeout(ANSWER_WAIT).ok();
    Ok(answer.and_then(|json| serde_json::from_str(&json).ok()))
}

fn wanted() -> String {
    let keys = serde_json::json!([Guard::KEYS, Guard::TICKET]).to_string();
    STORED.replace("WANTED", &keys)
}

/// The window's login, once TikTok has let the person in and its page has
/// stored its signing key (or `key_is_late`).
fn read(
    window: &WebviewWindow,
    key_is_late: impl Fn() -> bool,
) -> Result<Option<WindowLogin>, String> {
    let text = |error: tauri::Error| error.to_string();
    if !past_login(&window.url().map_err(text)?) {
        return Ok(None);
    }
    let site = SITE.parse().expect("a fixed URL parses");
    let cookies = jar(window.cookies_for_url(site).map_err(text)?);
    if cookies.get("sessionid").is_none() {
        return Ok(None);
    }
    let late = key_is_late();
    let Some(stored) = ask::<Stored>(window, &wanted())? else {
        return Ok(None);
    };
    let Some(identity) = ask::<Identity>(window, IDENTITY)? else {
        return Ok(None);
    };
    let key = match stored.found.as_slice() {
        [Some(keys), Some(ticket)] => Some((keys.clone(), ticket.clone())),
        _ if late => None,
        _ => return Ok(None),
    };
    let identity = identity.identity();
    let mut browser = Browser::new(&stored.time_zone);
    browser.user_agent = identity.user_agent;
    browser.client_hints = identity.client_hints;
    browser.accept_language = identity.accept_language;
    Ok(Some(WindowLogin {
        browser,
        cookies,
        stored: key,
    }))
}

fn logins<T>(work: impl FnOnce(&mut HashMap<String, Login>) -> T) -> T {
    let mut all = LOGINS.lock().unwrap_or_else(PoisonError::into_inner);
    work(all.get_or_insert_default())
}

/// Opens the login window of a new account.
pub(crate) fn begin(app: &tauri::AppHandle, id: &str) -> Result<AuthStep, String> {
    crm_chat_tiktok::page::valid_id(id)?;
    logins(|all| all.remove(id));
    if let Some(window) = app.get_webview_window(&label(id)) {
        let _ = window.set_focus();
    } else {
        let page = LOGIN_PAGE.parse().expect("a fixed URL parses");
        WebviewWindowBuilder::new(app, label(id), WebviewUrl::External(page))
            .title("Log in to TikTok")
            .inner_size(480.0, 760.0)
            .devtools(false)
            // Each account logs in from a clean browser.
            .incognito(true)
            .build()
            .map_err(|error| error.to_string())?;
    }
    Ok(AuthStep::Window { id: id.to_owned() })
}

/// Where the login stands: still in its window, or the account.
pub(crate) async fn poll(
    app: &tauri::AppHandle,
    accounts: &Accounts,
    id: &str,
) -> Result<AuthStep, String> {
    if let Some(step) = accounts.poll(id).await? {
        return Ok(step);
    }
    let waiting = AuthStep::Window { id: id.to_owned() };
    let Some(window) = app.get_webview_window(&label(id)) else {
        // The page polls until the person leaves the login: it keeps saying why.
        return Err(logins(|all| match all.get(id) {
            Some(Login::Failed(error)) => error.clone(),
            _ => {
                let error = "The TikTok login window was closed.".to_owned();
                all.insert(id.to_owned(), Login::Failed(error.clone()));
                error
            }
        }));
    };
    let (reads, account) = (window.clone(), id.to_owned());
    let login = tauri::async_runtime::spawn_blocking(move || {
        read(&reads, || logins(|all| key_is_late(all, &account)))
    })
    .await
    .map_err(|error| error.to_string())??;
    let Some(login) = login else {
        return Ok(waiting);
    };
    let _ = window.destroy();
    accounts.finish_login(id, login).await.inspect_err(|error| {
        logins(|all| all.insert(id.to_owned(), Login::Failed(error.clone())));
    })
}

/// Whether the page has had its time to store a key since the person got in;
/// the first call starts the time.
fn key_is_late(all: &mut HashMap<String, Login>, id: &str) -> bool {
    match all.get(id) {
        Some(Login::In(since)) => since.elapsed() >= KEY_WAIT,
        _ => {
            all.insert(id.to_owned(), Login::In(Instant::now()));
            false
        }
    }
}

/// Closes the login window of an account given up.
pub(crate) fn end(app: &tauri::AppHandle, id: &str) {
    logins(|all| all.remove(id));
    if let Some(window) = app.get_webview_window(&label(id)) {
        let _ = window.destroy();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        text.parse().expect("url")
    }

    #[test]
    fn the_login_window_shows_tiktok_only() {
        assert!(allows(&url(LOGIN_PAGE)));
        assert!(allows(&url("https://m.tiktok.com/login/")));
        assert!(allows(&url("about:blank")));
        assert!(!allows(&url("http://www.tiktok.com/")));
        assert!(!allows(&url("https://nottiktok.com/")));
        assert!(!allows(&url("https://tiktok.com.example.org/")));
        assert!(!allows(&url("https://accounts.google.com/")));
        assert!(!allows(&url("tauri://localhost/")));
        assert!(is_login(&label("a")) && !is_login("main"));
    }

    #[test]
    fn a_login_is_read_once_the_person_is_through() {
        assert!(past_login(&url("https://www.tiktok.com/foryou")));
        assert!(!past_login(&url(
            "https://www.tiktok.com/login/phone-or-email"
        )));
        assert!(!past_login(&url("https://www.tiktok.com/signup")));
        assert!(!past_login(&url("about:blank")));
    }

    #[test]
    fn the_windows_cookies_make_the_jar() {
        let cookie = |text: &'static str| tauri::webview::Cookie::parse(text).expect("a cookie");
        let jar = jar(vec![
            cookie("sessionid=x; Domain=.tiktok.com; Path=/; HttpOnly"),
            cookie("local=1; Domain=www.tiktok.com"),
        ]);
        assert_eq!(jar.get("sessionid"), Some("x"));
        assert_eq!(jar.header("im-api.tiktok.com"), "sessionid=x");
    }

    #[test]
    fn the_key_is_waited_for_once_the_person_is_in() {
        let mut all = HashMap::new();
        assert!(!key_is_late(&mut all, "a"));
        assert!(!key_is_late(&mut all, "a"));
        if let Some(then) = Instant::now().checked_sub(KEY_WAIT) {
            all.insert("a".to_owned(), Login::In(then));
            assert!(key_is_late(&mut all, "a"));
        }
    }

    #[test]
    fn the_page_is_asked_for_both_values() {
        let script = wanted();
        assert!(script.contains(Guard::KEYS) && script.contains(Guard::TICKET));
        assert!(!script.contains("WANTED"));
    }
}
