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

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex, PoisonError};

use crm_chat_core::{AuthStep, Network as NetworkName};
use crm_chat_network::{Error, LoginMethod, Network, Result, WindowCookie, WindowLogin};
use serde::Deserialize;

use crate::login_window::{self, Kept, LoginPage, LoginWindow};

/// Discord's login: discord.com and its subdomains, and the frames its
/// checks put in the page (hCaptcha's captcha, Cloudflare's challenge).
pub(crate) const DISCORD: LoginPage = LoginPage {
    label: "discord-login-",
    title: "Log in to Discord",
    page: crm_chat_discord::window_login::LOGIN_PAGE,
    sites: &["discord.com", "hcaptcha.com", "challenges.cloudflare.com"],
};

/// Where Google's login goes: google.com and its subdomains (its account,
/// recovery, passkey and consent pages), YouTube's, which it passes through to
/// set its cookies, and the same of the person's country, which it passes
/// through too (www.google.com/supported_domains). All of them are Google's own.
const GOOGLE_SITES: &[&str] = &[
    "google.com",
    "youtube.com",
    "google.ad",
    "google.ae",
    "google.al",
    "google.am",
    "google.as",
    "google.at",
    "google.az",
    "google.ba",
    "google.be",
    "google.bf",
    "google.bg",
    "google.bi",
    "google.bj",
    "google.bs",
    "google.bt",
    "google.by",
    "google.ca",
    "google.cat",
    "google.cd",
    "google.cf",
    "google.cg",
    "google.ch",
    "google.ci",
    "google.cl",
    "google.cm",
    "google.cn",
    "google.co.ao",
    "google.co.bw",
    "google.co.ck",
    "google.co.cr",
    "google.co.id",
    "google.co.il",
    "google.co.in",
    "google.co.jp",
    "google.co.ke",
    "google.co.kr",
    "google.co.ls",
    "google.co.ma",
    "google.co.mz",
    "google.co.nz",
    "google.co.th",
    "google.co.tz",
    "google.co.ug",
    "google.co.uk",
    "google.co.uz",
    "google.co.ve",
    "google.co.vi",
    "google.co.za",
    "google.co.zm",
    "google.co.zw",
    "google.com.af",
    "google.com.ag",
    "google.com.ar",
    "google.com.au",
    "google.com.bd",
    "google.com.bh",
    "google.com.bn",
    "google.com.bo",
    "google.com.br",
    "google.com.bz",
    "google.com.co",
    "google.com.cu",
    "google.com.cy",
    "google.com.do",
    "google.com.ec",
    "google.com.eg",
    "google.com.et",
    "google.com.fj",
    "google.com.gh",
    "google.com.gi",
    "google.com.gt",
    "google.com.hk",
    "google.com.jm",
    "google.com.kh",
    "google.com.kw",
    "google.com.lb",
    "google.com.ly",
    "google.com.mm",
    "google.com.mt",
    "google.com.mx",
    "google.com.my",
    "google.com.na",
    "google.com.ng",
    "google.com.ni",
    "google.com.np",
    "google.com.om",
    "google.com.pa",
    "google.com.pe",
    "google.com.pg",
    "google.com.ph",
    "google.com.pk",
    "google.com.pr",
    "google.com.py",
    "google.com.qa",
    "google.com.sa",
    "google.com.sb",
    "google.com.sg",
    "google.com.sl",
    "google.com.sv",
    "google.com.tj",
    "google.com.tr",
    "google.com.tw",
    "google.com.ua",
    "google.com.uy",
    "google.com.vc",
    "google.com.vn",
    "google.cv",
    "google.cz",
    "google.de",
    "google.dj",
    "google.dk",
    "google.dm",
    "google.dz",
    "google.ee",
    "google.es",
    "google.fi",
    "google.fm",
    "google.fr",
    "google.ga",
    "google.ge",
    "google.gg",
    "google.gl",
    "google.gm",
    "google.gr",
    "google.gy",
    "google.hn",
    "google.hr",
    "google.ht",
    "google.hu",
    "google.ie",
    "google.im",
    "google.iq",
    "google.is",
    "google.it",
    "google.je",
    "google.jo",
    "google.kg",
    "google.ki",
    "google.kz",
    "google.la",
    "google.li",
    "google.lk",
    "google.lt",
    "google.lu",
    "google.lv",
    "google.md",
    "google.me",
    "google.mg",
    "google.mk",
    "google.ml",
    "google.mn",
    "google.mu",
    "google.mv",
    "google.mw",
    "google.ne",
    "google.nl",
    "google.no",
    "google.nr",
    "google.nu",
    "google.pl",
    "google.pn",
    "google.ps",
    "google.pt",
    "google.ro",
    "google.rs",
    "google.ru",
    "google.rw",
    "google.sc",
    "google.se",
    "google.sh",
    "google.si",
    "google.sk",
    "google.sm",
    "google.sn",
    "google.so",
    "google.sr",
    "google.st",
    "google.td",
    "google.tg",
    "google.tl",
    "google.tm",
    "google.tn",
    "google.to",
    "google.tt",
    "google.vu",
    "google.ws",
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

/// The window logins whose window this module opened, by network and account
/// id: once the window is gone without an account, the person closed it.
static OPENED: Mutex<BTreeSet<(&'static str, String)>> = Mutex::new(BTreeSet::new());

/// The window logins that are through at the network while their window stays
/// open: Google Messages' check runs in it (`google_check.rs`), which closes
/// it. Nothing is read from it here meanwhile.
static LEFT_OPEN: Mutex<BTreeSet<(&'static str, String)>> = Mutex::new(BTreeSet::new());

fn left_open(network: NetworkName, id: &str) -> bool {
    LEFT_OPEN
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .contains(&(network.as_str(), id.to_owned()))
}

fn leave_open(network: NetworkName, id: &str, open: bool) {
    let mut all = LEFT_OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    let key = (network.as_str(), id.to_owned());
    if open {
        all.insert(key);
    } else {
        all.remove(&key);
    }
}

/// Whether a login that answers `step` may still need its window: until the
/// phone has the word, or it has ended.
fn needs_its_window(network: NetworkName, step: &Result<AuthStep>) -> bool {
    cfg!(target_os = "linux")
        && network == NetworkName::GoogleMessages
        && matches!(step, Ok(AuthStep::Emoji { emoji, .. }) if emoji.is_empty())
}

const CLOSED: &str = "The login window was closed before the login was through. Try again";

fn opened(network: NetworkName, id: &str, open: bool) {
    let mut all = OPENED.lock().unwrap_or_else(PoisonError::into_inner);
    let key = (network.as_str(), id.to_owned());
    if open {
        all.insert(key);
    } else {
        all.remove(&key);
    }
}

/// What a login says whose window is gone: the network's answer, except that
/// the person is no longer at a window this module had opened.
fn after_the_window(network: NetworkName, id: &str, step: Result<AuthStep>) -> Result<AuthStep> {
    let had = OPENED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .contains(&(network.as_str(), id.to_owned()));
    match step {
        Ok(AuthStep::Window { .. }) if had => {
            opened(network, id, false);
            failed(network, id, Some(CLOSED.to_owned()));
            Err(Error::new(CLOSED))
        }
        step => step,
    }
}

/// Whether Google let the person in and then left them on a page that leads
/// nowhere: the front page of the account or of the search, as after an
/// offer (a passkey, a recovery number) that forgot where the login was
/// going. Any other page may still be asking them something.
fn strayed(page: &LoginPage, login: &WindowLogin) -> bool {
    let Ok(url) = tauri::Url::parse(&login.url) else {
        return false;
    };
    let host = url.host_str().unwrap_or_default();
    page.sites == GOOGLE_SITES
        && url.path() == "/"
        && (host == "myaccount.google.com" || host.starts_with("www.google."))
        && ["SID", "SAPISID"]
            .iter()
            .all(|name| login.cookies.iter().any(|cookie| cookie.name == *name))
}

/// Sends a window to `page`.
pub(crate) fn go_script(page: &str) -> String {
    format!(
        "(() => {{ location.assign({}); return true; }})()",
        serde_json::Value::from(page)
    )
}

/// The browser a network keeps for its logins, for the window of `id`, or of
/// the person of account `again` logging in again. Only Google Messages does:
/// Google's check has to run in the browser that logged in, and a try that it
/// stopped goes on without a new login (`crates/gmessages/src/profile.rs`).
#[cfg(target_os = "linux")]
fn kept(
    app: &tauri::AppHandle,
    network: NetworkName,
    id: &str,
    again: Option<&str>,
) -> Result<Option<Kept>> {
    use tauri::Manager;
    if network != NetworkName::GoogleMessages {
        return Ok(None);
    }
    let data = app
        .path()
        .app_data_dir()
        .map_err(|error| Error::new(error.to_string()))?;
    let root = data.join(crate::kit_networks::GOOGLE_MESSAGES);
    let profile = crm_chat_gmessages::login_profile(&root, id, again)?;
    // Its window is the check's too, once the person is through.
    crate::google_check::hold(&profile, id);
    Ok(Some(Kept {
        profile,
        // It is through once Google gives this one, so it has to be anew.
        without: &[crm_chat_gmessages::ARRIVAL],
    }))
}

#[cfg(not(target_os = "linux"))]
fn kept(
    _app: &tauri::AppHandle,
    _network: NetworkName,
    _id: &str,
    _again: Option<&str>,
) -> Result<Option<Kept>> {
    Ok(None)
}

/// `begin_login`: the network's own answer; for a window login, the window
/// opens too. `again`: the account whose person logs in again.
pub(crate) async fn begin(
    app: &tauri::AppHandle,
    network: &Arc<dyn Network>,
    id: &str,
    method: LoginMethod,
    again: Option<&str>,
) -> Result<AuthStep> {
    let name = network.network();
    failed(name, id, None);
    opened(name, id, false);
    let late = left_open(name, id);
    leave_open(name, id, false);
    if let Some(window) = page(name).and_then(|page| LoginWindow::get(app, page, id).ok().flatten())
    {
        // Another way chosen: the window of the last try goes. So does one
        // that was the last try's check's.
        if late || method != LoginMethod::Window {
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
            let kept = kept(app, name, id, again)?;
            page.open_kept(app, id, None, kept).map_err(Error::new)?;
            opened(name, id, true);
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
    let shown = page(name);
    let window = match shown.map(|page| LoginWindow::get(app, page, id)) {
        Some(Ok(window)) => window,
        // Not told is not closed.
        Some(Err(_)) => return network.poll(id).await,
        None => None,
    };
    let Some(window) = window else {
        if let Some(error) = failed(name, id, None) {
            // The page polls until the person leaves the login: keep saying why.
            failed(name, id, Some(error.clone()));
            return Err(Error::new(error));
        }
        return after_the_window(name, id, network.poll(id).await);
    };
    if left_open(name, id) {
        let step = network.poll(id).await;
        if !needs_its_window(name, &step) {
            leave_open(name, id, false);
            window.close();
        }
        return step;
    }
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
    let back = shown
        .filter(|page| strayed(page, &login))
        .map(|page| go_script(page.page));
    match network.finish_window(id, login).await {
        Ok(Some(step)) => {
            opened(name, id, false);
            let step = Ok(step);
            if needs_its_window(name, &step) {
                leave_open(name, id, true);
            } else {
                window.close();
            }
            step
        }
        Ok(None) => {
            if let Some(script) = back {
                let ask = move || login_window::ask::<bool>(&window, &script);
                let _ = tauri::async_runtime::spawn_blocking(ask).await;
            }
            Ok(waiting)
        }
        Err(error) => {
            opened(name, id, false);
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
    opened(name, id, false);
    leave_open(name, id, false);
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

pub(crate) fn cookie(cookie: tauri::webview::Cookie<'static>) -> WindowCookie {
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

    /// Every kind of page between the password and Messages for web.
    #[test]
    fn googles_window_goes_through_every_page_of_a_login() {
        for page in [
            "https://accounts.google.com/v3/signin/challenge/pwd",
            "https://accounts.google.com/v3/signin/speedbump/passkeyenrollment",
            "https://accounts.google.com/signin/v2/challenge/ipp/consent",
            "https://accounts.google.com/CheckCookie",
            "https://gds.google.com/web/chip",
            "https://gds.google.com/web/recoveryoptions",
            "https://myaccount.google.com/interstitials/birthday",
            "https://myaccount.google.com/signinoptions/passkeys",
            "https://consent.google.com/ml",
            "https://consent.google.nl/ml",
            "https://accounts.youtube.com/accounts/SetSID",
            "https://accounts.google.nl/accounts/SetSID",
            "https://www.google.nl/",
            "https://accounts.google.com.hk/accounts/SetSID",
            "https://accounts.google.cat/accounts/SetSID",
            "https://messages.google.com/accounts/SetOSID",
            "https://messages.google.com/web/config",
        ] {
            assert!(GOOGLE_MESSAGES.allows(&url(page)), "{page}");
        }
        // Another company's login, and look-alikes.
        for page in [
            "https://login.example.org/saml",
            "https://notgoogle.nl/",
            "https://google.example/",
            "https://google.nl.example.org/",
        ] {
            assert!(!GOOGLE_MESSAGES.allows(&url(page)), "{page}");
        }
    }

    fn at(page: &str, cookies: &[&str]) -> WindowLogin {
        WindowLogin {
            url: page.to_owned(),
            cookies: cookies
                .iter()
                .map(|name| cookie(tauri::webview::Cookie::new((*name).to_owned(), "x")))
                .collect(),
            identity: crm_chat_network::BrowserIdentity {
                user_agent: String::new(),
                client_hints: Vec::new(),
                accept_language: String::new(),
                time_zone: String::new(),
            },
            stored: BTreeMap::new(),
            late: false,
        }
    }

    #[test]
    fn a_google_login_left_on_a_front_page_is_sent_on() {
        let through = ["SID", "SAPISID"];
        for (page, cookies, sent_on) in [
            ("https://myaccount.google.com/?pli=1", &through[..], true),
            ("https://www.google.nl/", &through, true),
            // Not in yet, or still asked something.
            ("https://myaccount.google.com/", &[], false),
            (
                "https://myaccount.google.com/signinoptions/passkeys",
                &through,
                false,
            ),
            ("https://gds.google.com/", &through, false),
            ("https://accounts.google.com/", &through, false),
        ] {
            let login = at(page, cookies);
            assert_eq!(strayed(&GOOGLE_MESSAGES, &login), sent_on, "{page}");
            assert!(!strayed(&DISCORD, &login));
        }
        assert!(go_script(GOOGLE_MESSAGES.page).contains("location.assign(\"https://accounts."));
    }

    #[test]
    fn a_window_the_person_closed_is_said() {
        let (network, id) = (NetworkName::GoogleMessages, "closed-window");
        let window = || Ok(AuthStep::Window { id: id.to_owned() });
        // A window elsewhere (the mock network's) is waited for.
        assert_eq!(after_the_window(network, id, window()), window());
        opened(network, id, true);
        // Read and closed by this module: the login goes on without it.
        let emoji = || {
            Ok(AuthStep::Emoji {
                id: id.to_owned(),
                emoji: String::new(),
            })
        };
        assert_eq!(after_the_window(network, id, emoji()), emoji());
        assert_eq!(
            after_the_window(network, id, window()).unwrap_err().text(),
            CLOSED
        );
        assert_eq!(failed(network, id, None).as_deref(), Some(CLOSED));
        assert_eq!(after_the_window(network, id, window()), window());
    }

    #[test]
    fn google_messages_window_stays_until_the_phone_has_its_part() {
        let emoji = |emoji: &str| {
            Ok(AuthStep::Emoji {
                id: "a".to_owned(),
                emoji: emoji.to_owned(),
            })
        };
        let google = NetworkName::GoogleMessages;
        assert_eq!(
            needs_its_window(google, &emoji("")),
            cfg!(target_os = "linux")
        );
        assert!(!needs_its_window(google, &emoji("🦊")));
        assert!(!needs_its_window(google, &Err(Error::new("no"))));
        assert!(!needs_its_window(NetworkName::Discord, &emoji("")));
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
