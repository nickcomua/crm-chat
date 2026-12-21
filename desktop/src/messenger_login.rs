//! Messenger's login: Facebook's own login page in a window of its own.
//!
//! The window is not the app's page: the capability names the main window
//! only, so it has none of the shell's commands, and it may only show
//! Facebook's pages (`allows`, asked by the `stay-local` plugin in `lib.rs`).
//! It keeps nothing on this device. Once Facebook has logged the person in,
//! the window's cookies become the account's session, with the browser's own
//! identity, and the window closes.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use crm_chat_core::AuthStep;
use crm_chat_messenger::page::Accounts;
use crm_chat_messenger::{BrowserIdentity, Cookie, CookieJar};
use serde::Deserialize;
use tauri::Url;

use crate::login_window::{self, Device, LoginPage, LoginWindow};

const LOGIN_PAGE: &str = "https://www.facebook.com/login/";
/// What the window's browser says of itself in its requests.
const IDENTITY: &str = "(() => {
  const data = navigator.userAgentData;
  return {
    agent: navigator.userAgent,
    languages: Array.from(navigator.languages || []),
    brands: data ? data.brands.map(({ brand, version }) => [brand, version]) : [],
    mobile: data ? data.mobile : false,
    platform: data ? data.platform : '',
  };
})()";

/// Why each login ended without an account, for the page's next poll.
static FAILED: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

#[derive(Deserialize)]
struct Browser {
    agent: String,
    languages: Vec<String>,
    brands: Vec<(String, String)>,
    mobile: bool,
    platform: String,
}

impl Browser {
    /// The headers this browser sends, as Chromium and WebKit write them.
    /// WebKit has no client hints.
    fn identity(self) -> BrowserIdentity {
        let client_hints = if self.brands.is_empty() {
            Vec::new()
        } else {
            let brands: Vec<String> = self
                .brands
                .iter()
                .map(|(brand, version)| format!("\"{brand}\";v=\"{version}\""))
                .collect();
            vec![
                ("sec-ch-ua".to_owned(), brands.join(", ")),
                (
                    "sec-ch-ua-mobile".to_owned(),
                    if self.mobile { "?1" } else { "?0" }.to_owned(),
                ),
                (
                    "sec-ch-ua-platform".to_owned(),
                    format!("\"{}\"", self.platform),
                ),
            ]
        };
        let languages: Vec<String> = self
            .languages
            .iter()
            .take(9)
            .enumerate()
            .map(|(at, language)| match at {
                0 => language.clone(),
                _ => format!("{language};q=0.{}", 10 - at),
            })
            .collect();
        BrowserIdentity {
            user_agent: self.agent,
            client_hints,
            accept_language: if languages.is_empty() {
                BrowserIdentity::default().accept_language
            } else {
                languages.join(",")
            },
        }
    }
}

/// The window shows Facebook's pages, and the frames its login puts its own
/// checks in (`fbsbx.com`).
pub(crate) const LOGIN: LoginPage = LoginPage {
    label: "messenger-login-",
    title: "Log in to Messenger",
    page: LOGIN_PAGE,
    sites: &["facebook.com", "fbsbx.com"],
};

/// Whether the window has left the login: Facebook sets the session's
/// cookies before it asks for a code or to confirm who it is, and they are
/// good only once the person is through.
fn past_login(url: &Url) -> bool {
    let path = url.path();
    LOGIN.allows(url)
        && url.scheme() == "https"
        && ![
            "/login",
            "/checkpoint",
            "/two_step_verification",
            "/two_factor",
            "/recover",
            "/auth_platform",
        ]
        .iter()
        .any(|step| path.starts_with(step))
}

/// The window's Facebook cookies. `domain` comes without its leading dot.
fn jar(cookies: Vec<tauri::webview::Cookie<'static>>) -> CookieJar {
    CookieJar::new(
        cookies
            .into_iter()
            .map(|cookie| Cookie {
                name: cookie.name().to_owned(),
                value: cookie.value().to_owned(),
                domain: match cookie.domain() {
                    Some(host) if host != "facebook.com" => host.to_owned(),
                    _ => ".facebook.com".to_owned(),
                },
                path: cookie.path().unwrap_or("/").to_owned(),
                expires: cookie.expires_datetime().map(|at| at.unix_timestamp()),
                secure: cookie.secure().unwrap_or(false),
                http_only: cookie.http_only().unwrap_or(false),
            })
            .collect(),
    )
}

/// The window's login, once Facebook has let the person in. Waits for the
/// window's thread, so never call it on that thread.
fn read(window: &LoginWindow) -> Result<Option<(CookieJar, BrowserIdentity)>, String> {
    if !past_login(&window.url()?) {
        return Ok(None);
    }
    let cookies = jar(window.cookies(LOGIN_PAGE)?);
    if cookies.get("c_user").is_none() || cookies.get("xs").is_none() {
        return Ok(None);
    }
    Ok(browser(window)?.map(|identity| (cookies, identity)))
}

/// What browser the window is; `None` when it does not answer, as it may
/// not between two pages: the next poll asks again. Instagram's and TikTok's
/// login windows read it here too.
pub(crate) fn browser(window: &LoginWindow) -> Result<Option<BrowserIdentity>, String> {
    Ok(login_window::ask::<Browser>(window, IDENTITY)?.map(Browser::identity))
}

fn failed(id: &str, error: Option<String>) -> Option<String> {
    let mut all = FAILED.lock().unwrap_or_else(PoisonError::into_inner);
    let all = all.get_or_insert_default();
    match error {
        Some(error) => all.insert(id.to_owned(), error),
        None => all.remove(id),
    }
}

/// The browser of account `again`, for its person to log in again from.
fn device(accounts: &Accounts, again: &str) -> Result<Option<Device>, String> {
    Ok(accounts.device(again)?.map(|(user, cookies)| Device {
        user,
        cookies: cookies.into_iter().map(set_cookie).collect(),
    }))
}

/// A kept cookie, for the window.
fn set_cookie(cookie: Cookie) -> tauri::webview::Cookie<'static> {
    let mut set = tauri::webview::Cookie::build((cookie.name, cookie.value))
        .domain(cookie.domain)
        .path(cookie.path)
        .secure(cookie.secure)
        .http_only(cookie.http_only);
    if let Some(at) = cookie
        .expires
        .and_then(|at| time::OffsetDateTime::from_unix_timestamp(at).ok())
    {
        set = set.expires(at);
    }
    set.build()
}

/// Opens the login window of a new account, or for the person of account
/// `again` to log in again.
pub(crate) fn begin(
    app: &tauri::AppHandle,
    accounts: &Accounts,
    id: &str,
    again: Option<&str>,
) -> Result<AuthStep, String> {
    crm_chat_messenger::page::valid_id(id)?;
    failed(id, None);
    let device = again
        .map(|again| device(accounts, again))
        .transpose()?
        .flatten();
    LOGIN.open(app, id, device)?;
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
    let Some(window) = LoginWindow::get(app, &LOGIN, id)? else {
        let error = failed(id, None);
        let error = error.unwrap_or_else(|| "The Messenger login window was closed.".to_owned());
        // The page polls until the person leaves the login: it keeps saying why.
        failed(id, Some(error.clone()));
        return Err(error);
    };
    let reads = window.clone();
    let login = tauri::async_runtime::spawn_blocking(move || read(&reads))
        .await
        .map_err(|error| error.to_string())??;
    let Some((cookies, identity)) = login else {
        return Ok(waiting);
    };
    window.close();
    let user = cookies.get("c_user").unwrap_or_default();
    let finished = match LOGIN.is_for(id, user) {
        Ok(()) => accounts.finish_login(id, cookies, identity).await,
        Err(error) => Err(error),
    };
    match finished {
        Ok(Some(step)) => Ok(step),
        Ok(None) => Ok(waiting),
        Err(error) => {
            failed(id, Some(error.clone()));
            Err(error)
        }
    }
}

/// Closes the login window of an account given up.
pub(crate) fn end(app: &tauri::AppHandle, id: &str) {
    failed(id, None);
    if let Ok(Some(window)) = LoginWindow::get(app, &LOGIN, id) {
        window.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As Android's `CookieManagerCompat.getCookieInfo` writes them, and as
    /// `getCookie` does on an older WebView (names and values only).
    #[test]
    fn the_session_is_read_from_androids_cookies() {
        let parse = |line: &'static str| tauri::webview::Cookie::parse(line).expect("parses");
        let full = jar(vec![
            parse("c_user=9; domain=.facebook.com; path=/; expires=Fri, 17 Dec 2100 10:00:00 GMT; secure; samesite=none"),
            parse("xs=1%3Ab; domain=.facebook.com; path=/; expires=Fri, 17 Dec 2100 10:00:00 GMT; secure; httponly"),
        ]);
        let bare = jar(vec![parse("c_user=9"), parse("xs=1%3Ab")]);
        for jar in [&full, &bare] {
            for site in [
                "https://www.facebook.com/messages/",
                "wss://gateway.facebook.com/ws",
            ] {
                assert_eq!(
                    jar.header_for(&url(site)).as_deref(),
                    Some("c_user=9; xs=1%3Ab")
                );
            }
        }
        assert!(full.cookies()[1].http_only && full.cookies()[1].expires.is_some());
    }

    fn url(text: &str) -> Url {
        text.parse().expect("url")
    }

    #[test]
    fn the_login_window_shows_facebook_only() {
        assert!(LOGIN.allows(&url(LOGIN_PAGE)));
        assert!(LOGIN.allows(&url("https://m.facebook.com/checkpoint/")));
        assert!(LOGIN.allows(&url("https://www.fbsbx.com/captcha/")));
        assert!(LOGIN.allows(&url("about:blank")));
        assert!(!LOGIN.allows(&url("http://www.facebook.com/")));
        assert!(!LOGIN.allows(&url("https://notfacebook.com/")));
        assert!(!LOGIN.allows(&url("https://facebook.com.example.org/")));
        assert!(!LOGIN.allows(&url("tauri://localhost/")));
    }

    #[test]
    fn a_login_is_read_once_the_person_is_through() {
        assert!(past_login(&url("https://www.facebook.com/")));
        assert!(past_login(&url("https://www.facebook.com/messages/")));
        assert!(!past_login(&url(LOGIN_PAGE)));
        assert!(!past_login(&url("https://www.facebook.com/checkpoint/1/")));
        assert!(!past_login(&url(
            "https://www.facebook.com/two_step_verification/two_factor/"
        )));
        assert!(!past_login(&url("about:blank")));
    }

    #[test]
    fn the_session_keeps_the_windows_identity() {
        let webkit: Browser = serde_json::from_str(
            r#"{"agent":"WebKit","languages":["uk-UA","en"],"brands":[],"mobile":false,"platform":""}"#,
        )
        .expect("parses");
        let identity = webkit.identity();
        assert_eq!(identity.accept_language, "uk-UA,en;q=0.9");
        assert!(identity.client_hints.is_empty());
        let chromium: Browser = serde_json::from_str(
            r#"{"agent":"Edge","languages":[],"brands":[["Chromium","158"],["Not A","9"]],"mobile":false,"platform":"Windows"}"#,
        )
        .expect("parses");
        let hints = chromium.identity().client_hints;
        assert_eq!(hints[0].1, r#""Chromium";v="158", "Not A";v="9""#);
        assert_eq!(hints[1].1, "?0");
        assert_eq!(hints[2].1, r#""Windows""#);
    }
}
