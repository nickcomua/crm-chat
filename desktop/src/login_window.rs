//! A window that shows a network's own login page (Messenger's, Instagram's,
//! TikTok's), on the desktop and on Android.
//!
//! The window has none of the shell's commands (the capability names the
//! main window only), goes to the network's own sites only, and keeps
//! nothing on this device, except where the network keeps the browser a login
//! was made in ([`Kept`]). The network's login module opens it, and reads
//! its address, cookies and browser until the person is in.
//!
//! On the desktop it is a second webview window. On Android Tauri cannot
//! read another window's cookies, so it is a WebView of the app's own, over
//! the page (`LoginPlugin.kt`); this module is its only caller.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use crm_chat_network::WindowCookie;
use serde::de::DeserializeOwned;
use tauri::webview::Cookie;
use tauri::Url;

/// How long a window's page may take to answer a question.
const ANSWER_WAIT: Duration = Duration::from_secs(5);

/// Why a login is refused where another account was to log in again.
pub(crate) const ANOTHER_ACCOUNT: &str =
    "That is another account than the one to log in again. Use Add account for it.";

/// A network's login.
#[derive(Clone)]
pub(crate) struct LoginPage {
    /// The window's label before the account's id. Contains `-login-`.
    pub label: &'static str,
    pub title: &'static str,
    pub page: &'static str,
    /// The sites the window may go to, each with its subdomains.
    pub sites: &'static [&'static str],
}

impl LoginPage {
    fn label(&self, id: &str) -> String {
        format!("{}{id}", self.label)
    }

    /// Whether the window may show `url`.
    pub(crate) fn allows(&self, url: &Url) -> bool {
        if url.scheme() == "about" {
            return true;
        }
        url.scheme() == "https"
            && url.host_str().is_some_and(|host| {
                self.sites.iter().any(|site| {
                    host.strip_suffix(site)
                        .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
                })
            })
    }

    /// Whether Android's window asks for the site's desktop pages, and so says
    /// it is a desktop browser. Not to log in to Google Messages: Google
    /// turns some embedded browsers away, and this one says what it is.
    #[cfg(any(target_os = "android", test))]
    pub(crate) fn asks_for_desktop_site(&self) -> bool {
        !self.label.starts_with("googlemessages-")
    }

    /// Whether somebody has something to do in the window: one that only
    /// shows what goes on (`google_check.rs`) leaves them where they are.
    #[cfg(any(desktop, test))]
    pub(crate) fn takes_the_person(&self) -> bool {
        self.label != crate::google_check::PAGE.label
    }

    /// Whether the window, or a frame in its page, may load `url`: the two
    /// are asked about alike. A frame may be another site's, as a captcha's
    /// is. On Linux `login_browser.rs` holds the window itself to
    /// [`LoginPage::allows`].
    #[cfg(any(desktop, test))]
    pub(crate) fn loads(&self, url: &Url) -> bool {
        #[cfg(target_os = "linux")]
        return crate::login_browser::loads(url);
        #[cfg(not(target_os = "linux"))]
        self.allows(url)
    }

    /// Whether a window is one of this network's logins.
    #[cfg(any(desktop, test))]
    pub(crate) fn owns(&self, label: &str) -> bool {
        label.starts_with(self.label)
    }
}

/// The browser of an account whose person logs in again: Meta knows it by
/// these cookies, and a login from a browser it does not know is one more
/// thing for it to check. Only for that account: `user` must be who logs in.
pub(crate) struct Device {
    pub user: String,
    pub cookies: Vec<WindowCookie>,
}

/// A browser kept on this device for a login: its cookies and storage stay in
/// `profile`, and every window of that profile has them. Android keeps none:
/// its windows start clean (`LoginPlugin.kt`), with the cookies given.
#[cfg_attr(target_os = "android", allow(dead_code))]
pub(crate) struct Kept {
    pub profile: PathBuf,
    /// Cookies, by host and name, that the window begins without.
    pub without: &'static [(&'static str, &'static str)],
}

/// A kept cookie as Tauri takes it. On Linux `login_browser.rs` sets them:
/// this type forgets that a cookie is a whole domain's.
#[cfg(any(not(target_os = "linux"), test))]
fn browser_cookie(cookie: &WindowCookie, page: &str) -> Cookie<'static> {
    let mut set = Cookie::build((cookie.name.clone(), cookie.value.clone()))
        .path(cookie.path.clone())
        .secure(cookie.secure)
        .http_only(cookie.http_only);
    // Android sets each on the page it opens, so the page's own need no
    // domain; some (`__Host-…`) may name none.
    let own = Url::parse(page).is_ok_and(|page| page.host_str() == Some(&cookie.domain));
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

/// By login window (its label), whom the login is for.
static FOR_USER: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());

impl LoginPage {
    /// Opens an account's login, from `device` when the person logs in again.
    pub(crate) fn open(
        &self,
        app: &tauri::AppHandle,
        id: &str,
        device: Option<Device>,
    ) -> Result<(), String> {
        self.open_kept(app, id, device, None)
    }

    /// The same in a browser that is kept, or as ever where `kept` is none.
    pub(crate) fn open_kept(
        &self,
        app: &tauri::AppHandle,
        id: &str,
        device: Option<Device>,
        kept: Option<Kept>,
    ) -> Result<(), String> {
        let (user, cookies) = device.map_or((None, Vec::new()), |device| {
            (Some(device.user), device.cookies)
        });
        self.expect(id, user);
        LoginWindow::open(app, self, id, cookies, kept)
    }

    /// Notes whom the login of account `id` is for; `None`: anyone.
    pub(crate) fn expect(&self, id: &str, user: Option<String>) {
        let mut all = FOR_USER.lock().unwrap_or_else(PoisonError::into_inner);
        match user {
            Some(user) => all.insert(self.label(id), user),
            None => all.remove(&self.label(id)),
        };
    }

    /// Refuses the login of `user` where another account's was asked for: it
    /// came from that account's browser.
    pub(crate) fn is_for(&self, id: &str, user: &str) -> Result<(), String> {
        let all = FOR_USER.lock().unwrap_or_else(PoisonError::into_inner);
        match all.get(&self.label(id)) {
            Some(expected) if expected != user => Err(ANOTHER_ACCOUNT.to_owned()),
            _ => Ok(()),
        }
    }
}

/// Asks the window's page. `None` when it does not answer, as it may not
/// between two pages: the next poll asks again.
pub(crate) fn ask<T: DeserializeOwned>(
    window: &LoginWindow,
    script: &str,
) -> Result<Option<T>, String> {
    let answer = window.ask(script)?;
    Ok(answer.and_then(|json| serde_json::from_str(&json).ok()))
}

pub(crate) use shell::{plugin, LoginWindow};

#[cfg(desktop)]
mod shell {
    use tauri::{Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

    use super::{Cookie, Kept, LoginPage, Url, WindowCookie, ANSWER_WAIT};

    /// An open login window. Its questions wait for the window's thread, so
    /// never ask them on that thread.
    #[derive(Clone)]
    pub(crate) struct LoginWindow(WebviewWindow);

    #[cfg(target_os = "linux")]
    const NO_COOKIES: &str = "the window did not take its cookies";

    /// Nothing to set up on the desktop.
    pub(crate) fn plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
        tauri::plugin::Builder::new("login-window").build()
    }

    fn text(error: tauri::Error) -> String {
        error.to_string()
    }

    impl LoginWindow {
        /// Opens an account's login, or brings the one it has to the front.
        pub(crate) fn open(
            app: &tauri::AppHandle,
            login: &LoginPage,
            id: &str,
            cookies: Vec<WindowCookie>,
            kept: Option<Kept>,
        ) -> Result<(), String> {
            #[cfg(feature = "mock-network")]
            crate::mock::no_real_network::<()>()?;
            if let Some(Self(window)) = Self::get(app, login, id)? {
                let _ = window.set_focus();
                return Ok(());
            }
            let page: Url = login.page.parse().expect("a fixed URL parses");
            // The window is set up, and has its cookies, before the first
            // request.
            let blank = "about:blank".parse().expect("a fixed URL parses");
            let window =
                WebviewWindowBuilder::new(app, login.label(id), WebviewUrl::External(blank))
                    .title(login.title)
                    .inner_size(480.0, 760.0)
                    .devtools(false)
                    .focused(login.takes_the_person());
            let without = kept.as_ref().map_or(&[][..], |kept| kept.without);
            let window = match kept {
                Some(kept) => window.data_directory(kept.profile),
                // Each account logs in from a clean browser.
                None => window.incognito(true),
            };
            let window = window.build().map_err(text)?;
            // One that is not set up is no use, and would be taken for open.
            let ready = Self(window.clone()).prepare(login, cookies, without);
            if let Err(error) = ready.and_then(|()| window.navigate(page).map_err(text)) {
                let _ = window.destroy();
                return Err(error);
            }
            Ok(())
        }

        /// Sets the window up, before its first page.
        fn prepare(
            &self,
            login: &LoginPage,
            cookies: Vec<WindowCookie>,
            without: &'static [(&'static str, &'static str)],
        ) -> Result<(), String> {
            #[cfg(target_os = "linux")]
            {
                let shown = login.clone();
                let (said, hears) = std::sync::mpsc::channel();
                self.0
                    .with_webview(move |webview| {
                        let view = webview.inner();
                        crate::login_browser::prepare(&view, move |url| shown.allows(url));
                        crate::login_browser::set_cookies(&view, cookies, without, move |set| {
                            let _ = said.send(set);
                        });
                    })
                    .map_err(text)?;
                hears.recv_timeout(ANSWER_WAIT).map_err(|_| NO_COOKIES)?
            }
            #[cfg(not(target_os = "linux"))]
            {
                // Only on Linux is a browser kept (`trait_login.rs`).
                let _ = without;
                for cookie in &cookies {
                    let cookie = super::browser_cookie(cookie, login.page);
                    self.0.set_cookie(cookie).map_err(text)?;
                }
                Ok(())
            }
        }

        /// Brings an open window's browser up to these cookies.
        #[cfg(target_os = "linux")]
        pub(crate) fn take_cookies(&self, cookies: Vec<WindowCookie>) -> Result<(), String> {
            let (said, hears) = std::sync::mpsc::channel();
            self.0
                .with_webview(move |webview| {
                    crate::login_browser::set_cookies(&webview.inner(), cookies, &[], move |set| {
                        let _ = said.send(set);
                    });
                })
                .map_err(text)?;
            hears.recv_timeout(ANSWER_WAIT).map_err(|_| NO_COOKIES)?
        }

        /// Runs `script` in each page of `site` the window goes to from now
        /// on, and hands on what it posts to the message handler `name`.
        #[cfg(target_os = "linux")]
        pub(crate) fn run_in_pages(
            &self,
            name: &'static str,
            script: &str,
            site: &'static str,
            hears: impl Fn(String) + Send + 'static,
        ) -> Result<(), String> {
            let script = script.to_owned();
            let (said, ready) = std::sync::mpsc::channel();
            self.0
                .with_webview(move |webview| {
                    let view = webview.inner();
                    let runs =
                        crate::login_browser::run_in_pages(&view, name, &script, site, hears);
                    let _ = said.send(runs);
                })
                .map_err(text)?;
            ready
                .recv_timeout(ANSWER_WAIT)
                .map_err(|_| "the window did not answer".to_owned())?
        }

        /// Says above the page what the window is for, and brings it to the
        /// front.
        #[cfg(target_os = "linux")]
        pub(crate) fn say(&self, title: &str, words: &'static str) -> Result<(), String> {
            self.0.set_title(title).map_err(text)?;
            let window = self.0.clone();
            self.0
                .run_on_main_thread(move || {
                    if let Ok(above) = window.default_vbox() {
                        crate::login_browser::say(&above, words);
                    }
                    let _ = window.unminimize();
                    let _ = window.set_focus();
                })
                .map_err(text)
        }

        pub(crate) fn go(&self, url: &str) -> Result<(), String> {
            let url = url.parse().expect("a fixed URL parses");
            self.0.navigate(url).map_err(text)
        }

        /// An account's login window, while it is open.
        pub(crate) fn get(
            app: &tauri::AppHandle,
            login: &LoginPage,
            id: &str,
        ) -> Result<Option<Self>, String> {
            Ok(app.get_webview_window(&login.label(id)).map(Self))
        }

        pub(crate) fn url(&self) -> Result<Url, String> {
            self.0.url().map_err(text)
        }

        /// The cookies the window would send to `site`.
        pub(crate) fn cookies(&self, site: &str) -> Result<Vec<Cookie<'static>>, String> {
            let site = site.parse().expect("a fixed URL parses");
            self.0.cookies_for_url(site).map_err(text)
        }

        /// What `script` evaluates to in the window's page, as JSON.
        pub(super) fn ask(&self, script: &str) -> Result<Option<String>, String> {
            let (said, hears) = std::sync::mpsc::channel();
            self.0
                .eval_with_callback(script, move |json| {
                    let _ = said.send(json);
                })
                .map_err(text)?;
            Ok(hears.recv_timeout(ANSWER_WAIT).ok())
        }

        pub(crate) fn close(&self) {
            let _ = self.0.destroy();
        }
    }
}

#[cfg(target_os = "android")]
mod shell {
    use serde::de::DeserializeOwned;
    use serde::Deserialize;
    use serde_json::{json, Value};
    use tauri::plugin::PluginHandle;
    use tauri::{Manager, Wry};

    use super::{browser_cookie, Cookie, Kept, LoginPage, Url, WindowCookie, ANSWER_WAIT};

    /// `LoginPlugin.kt`.
    struct Windows(PluginHandle<Wry>);

    #[derive(Deserialize)]
    struct State {
        url: Option<String>,
    }

    #[derive(Deserialize)]
    struct Cookies {
        cookies: Vec<String>,
    }

    #[derive(Deserialize)]
    struct Answer {
        answer: Option<String>,
    }

    /// An open login window. Its questions wait for the app's main thread,
    /// so never ask them on that thread.
    #[derive(Clone)]
    pub(crate) struct LoginWindow {
        app: tauri::AppHandle,
        label: String,
    }

    pub(crate) fn plugin() -> tauri::plugin::TauriPlugin<Wry> {
        tauri::plugin::Builder::new("login-window")
            .setup(|app, api| {
                let windows = api.register_android_plugin("app.crmchat.android", "LoginPlugin")?;
                app.manage(Windows(windows));
                Ok(())
            })
            .build()
    }

    fn run<T: DeserializeOwned + Send + 'static>(
        app: &tauri::AppHandle,
        command: &'static str,
        arguments: Value,
    ) -> Result<T, String> {
        let windows = app
            .try_state::<Windows>()
            .ok_or("The app cannot open a login window.")?;
        windows
            .0
            .run_mobile_plugin(command, arguments)
            .map_err(|error| error.to_string())
    }

    impl LoginWindow {
        /// Opens an account's login, unless it is open.
        pub(crate) fn open(
            app: &tauri::AppHandle,
            login: &LoginPage,
            id: &str,
            cookies: Vec<WindowCookie>,
            _kept: Option<Kept>,
        ) -> Result<(), String> {
            run(
                app,
                "open",
                json!({
                    "label": login.label(id),
                    "title": login.title,
                    "url": login.page,
                    "sites": login.sites,
                    "desktopSite": login.asks_for_desktop_site(),
                    "cookies": cookies
                        .iter()
                        .map(|cookie| browser_cookie(cookie, login.page).to_string())
                        .collect::<Vec<_>>(),
                }),
            )
        }

        /// An account's login window, while it is open.
        pub(crate) fn get(
            app: &tauri::AppHandle,
            login: &LoginPage,
            id: &str,
        ) -> Result<Option<Self>, String> {
            let window = Self {
                app: app.clone(),
                label: login.label(id),
            };
            Ok(window.state()?.url.is_some().then_some(window))
        }

        pub(crate) fn go(&self, url: &str) -> Result<(), String> {
            self.ask(&crate::trait_login::go_script(url)).map(drop)
        }

        fn state(&self) -> Result<State, String> {
            run(&self.app, "state", json!({ "label": self.label }))
        }

        /// The page on screen; a blank one once the window is closed.
        pub(crate) fn url(&self) -> Result<Url, String> {
            let url = self.state()?.url;
            let url = url.as_deref().unwrap_or("about:blank");
            url.parse()
                .map_err(|_| "an address that does not parse".to_owned())
        }

        /// The cookies the window would send to `site`.
        pub(crate) fn cookies(&self, site: &str) -> Result<Vec<Cookie<'static>>, String> {
            let arguments = json!({ "label": self.label, "url": site });
            let found: Cookies = run(&self.app, "cookies", arguments)?;
            Ok(found
                .cookies
                .into_iter()
                .filter_map(|cookie| Cookie::parse(cookie).ok())
                .collect())
        }

        /// What `script` evaluates to in the window's page, as JSON.
        pub(super) fn ask(&self, script: &str) -> Result<Option<String>, String> {
            // The page may go away before it answers, so do not wait for good.
            let (said, hears) = std::sync::mpsc::channel();
            let (app, arguments) = (
                self.app.clone(),
                json!({ "label": self.label, "script": script }),
            );
            tauri::async_runtime::spawn(async move {
                let Some(windows) = app.try_state::<Windows>() else {
                    return;
                };
                let answer = windows.0.run_mobile_plugin_async("ask", arguments).await;
                let _ = said.send(answer.map_err(|error| error.to_string()));
            });
            match hears.recv_timeout(ANSWER_WAIT) {
                Ok(answer) => answer.map(|answer: Answer| answer.answer),
                Err(_) => Ok(None),
            }
        }

        pub(crate) fn close(&self) {
            let _ = run::<()>(&self.app, "close", json!({ "label": self.label }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kept_cookie_goes_to_its_own_place() {
        let kept = WindowCookie {
            name: "SID".into(),
            value: "x".into(),
            domain: ".google.com".into(),
            path: "/".into(),
            expires: Some(4_000_000_000),
            secure: true,
            http_only: true,
        };
        let set = browser_cookie(&kept, "https://messages.google.com/web/config");
        assert!(set.to_string().contains("Domain=google.com"));
        assert_eq!((set.secure(), set.http_only()), (Some(true), Some(true)));
        assert!(set.expires_datetime().is_some());
    }
}
