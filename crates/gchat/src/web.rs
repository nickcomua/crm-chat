//! HTTP with chat.google.com, as the browser that logged in.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use crm_chat_account_kit::files;
use crm_chat_chrome_net::wreq::{redirect, Client, Method, Response, StatusCode};
use crm_chat_network::{whole, Error, Result};
use prost::Message;
use serde_json::Value;
use url::Url;

use crate::session::{now, Session};
use crate::wire;

/// The key Google Chat's web client carries in its page: it names that web
/// app to Google's API and is the same for everyone. It is no one's secret.
const WEB_APP_KEY: &str = "AIzaSyD7InnYR3VKdb4j2rMUEbTCIr2VyEazl6k";
const ANSWER_WAIT: Duration = Duration::from_secs(45);
const FILE_WAIT: Duration = Duration::from_secs(600);
/// The page's request token is fetched anew this often.
const TOKEN_LIFE: Duration = Duration::from_secs(12 * 60 * 60);
/// Changed cookies are written at most this often, in seconds.
const SAVE_EVERY: i64 = 60;
const REDIRECTS: usize = 10;

/// How a request failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failed {
    /// Google does not know this login any more.
    LoggedOut,
    /// The event channel has to be opened anew.
    Channel,
    /// Anything else, in words.
    Other(String),
}

impl From<Failed> for Error {
    fn from(failed: Failed) -> Self {
        match failed {
            Failed::LoggedOut => Error::new("Google has ended this login. Log in again"),
            Failed::Channel => Error::new("Google Chat closed the connection"),
            Failed::Other(why) => Error::new(why),
        }
    }
}

pub fn unreachable(error: impl std::fmt::Display) -> Failed {
    Failed::Other(format!("Google Chat could not be reached: {error}"))
}

/// Where Google is; the tests have their own.
#[derive(Debug, Clone)]
pub struct Hosts {
    pub chat: String,
    pub accounts: String,
}

impl Default for Hosts {
    fn default() -> Self {
        Self {
            chat: "https://chat.google.com".to_owned(),
            accounts: "https://accounts.google.com".to_owned(),
        }
    }
}

struct Token {
    text: String,
    since: Instant,
}

pub struct Web {
    http: Client,
    pub hosts: Hosts,
    session: Mutex<Session>,
    /// Where the session is saved; `None` while a login is not through.
    dir: Option<PathBuf>,
    saved: AtomicI64,
    /// The file is another login's now ([`Web::close`]).
    closed: AtomicBool,
    token: Mutex<Option<Token>>,
    calls: AtomicU64,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// One request.
pub struct Ask<'a> {
    pub method: Method,
    pub url: Url,
    pub headers: Vec<(&'a str, String)>,
    pub body: Vec<u8>,
    /// How long the whole answer may take; `None` for the event channel.
    pub wait: Option<Duration>,
}

impl Ask<'_> {
    pub fn get(url: Url) -> Self {
        Self {
            method: Method::GET,
            url,
            headers: Vec::new(),
            body: Vec::new(),
            wait: Some(ANSWER_WAIT),
        }
    }

    pub fn post(url: Url, body: Vec<u8>) -> Self {
        Self {
            method: Method::POST,
            body,
            ..Self::get(url)
        }
    }
}

impl<'a> Ask<'a> {
    pub fn header(mut self, name: &'a str, value: impl Into<String>) -> Self {
        self.headers.push((name, value.into()));
        self
    }
}

impl Web {
    pub fn new(hosts: Hosts, session: Session, dir: Option<PathBuf>) -> Result<Self> {
        let http = crm_chat_chrome_net::client_builder(&session.browser.user_agent)
            // Each step with the cookies of its own site.
            .redirect(redirect::Policy::none())
            .connect_timeout(Duration::from_secs(20))
            .build()
            .map_err(|error| Error::new(format!("No connection can be made: {error}")))?;
        Ok(Self {
            http,
            hosts,
            session: Mutex::new(session),
            dir,
            saved: AtomicI64::new(0),
            closed: AtomicBool::new(false),
            token: Mutex::default(),
            calls: AtomicU64::new(1),
        })
    }

    pub fn session(&self) -> Session {
        lock(&self.session).clone()
    }

    /// Writes the cookies as they are now.
    pub fn save(&self) -> Result<()> {
        let Some(dir) = &self.dir else {
            return Ok(());
        };
        whole::write_newest(&dir.join(crm_chat_web_session::FILE), || {
            if self.closed.load(Ordering::SeqCst) {
                return None;
            }
            // Where this fails, so does the write, and says why.
            let _ = files::private_dir(dir);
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

    /// A page of Google Chat's, with a query.
    pub fn page(&self, path: &str, query: &[(&str, &str)]) -> Result<Url, Failed> {
        with_query(&format!("{}{path}", self.hosts.chat), query)
    }

    /// Sends one request with this login's cookies, and keeps what the
    /// answer sets. No status is an error here.
    pub async fn send(&self, ask: Ask<'_>) -> Result<Response, Failed> {
        let (cookies, browser) = {
            let session = lock(&self.session);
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
        if !cookies.is_empty() {
            request = request.header("cookie", cookies);
        }
        for (name, value) in ask.headers {
            request = request.header(name, value);
        }
        if let Some(wait) = ask.wait {
            request = request.timeout(wait);
        }
        if !ask.body.is_empty() {
            request = request.body(ask.body);
        }
        let answer = tokio::time::timeout(ask.wait.unwrap_or(ANSWER_WAIT), request.send())
            .await
            .map_err(|_| Failed::Other("Google Chat does not answer".to_owned()))?
            .map_err(unreachable)?;
        self.keep_cookies(&ask.url, &answer);
        Ok(answer)
    }

    fn keep_cookies(&self, url: &Url, answer: &Response) {
        let set: Vec<&str> = answer
            .headers()
            .get_all("set-cookie")
            .iter()
            .filter_map(|value| value.to_str().ok())
            .collect();
        if set.is_empty() {
            return;
        }
        {
            let mut session = lock(&self.session);
            for cookie in set {
                session.take(url, cookie);
            }
        }
        let now = now();
        if now - self.saved.load(Ordering::Relaxed) >= SAVE_EVERY {
            self.saved.store(now, Ordering::Relaxed);
            if let Err(error) = self.save() {
                tracing::warn!("Google's cookies were not saved: {error}");
                self.saved.store(0, Ordering::Relaxed);
            }
        }
    }

    // The page's token.

    /// The token API calls carry, from the page the web client opens with.
    /// Also tells whether the login still holds.
    async fn token(&self) -> Result<String, Failed> {
        if let Some(token) = &*lock(&self.token) {
            if token.since.elapsed() < TOKEN_LIFE {
                return Ok(token.text.clone());
            }
        }
        self.refresh().await
    }

    pub async fn refresh(&self) -> Result<String, Failed> {
        let url = self.page(
            "/u/0/mole/world",
            &[
                ("origin", "https://mail.google.com"),
                ("shell", "9"),
                ("hl", "en"),
                ("wfi", "gtn-roster-iframe-id"),
            ],
        )?;
        let answer = self
            .send(Ask::get(url).header("referer", "https://mail.google.com/"))
            .await?;
        // To the login page, or wherever Google wants the person to be.
        if answer.status().is_redirection() {
            return Err(Failed::LoggedOut);
        }
        let page = checked(answer).await?.text().await.map_err(unreachable)?;
        let text = token_in(&page)?;
        *lock(&self.token) = Some(Token {
            text: text.clone(),
            since: Instant::now(),
        });
        Ok(text)
    }

    // The API.

    /// Calls `endpoint`, once more with a new token when it is refused.
    pub async fn api<A: Message + Default>(
        &self,
        endpoint: &str,
        body: &impl Message,
    ) -> Result<A, Failed> {
        let body = body.encode_to_vec();
        for first in [true, false] {
            let token = self.token().await?;
            let call = self.calls.fetch_add(1, Ordering::Relaxed).to_string();
            let url = self.page(
                &format!("/u/0/api/{endpoint}"),
                &[
                    ("c", &call),
                    ("rt", "b"),
                    ("alt", "proto"),
                    ("key", WEB_APP_KEY),
                ],
            )?;
            let ask = Ask::post(url, body.clone())
                .header("content-type", "application/x-protobuf")
                .header("x-goog-encode-response-if-executable", "base64")
                .header("x-framework-xsrf-token", token)
                .header("origin", &self.hosts.chat)
                .header("referer", format!("{}/", self.hosts.chat));
            let answer = self.send(ask).await?;
            if first && refused(answer.status()) {
                lock(&self.token).take();
                continue;
            }
            let bytes = checked(answer).await?.bytes().await.map_err(unreachable)?;
            return decode(&bytes);
        }
        std::unreachable!("the second call answers")
    }

    // Files.

    pub async fn upload(
        &self,
        group: &wire::GroupId,
        name: &str,
        mime: &str,
        bytes: Vec<u8>,
    ) -> Result<wire::Upload, Failed> {
        let refused = || Failed::Other("Google Chat did not take the file".to_owned());
        let url = self.page("/uploads", &[("group_id", group.bare())])?;
        let ask = Ask::post(url, Vec::new())
            .header("content-length", "0")
            .header("x-goog-upload-protocol", "resumable")
            .header("x-goog-upload-command", "start")
            .header("x-goog-upload-content-length", bytes.len().to_string())
            .header("x-goog-upload-content-type", mime)
            .header("x-goog-upload-file-name", header_text(name));
        let answer = checked(self.send(ask).await?).await?;
        let to: Url = answer
            .headers()
            .get("x-goog-upload-url")
            .and_then(|url| url.to_str().ok()?.parse().ok())
            .ok_or_else(refused)?;
        let mut ask = Ask::post(to, bytes)
            .header("x-goog-upload-protocol", "resumable")
            .header("x-goog-upload-command", "upload, finalize")
            .header("x-goog-upload-offset", "0");
        ask.method = Method::PUT;
        ask.wait = Some(FILE_WAIT);
        let answer = checked(self.send(ask).await?).await?;
        let body = answer.bytes().await.map_err(unreachable)?;
        let mut upload: wire::Upload = decode(&body)?;
        if upload.token.is_empty() && upload.backend.is_none() {
            return Err(refused());
        }
        if upload.name.is_empty() {
            name.clone_into(&mut upload.name);
        }
        if upload.mime.is_empty() {
            mime.clone_into(&mut upload.mime);
        }
        Ok(upload)
    }

    /// Fetches a file, following Google from site to site.
    pub async fn fetch(&self, mut url: Url) -> Result<Vec<u8>, Failed> {
        for _ in 0..REDIRECTS {
            let mut ask = Ask::get(url.clone());
            ask.wait = Some(FILE_WAIT);
            let answer = self.send(ask).await?;
            if !answer.status().is_redirection() {
                let bytes = checked(answer).await?.bytes().await.map_err(unreachable)?;
                return Ok(bytes.to_vec());
            }
            url = answer
                .headers()
                .get("location")
                .and_then(|to| url.join(to.to_str().ok()?).ok())
                .ok_or_else(|| Failed::Other("Google Chat did not give the file".to_owned()))?;
        }
        Err(Failed::Other(
            "Google Chat did not give the file".to_owned(),
        ))
    }

    pub fn file_url(&self, token: &str) -> Result<Url, Failed> {
        let query = [("url_type", "DOWNLOAD_URL"), ("attachment_token", token)];
        self.page("/api/get_attachment_url", &query)
    }

    /// Ends this browser's login at Google, as "Sign out" does.
    pub async fn logout(&self) -> Result<(), Failed> {
        let url = with_query(&format!("{}/Logout", self.hosts.accounts), &[])?;
        let answer = self.send(Ask::get(url)).await?;
        if answer.status().is_client_error() || answer.status().is_server_error() {
            return Err(status(answer.status()));
        }
        Ok(())
    }
}

fn with_query(url: &str, query: &[(&str, &str)]) -> Result<Url, Failed> {
    let mut url: Url = url.parse().map_err(unreachable)?;
    if !query.is_empty() {
        url.query_pairs_mut().extend_pairs(query);
    }
    Ok(url)
}

/// A file name as a header can carry it.
fn header_text(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_graphic() || c == ' ' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn refused(status: StatusCode) -> bool {
    matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN)
}

fn status(status: StatusCode) -> Failed {
    Failed::Other(format!(
        "Google Chat answered with an error ({})",
        status.as_u16()
    ))
}

async fn checked(answer: Response) -> Result<Response, Failed> {
    if answer.status().is_success() {
        return Ok(answer);
    }
    Err(status(answer.status()))
}

/// An answer in protobuf, which Google sends as base64 where the header asks
/// for it.
fn decode<A: Message + Default>(bytes: &[u8]) -> Result<A, Failed> {
    let text = bytes.trim_ascii();
    let plain = if text.is_empty() {
        Vec::new()
    } else {
        BASE64.decode(text).unwrap_or_else(|_| bytes.to_vec())
    };
    A::decode(&plain[..])
        .map_err(|_| Failed::Other("Google Chat gave an answer this app cannot read".to_owned()))
}

/// The request token among the values Google's page starts with.
fn token_in(page: &str) -> Result<String, Failed> {
    let unreadable = || Failed::Other("Google Chat's page has changed".to_owned());
    let start = page.find("WIZ_global_data").ok_or_else(unreadable)?;
    let rest = &page[start..];
    let rest = &rest[rest.find('{').ok_or_else(unreadable)?..];
    let values = serde_json::Deserializer::from_str(rest)
        .into_iter::<Value>()
        .next()
        .and_then(std::result::Result::ok)
        .ok_or_else(unreadable)?;
    if values["qwAQke"] == "AccountsSignInUi" {
        return Err(Failed::LoggedOut);
    }
    let token = values["SMqcke"].as_str().ok_or_else(unreadable)?;
    Ok(token.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_gives_the_token_or_says_the_login_is_over() {
        let page = |values: &str| {
            format!("<script nonce=\"x\">window.WIZ_global_data = {values};</script><p>{{}}</p>")
        };
        assert_eq!(
            token_in(&page(r#"{"qwAQke":"DynamiteWebUi","SMqcke":"ABC:1"}"#)),
            Ok("ABC:1".to_owned())
        );
        assert_eq!(
            token_in(&page(r#"{"qwAQke":"AccountsSignInUi"}"#)),
            Err(Failed::LoggedOut)
        );
        assert!(matches!(token_in("<html>"), Err(Failed::Other(_))));
    }

    #[test]
    fn answers_come_as_base64_or_plain() {
        let wanted = wire::User {
            name: "Ann".into(),
            ..Default::default()
        };
        let plain = wanted.encode_to_vec();
        assert_eq!(decode(&plain), Ok(wanted.clone()));
        assert_eq!(decode(BASE64.encode(&plain).as_bytes()), Ok(wanted));
        assert_eq!(decode(b""), Ok(wire::Done::default()));
    }

    #[test]
    fn names_fit_a_header() {
        assert_eq!(header_text("звіт 1.pdf"), "____ 1.pdf");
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
            std::env::temp_dir().join(format!("crm-chat-gchat-{name}-{}", std::process::id()));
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
        let web = Web::new(Hosts::default(), signed_in("0"), Some(dir.clone())).unwrap();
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
        let web = Web::new(Hosts::default(), signed_in("old"), Some(dir.clone())).unwrap();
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
        let web = Web::new(Hosts::default(), signed_in("old"), Some(dir.clone())).unwrap();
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
