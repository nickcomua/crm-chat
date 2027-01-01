//! Requests to linkedin.com as its web client makes them.

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use crm_chat_account_kit::files;
use crm_chat_chrome_net::wreq::{Method, Response, StatusCode};
use crm_chat_network::{Error, Result};
use crm_chat_web_session::{Ask, Browser, Session};
use serde_json::{json, Value};
use url::{form_urlencoded, Url};

pub const SITE: &str = "https://www.linkedin.com";
const FILE_WAIT: Duration = Duration::from_secs(600);
/// What LinkedIn answers a client it does not want.
const DENIED: u16 = 999;
/// The web client's version, where its page does not say one.
const VERSION: &str = "1.13.40953";

const NORMALIZED: &str = "application/vnd.linkedin.normalized+json+2.1";
const GRAPHQL: &str = "application/graphql";
const JSON: &str = "application/json";
const TEXT: &str = "text/plain;charset=UTF-8";

/// The events asked for, and the query each is filled in by. The queries
/// are LinkedIn's own, named by their hashes in its web client.
const TOPICS: [(&str, &str); 6] = [
    ("conversationsTopic", "f855048b390b286e513d7b23c59efee3"),
    (
        "conversationDeletesTopic",
        "282abe5fa1a242cb76825c32dbbfaede",
    ),
    ("messagesTopic", "db0f1d3f53747f49f3fd87b139df9eda"),
    (
        "messageSeenReceiptsTopic",
        "e23d3971dc83a115b03584cf2381256c",
    ),
    (
        "messageReactionSummariesTopic",
        "85ff5a1aabf7c52f40aa85ccc84e3bf5",
    ),
    ("typingIndicatorsTopic", "234ce03cd062b2438dae060ca854a6d2"),
];

/// How a request failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failed {
    /// LinkedIn does not know this login any more.
    LoggedOut,
    /// LinkedIn wants the person on its own page first.
    Action(String),
    /// LinkedIn refused this one thing.
    Refused(u16, String),
    /// Anything else, in words.
    Other(String),
}

impl From<Failed> for Error {
    fn from(failed: Failed) -> Self {
        match failed {
            Failed::LoggedOut => Error::new("LinkedIn has ended this login. Log in again"),
            Failed::Action(_) => Error::new("LinkedIn wants you to do something on its page first"),
            Failed::Refused(429, _) => {
                Error::new("LinkedIn asks for fewer requests. Try again later")
            }
            Failed::Refused(status, code) if code.is_empty() => {
                Error::new(format!("LinkedIn refused this ({status})"))
            }
            Failed::Refused(status, code) => {
                Error::new(format!("LinkedIn refused this ({status}, {code})"))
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
    Failed::Other(format!("LinkedIn could not be reached: {error}"))
}

/// Whether a page of LinkedIn's is one that wants something of the person.
pub fn wants_the_person(path: &str) -> bool {
    path.contains("checkpoint") || path.contains("challenge") || path.contains("/restricted")
}

/// Whether a page is there for people who are not logged in.
pub fn login_page(path: &str) -> bool {
    let start = path.trim_start_matches('/');
    start.is_empty()
        || ["login", "uas/", "authwall", "signup", "home", "m/login"]
            .iter()
            .any(|page| start.starts_with(page))
}

/// A value inside `variables=(…)`, where brackets and colons mean something.
pub fn quoted(value: &str) -> String {
    form_urlencoded::byte_serialize(value.as_bytes()).collect()
}

/// What the web client's page says of itself; the calls repeat it.
struct Page {
    version: String,
    instance: String,
}

/// Where a heartbeat stands among a connection's ([`Web::beat`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Beat {
    First,
    Further,
    Last,
}

pub struct Web {
    browser: Browser,
    site: Url,
    page: Mutex<Page>,
}

impl Web {
    pub fn new(site: &str, session: Session, dir: PathBuf) -> Result<Self> {
        Ok(Self {
            browser: Browser::new(session, dir)?,
            site: Url::parse(site).map_err(|error| Error::new(error.to_string()))?,
            page: Mutex::new(Page {
                version: VERSION.to_owned(),
                // The web client makes one up for each page it shows.
                instance: format!(
                    "urn:li:page:d_flagship3_messaging_conversation_detail;{}",
                    BASE64.encode(files::random_hex(16))
                ),
            }),
        })
    }

    pub fn save(&self) -> Result<()> {
        self.browser.save()
    }

    /// The last save ([`Browser::close`]).
    pub fn close(&self) -> Result<()> {
        self.browser.close()
    }

    pub fn has_login(&self) -> bool {
        let session = self.browser.session();
        session.has(&self.site, "li_at") && session.has(&self.site, "JSESSIONID")
    }

    /// The session cookie LinkedIn wants back in a header.
    fn csrf(&self) -> String {
        let session = self.browser.session();
        let cookie = session.get(&self.site, "JSESSIONID").unwrap_or_default();
        cookie.trim_matches('"').to_owned()
    }

    fn url(&self, path: &str, query: &str) -> Result<Url, Failed> {
        let mut url = self
            .site
            .join(path)
            .map_err(|error| Failed::Other(error.to_string()))?;
        url.set_query((!query.is_empty()).then_some(query));
        Ok(url)
    }

    /// The version its page said last, from before a restart.
    pub fn be(&self, version: String) {
        self.page.lock().unwrap_or_else(|e| e.into_inner()).version = version;
    }

    pub fn version(&self) -> String {
        let page = self.page.lock().unwrap_or_else(|e| e.into_inner());
        page.version.clone()
    }

    /// The headers of the web client's own calls.
    fn call(&self, ask: Ask, accept: &str) -> Ask {
        let (version, instance) = {
            let page = self.page.lock().unwrap_or_else(|e| e.into_inner());
            (page.version.clone(), page.instance.clone())
        };
        let track = json!({
            "clientVersion": version,
            "mpVersion": version,
            "osName": "web",
            "deviceFormFactor": "DESKTOP",
            "mpName": "voyager-web",
        });
        ask.header("accept", accept)
            .header("csrf-token", self.csrf())
            .header("x-li-lang", "en_US")
            .header("x-li-page-instance", instance)
            .header("x-li-track", track.to_string())
            .header("x-restli-protocol-version", "2.0.0")
            .header("referer", format!("{}messaging/", self.site))
            .header("sec-fetch-dest", "empty")
            .header("sec-fetch-mode", "cors")
            .header("sec-fetch-site", "same-origin")
    }

    /// Sends a request and tells what the answer means.
    async fn send(&self, ask: Ask) -> Result<Response, Failed> {
        let answer = self.browser.send(ask).await.map_err(unreachable)?;
        let status = answer.status();
        // LinkedIn ends a login by taking its cookie back.
        if !self.has_login() || status == StatusCode::UNAUTHORIZED {
            return Err(Failed::LoggedOut);
        }
        if status.is_redirection() {
            return Err(self.led_to(&answer));
        }
        if status.as_u16() == DENIED {
            return Err(Failed::Action(self.site.to_string()));
        }
        if status.is_success() {
            return Ok(answer);
        }
        let body = answer.bytes().await.unwrap_or_default();
        let said: Value = serde_json::from_slice(&body).unwrap_or_default();
        let word = |said: &Value| said["code"].as_str().map(str::to_owned);
        let code = word(&said).or_else(|| word(&said["data"]));
        // A word of theirs, not a text of any kind.
        let code = code.filter(|code| {
            code.len() < 80 && code.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        });
        let code = code.unwrap_or_default();
        if code.contains("CHALLENGE") || code.contains("CHECKPOINT") {
            return Err(Failed::Action(self.site.to_string()));
        }
        Err(Failed::Refused(status.as_u16(), code))
    }

    /// What it means that an answer leads elsewhere.
    fn led_to(&self, answer: &Response) -> Failed {
        let to = answer.headers().get("location");
        let to = to.and_then(|to| self.site.join(to.to_str().ok()?).ok());
        let Some(to) = to else {
            return Failed::Other("LinkedIn led nowhere".to_owned());
        };
        let ours = to.origin() == self.site.origin()
            || to.scheme() == "https"
                && to
                    .host_str()
                    .is_some_and(|host| host == "linkedin.com" || host.ends_with(".linkedin.com"));
        if ours && wants_the_person(to.path()) {
            Failed::Action(to.to_string())
        } else if ours && login_page(to.path()) {
            Failed::LoggedOut
        } else {
            Failed::Other("LinkedIn answered with another page".to_owned())
        }
    }

    /// Opens the messaging page, as a browser does before its client runs:
    /// it says whether the login holds, and which version the client is.
    pub async fn open(&self) -> Result<(), Failed> {
        let ask = Ask::get(self.url("/messaging/", "")?)
            .header(
                "accept",
                "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,*/*;q=0.8",
            )
            .header("sec-fetch-dest", "document")
            .header("sec-fetch-mode", "navigate")
            .header("sec-fetch-site", "none")
            .header("sec-fetch-user", "?1")
            .header("upgrade-insecure-requests", "1");
        let answer = self.send(ask).await?;
        let page = answer.text().await.map_err(unreachable)?;
        if let Some(version) = version_in(&page) {
            let mut page = self.page.lock().unwrap_or_else(|e| e.into_inner());
            page.version = version;
        }
        Ok(())
    }

    async fn read(answer: Response) -> Result<Value, Failed> {
        let bytes = answer.bytes().await.map_err(unreachable)?;
        if bytes.is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_slice(&bytes)
            .map_err(|_| Failed::Other("LinkedIn gave an answer this app cannot read".to_owned()))
    }

    pub async fn get(&self, path: &str) -> Result<Value, Failed> {
        let ask = self.call(Ask::get(self.url(path, "")?), JSON);
        Self::read(self.send(ask).await?).await
    }

    /// One of the messaging queries; its values are [`quoted`] already.
    pub async fn query(&self, id: &str, with: &[(&str, String)]) -> Result<Value, Failed> {
        let with: Vec<String> = with
            .iter()
            .map(|(name, value)| format!("{name}:{value}"))
            .collect();
        let query = format!("queryId={id}&variables=({})", with.join(","));
        let url = self.url("/voyager/api/voyagerMessagingGraphQL/graphql", &query)?;
        let ask = self.call(Ask::get(url), GRAPHQL);
        let mut answer = Self::read(self.send(ask).await?).await?;
        if answer["data"].is_null() {
            return Err(Failed::Other(
                "LinkedIn did not answer the question".to_owned(),
            ));
        }
        Ok(answer["data"].take())
    }

    /// Asks for a change under `/voyager/api/`.
    pub async fn act(&self, path: &str, query: &str, body: &Value) -> Result<Value, Failed> {
        let url = self.url(&format!("/voyager/api/{path}"), query)?;
        let ask = self
            .call(Ask::post(url, body.to_string()), JSON)
            .header("content-type", TEXT)
            .header("origin", self.origin());
        Self::read(self.send(ask).await?).await
    }

    /// Takes something away under `/voyager/api/`.
    pub async fn remove(&self, path: &str) -> Result<Value, Failed> {
        let url = self.url(&format!("/voyager/api/{path}"), "")?;
        let ask = self
            .call(Ask::new(Method::DELETE, url), JSON)
            .header("origin", self.origin());
        Self::read(self.send(ask).await?).await
    }

    fn origin(&self) -> String {
        self.site.origin().ascii_serialization()
    }

    // Events.

    /// Opens the long answer events come in.
    pub async fn listen(&self, session: &str) -> Result<Response, Failed> {
        let topics: serde_json::Map<String, Value> = TOPICS
            .iter()
            .map(|(topic, hash)| {
                let id = format!("voyagerMessagingDashMessengerRealtimeDecoration.{hash}");
                let query = json!({ "queryId": id, "variables": {}, "extensions": {} });
                ((*topic).to_owned(), query)
            })
            .collect();
        let topics = json!({ "topicToGraphQLQueryParams": topics });
        let ask = self
            .call(
                Ask::get(self.url("/realtime/connect", "rc=1")?),
                "text/event-stream",
            )
            .header("x-li-accept", NORMALIZED)
            .header("x-li-query-accept", GRAPHQL)
            .header("x-li-query-map", topics.to_string())
            .header("x-li-realtime-session", session)
            .wait(None);
        self.send(ask).await
    }

    /// Tells LinkedIn once a minute that the connection is in use, as its
    /// client does while it is open; the last one says that it no longer is.
    pub async fn beat(&self, session: &str, me: &str, beat: Beat) -> Result<(), Failed> {
        let body = json!({
            "isFirstHeartbeat": beat == Beat::First,
            "isLastHeartbeat": beat == Beat::Last,
            "realtimeSessionId": session,
            "mpName": "voyager-web",
            "mpVersion": self.version(),
            "clientId": "voyager-web",
            "actorUrn": me,
            "contextUrns": [me],
        });
        let url = self.url(
            "/realtime/realtimeFrontendClientConnectivityTracking",
            "action=sendHeartbeat",
        )?;
        let ask = self
            .call(Ask::post(url, body.to_string()), "*/*")
            .header("content-type", TEXT)
            .header("origin", self.origin());
        self.send(ask).await.map(drop)
    }

    // Files.

    /// Hands a file over; answers LinkedIn's name for it.
    pub async fn upload(
        &self,
        kind: &str,
        name: &str,
        mime: &str,
        bytes: Vec<u8>,
    ) -> Result<String, Failed> {
        let refused = || Failed::Other("LinkedIn did not take the file".to_owned());
        let body = json!({ "mediaUploadType": kind, "fileSize": bytes.len(), "filename": name });
        let url = self.url(
            "/voyager/api/voyagerVideoDashMediaUploadMetadata",
            "action=upload",
        )?;
        let ask = self
            .call(Ask::post(url, body.to_string()), NORMALIZED)
            .header("content-type", "application/json; charset=UTF-8")
            .header("origin", self.origin());
        let place = Self::read(self.send(ask).await?).await?;
        let place = &place["data"]["value"];
        let urn = place["urn"].as_str().ok_or_else(refused)?.to_owned();
        let to = place["singleUploadUrl"].as_str().ok_or_else(refused)?;
        let to = Url::parse(to).map_err(|_| refused())?;
        let mut ask = Ask::new(Method::PUT, to.clone())
            .body(bytes)
            .header("content-type", mime)
            .header("origin", self.origin())
            .wait(Some(FILE_WAIT));
        if to.origin() == self.site.origin() {
            ask = ask.header("csrf-token", self.csrf());
        }
        let answer = self.browser.send(ask).await.map_err(unreachable)?;
        if !answer.status().is_success() {
            return Err(refused());
        }
        Ok(urn)
    }

    /// Fetches a file. Its address is signed and runs out: that is
    /// [`Failed::Refused`].
    pub async fn fetch(&self, url: &str) -> Result<Vec<u8>, Failed> {
        let mut url = Url::parse(url)
            .map_err(|_| Failed::Other("LinkedIn gave no address for this file".to_owned()))?;
        for _ in 0..5 {
            if url.scheme() != "https" && url.origin() != self.site.origin() {
                break;
            }
            let ask = Ask::get(url.clone())
                .header("referer", self.site.to_string())
                .wait(Some(FILE_WAIT));
            let answer = self.browser.send(ask).await.map_err(unreachable)?;
            let status = answer.status();
            if status.is_redirection() {
                let to = answer.headers().get("location");
                match to.and_then(|to| url.join(to.to_str().ok()?).ok()) {
                    Some(to) => url = to,
                    None => break,
                }
                continue;
            }
            if !status.is_success() {
                return Err(Failed::Refused(status.as_u16(), String::new()));
            }
            return Ok(answer.bytes().await.map_err(unreachable)?.to_vec());
        }
        Err(Failed::Other("LinkedIn did not give the file".to_owned()))
    }

    /// Ends the login at LinkedIn, as its own Sign out does.
    pub async fn logout(&self) -> Result<(), Failed> {
        let query = format!("csrfToken={}", quoted(&self.csrf()));
        let ask = Ask::get(self.url("/uas/logout", &query)?)
            .header("referer", format!("{}messaging/", self.site));
        self.browser.send(ask).await.map(drop).map_err(unreachable)
    }
}

/// The client's version in its page: `"clientVersion":"1.13.1"`, or the same
/// with escaped quotes.
fn version_in(page: &str) -> Option<String> {
    ["clientVersion", "serviceVersion", "mpVersion"]
        .iter()
        .find_map(|name| {
            let (_, rest) = page.split_once(name)?;
            let start = rest.find(|c: char| c.is_ascii_digit())?;
            // Next to it, not anywhere below.
            if start > 24 {
                return None;
            }
            let version: String = rest[start..]
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.')
                .collect();
            (version.contains('.') && version.len() < 24).then_some(version)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clients_version_is_read_from_its_page() {
        for page in [
            r#"{"clientVersion":"1.13.5","x":1}"#,
            "{&quot;clientVersion&quot;:&quot;1.13.5&quot;}",
            r#"<meta name="serviceVersion" content="1.13.5">"#,
        ] {
            assert_eq!(version_in(page).as_deref(), Some("1.13.5"), "{page}");
        }
        assert_eq!(
            version_in("<html>clientVersion of something 12</html>"),
            None
        );
        assert_eq!(version_in(""), None);
    }

    #[test]
    fn pages_are_told_apart() {
        assert!(wants_the_person("/checkpoint/challenge/AgE"));
        assert!(!wants_the_person("/messaging/thread/2-x"));
        assert!(login_page("/uas/login") && login_page("/") && login_page("/authwall"));
        assert!(!login_page("/feed/") && !login_page("/messaging/"));
    }

    #[test]
    fn values_are_quoted_for_a_query() {
        assert_eq!(
            quoted("urn:li:msg_conversation:(urn:li:fsd_profile:a,2-b==)"),
            "urn%3Ali%3Amsg_conversation%3A%28urn%3Ali%3Afsd_profile%3Aa%2C2-b%3D%3D%29"
        );
    }
}
