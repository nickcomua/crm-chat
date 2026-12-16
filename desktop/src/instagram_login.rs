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
use tauri::{Manager, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

const LOGIN_PAGE: &str = "https://www.instagram.com/accounts/login/";
const LABEL: &str = "instagram-login-";

/// Why each login ended without an account, for the page's next poll.
static FAILED: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

fn label(id: &str) -> String {
    format!("{LABEL}{id}")
}

/// Whether a window is an Instagram login.
pub(crate) fn is_login(label: &str) -> bool {
    label.starts_with(LABEL)
}

/// The pages a login window may show: Instagram's, and the frames its login
/// puts its own checks in (`fbsbx.com`). "Log in with Facebook" leaves for
/// Facebook's site, so it does not open here.
pub(crate) fn allows(url: &Url) -> bool {
    if url.scheme() == "about" {
        return true;
    }
    url.scheme() == "https"
        && url.host_str().is_some_and(|host| {
            ["instagram.com", "fbsbx.com"].iter().any(|site| {
                host.strip_suffix(site)
                    .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
            })
        })
}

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
fn read(window: &WebviewWindow) -> Result<Option<(CookieJar, BrowserIdentity)>, String> {
    let text = |error: tauri::Error| error.to_string();
    if !past_login(&window.url().map_err(text)?) {
        return Ok(None);
    }
    let site = LOGIN_PAGE.parse().expect("a fixed URL parses");
    let cookies = jar(window.cookies_for_url(site).map_err(text)?);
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

/// Opens the login window of a new account.
pub(crate) fn begin(app: &tauri::AppHandle, id: &str) -> Result<AuthStep, String> {
    crm_chat_instagram::page::valid_id(id)?;
    failed(id, None);
    if let Some(window) = app.get_webview_window(&label(id)) {
        let _ = window.set_focus();
    } else {
        let page = LOGIN_PAGE.parse().expect("a fixed URL parses");
        WebviewWindowBuilder::new(app, label(id), WebviewUrl::External(page))
            .title("Log in to Instagram")
            .inner_size(480.0, 720.0)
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
    let _ = window.destroy();
    match accounts.finish_login(id, cookies, identity).await {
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
    fn the_login_window_shows_instagram_only() {
        assert!(allows(&url(LOGIN_PAGE)));
        assert!(allows(&url("https://instagram.com/")));
        assert!(allows(&url("https://www.fbsbx.com/captcha/")));
        assert!(allows(&url("about:blank")));
        assert!(!allows(&url("http://www.instagram.com/")));
        assert!(!allows(&url("https://notinstagram.com/")));
        assert!(!allows(&url("https://instagram.com.example.org/")));
        assert!(!allows(&url("https://www.facebook.com/")));
        assert!(!allows(&url("tauri://localhost/")));
    }

    #[test]
    fn only_its_own_windows_are_its_logins() {
        assert!(is_login(&label("0b9c3c5e")));
        assert!(!is_login("main"));
        assert!(!is_login("messenger-login-0b9c3c5e"));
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
