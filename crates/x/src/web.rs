//! Requests to x.com as its web client makes them.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use crm_chat_account_kit::files;
use crm_chat_chrome_net::wreq::{Response, StatusCode};
use crm_chat_network::{Error, Result};
use crm_chat_web_session::{now, Ask, Browser, Session};
use serde_json::{json, Value};
use url::{form_urlencoded, Url};
use uuid::Uuid;

/// The web client's own token, which X's page carries for everyone: it
/// names the client, not the person.
const CLIENT: &str = "Bearer AAAAAAAAAAAAAAAAAAAAANRILgAAAAAAnNwIzUejRCOuH5E6I8xnZz4puTs%3D1Zv7ttfk8LF81IUq16cHjhLTvJu4FA33AGWWjCpTnA";
const FILE_WAIT: Duration = Duration::from_secs(600);
/// A part of an upload.
const PART: usize = 4 << 20;
const JSON: &str = "application/json";
const FORM: &str = "application/x-www-form-urlencoded";
/// X's page for an account it has locked or wants to check.
const CHECK: &str = "/account/access";

/// How a request failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failed {
    /// X does not know this login any more.
    LoggedOut,
    /// X wants the person on its own page first.
    Action(String),
    /// X asks to wait this many seconds.
    Tired(i64),
    /// X refused this one thing: the status, and X's number for the reason.
    Refused(u16, i64),
    /// Anything else, in words.
    Other(String),
}

/// X keeps the messages of this account in X Chat only.
pub const CHAT_ONLY: i64 = 141;

impl Failed {
    pub fn is(&self, reason: i64) -> bool {
        matches!(self, Self::Refused(_, code) if *code == reason)
    }
}

impl From<Failed> for Error {
    fn from(failed: Failed) -> Self {
        match failed {
            Failed::LoggedOut => Error::new("X has ended this login. Log in again"),
            Failed::Action(_) => Error::new("X wants you to do something on its page first"),
            Failed::Tired(_) => Error::new("X asks for fewer requests. Try again in a few minutes"),
            Failed::Refused(_, CHAT_ONLY) => Error::new(
                "X keeps this account's messages in X Chat only, which this app cannot use",
            ),
            Failed::Refused(_, 349 | 150) => {
                Error::new("X does not let you write to this person")
            }
            Failed::Refused(_, 226) => Error::new(
                "X took this for an automated request and refused it. Write in X itself for a while",
            ),
            Failed::Refused(status, 0) => Error::new(format!("X refused this ({status})")),
            Failed::Refused(status, code) => {
                Error::new(format!("X refused this ({status}, reason {code})"))
            }
            Failed::Other(why) => Error::new(why),
        }
    }
}

impl From<Error> for Failed {
    fn from(error: Error) -> Self {
        Self::Other(error.to_string())
    }
}

pub fn unreachable(error: impl std::fmt::Display) -> Failed {
    Failed::Other(format!("X could not be reached: {error}"))
}

/// X's hosts.
#[derive(Debug, Clone)]
pub struct Sites {
    pub page: String,
    pub api: String,
    pub upload: String,
}

impl Default for Sites {
    fn default() -> Self {
        Self {
            page: "https://x.com".to_owned(),
            api: "https://api.x.com".to_owned(),
            upload: "https://upload.x.com".to_owned(),
        }
    }
}

/// Whether a page is there for people who are not logged in.
pub fn login_page(path: &str) -> bool {
    let start = path.trim_start_matches('/');
    start.is_empty()
        || ["i/flow", "i/jf", "login", "logout", "signup", "onboarding"]
            .iter()
            .any(|page| start.starts_with(page))
}

pub fn wants_the_person(path: &str) -> bool {
    path.starts_with(CHECK) || path.starts_with("/account/login_challenge")
}

fn form(fields: &[(&str, &str)]) -> String {
    form_urlencoded::Serializer::new(String::new())
        .extend_pairs(fields)
        .finish()
}

pub struct Web {
    browser: Browser,
    pub sites: Sites,
    page: Url,
    /// The web client makes one up for each page it shows.
    client: String,
    /// Until when X wants nothing asked, by path.
    resting: Mutex<HashMap<String, i64>>,
}

impl Web {
    pub fn new(sites: Sites, session: Session, dir: PathBuf) -> Result<Self> {
        let page = Url::parse(&sites.page).map_err(|error| Error::new(error.to_string()))?;
        Ok(Self {
            browser: Browser::new(session, dir)?,
            sites,
            page,
            client: Uuid::new_v4().to_string(),
            resting: Mutex::default(),
        })
    }

    pub fn save(&self) -> Result<()> {
        self.browser.save()
    }

    /// The last save ([`Browser::close`]).
    pub fn close(&self) -> Result<()> {
        self.browser.close()
    }

    fn cookie(&self, name: &str) -> String {
        let session = self.browser.session();
        session.get(&self.page, name).unwrap_or_default().to_owned()
    }

    pub fn has_login(&self) -> bool {
        !self.cookie("auth_token").is_empty() && !self.cookie("ct0").is_empty()
    }

    /// Whose login it is: `u=123` in a cookie, plain or quoted.
    pub fn me(&self) -> Option<String> {
        let cookie = self.cookie("twid");
        let cookie = cookie.trim_matches('"').replace("%3D", "=");
        let id = cookie.strip_prefix("u=")?;
        (!id.is_empty() && id.chars().all(|c| c.is_ascii_digit())).then(|| id.to_owned())
    }

    fn check_page(&self) -> Failed {
        Failed::Action(format!("{}{CHECK}", self.sites.page))
    }

    fn call(&self, ask: Ask, accept: &str) -> Ask {
        ask.header("accept", accept)
            .header("authorization", CLIENT)
            .header("x-csrf-token", self.cookie("ct0"))
            .header("x-client-uuid", self.client.clone())
            .header("x-twitter-active-user", "yes")
            .header("x-twitter-auth-type", "OAuth2Session")
            .header("x-twitter-client-language", "en")
            .header("origin", self.page.origin().ascii_serialization())
            .header("referer", format!("{}/messages", self.sites.page))
            .header("sec-fetch-dest", "empty")
            .header("sec-fetch-mode", "cors")
            .header("sec-fetch-site", "same-origin")
    }

    /// Sends a request and tells what the answer means. `place` is what X
    /// counts requests by.
    async fn send(&self, place: &str, ask: Ask) -> Result<Response, Failed> {
        let until = {
            let mut resting = self.resting.lock().unwrap_or_else(|e| e.into_inner());
            resting.retain(|_, until| *until > now());
            resting.get(place).copied()
        };
        if let Some(until) = until {
            return Err(Failed::Tired(until - now()));
        }
        let answer = self.browser.send(ask).await.map_err(unreachable)?;
        let status = answer.status();
        let number =
            |name: &str| -> Option<i64> { answer.headers().get(name)?.to_str().ok()?.parse().ok() };
        let mut rest = None;
        if number("x-rate-limit-remaining") == Some(0) {
            rest = number("x-rate-limit-reset");
        }
        if status == StatusCode::TOO_MANY_REQUESTS {
            let wait = number("retry-after").unwrap_or(0).clamp(0, 86_400);
            // Without a word on it, a quarter of an hour, as X counts.
            let told = rest.or((wait > 0).then_some(now() + wait));
            rest = Some(told.unwrap_or(now() + 15 * 60));
        }
        if let Some(until) = rest.filter(|until| *until > now()) {
            let mut resting = self.resting.lock().unwrap_or_else(|e| e.into_inner());
            resting.insert(place.to_owned(), until);
            if status == StatusCode::TOO_MANY_REQUESTS {
                return Err(Failed::Tired(until - now()));
            }
        }
        if !self.has_login() {
            return Err(Failed::LoggedOut);
        }
        if status.is_success() {
            return Ok(answer);
        }
        if status.is_redirection() {
            let to = answer.headers().get("location");
            let to = to.and_then(|to| self.page.join(to.to_str().ok()?).ok());
            return Err(match to {
                Some(to) if wants_the_person(to.path()) => self.check_page(),
                Some(to) if login_page(to.path()) => Failed::LoggedOut,
                _ => Failed::Other("X answered with another page".to_owned()),
            });
        }
        let body = answer.bytes().await.unwrap_or_default();
        Err(self.refusal(status, &body))
    }

    fn refusal(&self, status: StatusCode, body: &[u8]) -> Failed {
        let said: Value = serde_json::from_slice(body).unwrap_or_default();
        let code = said["errors"][0]["code"].as_i64().unwrap_or(0);
        match code {
            // Could not authenticate; no such token.
            32 | 89 => Failed::LoggedOut,
            // Suspended; locked until the person looks.
            63 | 64 | 326 => self.check_page(),
            88 => Failed::Tired(15 * 60),
            // Cloudflare's own page, for a person's browser to answer.
            _ if body.windows(10).any(|part| part == b"cf_chl_opt") => {
                Failed::Action(self.sites.page.clone())
            }
            0 if status == StatusCode::UNAUTHORIZED => Failed::LoggedOut,
            _ => Failed::Refused(status.as_u16(), code),
        }
    }

    async fn read(answer: Response) -> Result<Value, Failed> {
        let bytes = answer.bytes().await.map_err(unreachable)?;
        if bytes.is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_slice(&bytes)
            .map_err(|_| Failed::Other("X gave an answer this app cannot read".to_owned()))
    }

    fn url(base: &str, path: &str, fields: &[(&str, &str)]) -> Result<Url, Failed> {
        let mut url = Url::parse(&format!("{base}{path}"))
            .map_err(|error| Failed::Other(error.to_string()))?;
        if !fields.is_empty() {
            url.set_query(Some(&form(fields)));
        }
        Ok(url)
    }

    /// Asks the older message API: `/i/api/1.1/dm/<path>.json`.
    pub async fn get(&self, path: &str, with: &[(&str, &str)]) -> Result<Value, Failed> {
        self.get_api(&format!("dm/{path}"), with).await
    }

    pub async fn post(&self, path: &str, fields: &[(&str, &str)]) -> Result<Value, Failed> {
        self.post_api(&format!("dm/{path}"), fields).await
    }

    /// Asks the older API: `/i/api/1.1/<path>.json`.
    pub async fn get_api(&self, path: &str, with: &[(&str, &str)]) -> Result<Value, Failed> {
        let path = format!("/i/api/1.1/{path}.json");
        let ask = self.call(Ask::get(Self::url(&self.sites.page, &path, with)?), "*/*");
        Self::read(self.send(&path, ask).await?).await
    }

    pub async fn post_api(&self, path: &str, fields: &[(&str, &str)]) -> Result<Value, Failed> {
        let path = format!("/i/api/1.1/{path}.json");
        let url = Self::url(&self.sites.page, &path, &[])?;
        let ask = self
            .call(Ask::post(url, form(fields)), "*/*")
            .header("content-type", FORM);
        Self::read(self.send(&path, ask).await?).await
    }

    /// Sends a message.
    pub async fn write(&self, with: &[(&str, &str)], message: &Value) -> Result<Value, Failed> {
        let path = "/i/api/1.1/dm/new2.json";
        let url = Self::url(&self.sites.page, path, with)?;
        let ask = self
            .call(Ask::post(url, message.to_string()), "*/*")
            .header("content-type", JSON);
        Self::read(self.send(path, ask).await?).await
    }

    /// One of the web client's changes, by its name and hash there.
    pub async fn change(&self, id: &str, name: &str, with: Value) -> Result<Value, Failed> {
        let path = format!("/i/api/graphql/{id}/{name}");
        let body = json!({ "variables": with, "queryId": id });
        let url = Self::url(&self.sites.page, &path, &[])?;
        let ask = self
            .call(Ask::post(url, body.to_string()), "*/*")
            .header("content-type", JSON);
        self.answered(Self::read(self.send(&path, ask).await?).await?)
    }

    /// One of the web client's questions about X Chat.
    pub async fn ask(&self, id: &str, name: &str, with: &Value) -> Result<Value, Failed> {
        let path = format!("/graphql/{id}/{name}");
        let with = with.to_string();
        let url = Self::url(&self.sites.api, &path, &[("variables", &with)])?;
        let ask = self.call(Ask::get(url), "*/*");
        self.answered(Self::read(self.send(&path, ask).await?).await?)
    }

    /// GraphQL says "refused" in an answer that looks well.
    fn answered(&self, mut answer: Value) -> Result<Value, Failed> {
        if answer["errors"]
            .as_array()
            .is_some_and(|all| !all.is_empty())
        {
            return Err(self.refusal(StatusCode::OK, answer.to_string().as_bytes()));
        }
        Ok(answer["data"].take())
    }

    // Events of the chat being looked at.

    pub async fn listen(&self, topics: &str) -> Result<Response, Failed> {
        let path = "/live_pipeline/events";
        let ask = Ask::get(Self::url(&self.sites.api, path, &[("topic", topics)])?)
            .header("accept", "text/event-stream")
            .header("cache-control", "no-cache")
            .header("origin", self.page.origin().ascii_serialization())
            .header("referer", format!("{}/", self.sites.page))
            .header("sec-fetch-dest", "empty")
            .header("sec-fetch-mode", "cors")
            .header("sec-fetch-site", "same-site")
            .wait(None);
        self.send(path, ask).await
    }

    /// Keeps a stream's topics; X forgets them after a while.
    pub async fn renew(&self, session: &str, topics: &str) -> Result<(), Failed> {
        let path = "/1.1/live_pipeline/update_subscriptions";
        let fields = [("sub_topics", topics), ("unsub_topics", "")];
        let ask = self
            .call(
                Ask::post(Self::url(&self.sites.api, path, &[])?, form(&fields)),
                "*/*",
            )
            .header("content-type", FORM)
            .header("livepipeline-session", session);
        self.send(path, ask).await.map(drop)
    }

    // Files.

    async fn uploading(
        &self,
        with: &[(&str, &str)],
        body: Option<(String, Vec<u8>)>,
        get: bool,
    ) -> Result<Value, Failed> {
        let path = "/i/media/upload.json";
        let url = Self::url(&self.sites.upload, path, with)?;
        let ask = if get {
            Ask::get(url)
        } else {
            Ask::post(
                url,
                body.as_ref()
                    .map(|(_, bytes)| bytes.clone())
                    .unwrap_or_default(),
            )
        };
        let mut ask = self.call(ask, "*/*").wait(Some(FILE_WAIT));
        if let Some((mime, _)) = body {
            ask = ask.header("content-type", mime);
        }
        Self::read(self.send(path, ask).await?).await
    }

    /// Hands a file over and waits until X has worked through it; answers
    /// X's name for it.
    pub async fn upload(
        &self,
        category: &str,
        mime: &str,
        bytes: &[u8],
        second: Duration,
    ) -> Result<String, Failed> {
        let refused = || Failed::Other("X did not take the file".to_owned());
        let size = bytes.len().to_string();
        let begun = [
            ("command", "INIT"),
            ("total_bytes", &size),
            ("media_type", mime),
            ("media_category", category),
        ];
        let begun = self.uploading(&begun, None, false).await?;
        let id = begun["media_id_string"]
            .as_str()
            .ok_or_else(refused)?
            .to_owned();
        for (index, part) in bytes.chunks(PART).enumerate() {
            let edge = format!("----WebKitFormBoundary{}", files::random_hex(16));
            let mut body = format!(
                "--{edge}\r\nContent-Disposition: form-data; name=\"media\"; filename=\"blob\"\r\n\
                 Content-Type: application/octet-stream\r\n\r\n"
            )
            .into_bytes();
            body.extend_from_slice(part);
            body.extend_from_slice(format!("\r\n--{edge}--\r\n").as_bytes());
            let index = index.to_string();
            let with = [
                ("command", "APPEND"),
                ("media_id", &id),
                ("segment_index", &index),
            ];
            let mime = format!("multipart/form-data; boundary={edge}");
            self.uploading(&with, Some((mime, body)), false).await?;
        }
        let with = [("command", "FINALIZE"), ("media_id", id.as_str())];
        let mut state = self.uploading(&with, None, false).await?;
        for _ in 0..60 {
            let work = &state["processing_info"];
            match work["state"].as_str() {
                None | Some("succeeded") => return Ok(id),
                Some("failed") => return Err(refused()),
                Some(_) => {}
            }
            let wait = work["check_after_secs"].as_u64().unwrap_or(1).clamp(1, 30);
            tokio::time::sleep(second * u32::try_from(wait).unwrap_or(30)).await;
            let with = [("command", "STATUS"), ("media_id", id.as_str())];
            state = self.uploading(&with, None, true).await?;
        }
        Err(refused())
    }

    /// Fetches a file. The pictures of direct messages want the login's
    /// cookies; the browser's rules decide where these go.
    pub async fn fetch(&self, url: &str) -> Result<Vec<u8>, Failed> {
        let url = Url::parse(url)
            .map_err(|_| Failed::Other("X gave no address for this file".to_owned()))?;
        if url.scheme() != "https" && url.origin() != self.page.origin() {
            return Err(Failed::Other("X gave no address for this file".to_owned()));
        }
        let ask = Ask::get(url)
            .header("referer", format!("{}/", self.sites.page))
            .wait(Some(FILE_WAIT));
        let answer = self.browser.send(ask).await.map_err(unreachable)?;
        if !answer.status().is_success() {
            return Err(Failed::Refused(answer.status().as_u16(), 0));
        }
        Ok(answer.bytes().await.map_err(unreachable)?.to_vec())
    }

    /// Ends the login at X, as its own Log out does.
    pub async fn logout(&self) -> Result<(), Failed> {
        let path = "/1.1/account/logout.json";
        let fields = [("redirectAfterLogout", "/account/switch")];
        let ask = self
            .call(
                Ask::post(Self::url(&self.sites.api, path, &[])?, form(&fields)),
                "*/*",
            )
            .header("content-type", FORM);
        match self.send(path, ask).await {
            // X takes the cookies back with its answer.
            Ok(_) | Err(Failed::LoggedOut) => Ok(()),
            Err(failed) => Err(failed),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_are_told_apart() {
        assert!(login_page("/i/flow/login") && login_page("/") && login_page("/login"));
        assert!(!login_page("/home") && !login_page("/i/chat"));
        assert!(wants_the_person("/account/access") && !wants_the_person("/messages"));
    }
}
