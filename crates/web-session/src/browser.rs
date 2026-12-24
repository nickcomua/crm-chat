//! Requests as the browser that logged in: its headers, its cookies, and
//! the connection of a browser of its kind (`crates/chrome-net`).

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use crm_chat_account_kit::files::private_dir;
use crm_chat_chrome_net::wreq::{redirect, Client, Method, Response};
use crm_chat_network::{whole, Error, Result};
use url::Url;

use crate::session::{now, Session, FILE};

const ANSWER_WAIT: Duration = Duration::from_secs(45);
/// Changed cookies are written at most this often, in seconds.
const SAVE_EVERY: i64 = 60;

/// One request.
pub struct Ask {
    method: Method,
    url: Url,
    headers: Vec<(&'static str, String)>,
    body: Vec<u8>,
    wait: Option<Duration>,
    cookies: bool,
}

impl Ask {
    pub fn new(method: Method, url: Url) -> Self {
        Self {
            method,
            url,
            headers: Vec::new(),
            body: Vec::new(),
            wait: Some(ANSWER_WAIT),
            cookies: true,
        }
    }

    pub fn get(url: Url) -> Self {
        Self::new(Method::GET, url)
    }

    pub fn post(url: Url, body: impl Into<Vec<u8>>) -> Self {
        Self::new(Method::POST, url).body(body)
    }

    pub fn body(mut self, body: impl Into<Vec<u8>>) -> Self {
        self.body = body.into();
        self
    }

    pub fn header(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.headers.push((name, value.into()));
        self
    }

    /// How long the whole answer may take; `None` for a stream.
    pub fn wait(mut self, wait: Option<Duration>) -> Self {
        self.wait = wait;
        self
    }

    /// Without this login's cookies, also where they would go.
    pub fn stranger(mut self) -> Self {
        self.cookies = false;
        self
    }
}

pub struct Browser {
    http: Client,
    session: Mutex<Session>,
    /// Where the session is saved, if it is.
    place: Option<(PathBuf, &'static str)>,
    saved: AtomicI64,
    /// The file is another login's now ([`Browser::close`]).
    closed: AtomicBool,
}

impl Browser {
    pub fn new(session: Session, dir: PathBuf) -> Result<Self> {
        Self::kept_in(session, Some((dir, FILE)))
    }

    /// Of a login that is not through yet: its cookies are written nowhere.
    pub fn unsaved(session: Session) -> Result<Self> {
        Self::kept_in(session, None)
    }

    /// With its cookies in a file of another name ([`Session::load_from`]).
    pub fn kept_in(session: Session, place: Option<(PathBuf, &'static str)>) -> Result<Self> {
        let http = crm_chat_chrome_net::client_builder(&session.browser.user_agent)
            // Where an answer leads says what the network wants; and each
            // step goes with the cookies of its own site.
            .redirect(redirect::Policy::none())
            .connect_timeout(Duration::from_secs(20))
            .build()
            .map_err(|error| Error::new(format!("No connection can be made: {error}")))?;
        Ok(Self {
            http,
            session: Mutex::new(session),
            place,
            saved: AtomicI64::new(0),
            closed: AtomicBool::new(false),
        })
    }

    pub fn session(&self) -> MutexGuard<'_, Session> {
        self.session
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Writes the cookies as they are now.
    pub fn save(&self) -> Result<()> {
        let Some((dir, file)) = &self.place else {
            return Ok(());
        };
        whole::write_newest(&dir.join(file), || {
            if self.closed.load(Ordering::SeqCst) {
                return None;
            }
            // Where this fails, so does the write, and says why.
            let _ = private_dir(dir);
            Some(self.session().bytes())
        })
        .map_err(|error| Error::new(format!("Could not save the account: {error}")))
    }

    /// Writes the cookies a last time. Answers that are still on their way
    /// change no file after this: a new login may be in it by then, or the
    /// account be removed.
    pub fn close(&self) -> Result<()> {
        let saved = self.save();
        self.closed.store(true, Ordering::SeqCst);
        saved
    }

    /// Sends one request, and keeps the cookies the answer sets. No status
    /// is an error here, and no redirect is followed; an error is that of
    /// the connection, in words.
    pub async fn send(&self, ask: Ask) -> Result<Response, String> {
        let (cookies, browser) = {
            let session = self.session();
            (session.header(&ask.url), session.browser.clone())
        };
        let mut request = self
            .http
            .request(ask.method, ask.url.as_str())
            .header("user-agent", &browser.user_agent);
        for (name, value) in &browser.client_hints {
            request = request.header(name, value);
        }
        if !browser.accept_language.is_empty() {
            request = request.header("accept-language", &browser.accept_language);
        }
        for (name, value) in &ask.headers {
            request = request.header(*name, value);
        }
        if ask.cookies && !cookies.is_empty() {
            request = request.header("cookie", cookies);
        }
        if let Some(wait) = ask.wait {
            request = request.timeout(wait);
        }
        if !ask.body.is_empty() {
            request = request.body(ask.body);
        }
        // A stream's headers have to come in time too.
        let answer = tokio::time::timeout(ask.wait.unwrap_or(ANSWER_WAIT), request.send())
            .await
            .map_err(|_| "no answer in time".to_owned())?
            .map_err(|error| error.to_string())?;
        if ask.cookies {
            self.keep_cookies(&ask.url, &answer);
        }
        Ok(answer)
    }

    fn keep_cookies(&self, url: &Url, answer: &Response) {
        let mut any = false;
        for cookie in answer.headers().get_all("set-cookie") {
            if let Ok(cookie) = cookie.to_str() {
                self.session().take(url, cookie);
                any = true;
            }
        }
        let now = now();
        if any && now - self.saved.load(Ordering::Relaxed) >= SAVE_EVERY {
            self.saved.store(now, Ordering::Relaxed);
            if let Err(error) = self.save() {
                tracing::warn!("the login's cookies were not saved: {error}");
                self.saved.store(0, Ordering::Relaxed);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lock(session: &Mutex<Session>) -> MutexGuard<'_, Session> {
        session.lock().unwrap()
    }

    fn signed_in(value: &str) -> Session {
        let login = crm_chat_network::WindowLogin {
            url: "https://a.example/".into(),
            cookies: vec![crm_chat_network::WindowCookie {
                name: "token".into(),
                value: value.into(),
                domain: "a.example".into(),
                path: "/".into(),
                expires: None,
                secure: true,
                http_only: true,
            }],
            identity: crm_chat_network::BrowserIdentity {
                user_agent: String::new(),
                client_hints: Vec::new(),
                accept_language: String::new(),
                time_zone: String::new(),
            },
            stored: Default::default(),
            late: false,
        };
        Session::new(login, &["a.example"])
    }

    fn folder(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("crm-chat-browser-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn token(session: &Session) -> String {
        let url = "https://a.example/".parse().unwrap();
        session.get(&url, "token").unwrap().to_owned()
    }

    fn saved(dir: &std::path::Path) -> String {
        token(&Session::load(dir).unwrap())
    }

    #[test]
    fn saves_side_by_side_all_work_and_the_newest_cookies_stay() {
        let dir = folder("many");
        let web = Browser::new(signed_in("0"), dir.clone()).unwrap();
        let url: Url = "https://a.example/".parse().unwrap();
        std::thread::scope(|scope| {
            for thread in 0..8 {
                let (web, url) = (&web, &url);
                scope.spawn(move || {
                    for turn in 0..10 {
                        let cookie = format!("token={thread}-{turn}; Path=/; Secure");
                        lock(&web.session).take(url, &cookie);
                        web.save().expect("saved");
                    }
                });
            }
        });
        assert_eq!(saved(&dir), token(&lock(&web.session)));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_failed_save_leaves_the_login_that_was_there() {
        let dir = folder("fails");
        let web = Browser::new(signed_in("old"), dir.clone()).unwrap();
        web.save().unwrap();
        std::fs::create_dir(dir.join(format!("session.json.{}.tmp", std::process::id()))).unwrap();
        *lock(&web.session) = signed_in("renewed");
        let error = web.save().unwrap_err().to_string();
        assert!(!error.contains("renewed"), "{error}");
        assert_eq!(saved(&dir), "old");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn after_the_last_save_a_late_answer_changes_no_file() {
        let dir = folder("closed");
        let web = Browser::new(signed_in("old"), dir.clone()).unwrap();
        web.close().unwrap();
        assert_eq!(saved(&dir), "old");
        signed_in("new").save(&dir).unwrap();
        web.save().unwrap();
        assert_eq!(saved(&dir), "new");
        std::fs::remove_dir_all(&dir).unwrap();
        web.save().unwrap();
        assert!(!dir.exists(), "a removed account does not come back");
    }
}
