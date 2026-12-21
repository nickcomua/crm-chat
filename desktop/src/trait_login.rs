//! A network's login window driven by the network contract alone: the
//! trait says which page to open (`login_page`) and decides from what the
//! window holds whether the person is in (`finish_window`). Discord's login
//! on its own page goes this way; Messenger, Instagram and TikTok still have
//! modules of their own (`messenger_login.rs`, …).
//!
//! The window is the same as theirs (`login_window.rs`): none of the shell's
//! commands, the network's sites only, nothing kept on this device. Whatever
//! the network asks there (a password, a code, a captcha, "was this you?")
//! is its own page's, shown to the person; the shell only reads the window
//! once the network has let them in.
//!
//! A network with this window may also log in another way (Discord's QR
//! code): `begin_login` opens the window only for `LoginMethod::Window`,
//! and `poll` reads the window only while it is open.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, PoisonError};

use crm_chat_core::{AuthStep, Network as NetworkName};
use crm_chat_network::{Error, LoginMethod, Network, Result, WindowCookie, WindowLogin};
use serde::Deserialize;

use crate::login_window::{self, LoginPage, LoginWindow};

/// Discord's login: discord.com and its subdomains, and the frames its
/// checks put in the page (hCaptcha's captcha, Cloudflare's challenge).
pub(crate) const DISCORD: LoginPage = LoginPage {
    label: "discord-login-",
    title: "Log in to Discord",
    page: crm_chat_discord::window_login::LOGIN_PAGE,
    sites: &["discord.com", "hcaptcha.com", "challenges.cloudflare.com"],
};

/// Where Google's login goes: google.com and its subdomains, YouTube's,
/// which it passes through to set its cookies, and the account pages of the
/// person's country, which it passes through too (www.google.com/supported_domains).
/// All of them are Google's own.
const GOOGLE_SITES: &[&str] = &[
    "google.com",
    "youtube.com",
    "accounts.google.ad",
    "accounts.google.ae",
    "accounts.google.al",
    "accounts.google.am",
    "accounts.google.as",
    "accounts.google.at",
    "accounts.google.az",
    "accounts.google.ba",
    "accounts.google.be",
    "accounts.google.bf",
    "accounts.google.bg",
    "accounts.google.bi",
    "accounts.google.bj",
    "accounts.google.bs",
    "accounts.google.bt",
    "accounts.google.by",
    "accounts.google.ca",
    "accounts.google.cat",
    "accounts.google.cd",
    "accounts.google.cf",
    "accounts.google.cg",
    "accounts.google.ch",
    "accounts.google.ci",
    "accounts.google.cl",
    "accounts.google.cm",
    "accounts.google.cn",
    "accounts.google.co.ao",
    "accounts.google.co.bw",
    "accounts.google.co.ck",
    "accounts.google.co.cr",
    "accounts.google.co.id",
    "accounts.google.co.il",
    "accounts.google.co.in",
    "accounts.google.co.jp",
    "accounts.google.co.ke",
    "accounts.google.co.kr",
    "accounts.google.co.ls",
    "accounts.google.co.ma",
    "accounts.google.co.mz",
    "accounts.google.co.nz",
    "accounts.google.co.th",
    "accounts.google.co.tz",
    "accounts.google.co.ug",
    "accounts.google.co.uk",
    "accounts.google.co.uz",
    "accounts.google.co.ve",
    "accounts.google.co.vi",
    "accounts.google.co.za",
    "accounts.google.co.zm",
    "accounts.google.co.zw",
    "accounts.google.com.af",
    "accounts.google.com.ag",
    "accounts.google.com.ar",
    "accounts.google.com.au",
    "accounts.google.com.bd",
    "accounts.google.com.bh",
    "accounts.google.com.bn",
    "accounts.google.com.bo",
    "accounts.google.com.br",
    "accounts.google.com.bz",
    "accounts.google.com.co",
    "accounts.google.com.cu",
    "accounts.google.com.cy",
    "accounts.google.com.do",
    "accounts.google.com.ec",
    "accounts.google.com.eg",
    "accounts.google.com.et",
    "accounts.google.com.fj",
    "accounts.google.com.gh",
    "accounts.google.com.gi",
    "accounts.google.com.gt",
    "accounts.google.com.hk",
    "accounts.google.com.jm",
    "accounts.google.com.kh",
    "accounts.google.com.kw",
    "accounts.google.com.lb",
    "accounts.google.com.ly",
    "accounts.google.com.mm",
    "accounts.google.com.mt",
    "accounts.google.com.mx",
    "accounts.google.com.my",
    "accounts.google.com.na",
    "accounts.google.com.ng",
    "accounts.google.com.ni",
    "accounts.google.com.np",
    "accounts.google.com.om",
    "accounts.google.com.pa",
    "accounts.google.com.pe",
    "accounts.google.com.pg",
    "accounts.google.com.ph",
    "accounts.google.com.pk",
    "accounts.google.com.pr",
    "accounts.google.com.py",
    "accounts.google.com.qa",
    "accounts.google.com.sa",
    "accounts.google.com.sb",
    "accounts.google.com.sg",
    "accounts.google.com.sl",
    "accounts.google.com.sv",
    "accounts.google.com.tj",
    "accounts.google.com.tr",
    "accounts.google.com.tw",
    "accounts.google.com.ua",
    "accounts.google.com.uy",
    "accounts.google.com.vc",
    "accounts.google.com.vn",
    "accounts.google.cv",
    "accounts.google.cz",
    "accounts.google.de",
    "accounts.google.dj",
    "accounts.google.dk",
    "accounts.google.dm",
    "accounts.google.dz",
    "accounts.google.ee",
    "accounts.google.es",
    "accounts.google.fi",
    "accounts.google.fm",
    "accounts.google.fr",
    "accounts.google.ga",
    "accounts.google.ge",
    "accounts.google.gg",
    "accounts.google.gl",
    "accounts.google.gm",
    "accounts.google.gr",
    "accounts.google.gy",
    "accounts.google.hn",
    "accounts.google.hr",
    "accounts.google.ht",
    "accounts.google.hu",
    "accounts.google.ie",
    "accounts.google.im",
    "accounts.google.iq",
    "accounts.google.is",
    "accounts.google.it",
    "accounts.google.je",
    "accounts.google.jo",
    "accounts.google.kg",
    "accounts.google.ki",
    "accounts.google.kz",
    "accounts.google.la",
    "accounts.google.li",
    "accounts.google.lk",
    "accounts.google.lt",
    "accounts.google.lu",
    "accounts.google.lv",
    "accounts.google.md",
    "accounts.google.me",
    "accounts.google.mg",
    "accounts.google.mk",
    "accounts.google.ml",
    "accounts.google.mn",
    "accounts.google.mu",
    "accounts.google.mv",
    "accounts.google.mw",
    "accounts.google.ne",
    "accounts.google.nl",
    "accounts.google.no",
    "accounts.google.nr",
    "accounts.google.nu",
    "accounts.google.pl",
    "accounts.google.pn",
    "accounts.google.ps",
    "accounts.google.pt",
    "accounts.google.ro",
    "accounts.google.rs",
    "accounts.google.ru",
    "accounts.google.rw",
    "accounts.google.sc",
    "accounts.google.se",
    "accounts.google.sh",
    "accounts.google.si",
    "accounts.google.sk",
    "accounts.google.sm",
    "accounts.google.sn",
    "accounts.google.so",
    "accounts.google.sr",
    "accounts.google.st",
    "accounts.google.td",
    "accounts.google.tg",
    "accounts.google.tl",
    "accounts.google.tm",
    "accounts.google.tn",
    "accounts.google.to",
    "accounts.google.tt",
    "accounts.google.vu",
    "accounts.google.ws",
];

/// Google Chat's login: Google's account pages and google.com's subdomains,
/// and YouTube's, which the login passes through to set its cookies.
pub(crate) const GOOGLE_CHAT: LoginPage = LoginPage {
    label: "googlechat-login-",
    title: "Log in to Google Chat",
    page: crm_chat_gchat::LOGIN_PAGE,
    sites: GOOGLE_SITES,
};

/// Google Messages' login: Google's account pages, as Google Chat's, up to a
/// page of messages.google.com. The emoji to pick on the phone comes after
/// it, in the app.
pub(crate) const GOOGLE_MESSAGES: LoginPage = LoginPage {
    label: "googlemessages-login-",
    title: "Log in to Google Messages",
    page: crm_chat_gmessages::LOGIN_PAGE,
    sites: GOOGLE_SITES,
};

/// LinkedIn's login: its own pages, and the puzzle its checks put in them
/// (Arkose Labs), which the person solves.
pub(crate) const LINKEDIN: LoginPage = LoginPage {
    label: "linkedin-login-",
    title: "Log in to LinkedIn",
    page: crm_chat_linkedin::LOGIN_PAGE,
    sites: &["linkedin.com", "arkoselabs.com", "funcaptcha.com"],
};

/// X's login: its own pages, and the puzzle its checks put in them (Arkose
/// Labs), which the person solves.
pub(crate) const X: LoginPage = LoginPage {
    label: "x-login-",
    title: "Log in to X",
    page: crm_chat_x::LOGIN_PAGE,
    sites: &["x.com", "twitter.com", "arkoselabs.com", "funcaptcha.com"],
};

/// The networks whose login window this module opens.
pub(crate) const PAGES: [&LoginPage; 5] = [&DISCORD, &GOOGLE_CHAT, &GOOGLE_MESSAGES, &LINKEDIN, &X];

/// This module's window of a network, if it opens one.
pub(crate) fn page(network: NetworkName) -> Option<&'static LoginPage> {
    match network {
        NetworkName::Discord => Some(&DISCORD),
        NetworkName::GoogleChat => Some(&GOOGLE_CHAT),
        NetworkName::GoogleMessages => Some(&GOOGLE_MESSAGES),
        NetworkName::LinkedIn => Some(&LINKEDIN),
        NetworkName::X => Some(&X),
        _ => None,
    }
}

/// Reads the keys the network wants from the page's `localStorage`. A page
/// may have hidden its own `window.localStorage` (Discord's does): a blank
/// frame of the same origin has the same storage.
const STORED: &str = r#"((keys) => {
  let storage = null;
  let frame = null;
  try { storage = window.localStorage; } catch (e) {}
  if (!storage) {
    try {
      frame = document.createElement('iframe');
      frame.style.display = 'none';
      document.documentElement.appendChild(frame);
      storage = frame.contentWindow.localStorage;
    } catch (e) {}
  }
  const found = {};
  if (storage) {
    for (const key of keys) {
      const value = storage.getItem(key);
      if (value !== null) found[key] = value;
    }
  }
  if (frame) frame.remove();
  return { timeZone: Intl.DateTimeFormat().resolvedOptions().timeZone || '', found };
})(KEYS)"#;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Stored {
    time_zone: String,
    found: BTreeMap<String, String>,
}

fn stored_script(keys: &[String]) -> String {
    STORED.replace(
        "KEYS",
        &serde_json::to_string(keys).unwrap_or_else(|_| "[]".to_owned()),
    )
}

/// Why each window login ended without an account, for the page's next
/// poll, by network and account id.
static FAILED: Mutex<Option<HashMap<(NetworkName, String), String>>> = Mutex::new(None);

fn failed(network: NetworkName, id: &str, error: Option<String>) -> Option<String> {
    let mut all = FAILED.lock().unwrap_or_else(PoisonError::into_inner);
    let all = all.get_or_insert_default();
    let key = (network, id.to_owned());
    match error {
        Some(error) => all.insert(key, error),
        None => all.remove(&key),
    }
}

/// `begin_login`: the network's own answer; for a window login, the window
/// opens too.
pub(crate) async fn begin(
    app: &tauri::AppHandle,
    network: &Arc<dyn Network>,
    id: &str,
    method: LoginMethod,
) -> Result<AuthStep> {
    let name = network.network();
    failed(name, id, None);
    if let Some(window) = page(name).and_then(|page| LoginWindow::get(app, page, id).ok().flatten())
    {
        // Another way chosen: the window of the last try goes.
        if method != LoginMethod::Window {
            window.close();
        }
    }
    let window = method == LoginMethod::Window;
    let step = network.begin_login(id, method).await?;
    if window && matches!(step, AuthStep::Window { .. }) {
        let page = page(name).ok_or_else(|| Error::new("this network has no login window"))?;
        // The mock network has a page of its own, on its control port: a
        // test finishes that login there, and no real page opens.
        if network
            .login_page()
            .is_some_and(|named| named.url == page.page)
        {
            page.open(app, id, None).map_err(Error::new)?;
        }
    }
    Ok(step)
}

/// `poll`: what the window holds while it is open, the network's own
/// answer otherwise.
pub(crate) async fn poll(
    app: &tauri::AppHandle,
    network: &Arc<dyn Network>,
    id: &str,
) -> Result<AuthStep> {
    let name = network.network();
    let window = page(name).and_then(|page| LoginWindow::get(app, page, id).ok().flatten());
    let Some(window) = window else {
        if let Some(error) = failed(name, id, None) {
            // The page polls until the person leaves the login: keep saying why.
            failed(name, id, Some(error.clone()));
            return Err(Error::new(error));
        }
        return network.poll(id).await;
    };
    let Some(login_page) = network.login_page() else {
        return network.poll(id).await;
    };
    let reads = window.clone();
    let login = tauri::async_runtime::spawn_blocking(move || read(&reads, &login_page))
        .await
        .map_err(|error| Error::new(error.to_string()))?
        .map_err(Error::new)?;
    let waiting = AuthStep::Window { id: id.to_owned() };
    let Some(login) = login else {
        return Ok(waiting);
    };
    match network.finish_window(id, login).await {
        Ok(Some(step)) => {
            window.close();
            Ok(step)
        }
        Ok(None) => Ok(waiting),
        Err(error) => {
            window.close();
            failed(name, id, Some(error.to_string()));
            Err(error)
        }
    }
}

/// `logout`: the window of a login given up closes; the network forgets
/// the account.
pub(crate) async fn logout(
    app: &tauri::AppHandle,
    network: &Arc<dyn Network>,
    id: &str,
) -> Result<()> {
    let name = network.network();
    failed(name, id, None);
    if let Some(window) = page(name).and_then(|page| LoginWindow::get(app, page, id).ok().flatten())
    {
        window.close();
    }
    network.logout(id).await
}

/// What the window holds now: its address, its cookies for the network's
/// sites, the stored values it wants, and its browser. `None` when the page
/// does not answer (between two pages): the next poll asks again.
fn read(
    window: &LoginWindow,
    page: &crm_chat_network::LoginPage,
) -> std::result::Result<Option<WindowLogin>, String> {
    let url = window.url()?;
    let mut cookies = Vec::new();
    for site in &page.cookie_sites {
        let site = format!("https://{site}/");
        cookies.extend(window.cookies(&site)?.into_iter().map(cookie));
    }
    let stored = if page.storage.is_empty() {
        None
    } else {
        login_window::ask::<Stored>(window, &stored_script(&page.storage))?
    };
    let Some(mut identity) = crate::messenger_login::browser(window)? else {
        return Ok(None);
    };
    let identity = {
        let mut network = crm_chat_network::BrowserIdentity {
            user_agent: std::mem::take(&mut identity.user_agent),
            client_hints: std::mem::take(&mut identity.client_hints),
            accept_language: std::mem::take(&mut identity.accept_language),
            time_zone: String::new(),
        };
        if let Some(stored) = &stored {
            network.time_zone = stored.time_zone.clone();
        }
        network
    };
    Ok(Some(WindowLogin {
        url: url.to_string(),
        cookies,
        identity,
        stored: stored.map(|s| s.found).unwrap_or_default(),
        late: false,
    }))
}

fn cookie(cookie: tauri::webview::Cookie<'static>) -> WindowCookie {
    WindowCookie {
        name: cookie.name().to_owned(),
        value: cookie.value().to_owned(),
        domain: cookie.domain().unwrap_or("").to_owned(),
        path: cookie.path().unwrap_or("/").to_owned(),
        expires: cookie.expires_datetime().map(|at| at.unix_timestamp()),
        secure: cookie.secure().unwrap_or(false),
        http_only: cookie.http_only().unwrap_or(false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> tauri::Url {
        text.parse().expect("url")
    }

    #[test]
    fn discords_window_shows_discord_only() {
        assert!(DISCORD.allows(&url("https://discord.com/login")));
        assert!(DISCORD.allows(&url("https://canary.discord.com/channels/@me")));
        assert!(!DISCORD.allows(&url("http://discord.com/login")));
        assert!(!DISCORD.allows(&url("https://discord.com.example.org/login")));
        assert!(!DISCORD.allows(&url("https://notdiscord.com/")));
        assert!(DISCORD.owns("discord-login-a"));
        assert_eq!(
            page(NetworkName::Discord).map(|p| p.page),
            Some(DISCORD.page)
        );
        assert!(page(NetworkName::Messenger).is_none());
    }

    #[test]
    fn the_window_is_the_one_the_network_names() {
        let accounts = crm_chat_discord::page::Accounts::new(
            std::env::temp_dir().join(format!("crm-chat-trait-login-{}", std::process::id())),
        );
        let named = Network::login_page(&accounts).expect("a login page");
        assert_eq!(named.url, DISCORD.page);
        for site in &named.cookie_sites {
            assert!(DISCORD.allows(&url(&format!("https://{site}/"))));
        }
    }

    #[test]
    fn google_chats_window_is_the_one_it_names_and_shows_google_only() {
        let accounts = crm_chat_gchat::accounts(std::env::temp_dir());
        let named = Network::login_page(&accounts).expect("a login page");
        assert_eq!(named.url, GOOGLE_CHAT.page);
        for site in &named.cookie_sites {
            assert!(GOOGLE_CHAT.allows(&url(&format!("https://{site}/"))));
        }
        assert!(!GOOGLE_CHAT.allows(&url("https://google.com.example.org/")));
        assert!(!GOOGLE_CHAT.allows(&url("http://accounts.google.com/")));
    }

    #[test]
    fn google_messages_window_is_the_one_it_names_and_shows_google_only() {
        let accounts = crm_chat_gmessages::accounts(std::env::temp_dir());
        let named = Network::login_page(&accounts).expect("a login page");
        assert_eq!(named.url, GOOGLE_MESSAGES.page);
        assert!(GOOGLE_MESSAGES.allows(&url(&named.url)));
        for site in &named.cookie_sites {
            assert!(GOOGLE_MESSAGES.allows(&url(&format!("https://{site}/"))));
        }
        // The pages of the person's country, on the way out of the login.
        for host in [
            "accounts.google.nl",
            "accounts.google.co.uk",
            "accounts.google.com.ua",
        ] {
            for page in [&GOOGLE_MESSAGES, &GOOGLE_CHAT] {
                assert!(page.allows(&url(&format!("https://{host}/accounts/SetSID"))));
            }
        }
        assert!(!GOOGLE_MESSAGES.allows(&url("https://accounts.google.nl.example.org/")));
        assert!(!GOOGLE_MESSAGES.allows(&url("https://accounts-google.nl/")));
        assert!(!GOOGLE_MESSAGES.allows(&url("https://google.com.example.org/")));
        assert!(!GOOGLE_MESSAGES.allows(&url("http://accounts.google.com/")));
        // Google is told what kind of browser this is, and decides.
        assert!(!GOOGLE_MESSAGES.asks_for_desktop_site());
        assert!(LINKEDIN.asks_for_desktop_site());
        assert!(!GOOGLE_CHAT.owns("googlemessages-login-a"));
    }

    #[test]
    fn linkedins_window_is_the_one_it_names_and_shows_linkedin_only() {
        let accounts = crm_chat_linkedin::accounts(std::env::temp_dir());
        let named = Network::login_page(&accounts).expect("a login page");
        assert_eq!(named.url, LINKEDIN.page);
        for site in &named.cookie_sites {
            assert!(LINKEDIN.allows(&url(&format!("https://{site}/"))));
        }
        assert!(!LINKEDIN.allows(&url("https://linkedin.com.example.org/")));
        assert!(!LINKEDIN.allows(&url("https://accounts.google.com/")));
    }

    #[test]
    fn xs_window_is_the_one_it_names_and_shows_x_only() {
        let accounts = crm_chat_x::accounts(std::env::temp_dir());
        let named = Network::login_page(&accounts).expect("a login page");
        assert_eq!(named.url, X.page);
        for site in &named.cookie_sites {
            assert!(X.allows(&url(&format!("https://{site}/"))));
        }
        assert!(!X.allows(&url("https://notx.com/")));
        assert!(!X.allows(&url("https://x.com.example.org/")));
    }

    #[test]
    fn the_storage_script_names_the_keys() {
        let script = stored_script(&["token".to_owned(), "fingerprint".to_owned()]);
        assert!(script.contains(r#"(["token","fingerprint"])"#));
        let answer: Stored =
            serde_json::from_str(r#"{"timeZone":"Europe/Kyiv","found":{"token":"\"abc\""}}"#)
                .expect("parses");
        assert_eq!(answer.time_zone, "Europe/Kyiv");
        assert_eq!(answer.found["token"], "\"abc\"");
    }
}
