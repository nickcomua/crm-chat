//! HTTP as tiktok.com's own page makes it: one browser identity (user agent,
//! web id, `verifyFp`, language, time zone), the `.tiktok.com` cookies, the
//! common query parameters, and signatures where the page signs.

use crate::error::{Error, Result};
use crate::sign::{SignRequest, Signer, WebSigner};
use crm_chat_chrome_net::wreq::{
    self,
    header::{HeaderMap, HeaderName, HeaderValue},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// Chrome on Linux, the version the signer profile was captured from.
pub const USER_AGENT: &str =
    "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/158.0.0.0 Safari/537.36";
const SEC_CH_UA: &str = r#""Chromium";v="158", "Not.A/Brand";v="24", "Google Chrome";v="158""#;

/// The browser this client presents. Kept with the account, so TikTok sees
/// the same browser after a restart.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Browser {
    pub user_agent: String,
    /// TikTok's web id for this browser (`wid`), sent as `device_id`.
    pub device_id: String,
    pub verify_fp: String,
    pub language: String,
    /// Two-letter region TikTok assigned (`NL`, `US`); "" until known.
    pub region: String,
    pub time_zone: String,
    /// The `sec-ch-ua*` headers a real browser sent, when the session came
    /// from one; empty means Chrome 158 on Linux, or none at all when the
    /// user agent is not Chromium's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub client_hints: Vec<(String, String)>,
    /// The browser's `Accept-Language`; "" means `en-US,en;q=0.9`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub accept_language: String,
}

impl Browser {
    pub fn new(time_zone: &str) -> Self {
        Browser {
            user_agent: USER_AGENT.to_owned(),
            device_id: String::new(),
            verify_fp: new_verify_fp(),
            language: "en".to_owned(),
            region: String::new(),
            time_zone: time_zone.to_owned(),
            client_hints: Vec::new(),
            accept_language: String::new(),
        }
    }

    /// The headers that say which browser this is: client hints and
    /// language, the real browser's when known.
    pub fn identity_headers(&self) -> Vec<(String, String)> {
        let mut headers = vec![(
            "accept-language".to_owned(),
            if self.accept_language.is_empty() {
                "en-US,en;q=0.9".to_owned()
            } else {
                self.accept_language.clone()
            },
        )];
        // Only Chromium sends client hints: none go out under a WebKit login
        // window's user agent.
        if self.client_hints.is_empty() && self.user_agent.contains("Chrome/") {
            headers.push(("sec-ch-ua".into(), SEC_CH_UA.into()));
            headers.push(("sec-ch-ua-mobile".into(), "?0".into()));
            headers.push(("sec-ch-ua-platform".into(), "\"Linux\"".into()));
        } else {
            headers.extend(self.client_hints.iter().cloned());
        }
        headers
    }

    /// `browser_version`: the user agent without its `Mozilla/` prefix.
    pub fn browser_version(&self) -> &str {
        self.user_agent
            .strip_prefix("Mozilla/")
            .unwrap_or(&self.user_agent)
    }

    /// The query parameters tiktok.com's page puts on its API calls.
    pub fn common_query(&self, logged_in: bool) -> Vec<(&'static str, String)> {
        vec![
            ("aid", "1988".into()),
            ("app_language", self.language.clone()),
            ("app_name", "tiktok_web".into()),
            ("browser_language", "en-US".into()),
            ("browser_name", "Mozilla".into()),
            ("browser_online", "true".into()),
            ("browser_platform", "Linux x86_64".into()),
            ("browser_version", self.browser_version().into()),
            ("channel", "tiktok_web".into()),
            ("cookie_enabled", "true".into()),
            ("data_collection_enabled", "false".into()),
            ("device_id", self.device_id.clone()),
            ("device_platform", "web_pc".into()),
            ("focus_state", "true".into()),
            ("from_page", String::new()),
            ("history_len", "2".into()),
            ("is_fullscreen", "false".into()),
            ("is_page_visible", "true".into()),
            ("os", "linux".into()),
            ("priority_region", String::new()),
            ("referer", String::new()),
            ("region", self.region.clone()),
            ("root_referer", String::new()),
            ("screen_height", "1080".into()),
            ("screen_width", "1920".into()),
            ("tz_name", self.time_zone.clone()),
            ("user_is_login", logged_in.to_string()),
            ("verifyFp", self.verify_fp.clone()),
            ("webcast_language", self.language.clone()),
        ]
    }
}

/// `verify_<8>_<8>_<4>_<4>_<4>_<12>`, letters and digits, as the page makes it.
pub fn new_verify_fp() -> String {
    format!(
        "verify_{}_{}_{}_{}_{}_{}",
        random_text(8, ALNUM_LOWER),
        random_text(8, ALNUM),
        random_text(4, ALNUM),
        random_text(4, ALNUM),
        random_text(4, ALNUM),
        random_text(12, ALNUM)
    )
}

pub const ALNUM: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
pub const ALNUM_LOWER: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
pub const UPPER_DIGITS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";

pub fn random_text(len: usize, alphabet: &[u8]) -> String {
    let mut bytes = vec![0u8; len];
    getrandom::fill(&mut bytes).expect("the system random source failed");
    bytes
        .iter()
        .map(|b| alphabet[usize::from(*b) % alphabet.len()] as char)
        .collect()
}

/// Percent-encodes everything but RFC 3986's unreserved characters, as the
/// page encodes its query values.
pub fn encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

pub fn query_string<K: AsRef<str>, V: AsRef<str>>(pairs: &[(K, V)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", k.as_ref(), encode(v.as_ref())))
        .collect::<Vec<_>>()
        .join("&")
}

/// One stored cookie.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cookie {
    pub value: String,
    /// The domain it applies to, without a leading dot (`tiktok.com`).
    pub domain: String,
    /// Unix seconds; `None` for a session cookie.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires: Option<i64>,
}

/// The cookies TikTok set, by name and domain.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Jar {
    cookies: BTreeMap<String, Cookie>,
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

impl Jar {
    fn key(domain: &str, name: &str) -> String {
        format!("{domain}\t{name}")
    }

    pub fn len(&self) -> usize {
        self.cookies.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cookies.is_empty()
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.cookies
            .iter()
            .filter(|(k, _)| k.split('\t').nth(1) == Some(name))
            .map(|(_, c)| c.value.as_str())
            .next()
    }

    pub fn set(&mut self, domain: &str, name: &str, value: &str) {
        self.insert(domain, name, value, None);
    }

    /// Adds a cookie for `domain` (leading dot ignored), expiring at
    /// `expires` (unix seconds) or with the session.
    pub fn insert(&mut self, domain: &str, name: &str, value: &str, expires: Option<i64>) {
        let domain = domain.trim_start_matches('.').to_ascii_lowercase();
        self.cookies.insert(
            Self::key(&domain, name),
            Cookie {
                value: value.to_owned(),
                domain,
                expires,
            },
        );
    }

    /// Applies one `Set-Cookie` header received from `host`.
    pub fn store(&mut self, header: &str, host: &str) {
        let mut parts = header.split(';');
        let Some((name, value)) = parts.next().and_then(|p| p.split_once('=')) else {
            return;
        };
        let (name, value) = (name.trim(), value.trim());
        let mut domain = host.to_owned();
        let mut expires = None;
        for attr in parts {
            let (k, v) = attr.split_once('=').unwrap_or((attr, ""));
            match k.trim().to_ascii_lowercase().as_str() {
                "domain" => domain = v.trim().trim_start_matches('.').to_ascii_lowercase(),
                "max-age" => {
                    if let Ok(age) = v.trim().parse::<i64>() {
                        expires = Some(now_secs() + age);
                    }
                }
                "expires" if expires.is_none() => expires = parse_http_date(v.trim()),
                _ => {}
            }
        }
        let key = Self::key(&domain, name);
        if value.is_empty() || expires.is_some_and(|e| e <= now_secs()) {
            self.cookies.remove(&key);
        } else {
            self.cookies.insert(
                key,
                Cookie {
                    value: value.to_owned(),
                    domain,
                    expires,
                },
            );
        }
    }

    /// The `Cookie` header for a request to `host`.
    pub fn header(&self, host: &str) -> String {
        let now = now_secs();
        self.cookies
            .iter()
            .filter(|(_, c)| host == c.domain || host.ends_with(&format!(".{}", c.domain)))
            .filter(|(_, c)| c.expires.is_none_or(|e| e > now))
            .map(|(k, c)| format!("{}={}", k.split('\t').nth(1).unwrap_or_default(), c.value))
            .collect::<Vec<_>>()
            .join("; ")
    }
}

/// `Fri, 10 Dec 2027 13:33:30 GMT` → unix seconds.
fn parse_http_date(text: &str) -> Option<i64> {
    let parts: Vec<&str> = text
        .split([' ', ':', '-'])
        .filter(|p| !p.is_empty())
        .collect();
    // [Fri,] 10 Dec 2027 13 33 30 GMT
    let p: Vec<&str> = parts.into_iter().filter(|p| !p.ends_with(',')).collect();
    if p.len() < 6 {
        return None;
    }
    let day: i64 = p[0].parse().ok()?;
    let month = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ]
    .iter()
    .position(|m| p[1].eq_ignore_ascii_case(m))? as i64
        + 1;
    let mut year: i64 = p[2].parse().ok()?;
    if year < 100 {
        year += 2000;
    }
    let (h, m, s): (i64, i64, i64) = (p[3].parse().ok()?, p[4].parse().ok()?, p[5].parse().ok()?);
    // Days from civil (Howard Hinnant).
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + h * 3600 + m * 60 + s)
}

/// How a request is sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A top-level page load.
    Document,
    /// `fetch` from the page (same origin or CORS).
    Fetch,
}

pub struct Request<'a> {
    pub method: wreq::Method,
    /// Scheme, host and path.
    pub url: &'a str,
    pub query: String,
    pub body: Vec<u8>,
    pub content_type: Option<&'a str>,
    pub accept: &'a str,
    pub kind: Kind,
    /// Sign with X-Dynosaur and X-Gnarly, as from this page (host + path).
    pub sign_from: Option<&'a str>,
    pub referer: Option<&'a str>,
    pub headers: Vec<(&'a str, String)>,
}

impl<'a> Request<'a> {
    pub fn get(url: &'a str, query: String) -> Self {
        Request {
            method: wreq::Method::GET,
            url,
            query,
            body: Vec::new(),
            content_type: None,
            accept: "application/json, text/plain, */*",
            kind: Kind::Fetch,
            sign_from: None,
            referer: Some("https://www.tiktok.com/"),
            headers: Vec::new(),
        }
    }

    pub fn post(url: &'a str, query: String, body: Vec<u8>, content_type: &'a str) -> Self {
        Request {
            method: wreq::Method::POST,
            body,
            content_type: Some(content_type),
            ..Self::get(url, query)
        }
    }
}

/// The response: status, headers and body bytes.
pub struct Response {
    pub status: u16,
    pub headers: HeaderMap,
    pub body: Vec<u8>,
}

impl Response {
    pub fn json<T: serde::de::DeserializeOwned>(&self) -> Result<T> {
        serde_json::from_slice(&self.body).map_err(|e| {
            Error::Protocol(format!(
                "unexpected JSON ({e}): {}",
                String::from_utf8_lossy(&self.body[..self.body.len().min(300)])
            ))
        })
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(|v| v.to_str().ok())
    }
}

/// The browser, its cookies and the signer, shared by the account's parts.
pub struct Web {
    http: wreq::Client,
    pub browser: Mutex<Browser>,
    pub jar: Mutex<Jar>,
    signer: Box<dyn Signer>,
}

impl Web {
    pub fn new(browser: Browser, jar: Jar) -> Result<Self> {
        // BoringSSL with the TLS and HTTP/2 fingerprint of the Chrome the
        // browser names (`crm-chat-chrome-net`).
        let http = crm_chat_chrome_net::client_builder(&browser.user_agent)
            .redirect(wreq::redirect::Policy::none())
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .map_err(Error::Http)?;
        Ok(Web {
            http,
            browser: Mutex::new(browser),
            jar: Mutex::new(jar),
            signer: Box::new(WebSigner::default()),
        })
    }

    pub fn browser(&self) -> Browser {
        self.browser.lock().expect("browser").clone()
    }

    pub fn jar(&self) -> Jar {
        self.jar.lock().expect("jar").clone()
    }

    pub fn cookie(&self, name: &str) -> Option<String> {
        self.jar.lock().expect("jar").get(name).map(str::to_owned)
    }

    /// Sends one request, following redirects within tiktok.com, and keeps
    /// every cookie set along the way.
    pub async fn send(&self, request: Request<'_>) -> Result<Response> {
        let browser = self.browser();
        let mut query = request.query.clone();
        if let Some(page) = request.sign_from {
            let ms_token = self.cookie("msToken").unwrap_or_default();
            query = self.signer.sign(&SignRequest {
                query: &query,
                body: &request.body,
                user_agent: &browser.user_agent,
                ms_token: &ms_token,
                page,
            });
        }
        let mut url = if query.is_empty() {
            request.url.to_owned()
        } else {
            format!("{}?{query}", request.url)
        };
        for _ in 0..5 {
            let parsed = url::Url::parse(&url)
                .map_err(|e| Error::Protocol(format!("bad URL {url}: {e}")))?;
            let host = parsed.host_str().unwrap_or_default().to_owned();
            let mut headers = HeaderMap::new();
            let mut put = |k: &str, v: &str| {
                if let (Ok(k), Ok(v)) = (
                    HeaderName::from_bytes(k.as_bytes()),
                    HeaderValue::from_str(v),
                ) {
                    headers.insert(k, v);
                }
            };
            put("user-agent", &browser.user_agent);
            put("accept", request.accept);
            for (name, value) in browser.identity_headers() {
                put(&name, &value);
            }
            match request.kind {
                Kind::Document => {
                    put("sec-fetch-dest", "document");
                    put("sec-fetch-mode", "navigate");
                    put("sec-fetch-site", "none");
                    put("sec-fetch-user", "?1");
                    put("upgrade-insecure-requests", "1");
                }
                Kind::Fetch => {
                    put("sec-fetch-dest", "empty");
                    put("sec-fetch-mode", "cors");
                    put(
                        "sec-fetch-site",
                        if host == "www.tiktok.com" {
                            "same-origin"
                        } else {
                            "same-site"
                        },
                    );
                    put("priority", "u=1, i");
                    if host != "www.tiktok.com" || request.method != wreq::Method::GET {
                        put("origin", "https://www.tiktok.com");
                    }
                }
            }
            if let Some(referer) = request.referer {
                put("referer", referer);
            }
            if let Some(ct) = request.content_type {
                put("content-type", ct);
            }
            for (k, v) in &request.headers {
                put(k, v);
            }
            let cookies = self.jar.lock().expect("jar").header(&host);
            if !cookies.is_empty() {
                put("cookie", &cookies);
            }
            let mut builder = self
                .http
                .request(request.method.clone(), parsed.as_str())
                .headers(headers);
            if !request.body.is_empty() {
                builder = builder.body(request.body.clone());
            }
            let response = builder.send().await.map_err(Error::Http)?;
            let status = response.status().as_u16();
            let headers = response.headers().clone();
            {
                let mut jar = self.jar.lock().expect("jar");
                for value in headers.get_all("set-cookie") {
                    if let Ok(v) = value.to_str() {
                        jar.store(v, &host);
                    }
                }
                if let Some(token) = headers.get("x-ms-token").and_then(|v| v.to_str().ok()) {
                    if !token.is_empty() {
                        jar.set("tiktok.com", "msToken", token);
                    }
                }
            }
            if (300..400).contains(&status) {
                if let Some(next) = headers.get("location").and_then(|v| v.to_str().ok()) {
                    url = parsed
                        .join(next)
                        .map_err(|e| Error::Protocol(e.to_string()))?
                        .to_string();
                    continue;
                }
            }
            let body = response.bytes().await.map_err(Error::Http)?.to_vec();
            return Ok(Response {
                status,
                headers,
                body,
            });
        }
        Err(Error::Protocol(format!(
            "too many redirects from {}",
            request.url
        )))
    }

    /// Loads a tiktok.com page and returns its HTML.
    pub async fn page(&self, url: &str) -> Result<String> {
        let mut request = Request::get(url, String::new());
        request.kind = Kind::Document;
        request.accept = "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,image/apng,*/*;q=0.8";
        request.referer = None;
        let response = self.send(request).await?;
        if response.status != 200 {
            return Err(Error::Protocol(format!(
                "{url} answered {}",
                response.status
            )));
        }
        Ok(String::from_utf8_lossy(&response.body).into_owned())
    }

    /// Plain GET of a media URL (CDN), with the given extra headers.
    pub async fn fetch_bytes(&self, url: &str, headers: Vec<(&str, String)>) -> Result<Vec<u8>> {
        let mut request = Request::get(url, String::new());
        request.accept = "*/*";
        request.headers = headers;
        let response = self.send(request).await?;
        if response.status != 200 {
            return Err(Error::Protocol(format!(
                "download answered {}",
                response.status
            )));
        }
        Ok(response.body)
    }
}

/// What tiktok.com's HTML tells about this browser and account.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageContext {
    pub wid: Option<String>,
    pub region: Option<String>,
    pub language: Option<String>,
    pub user_id: Option<String>,
    pub unique_id: Option<String>,
    pub nickname: Option<String>,
    pub sec_uid: Option<String>,
    pub im_api: Option<String>,
    pub im_frontier: Option<String>,
}

#[derive(Deserialize)]
struct Universal {
    #[serde(rename = "__DEFAULT_SCOPE__")]
    scope: Scope,
}

#[derive(Deserialize)]
struct Scope {
    #[serde(rename = "webapp.app-context")]
    app: AppContext,
}

#[derive(Deserialize)]
struct AppContext {
    wid: Option<String>,
    region: Option<String>,
    language: Option<String>,
    #[serde(rename = "odinId")]
    odin_id: Option<String>,
    user: Option<PageUser>,
}

#[derive(Deserialize)]
struct PageUser {
    uid: Option<String>,
    #[serde(rename = "uniqueId")]
    unique_id: Option<String>,
    #[serde(rename = "nickName")]
    nick_name: Option<String>,
    #[serde(rename = "secUid")]
    sec_uid: Option<String>,
}

#[derive(Deserialize)]
struct ApiDomains {
    #[serde(rename = "imApi")]
    im_api: Option<String>,
    #[serde(rename = "imFrontier")]
    im_frontier: Option<String>,
}

fn script_json(html: &str, id: &str) -> Option<String> {
    let start = html.find(&format!("<script id=\"{id}\""))?;
    let open = start + html[start..].find('>')? + 1;
    let close = open + html[open..].find("</script>")?;
    Some(html[open..close].to_owned())
}

impl PageContext {
    pub fn parse(html: &str) -> Self {
        let mut out = PageContext::default();
        if let Some(app) = script_json(html, "__UNIVERSAL_DATA_FOR_REHYDRATION__")
            .and_then(|json| serde_json::from_str::<Universal>(&json).ok())
            .map(|u| u.scope.app)
        {
            out.wid = app.wid;
            out.region = app.region;
            out.language = app.language;
            let user = app.user;
            out.user_id = user.as_ref().and_then(|u| u.uid.clone()).or(app.odin_id);
            out.unique_id = user.as_ref().and_then(|u| u.unique_id.clone());
            out.nickname = user.as_ref().and_then(|u| u.nick_name.clone());
            out.sec_uid = user.as_ref().and_then(|u| u.sec_uid.clone());
        }
        if let Some(domains) = script_json(html, "api-domains")
            .and_then(|json| serde_json::from_str::<ApiDomains>(&json).ok())
        {
            out.im_api = domains.im_api;
            out.im_frontier = domains.im_frontier;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jar_keeps_replaces_and_deletes() {
        let mut jar = Jar::default();
        jar.store("ttwid=1%7Cabc; Domain=.tiktok.com; Path=/; Expires=Fri, 10 Dec 2099 13:33:30 GMT; HttpOnly", "www.tiktok.com");
        jar.store(
            "tt_csrf_token=x1; path=/; domain=.tiktok.com",
            "www.tiktok.com",
        );
        jar.store("local=1", "www.tiktok.com");
        assert_eq!(jar.get("ttwid"), Some("1%7Cabc"));
        assert_eq!(
            jar.header("im-api.tiktok.com"),
            "tt_csrf_token=x1; ttwid=1%7Cabc"
        );
        assert!(jar.header("www.tiktok.com").contains("local=1"));
        jar.store(
            "tt_csrf_token=; Max-Age=0; domain=.tiktok.com",
            "www.tiktok.com",
        );
        assert_eq!(jar.get("tt_csrf_token"), None);
        jar.store(
            "old=1; Expires=Thu, 01 Jan 1970 00:00:01 GMT; domain=tiktok.com",
            "www.tiktok.com",
        );
        assert_eq!(jar.get("old"), None);
    }

    #[test]
    fn http_dates_parse() {
        assert_eq!(
            parse_http_date("Fri, 10 Dec 2027 13:33:30 GMT"),
            Some(1_828_445_610)
        );
        assert_eq!(parse_http_date("Thu, 01-Jan-1970 00:00:01 GMT"), Some(1));
    }

    #[test]
    fn encodes_like_the_page() {
        assert_eq!(
            encode("5.0 (X11; Linux x86_64)"),
            "5.0%20%28X11%3B%20Linux%20x86_64%29"
        );
        assert_eq!(encode("\"1.0.19\""), "%221.0.19%22");
    }

    #[test]
    fn verify_fp_has_the_pages_shape() {
        let fp = new_verify_fp();
        let parts: Vec<&str> = fp.split('_').collect();
        assert_eq!(parts[0], "verify");
        assert_eq!(
            parts[1..].iter().map(|p| p.len()).collect::<Vec<_>>(),
            vec![8, 8, 4, 4, 4, 12]
        );
    }

    #[test]
    fn only_chromium_sends_client_hints() {
        let names = |b: &Browser| {
            b.identity_headers()
                .into_iter()
                .map(|(name, _)| name)
                .collect::<Vec<_>>()
        };
        let mut browser = Browser::new("UTC");
        assert!(names(&browser).contains(&"sec-ch-ua".to_owned()));
        browser.user_agent = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15".into();
        assert_eq!(names(&browser), ["accept-language"]);
    }

    #[test]
    fn reads_the_page_context() {
        let html = r#"<html><script id="api-domains" type="application/json">{"imApi":"https://im-api.tiktok.com","imFrontier":"wss://im-ws.tiktok.com/ws/v2"}</script>
<script id="__UNIVERSAL_DATA_FOR_REHYDRATION__" type="application/json">{"__DEFAULT_SCOPE__":{"webapp.app-context":{"language":"en","region":"NL","wid":"7719523425659766305","user":{"uid":"6900000000000000001","uniqueId":"someone","nickName":"Some One","secUid":"MS4w"}}}}</script></html>"#;
        let c = PageContext::parse(html);
        assert_eq!(c.wid.as_deref(), Some("7719523425659766305"));
        assert_eq!(c.region.as_deref(), Some("NL"));
        assert_eq!(c.user_id.as_deref(), Some("6900000000000000001"));
        assert_eq!(c.unique_id.as_deref(), Some("someone"));
        assert_eq!(c.im_api.as_deref(), Some("https://im-api.tiktok.com"));
        assert_eq!(
            c.im_frontier.as_deref(),
            Some("wss://im-ws.tiktok.com/ws/v2")
        );
    }
}
