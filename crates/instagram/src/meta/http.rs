//! HTTP to Meta's sites as the browser that logged in: the same user agent
//! and client hints, the account's cookies, and every `Set-Cookie` kept.
//!
//! Shared with Messenger: same types and methods as
//! `crates/messenger/src/meta/http.rs`. Additions here: HTTP/2 offered by
//! ALPN as Chrome does, a TLS config for WebSockets, `take_changed` to
//! save the cookies after a response changed them, and `hint`.

use std::sync::atomic::{AtomicBool, Ordering};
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
    /// Client hint headers as the browser sent them to the site
    /// (`sec-ch-ua`, `sec-ch-ua-mobile`, `sec-ch-ua-platform`, and those the
    /// site asked for with `Accept-CH`: `sec-ch-ua-full-version-list`,
    /// `dpr`, `viewport-width`…); empty for a browser without client hints.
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

    /// A browser known only by its user agent (a cookie file exported
    /// from it): Chrome's three default hints when it is Chrome, none
    /// otherwise.
    pub fn from_user_agent(user_agent: &str) -> Self {
        Self {
            user_agent: user_agent.to_owned(),
            // The GREASE brand and the order follow the version, as
            // Chromium makes them (`crm_chat_network::browser`).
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

    /// One client hint's value, by header name.
    pub fn hint(&self, name: &str) -> Option<&str> {
        self.client_hints
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// What kind of request the browser would be making, for its `accept` and
/// `sec-fetch-*` headers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fetch {
    /// A top-level page load.
    Document,
    /// `fetch`/XHR from the page.
    Api,
    /// An image, video or file from the CDN.
    Media,
}

/// One account's HTTP client. Cheap to clone; clones share the cookie jar.
#[derive(Clone)]
pub struct Http {
    client: wreq::Client,
    jar: Arc<Mutex<CookieJar>>,
    identity: BrowserIdentity,
    origin: Url,
    changed: Arc<AtomicBool>,
    /// The network half took the network away (`Network::lose_network`).
    #[cfg(any(test, feature = "testing"))]
    lost: Arc<AtomicBool>,
}

/// A WebSocket over the account's Chrome connection (`dgw.rs`).
pub type WsStream = tokio_tungstenite::WebSocketStream<crm_chat_chrome_net::wreq::Upgraded>;

/// A response's body and final URL.
pub struct Response {
    pub status: u16,
    pub url: Url,
    pub headers: HeaderMap,
    pub body: Vec<u8>,
}

impl Response {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

impl Http {
    /// `origin` is the site the page lives on (`https://www.instagram.com`).
    pub fn new(jar: CookieJar, identity: BrowserIdentity, origin: Url) -> Result<Self, Error> {
        // BoringSSL with the TLS and HTTP/2 fingerprint of the Chrome the
        // identity names (`crm-chat-chrome-net`).
        let client = crm_chat_chrome_net::client_builder(&identity.user_agent)
            .redirect(wreq::redirect::Policy::none())
            .connect_timeout(std::time::Duration::from_secs(20))
            .timeout(std::time::Duration::from_secs(120))
            .build()
            .map_err(|e| Error::Http(format!("could not build the HTTP client: {e}")))?;
        Ok(Self {
            client,
            jar: Arc::new(Mutex::new(jar)),
            identity,
            origin,
            changed: Arc::new(AtomicBool::new(false)),
            #[cfg(any(test, feature = "testing"))]
            lost: Arc::default(),
        })
    }

    /// Takes the network away, or gives it back: meanwhile every request
    /// and every new socket fails as unreachable.
    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn lose_network(&self, lost: bool) {
        self.lost.store(lost, Ordering::SeqCst);
    }

    /// Fails while the network is taken away (tests only).
    pub(crate) fn reachable(&self) -> Result<(), Error> {
        #[cfg(any(test, feature = "testing"))]
        if self.lost.load(Ordering::SeqCst) {
            return Err(Error::Http("the network is away".into()));
        }
        Ok(())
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

    /// Whether a response changed the cookies since the last call.
    pub fn take_changed(&self) -> bool {
        self.changed.swap(false, Ordering::SeqCst)
    }

    /// The changes [`take_changed`](Self::take_changed) told of were not kept
    /// after all.
    pub fn put_changed(&self) {
        self.changed.store(true, Ordering::SeqCst);
    }

    /// As if an answer had set this cookie.
    #[cfg(test)]
    pub fn answered(&self, set_cookie: &str) {
        let mut headers = HeaderMap::new();
        headers.insert("set-cookie", HeaderValue::from_str(set_cookie).unwrap());
        let mut jar = self.jar.lock().expect("cookie jar lock");
        assert!(jar.apply_response(&self.origin, &headers));
        self.changed.store(true, Ordering::SeqCst);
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
            Fetch::Media => {
                put("accept", "*/*");
                put("referer", self.origin.as_str());
                put("sec-fetch-dest", "empty");
                put("sec-fetch-mode", "cors");
                put("sec-fetch-site", "cross-site");
            }
        }
        if fetch != Fetch::Media {
            if let Some(cookie) = self.cookie_header(url) {
                put("cookie", &cookie);
            }
        }
        headers
    }

    /// Sends a request and keeps the cookies it sets. `extra` headers
    /// replace the defaults (a page's own `referer`, say). Follows up to
    /// ten redirects by hand, so cookies set on the way are kept too.
    pub async fn send(
        &self,
        method: wreq::Method,
        url: Url,
        fetch: Fetch,
        extra: &[(&str, String)],
        body: Option<Body>,
    ) -> Result<Response, Error> {
        self.reachable()?;
        let mut url = url;
        let mut method = method;
        let mut body = body;
        for _ in 0..10 {
            let mut headers = self.base_headers(&url, fetch);
            for (name, value) in extra {
                if let (Ok(name), Ok(value)) = (
                    HeaderName::from_bytes(name.as_bytes()),
                    HeaderValue::from_str(value),
                ) {
                    headers.insert(name, value);
                }
            }
            let mut request = self
                .client
                .request(method.clone(), url.as_str())
                .headers(headers);
            request = match body.take() {
                Some(Body::Form(pairs)) => {
                    let encoded = url::form_urlencoded::Serializer::new(String::new())
                        .extend_pairs(pairs.iter())
                        .finish();
                    request
                        .header("content-type", "application/x-www-form-urlencoded")
                        .body(encoded)
                }
                Some(Body::Bytes { content_type, data }) => {
                    request.header("content-type", content_type).body(data)
                }
                Some(Body::Multipart(form)) => request.multipart(form),
                None => request,
            };
            let response = request
                .send()
                .await
                .map_err(|e| Error::Http(format!("{url}: {e}")))?;
            if fetch != Fetch::Media
                && self
                    .jar
                    .lock()
                    .expect("cookie jar lock")
                    .apply_response(&url, response.headers())
            {
                self.changed.store(true, Ordering::SeqCst);
            }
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
            let body = response
                .bytes()
                .await
                .map_err(|e| Error::Http(format!("{url}: {e}")))?
                .to_vec();
            return Ok(Response {
                status: status.as_u16(),
                url,
                headers,
                body,
            });
        }
        Err(Error::Http(format!("{url}: too many redirects")))
    }

    pub async fn get(&self, url: Url, fetch: Fetch) -> Result<Response, Error> {
        self.send(wreq::Method::GET, url, fetch, &[], None).await
    }
}

/// A request body.
pub enum Body {
    Form(Vec<(String, String)>),
    Bytes { content_type: String, data: Vec<u8> },
    Multipart(wreq::multipart::Form),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guesses_hints_from_a_user_agent() {
        let identity = BrowserIdentity::from_user_agent(
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/157.0.0.0 Safari/537.36",
        );
        assert_eq!(identity.hint("sec-ch-ua-platform"), Some("\"Windows\""));
        assert_eq!(
            identity.hint("Sec-CH-UA"),
            Some(r#""Not-A.Brand";v="99", "Google Chrome";v="157", "Chromium";v="157""#)
        );
        let firefox = BrowserIdentity::from_user_agent(
            "Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0",
        );
        assert!(firefox.client_hints.is_empty());
    }

    #[test]
    fn identity_keeps_the_messenger_session_shape() {
        let json = serde_json::to_value(BrowserIdentity::default()).unwrap();
        assert!(json.get("userAgent").is_some());
        assert!(json.get("clientHints").is_some());
        assert!(json.get("acceptLanguage").is_some());
    }
}
