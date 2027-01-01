//! HTTP to Meta's sites as the browser that logged in: the same user agent
//! and client hints, the account's cookies, and every `Set-Cookie` kept.
//! Shared with Instagram.

use std::sync::{Arc, Mutex};

use crm_chat_chrome_net::wreq::{
    self,
    header::{HeaderMap, HeaderName, HeaderValue},
};
use serde::{Deserialize, Serialize};
use url::Url;

use crm_chat_network::browser::{self, ChromeBrand, Platform};

use super::cookies::CookieJar;
use crate::Error;

/// What the login browser sent about itself. Requests and the gateway
/// socket repeat it, so the session keeps looking like that browser.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserIdentity {
    pub user_agent: String,
    /// `sec-ch-ua`, `sec-ch-ua-mobile`, `sec-ch-ua-platform` as the browser
    /// sent them; empty for a browser without client hints (WebKit).
    #[serde(default)]
    pub client_hints: Vec<(String, String)>,
    #[serde(default = "default_language")]
    pub accept_language: String,
}

fn default_language() -> String {
    "en-US,en;q=0.9".to_owned()
}

/// The client hints Chrome sends on every request, asked for or not.
fn is_default_hint(name: &str) -> bool {
    ["sec-ch-ua", "sec-ch-ua-mobile", "sec-ch-ua-platform"]
        .iter()
        .any(|hint| hint.eq_ignore_ascii_case(name))
}

impl Default for BrowserIdentity {
    /// Chromium on Linux at the version the clients present
    /// (`crm_chat_network::browser::CHROME_MAJOR`), the browser the
    /// development login uses.
    fn default() -> Self {
        let user_agent = browser::chrome_user_agent(browser::CHROME_MAJOR, Platform::Linux);
        Self {
            client_hints: browser::client_hints(&user_agent, ChromeBrand::Chromium),
            user_agent,
            accept_language: default_language(),
        }
    }
}

impl BrowserIdentity {
    /// A browser known only by its user agent (a cookie file exported
    /// from it): Chrome's three default hints when it is Chrome, as that
    /// version makes them; none otherwise.
    pub fn from_user_agent(user_agent: &str) -> Self {
        Self {
            user_agent: user_agent.to_owned(),
            client_hints: browser::client_hints(user_agent, ChromeBrand::GoogleChrome),
            accept_language: default_language(),
        }
    }

    /// Whether the User-Agent and the client hints are one browser's.
    pub fn agrees(&self) -> bool {
        browser::hints_agree(&self.user_agent, &self.client_hints)
    }

    /// Hints that disagree with the User-Agent (none for a Chrome, or
    /// another version's) are made again from it, as that Chrome sends
    /// them; the User-Agent is what the server checks first. Answers
    /// whether they changed.
    pub fn repair(&mut self) -> bool {
        if self.agrees() {
            return false;
        }
        let chromium_only = self
            .client_hints
            .iter()
            .any(|(n, v)| n.eq_ignore_ascii_case("sec-ch-ua") && !v.contains("Google Chrome"));
        let brand = if chromium_only {
            ChromeBrand::Chromium
        } else {
            ChromeBrand::GoogleChrome
        };
        self.client_hints = browser::client_hints(&self.user_agent, brand);
        true
    }

    /// The headers every request carries.
    pub fn headers(&self) -> Vec<(String, String)> {
        let mut headers = vec![
            ("user-agent".to_owned(), self.user_agent.clone()),
            ("accept-language".to_owned(), self.accept_language.clone()),
        ];
        headers.extend(self.client_hints.iter().cloned());
        headers
    }

    /// The headers of a request to `url_on_origin` (the site the session
    /// is on) or elsewhere. The hints a site asked for with `Accept-CH`
    /// (`sec-ch-ua-full-version-list`, `dpr`, …) go back to that site only;
    /// the three Chrome sends everywhere go everywhere, as Chromium 159 does.
    pub fn headers_for(&self, url_on_origin: bool) -> Vec<(String, String)> {
        let mut headers = vec![
            ("user-agent".to_owned(), self.user_agent.clone()),
            ("accept-language".to_owned(), self.accept_language.clone()),
        ];
        headers.extend(
            self.client_hints
                .iter()
                .filter(|(name, _)| url_on_origin || is_default_hint(name))
                .cloned(),
        );
        headers
    }
}

/// What kind of request the browser would be making, for its `accept` and
/// `sec-fetch-*` headers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fetch {
    /// A top-level page load.
    Document,
    /// `fetch`/XHR from the page on www.facebook.com.
    Api,
    /// An image, video or file from the CDN.
    Media,
    /// `fetch` from the page to another facebook.com host without
    /// credentials (the browser's default for a cross-origin fetch): no
    /// cookies.
    CrossOrigin,
}

/// One account's HTTP client. Cheap to clone; clones share the cookie jar.
#[derive(Clone)]
pub struct Http {
    client: wreq::Client,
    jar: Arc<Mutex<CookieJar>>,
    identity: BrowserIdentity,
    origin: Url,
}

/// A WebSocket over a Chrome connection.
pub type WsStream = tokio_tungstenite::WebSocketStream<wreq::Upgraded>;

/// Opens the WebSocket a `tungstenite` request describes (URL and headers),
/// over BoringSSL as the Chrome its User-Agent names, offering only
/// http/1.1 as Chrome does for a WebSocket (`crm-chat-chrome-net`). A
/// refusal keeps its status: `HTTP 401`.
pub async fn connect_websocket(
    request: tokio_tungstenite::tungstenite::handshake::client::Request,
) -> Result<WsStream, String> {
    let user_agent = request
        .headers()
        .get("user-agent")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    let client = crm_chat_chrome_net::websocket_client(&user_agent);
    let upgraded = crm_chat_chrome_net::websocket_request(&client, request)
        .await
        .map_err(|e| match e {
            crm_chat_chrome_net::UpgradeError::Refused { status, .. } => {
                format!("HTTP {}", status.as_u16())
            }
            other => other.to_string(),
        })?;
    Ok(tokio_tungstenite::WebSocketStream::from_raw_socket(
        upgraded.stream,
        tokio_tungstenite::tungstenite::protocol::Role::Client,
        None,
    )
    .await)
}

/// A response's body and final URL.
pub struct Response {
    pub status: u16,
    pub url: Url,
    pub headers: HeaderMap,
    pub body: bytes::Bytes,
}

impl Response {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

impl Http {
    /// `origin` is the site the page lives on (`https://www.facebook.com`).
    pub fn new(jar: CookieJar, identity: BrowserIdentity, origin: Url) -> Result<Self, Error> {
        // BoringSSL with the TLS and HTTP/2 fingerprint of the Chrome the
        // identity names (`crm-chat-chrome-net`).
        let client = crm_chat_chrome_net::client_builder(&identity.user_agent)
            .redirect(wreq::redirect::Policy::none())
            .build()
            .map_err(|e| Error::Http(format!("could not build the HTTP client: {e}")))?;
        Ok(Self {
            client,
            jar: Arc::new(Mutex::new(jar)),
            identity,
            origin,
        })
    }

    pub fn identity(&self) -> &BrowserIdentity {
        &self.identity
    }

    pub fn origin(&self) -> &Url {
        &self.origin
    }

    /// A copy of the cookies as they are now.
    pub fn cookies(&self) -> CookieJar {
        self.jar.lock().expect("cookie jar lock").clone()
    }

    pub fn cookie(&self, name: &str) -> Option<String> {
        self.jar
            .lock()
            .expect("cookie jar lock")
            .get(name)
            .map(str::to_owned)
    }

    /// The `Cookie` header for `url`.
    pub fn cookie_header(&self, url: &Url) -> Option<String> {
        self.jar.lock().expect("cookie jar lock").header_for(url)
    }

    fn base_headers(&self, url: &Url, fetch: Fetch) -> HeaderMap {
        let mut headers = HeaderMap::new();
        let mut put = |name: &str, value: &str| {
            if let (Ok(name), Ok(value)) = (
                HeaderName::from_bytes(name.as_bytes()),
                HeaderValue::from_str(value),
            ) {
                headers.insert(name, value);
            }
        };
        let same_site = url.host_str() == self.origin.host_str();
        for (name, value) in self.identity.headers_for(same_site) {
            put(&name, &value);
        }
        match fetch {
            Fetch::Document => {
                put("accept", "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,image/apng,*/*;q=0.8");
                put("sec-fetch-dest", "document");
                put("sec-fetch-mode", "navigate");
                put("sec-fetch-site", "none");
                put("sec-fetch-user", "?1");
                put("upgrade-insecure-requests", "1");
            }
            Fetch::Api => {
                put("accept", "*/*");
                put("origin", self.origin.as_str().trim_end_matches('/'));
                put("referer", self.origin.as_str());
                put("sec-fetch-dest", "empty");
                put("sec-fetch-mode", "cors");
                put(
                    "sec-fetch-site",
                    if same_site {
                        "same-origin"
                    } else {
                        "same-site"
                    },
                );
            }
            Fetch::CrossOrigin => {
                put("accept", "*/*");
                put("origin", self.origin.as_str().trim_end_matches('/'));
                put("referer", self.origin.as_str());
                put("sec-fetch-dest", "empty");
                put("sec-fetch-mode", "cors");
                put("sec-fetch-site", "same-site");
            }
            Fetch::Media => {
                put("accept", "*/*");
                put("referer", self.origin.as_str());
                put("sec-fetch-dest", "empty");
                put("sec-fetch-mode", "cors");
                put("sec-fetch-site", "cross-site");
            }
        }
        if fetch != Fetch::CrossOrigin {
            if let Some(cookie) = self.cookie_header(url) {
                put("cookie", &cookie);
            }
        }
        headers
    }

    /// Sends a request and keeps the cookies it sets. Follows up to ten
    /// redirects by hand, so cookies set on the way are kept too.
    pub async fn send(
        &self,
        method: wreq::Method,
        url: Url,
        fetch: Fetch,
        extra: &[(&str, String)],
        body: Option<Body>,
    ) -> Result<Response, Error> {
        self.send_reporting(method, url, fetch, extra, body, None)
            .await
    }

    /// [`send`](Self::send), telling `report` how much of the answer came.
    async fn send_reporting(
        &self,
        method: wreq::Method,
        url: Url,
        fetch: Fetch,
        extra: &[(&str, String)],
        body: Option<Body>,
        report: Option<&Report>,
    ) -> Result<Response, Error> {
        let mut url = url;
        let mut method = method;
        let mut body = body;
        for _ in 0..10 {
            let mut headers = self.base_headers(&url, fetch);
            put_headers(&mut headers, extra);
            let mut request = self
                .client
                .request(method.clone(), url.as_str())
                .headers(headers);
            request = match body.take() {
                Some(Body::Form(pairs)) => request
                    .header("content-type", "application/x-www-form-urlencoded")
                    .body(encode(&pairs)),
                Some(Body::Bytes { content_type, data }) => {
                    request.header("content-type", content_type).body(data)
                }
                Some(Body::Counted {
                    content_type,
                    data,
                    report,
                }) => request
                    .header("content-type", content_type)
                    .header("content-length", data.len().to_string())
                    .body(counted(data.into(), report)),
                Some(Body::Multipart(form)) => request.multipart(form),
                None => request,
            };
            let response = request.send().await.map_err(|e| failed(&url, &e))?;
            self.keep_cookies(&url, response.headers());
            let status = response.status();
            if status.is_redirection() {
                let Some(location) = response
                    .headers()
                    .get("location")
                    .and_then(|l| l.to_str().ok())
                else {
                    return Err(Error::Http(format!("{url}: redirect without a location")));
                };
                url = url
                    .join(location)
                    .map_err(|e| Error::Http(format!("{url}: bad redirect {location}: {e}")))?;
                if status != wreq::StatusCode::TEMPORARY_REDIRECT
                    && status != wreq::StatusCode::PERMANENT_REDIRECT
                {
                    method = wreq::Method::GET;
                }
                continue;
            }
            let headers = response.headers().clone();
            let body = match report {
                None => response.bytes().await.map_err(|e| cut_short(&url, &e))?,
                Some(report) => read_reporting(&url, response, report).await?,
            };
            return Ok(Response {
                status: status.as_u16(),
                url,
                headers,
                body,
            });
        }
        Err(Error::Http(format!("{url}: too many redirects")))
    }

    /// Posts a form as the page does, once, for requests that must not
    /// reach the server twice: over a connection of its own, so that no
    /// stale one fails and is tried again, with the client's own retries
    /// off, and without following a redirect.
    pub async fn post_once(
        &self,
        url: Url,
        extra: &[(&str, String)],
        form: Vec<(String, String)>,
    ) -> Result<Response, Error> {
        let client = crm_chat_chrome_net::client_builder(&self.identity.user_agent)
            .redirect(wreq::redirect::Policy::none())
            .retry(wreq::retry::Policy::never())
            .pool_max_idle_per_host(0)
            .timeout(ONCE_TIMEOUT)
            .build()
            .map_err(|e| Error::Http(format!("could not build the HTTP client: {e}")))?;
        let mut headers = self.base_headers(&url, Fetch::Api);
        put_headers(&mut headers, extra);
        let response = client
            .post(url.as_str())
            .headers(headers)
            .header("content-type", "application/x-www-form-urlencoded")
            .body(encode(&form))
            .send()
            .await
            .map_err(|e| failed(&url, &e))?;
        self.keep_cookies(&url, response.headers());
        let (status, headers) = (response.status().as_u16(), response.headers().clone());
        let body = response.bytes().await.map_err(|e| cut_short(&url, &e))?;
        Ok(Response {
            status,
            url,
            headers,
            body,
        })
    }

    fn keep_cookies(&self, url: &Url, headers: &HeaderMap) {
        let mut jar = self.jar.lock().expect("cookie jar lock");
        for value in headers.get_all("set-cookie") {
            if let Ok(value) = value.to_str() {
                jar.apply_set_cookie(url, value);
            }
        }
    }

    pub async fn get(&self, url: Url, fetch: Fetch) -> Result<Response, Error> {
        self.send(wreq::Method::GET, url, fetch, &[], None).await
    }

    /// [`get`](Self::get), telling `report` how much of the answer came.
    pub async fn get_reporting(
        &self,
        url: Url,
        fetch: Fetch,
        report: &Report,
    ) -> Result<Response, Error> {
        self.send_reporting(wreq::Method::GET, url, fetch, &[], None, Some(report))
            .await
    }
}

/// Told how far a file is: the bytes done, of how many (0: not known).
pub type Report = Arc<dyn Fn(u64, u64) + Send + Sync>;

/// The bytes between two reports, and of one piece of an upload.
const STEP: usize = 256 * 1024;

/// A body that says how much of it was taken.
fn counted(data: bytes::Bytes, report: Report) -> wreq::Body {
    let total = data.len() as u64;
    let pieces = (0..data.len()).step_by(STEP).map(move |at| {
        report(at as u64, total);
        let end = data.len().min(at + STEP);
        Ok::<_, std::convert::Infallible>(data.slice(at..end))
    });
    wreq::Body::wrap_stream(futures_util::stream::iter(pieces))
}

async fn read_reporting(
    url: &Url,
    response: wreq::Response,
    report: &Report,
) -> Result<bytes::Bytes, Error> {
    use futures_util::StreamExt;
    let total = response.content_length().unwrap_or(0);
    let mut got = bytes::BytesMut::new();
    let mut told = 0;
    report(0, total);
    let mut pieces = std::pin::pin!(response.bytes_stream());
    while let Some(piece) = pieces.next().await {
        got.extend_from_slice(&piece.map_err(|e| cut_short(url, &e))?);
        if got.len() >= told + STEP {
            told = got.len();
            report(told as u64, total.max(told as u64));
        }
    }
    Ok(got.freeze())
}

/// How long one request sent with [`Http::post_once`] may take.
const ONCE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

fn put_headers(headers: &mut HeaderMap, extra: &[(&str, String)]) {
    for (name, value) in extra {
        if let (Ok(name), Ok(value)) = (
            HeaderName::from_bytes(name.as_bytes()),
            HeaderValue::from_str(value),
        ) {
            headers.insert(name, value);
        }
    }
}

fn encode(form: &[(String, String)]) -> String {
    url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(form)
        .finish()
}

/// First what happened: the rest stays out of the log (`diag`).
fn failed(url: &Url, e: &wreq::Error) -> Error {
    let what = if e.is_timeout() {
        "timed out"
    } else if e.is_connect() {
        "could not connect"
    } else {
        "the request failed"
    };
    Error::Http(format!("{what}: {url}: {e}"))
}

fn cut_short(url: &Url, e: &wreq::Error) -> Error {
    Error::Http(format!("the answer was cut short: {url}: {e}"))
}

/// A request body.
pub enum Body {
    Form(Vec<(String, String)>),
    Bytes {
        content_type: String,
        data: Vec<u8>,
    },
    /// Bytes sent in pieces, each told to `report`: a stale connection
    /// fails it, as pieces cannot be sent again.
    Counted {
        content_type: String,
        data: Vec<u8>,
        report: Report,
    },
    Multipart(wreq::multipart::Form),
}

#[cfg(test)]
mod identity_tests {
    use super::*;

    const CHROME_157_WINDOWS: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/157.0.0.0 Safari/537.36";

    #[test]
    fn the_default_is_the_chromium_the_clients_present() {
        let identity = BrowserIdentity::default();
        assert!(identity.agrees());
        assert!(identity
            .user_agent
            .contains(&format!("Chrome/{}.0.0.0", browser::CHROME_MAJOR)));
    }

    #[test]
    fn a_user_agent_alone_gets_that_chromes_hints() {
        let identity = BrowserIdentity::from_user_agent(CHROME_157_WINDOWS);
        assert!(identity.agrees());
        assert_eq!(
            identity.client_hints[0].1,
            r#""Not-A.Brand";v="99", "Google Chrome";v="157", "Chromium";v="157""#
        );
        assert_eq!(identity.client_hints[2].1, r#""Windows""#);
    }

    #[test]
    fn hints_of_another_version_are_made_again() {
        // A session saved with Chromium 158's hints and 159's User-Agent.
        let mut identity = BrowserIdentity {
            user_agent: browser::chrome_user_agent(159, Platform::Linux),
            ..BrowserIdentity::default()
        };
        identity.client_hints = browser::client_hints(
            &browser::chrome_user_agent(158, Platform::Linux),
            ChromeBrand::Chromium,
        );
        assert!(!identity.agrees());
        assert!(identity.repair());
        assert_eq!(
            identity.client_hints[0].1,
            r#""Chromium";v="159", "Not/A)Brand";v="8""#
        );
        assert!(!identity.repair());
        // WebKit has no hints, and needs none.
        let mut webkit = BrowserIdentity {
            user_agent: "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15".into(),
            client_hints: Vec::new(),
            accept_language: default_language(),
        };
        assert!(!webkit.repair());
    }

    #[test]
    fn hints_the_site_asked_for_go_back_to_it_only() {
        // As Chromium 159 sent them to a site whose Accept-CH asked.
        let mut identity = BrowserIdentity::default();
        identity.client_hints.extend([
            (
                "sec-ch-ua-full-version-list".to_owned(),
                r#""Chromium";v="159.0.8154.58", "Not/A)Brand";v="8.0.0.0""#.to_owned(),
            ),
            ("dpr".to_owned(), "1".to_owned()),
        ]);
        let on_site = identity.headers_for(true);
        let elsewhere = identity.headers_for(false);
        assert!(on_site
            .iter()
            .any(|(n, _)| n == "sec-ch-ua-full-version-list"));
        assert!(!elsewhere
            .iter()
            .any(|(n, _)| n == "sec-ch-ua-full-version-list" || n == "dpr"));
        assert!(elsewhere.iter().any(|(n, _)| n == "sec-ch-ua"));
    }
}

#[cfg(test)]
mod progress_tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    use super::*;

    /// Answers one request with `answer`; gives its head and body's length.
    async fn once(listener: tokio::net::TcpListener, answer: Vec<u8>) -> (String, usize) {
        let (mut stream, _) = listener.accept().await.expect("a caller");
        let (mut heard, mut buffer) = (Vec::new(), vec![0; 64 * 1024]);
        let (head, length) = loop {
            let read = stream.read(&mut buffer).await.expect("reads");
            heard.extend_from_slice(&buffer[..read]);
            if let Some(end) = heard.windows(4).position(|four| four == b"\r\n\r\n") {
                let head = String::from_utf8_lossy(&heard[..end]).to_lowercase();
                let length = head
                    .lines()
                    .find_map(|line| line.strip_prefix("content-length: "))
                    .map_or(0, |length| length.trim().parse().expect("a number"));
                heard.drain(..end + 4);
                break (head, length);
            }
        };
        while heard.len() < length {
            let read = stream.read(&mut buffer).await.expect("reads");
            assert_ne!(read, 0, "the whole body");
            heard.extend_from_slice(&buffer[..read]);
        }
        let start = format!(
            "HTTP/1.1 200 OK\r\ncontent-length: {}\r\n\r\n",
            answer.len()
        );
        stream.write_all(start.as_bytes()).await.expect("writes");
        stream.write_all(&answer).await.expect("writes");
        (head, heard.len())
    }

    /// What was reported: done and whole, in bytes.
    type Told = Arc<Mutex<Vec<(u64, u64)>>>;

    fn told() -> (Told, Report) {
        let told = Arc::new(Mutex::new(Vec::new()));
        let into = told.clone();
        let report: Report = Arc::new(move |done, total| {
            into.lock().expect("told").push((done, total));
        });
        (told, report)
    }

    #[tokio::test]
    async fn a_big_file_says_how_far_it_is_both_ways() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a port");
        let origin = format!("http://{}", listener.local_addr().expect("bound"));
        let origin = Url::parse(&origin).expect("a URL");
        let http = Http::new(
            CookieJar::default(),
            BrowserIdentity::default(),
            origin.clone(),
        )
        .expect("a client");
        let size = STEP * 3 + 10;
        let server = tokio::spawn(once(listener, vec![1; size]));
        let (sent, report) = told();
        let body = Body::Counted {
            content_type: "application/octet-stream".into(),
            data: vec![2; size],
            report,
        };
        let (came, report) = told();
        let answer = http
            .send_reporting(
                wreq::Method::POST,
                origin,
                Fetch::Api,
                &[],
                Some(body),
                Some(&report),
            )
            .await
            .expect("answers");
        assert_eq!(answer.body.len(), size);
        let (head, length) = server.await.expect("served");
        assert_eq!(length, size);
        assert!(!head.contains("transfer-encoding"), "{head}");
        let (step, size) = (STEP as u64, size as u64);
        assert_eq!(
            *sent.lock().expect("told"),
            [(0, size), (step, size), (step * 2, size), (step * 3, size)]
        );
        let came = came.lock().expect("told");
        assert_eq!(came.first(), Some(&(0, size)));
        assert!(came.len() >= 3 && came.iter().all(|(done, total)| done <= total));
    }
}
