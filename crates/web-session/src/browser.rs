//! Requests as the browser that logged in: its headers, its cookies, and
//! the connection of a browser of its kind (`crates/chrome-net`).

use std::path::PathBuf;
use std::sync::{Arc, MutexGuard};
use std::time::Duration;

use crm_chat_chrome_net::wreq::{redirect, Client, Method, Response};
use crm_chat_network::{Error, Result};
use url::Url;

use crate::keeper::Keeper;
use crate::session::{Session, FILE};

const ANSWER_WAIT: Duration = Duration::from_secs(45);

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
    kept: Arc<Keeper>,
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
            kept: Keeper::new(session, place),
        })
    }

    pub fn session(&self) -> MutexGuard<'_, Session> {
        self.kept.session()
    }

    /// Writes the cookies as they are now.
    pub fn save(&self) -> Result<()> {
        self.kept.save()
    }

    /// The last save ([`Keeper::close`]).
    pub fn close(&self) -> Result<()> {
        self.kept.close()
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
        if any {
            self.kept.changed();
        }
    }
}
