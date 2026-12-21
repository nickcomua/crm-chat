//! Instagram's login: Instagram's own login page in a window of its own, as
//! Messenger's (`messenger_login.rs`).
//!
//! The window has none of the shell's commands (the capability names the
//! main window only), shows Instagram's pages only (`allows`), and keeps
//! nothing on this device. Once Instagram has logged the person in, the
//! window's cookies become the account's session, with the browser's own
//! identity, and the window closes.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use crm_chat_core::AuthStep;
use crm_chat_instagram::page::Accounts;
use crm_chat_instagram::{BrowserIdentity, Cookie, CookieJar};
use tauri::Url;

use crate::login_window::{Device, LoginPage, LoginWindow};

const LOGIN_PAGE: &str = "https://www.instagram.com/accounts/login/";

/// Why each login ended without an account, for the page's next poll.
static FAILED: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

/// The window shows Instagram's pages, and the frames its login puts its own
/// checks in (`fbsbx.com`). "Log in with Facebook" leaves for Facebook's
/// site, so it does not open here.
pub(crate) const LOGIN: LoginPage = LoginPage {
    label: "instagram-login-",
    title: "Log in to Instagram",
    page: LOGIN_PAGE,
    sites: &["instagram.com", "fbsbx.com"],
};

/// Whether the window has left the login: on these pages Instagram still
/// asks for a password, a code, or who the person is, and a session it has
/// already set is not good yet.
fn past_login(url: &Url) -> bool {
    let path = url.path();
    url.scheme() == "https"
        && matches!(url.host_str(), Some("www.instagram.com" | "instagram.com"))
        && ![
            "/accounts/login",
            "/accounts/two_factor",
            "/accounts/password",
            "/accounts/recovery",
            "/accounts/emailsignup",
            "/accounts/suspended",
            "/accounts/disabled",
            "/auth_platform",
            "/challenge",
            "/consent",
            "/two_step_verification",
        ]
        .iter()
        .any(|step| path.starts_with(step))
}

/// The window's Instagram cookies. `domain` comes without its leading dot.
fn jar(cookies: Vec<tauri::webview::Cookie<'static>>) -> CookieJar {
    CookieJar::new(
        cookies
            .into_iter()
            .map(|cookie| Cookie {
                name: cookie.name().to_owned(),
                value: cookie.value().to_owned(),
                domain: match cookie.domain() {
                    Some(host) if host != "instagram.com" => host.to_owned(),
                    _ => ".instagram.com".to_owned(),
                },
                path: cookie.path().unwrap_or("/").to_owned(),
                expires: cookie.expires_datetime().map(|at| at.unix_timestamp()),
                secure: cookie.secure().unwrap_or(false),
                http_only: cookie.http_only().unwrap_or(false),
            })
            .collect(),
    )
}

/// The window's login, once Instagram has let the person in. Waits for the
/// window's thread, so never call it on that thread.
fn read(window: &LoginWindow) -> Result<Option<(CookieJar, BrowserIdentity)>, String> {
    if !past_login(&window.url()?) {
        return Ok(None);
    }
    let cookies = jar(window.cookies(LOGIN_PAGE)?);
    let has = |name: &str| cookies.get(name).is_some_and(|value| !value.is_empty());
    if !["sessionid", "csrftoken", "ds_user_id"]
        .into_iter()
        .all(has)
    {
        return Ok(None);
    }
    let identity = crate::messenger_login::browser(window)?.map(|browser| BrowserIdentity {
        user_agent: browser.user_agent,
        client_hints: browser.client_hints,
        accept_language: browser.accept_language,
    });
    Ok(identity.map(|identity| (cookies, identity)))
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
    crm_chat_instagram::page::valid_id(id)?;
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
        let error = error.unwrap_or_else(|| "The Instagram login window was closed.".to_owned());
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
    let user = cookies.get("ds_user_id").unwrap_or_default();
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

    fn url(text: &str) -> Url {
        text.parse().expect("url")
    }

    #[test]
    fn a_login_from_an_accounts_browser_is_for_its_person_only() {
        LOGIN.expect("again", Some("1001".to_owned()));
        assert!(LOGIN.is_for("again", "1001").is_ok());
        assert!(LOGIN.is_for("again", "2002").is_err());
        // Add account is for anyone, also under an id used before.
        assert!(LOGIN.is_for("new", "2002").is_ok());
        LOGIN.expect("again", None);
        assert!(LOGIN.is_for("again", "2002").is_ok());
    }

    #[test]
    fn the_login_window_shows_instagram_only() {
        assert!(LOGIN.allows(&url(LOGIN_PAGE)));
        assert!(LOGIN.allows(&url("https://instagram.com/")));
        assert!(LOGIN.allows(&url("https://www.fbsbx.com/captcha/")));
        assert!(LOGIN.allows(&url("about:blank")));
        assert!(!LOGIN.allows(&url("http://www.instagram.com/")));
        assert!(!LOGIN.allows(&url("https://notinstagram.com/")));
        assert!(!LOGIN.allows(&url("https://instagram.com.example.org/")));
        assert!(!LOGIN.allows(&url("https://www.facebook.com/")));
        assert!(!LOGIN.allows(&url("tauri://localhost/")));
    }

    #[test]
    fn only_its_own_windows_are_its_logins() {
        assert!(LOGIN.owns(&format!("{}{}", LOGIN.label, "0b9c3c5e")));
        assert!(!LOGIN.owns("main"));
        assert!(!LOGIN.owns("messenger-login-0b9c3c5e"));
    }

    #[test]
    fn a_login_is_read_once_the_person_is_through() {
        assert!(past_login(&url("https://www.instagram.com/")));
        assert!(past_login(&url("https://www.instagram.com/direct/inbox/")));
        // Offers to remember the login, after it.
        assert!(past_login(&url(
            "https://www.instagram.com/accounts/onetap/"
        )));
        assert!(!past_login(&url(LOGIN_PAGE)));
        assert!(!past_login(&url(
            "https://www.instagram.com/accounts/login/two_factor"
        )));
        assert!(!past_login(&url("https://www.instagram.com/challenge/1/")));
        assert!(!past_login(&url(
            "https://www.instagram.com/auth_platform/codeentry/"
        )));
        assert!(!past_login(&url("https://www.fbsbx.com/captcha/")));
        assert!(!past_login(&url("about:blank")));
    }
}
