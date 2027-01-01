//! Logging in on Discord's own login page, in a window of the shell.
//!
//! The person types their email or phone and password on discord.com, and
//! Discord asks there for whatever else it wants: a code from their
//! authenticator, a captcha, a new-location confirmation by email. All of
//! it is Discord's page; this client never sees the password and never
//! answers a challenge. Once Discord has let them in, its web client keeps
//! the account's token in the page's storage (`localStorage.token`), with
//! the fingerprint and installation id it was handed. The session is that
//! token, the window's cookies, and the window's own browser, so the client
//! goes on as the browser that logged in.

use std::collections::BTreeMap;

use crm_chat_network::{paste, Keys, WindowCookie, WindowLogin};
use url::Url;

use crate::properties::{WebIdentity, FALLBACK_CLIENT_BUILD_NUMBER};
use crate::Session;

/// Where the window opens.
pub const LOGIN_PAGE: &str = "https://discord.com/login";

/// The site whose cookies the window hands over.
pub const COOKIE_SITES: [&str; 1] = ["discord.com"];

/// What the web client keeps in the page's storage that the session needs:
/// the token, the `X-Fingerprint` and `X-Installation-ID` it sends.
pub const STORED: [&str; 3] = ["token", "fingerprint", "installation_id_v3"];

/// Whether the window has left the login: the token is stored only once the
/// password and any second step went through, but the page may still be on
/// a login path (a redirect not taken yet), and then it is read next time.
pub fn past_login(url: &str) -> bool {
    let Ok(url) = Url::parse(url) else {
        return false;
    };
    let host = url.host_str().unwrap_or("");
    let discord = host == "discord.com" || host.ends_with(".discord.com");
    url.scheme() == "https"
        && discord
        && ![
            "/login",
            "/register",
            "/verify",
            "/reset",
            "/authorize",
            "/ra/",
            "/oauth2",
        ]
        .iter()
        .any(|step| url.path().starts_with(step))
}

/// A value of the web client's storage: JSON (`"\"abc\""`), or the bare
/// text an older client kept.
fn stored_text(stored: &BTreeMap<String, String>, key: &str) -> Option<String> {
    let raw = stored.get(key)?.trim();
    let text = serde_json::from_str::<String>(raw).unwrap_or_else(|_| raw.to_owned());
    (!text.is_empty()).then_some(text)
}

/// The cookies Discord's API would be sent, by name.
fn discord_cookies(cookies: &[WindowCookie]) -> BTreeMap<String, String> {
    cookies
        .iter()
        .filter(|c| {
            let domain = c.domain.trim_start_matches('.');
            domain == "discord.com" || domain.ends_with(".discord.com") || domain.is_empty()
        })
        .map(|c| (c.name.clone(), c.value.clone()))
        .collect()
}

/// The language the browser asked for first (`uk-UA,uk;q=0.9` → `uk-UA`),
/// Discord's `system_locale`.
fn first_language(accept_language: &str) -> Option<String> {
    let first = accept_language.split(',').next()?.split(';').next()?.trim();
    (!first.is_empty()).then(|| first.to_owned())
}

/// The session a finished window login makes, before Discord has said who
/// the account is (`user_id` and the names are filled from `/users/@me`).
/// `None` while the page holds no token yet.
pub fn session_from_window(login: &WindowLogin, client_build_number: u64) -> Option<Session> {
    if !past_login(&login.url) {
        return None;
    }
    let token = stored_text(&login.stored, "token")?;
    let mut session = Session::new(
        token,
        String::new(),
        String::new(),
        None,
        None,
        client_build_number,
    );
    session.identity = WebIdentity::captured(
        login.identity.user_agent.clone(),
        login.identity.client_hints.clone(),
    );
    session.cookies = discord_cookies(&login.cookies);
    session.fingerprint = stored_text(&login.stored, "fingerprint");
    session.installation_id = stored_text(&login.stored, "installation_id_v3");
    if let Some(locale) = first_language(&login.identity.accept_language) {
        session.locale = locale;
    }
    if !login.identity.time_zone.is_empty() {
        session.timezone = login.identity.time_zone.clone();
    }
    Some(session)
}

/// The session of a pasted token, before Discord has said whose it is.
/// `None` when the paste holds no token (`header.time.signature`).
pub fn pasted_session(keys: &Keys) -> Option<Session> {
    let (token, identity) = paste::token(keys, "discord.com")?;

    if token.split('.').filter(|part| !part.is_empty()).count() != 3 {
        return None;
    }
    let mut session = Session::new(
        token,
        String::new(),
        String::new(),
        None,
        None,
        FALLBACK_CLIENT_BUILD_NUMBER,
    );
    if let Some(identity) = identity {
        session.identity = WebIdentity::captured(identity.user_agent, identity.client_hints);
        if let Some(locale) = first_language(&identity.accept_language) {
            session.locale = locale;
        }
    }
    if let Some(zone) = keys.0.get(1).filter(|zone| !zone.is_empty()) {
        session.timezone.clone_from(zone);
    }
    Some(session)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crm_chat_network::BrowserIdentity;

    fn login(url: &str, stored: &[(&str, &str)]) -> WindowLogin {
        WindowLogin {
            url: url.into(),
            cookies: vec![
                WindowCookie {
                    name: "__dcfduid".into(),
                    value: "d1".into(),
                    domain: ".discord.com".into(),
                    path: "/".into(),
                    expires: None,
                    secure: true,
                    http_only: true,
                },
                WindowCookie {
                    name: "other".into(),
                    value: "x".into(),
                    domain: "example.com".into(),
                    path: "/".into(),
                    expires: None,
                    secure: true,
                    http_only: false,
                },
            ],
            identity: BrowserIdentity {
                user_agent: "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15".into(),
                client_hints: Vec::new(),
                accept_language: "uk-UA,uk;q=0.9,en;q=0.8".into(),
                time_zone: "Europe/Kyiv".into(),
            },
            stored: stored
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect(),
            late: false,
        }
    }

    #[test]
    fn the_login_and_its_checks_are_not_the_end() {
        assert!(!past_login(LOGIN_PAGE));
        assert!(!past_login(
            "https://discord.com/login?redirect_to=%2Fchannels%2F%40me"
        ));
        assert!(!past_login("https://discord.com/verify#token=abc"));
        assert!(!past_login("https://discord.com.example.org/channels/@me"));
        assert!(!past_login("http://discord.com/channels/@me"));
        assert!(past_login("https://discord.com/channels/@me"));
        assert!(past_login("https://discord.com/app"));
    }

    #[test]
    fn a_window_without_a_token_is_not_logged_in_yet() {
        assert!(session_from_window(&login("https://discord.com/channels/@me", &[]), 1).is_none());
        assert!(session_from_window(&login(LOGIN_PAGE, &[("token", "\"t\"")]), 1).is_none());
    }

    #[test]
    fn a_pasted_token_makes_a_session_and_other_text_none() {
        let read = |text: &str| pasted_session(&Keys(vec![text.into(), "Europe/Kyiv".into()]));
        let session = read("\"aaa.bbb.c-c_c\"").expect("a token");
        assert_eq!(session.token, "aaa.bbb.c-c_c");
        assert_eq!(session.timezone, "Europe/Kyiv");
        assert!(!session.identity.captured, "it did not say its browser");
        let session = read("curl 'https://discord.com/api/v9/users/@me' -H 'authorization: aaa.bbb.ccc' -H 'accept-language: uk-UA,uk;q=0.9' -H 'user-agent: Real/1.0'").expect("a token");
        assert_eq!(session.identity.user_agent, "Real/1.0");
        assert!(session.identity.captured);
        assert_eq!(session.locale, "uk-UA");
        for text in [
            "",
            "aaa.bbb",
            "my password",
            "curl 'https://example.com/' -H 'authorization: a.b.c'",
        ] {
            assert!(read(text).is_none(), "{text}");
        }
    }

    #[test]
    fn the_session_is_the_windows_token_cookies_and_browser() {
        let session = session_from_window(
            &login(
                "https://discord.com/channels/@me",
                &[
                    ("token", "\"secret.token.value\""),
                    ("fingerprint", "\"123.abc\""),
                    ("installation_id_v3", "\"inst-1\""),
                ],
            ),
            698_700,
        )
        .expect("logged in");
        assert_eq!(session.token, "secret.token.value");
        assert_eq!(session.fingerprint.as_deref(), Some("123.abc"));
        assert_eq!(session.installation_id.as_deref(), Some("inst-1"));
        assert_eq!(session.cookies.len(), 1);
        assert_eq!(session.cookies["__dcfduid"], "d1");
        assert!(session.identity.captured);
        assert_eq!(session.identity.browser(), "Safari");
        assert_eq!(session.locale, "uk-UA");
        assert_eq!(session.timezone, "Europe/Kyiv");
        assert_eq!(session.client_build_number, 698_700);
    }
}
