//! What Discord's web client says about itself: `X-Super-Properties`, the
//! headers of its API requests, and the `client_build_number` of the build
//! discord.com serves (`docs/plans/client-identity.md`, "Discord").
//!
//! Read from the web client's own bundle (build 698700): the properties are
//! built in the `fast-connect` and `web` chunks from the browser's
//! User-Agent, `navigator.languages` and a `client_launch_id` made once per
//! launch, then extended with `client_heartbeat_session_id` (a UUID kept for
//! 30 minutes after its last use) and `client_app_state`. Every API request
//! carries them base64-encoded, with `X-Fingerprint` and
//! `X-Installation-ID` once Discord has handed those out.

use std::sync::OnceLock;

use crm_chat_chrome_net::wreq;

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use crm_chat_network::browser::{self, ChromeBrand, Platform, CHROME_MAJOR};
use http::header::{HeaderMap, HeaderName, HeaderValue, USER_AGENT};
use rand::RngCore;
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

/// The User-Agent of a client with no browser of its own: the stable
/// Chrome on Linux ([`CHROME_MAJOR`]).
pub fn web_user_agent() -> String {
    browser::chrome_user_agent(CHROME_MAJOR, Platform::Linux)
}

/// Fallback build number used only when live discovery cannot reach `discord.com`.
pub const FALLBACK_CLIENT_BUILD_NUMBER: u64 = 698_700;

/// How long a `client_heartbeat_session_id` lives after its last use, as
/// the web client keeps it (module 604594: `30 * MINUTE`).
pub const HEARTBEAT_SESSION_TTL_MS: u64 = 30 * 60 * 1000;

/// The browser an account's client is, kept with its session so every
/// request and every restart presents the same one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebIdentity {
    pub user_agent: String,
    /// `sec-ch-ua`, `sec-ch-ua-mobile`, `sec-ch-ua-platform`, as the browser
    /// sends them; empty for a browser without client hints.
    #[serde(default)]
    pub client_hints: Vec<(String, String)>,
    /// The browser of a window login: kept exactly. Otherwise it is the
    /// stable Chrome we present, which updates as Chrome does
    /// ([`WebIdentity::follow_chrome`]).
    #[serde(default)]
    pub captured: bool,
}

impl Default for WebIdentity {
    fn default() -> Self {
        Self::chrome(CHROME_MAJOR)
    }
}

impl WebIdentity {
    /// Google Chrome `major` on Linux, User-Agent and hints agreeing.
    pub fn chrome(major: u32) -> Self {
        let user_agent = browser::chrome_user_agent(major, Platform::Linux);
        Self {
            client_hints: browser::client_hints(&user_agent, ChromeBrand::GoogleChrome),
            user_agent,
            captured: false,
        }
    }

    /// The browser a login window was, as it said.
    pub fn captured(user_agent: String, client_hints: Vec<(String, String)>) -> Self {
        Self {
            user_agent,
            client_hints,
            captured: true,
        }
    }

    /// Chrome updates itself every few weeks; a presented Chrome older than
    /// the one this build presents moves up to it, never down. A captured
    /// browser stays as it was. Answers whether it changed.
    pub fn follow_chrome(&mut self) -> bool {
        if self.captured {
            return false;
        }
        let behind = browser::chrome_major(&self.user_agent).is_none_or(|m| m < CHROME_MAJOR);
        let disagrees = !browser::hints_agree(&self.user_agent, &self.client_hints);
        if behind || disagrees {
            *self = Self::default();
            true
        } else {
            false
        }
    }

    /// `os`, as the web client reads it from the User-Agent.
    pub fn os(&self) -> &'static str {
        let ua = &self.user_agent;
        if ua.contains("Windows") {
            if ua.contains("Phone") {
                "Windows Mobile"
            } else {
                "Windows"
            }
        } else if ua.contains("iPhone") || ua.contains("iPad") || ua.contains("iPod") {
            "iOS"
        } else if ua.contains("Android") {
            "Android"
        } else if ua.contains("Mac") {
            "Mac OS X"
        } else if ua.contains("Linux") {
            "Linux"
        } else {
            ""
        }
    }

    /// `browser`, as the web client names it (the subset a desktop or
    /// Android shell can be).
    pub fn browser(&self) -> &'static str {
        let ua = &self.user_agent;
        let brands = self.hint("sec-ch-ua").unwrap_or("");
        if brands.contains("\"Microsoft Edge\"") {
            "Edge"
        } else if brands.contains("\"Opera\"") {
            "Opera"
        } else if ua.contains("Android") {
            if ua.contains("Firefox") {
                "Android Firefox"
            } else if ua.contains("Chrome") {
                "Android Chrome"
            } else {
                "Android Mobile"
            }
        } else if ua.contains("Chrome") {
            "Chrome"
        } else if ua.contains("Firefox") {
            "Firefox"
        } else if ua.contains("Safari") || ua.contains("AppleWebKit") {
            // WebKit's vendor is Apple's: WebKitGTK reads as Safari too.
            "Safari"
        } else {
            ""
        }
    }

    /// `browser_version`: the version ua-parser-js reads for that browser.
    pub fn browser_version(&self) -> String {
        let after = |key: &str| {
            self.user_agent
                .split(key)
                .nth(1)
                .map(|rest| {
                    rest.chars()
                        .take_while(|c| c.is_ascii_digit() || *c == '.')
                        .collect::<String>()
                })
                .filter(|v| !v.is_empty())
        };
        match self.browser() {
            "Firefox" | "Android Firefox" => after("Firefox/"),
            "Safari" => after("Version/"),
            _ => after("Chrome/"),
        }
        .unwrap_or_default()
    }

    /// `os_version`: empty for Linux, as ua-parser-js reads Chrome's.
    pub fn os_version(&self) -> String {
        let ua = &self.user_agent;
        if let Some(rest) = ua.split("Windows NT ").nth(1) {
            return match rest.split([';', ')']).next().unwrap_or("") {
                "10.0" => "10".to_owned(),
                "6.3" => "8.1".to_owned(),
                "6.1" => "7".to_owned(),
                other => other.to_owned(),
            };
        }
        if let Some(rest) = ua.split("Mac OS X ").nth(1) {
            return rest
                .split([';', ')'])
                .next()
                .unwrap_or("")
                .replace('_', ".");
        }
        if let Some(rest) = ua.split("Android ").nth(1) {
            return rest.split([';', ')']).next().unwrap_or("").to_owned();
        }
        String::new()
    }

    fn hint(&self, name: &str) -> Option<&str> {
        self.client_hints
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// A random UUID v4, as `crypto.randomUUID` makes them.
pub fn new_uuid() -> String {
    let mut bytes = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut bytes);
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

/// The `client_launch_id` of this launch of the app: one UUID per process,
/// as the web client makes one when its bundle loads.
pub fn client_launch_id() -> &'static str {
    static LAUNCH: OnceLock<String> = OnceLock::new();
    LAUNCH.get_or_init(new_uuid)
}

/// The analytics heartbeat session the web client keeps in its storage
/// (`client_heartbeat_session_id`): a new UUID once 30 minutes pass without
/// it being used.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeartbeatSession {
    pub uuid: String,
    pub created_at_ms: u64,
    pub last_used_ms: u64,
}

impl HeartbeatSession {
    /// The session to use at `now_ms`: `current` still alive, else a new one.
    pub fn at(current: Option<&HeartbeatSession>, now_ms: u64) -> HeartbeatSession {
        match current {
            Some(alive) if alive.last_used_ms + HEARTBEAT_SESSION_TTL_MS > now_ms => {
                HeartbeatSession {
                    last_used_ms: now_ms.max(alive.last_used_ms),
                    ..alive.clone()
                }
            }
            _ => HeartbeatSession {
                uuid: new_uuid(),
                created_at_ms: now_ms,
                last_used_ms: now_ms,
            },
        }
    }
}

/// Typed payload serialized as base64 JSON in `X-Super-Properties` and
/// inside Gateway `IDENTIFY.properties`. The fields are in the order the
/// web client builds them, which is the order its JSON has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientProperties {
    pub os: String,
    pub browser: String,
    pub device: String,
    #[serde(default)]
    pub device_model_name: String,
    pub system_locale: String,
    pub has_client_mods: bool,
    pub browser_user_agent: String,
    pub browser_version: String,
    pub os_version: String,
    pub referrer: String,
    pub referring_domain: String,
    pub referrer_current: String,
    pub referring_domain_current: String,
    pub release_channel: String,
    pub client_build_number: u64,
    pub client_event_source: Option<String>,
    #[serde(default)]
    pub client_launch_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_heartbeat_session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_app_state: Option<String>,
}

/// `client_app_state` we report: the app runs in the background most of the
/// time, like the desktop client in the tray, and the gateway's QoS
/// heartbeat says the same (`active: false`).
pub const CLIENT_APP_STATE: &str = "unfocused";

impl ClientProperties {
    /// The properties of `identity` at this build and locale.
    pub fn new(
        identity: &WebIdentity,
        client_build_number: u64,
        locale: &str,
        heartbeat_session_id: Option<&str>,
    ) -> Self {
        Self {
            os: identity.os().to_owned(),
            browser: identity.browser().to_owned(),
            device: String::new(),
            device_model_name: String::new(),
            system_locale: locale.to_owned(),
            has_client_mods: false,
            browser_user_agent: identity.user_agent.clone(),
            browser_version: identity.browser_version(),
            os_version: identity.os_version(),
            referrer: String::new(),
            referring_domain: String::new(),
            referrer_current: String::new(),
            referring_domain_current: String::new(),
            release_channel: "stable".to_owned(),
            client_build_number,
            client_event_source: None,
            client_launch_id: client_launch_id().to_owned(),
            client_heartbeat_session_id: heartbeat_session_id.map(str::to_owned),
            client_app_state: heartbeat_session_id.map(|_| CLIENT_APP_STATE.to_owned()),
        }
    }

    /// Before any login: the presented Chrome, no heartbeat session yet.
    pub fn web(client_build_number: u64, locale: &str) -> Self {
        Self::new(&WebIdentity::default(), client_build_number, locale, None)
    }

    /// Encodes the properties struct as base64 JSON for the `X-Super-Properties` header.
    pub fn encode_header_value(&self) -> Result<String> {
        let json = serde_json::to_vec(self)
            .map_err(|err| Error::Protocol(format!("serialize X-Super-Properties: {err}")))?;
        Ok(STANDARD.encode(json))
    }
}

/// What an API request says beyond the properties.
#[derive(Debug, Clone, Default)]
pub struct RequestContext<'a> {
    pub locale: &'a str,
    pub timezone: &'a str,
    /// `X-Fingerprint`, once `/experiments` handed one out.
    pub fingerprint: Option<&'a str>,
    /// `X-Installation-ID`, once `/experiments` handed one out.
    pub installation_id: Option<&'a str>,
}

/// The headers of an API request from the web client on discord.com: the
/// browser's own (User-Agent, client hints, `sec-fetch-*`) and the client's.
pub fn web_headers(
    props: &ClientProperties,
    identity: &WebIdentity,
    context: &RequestContext<'_>,
) -> Result<HeaderMap> {
    let mut headers = HeaderMap::new();
    let super_props = props.encode_header_value()?;
    let mut put = |name: &str, value: &str| {
        if let (Ok(name), Ok(value)) = (
            HeaderName::from_bytes(name.to_ascii_lowercase().as_bytes()),
            HeaderValue::from_str(value),
        ) {
            headers.insert(name, value);
        }
    };

    put("user-agent", &identity.user_agent);
    for (name, value) in &identity.client_hints {
        put(name, value);
    }
    put("accept", "*/*");
    put("accept-language", &accept_language(context.locale));
    put("origin", "https://discord.com");
    put("referer", "https://discord.com/channels/@me");
    put("sec-fetch-dest", "empty");
    put("sec-fetch-mode", "cors");
    put("sec-fetch-site", "same-origin");
    put("priority", "u=1, i");
    put("x-super-properties", &super_props);
    put("x-discord-locale", context.locale);
    put("x-discord-timezone", context.timezone);
    put("x-debug-options", "bugReporterEnabled");
    if let Some(fp) = context.fingerprint.filter(|f| !f.is_empty()) {
        put("x-fingerprint", fp);
    }
    if let Some(id) = context.installation_id.filter(|i| !i.is_empty()) {
        put("x-installation-id", id);
    }
    if headers.get(USER_AGENT).is_none() {
        return Err(Error::Protocol("invalid User-Agent".to_owned()));
    }
    Ok(headers)
}

/// `navigator.languages` as Chrome sends them for one locale.
pub fn accept_language(locale: &str) -> String {
    match locale.split_once('-') {
        Some((language, _)) => format!("{locale},{language};q=0.9"),
        None => locale.to_owned(),
    }
}

/// The headers of a top-level page load in that browser.
pub fn document_headers(identity: &WebIdentity, locale: &str) -> HeaderMap {
    browser_headers(
        identity,
        locale,
        &[
            ("accept", "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,image/apng,*/*;q=0.8"),
            ("sec-fetch-dest", "document"),
            ("sec-fetch-mode", "navigate"),
            ("sec-fetch-site", "none"),
            ("sec-fetch-user", "?1"),
            ("upgrade-insecure-requests", "1"),
        ],
    )
}

/// The headers of a script the page loads.
pub fn script_headers(identity: &WebIdentity, locale: &str) -> HeaderMap {
    browser_headers(
        identity,
        locale,
        &[
            ("accept", "*/*"),
            ("referer", "https://discord.com/login"),
            ("sec-fetch-dest", "script"),
            ("sec-fetch-mode", "no-cors"),
            ("sec-fetch-site", "same-origin"),
        ],
    )
}

/// A fetch from discord.com's page to another site (the CDN, the upload
/// bucket): the browser's own headers, no credentials.
pub fn cross_site_headers(identity: &WebIdentity, locale: &str) -> HeaderMap {
    browser_headers(
        identity,
        locale,
        &[
            ("accept", "*/*"),
            ("origin", "https://discord.com"),
            ("referer", "https://discord.com/"),
            ("sec-fetch-dest", "empty"),
            ("sec-fetch-mode", "cors"),
            ("sec-fetch-site", "cross-site"),
        ],
    )
}

fn browser_headers(identity: &WebIdentity, locale: &str, extra: &[(&str, &str)]) -> HeaderMap {
    let mut headers = HeaderMap::new();
    let all = [
        ("user-agent", identity.user_agent.as_str()),
        ("accept-language", &accept_language(locale)),
    ];
    let hints = identity
        .client_hints
        .iter()
        .map(|(n, v)| (n.as_str(), v.as_str()));
    for (name, value) in all.into_iter().chain(hints).chain(extra.iter().copied()) {
        if let (Ok(name), Ok(value)) = (
            HeaderName::from_bytes(name.to_ascii_lowercase().as_bytes()),
            HeaderValue::from_str(value),
        ) {
            headers.insert(name, value);
        }
    }
    headers
}

/// Fetches the current `client_build_number` from Discord's public web app page and JS chunks.
///
/// This hits only public unauthenticated web pages (`https://discord.com/login` and its
/// linked `/assets/*.js` scripts), matching `discord.py-self`'s build-number discovery.
pub async fn fetch_client_build_number(
    http: &wreq::Client,
    identity: &WebIdentity,
    locale: &str,
) -> Result<u64> {
    let resp = http
        .get("https://discord.com/login")
        .headers(document_headers(identity, locale))
        .send()
        .await?;

    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        return Err(Error::TlsOrCloudflareRejected {
            status: status.as_u16(),
            detail: format!(
                "GET https://discord.com/login returned HTTP {}: {}",
                status.as_u16(),
                truncate_for_log(&body, 300)
            ),
        });
    }

    let html = resp.text().await?;
    if let Some(build) = extract_build_number(&html) {
        return Ok(build);
    }

    // Collect script asset paths referenced in the HTML. Discord typically puts the
    // buildNumber inside one of the last bundled chunks, so inspect from the end first.
    let script_re = Regex::new(r#"src="(/assets/[^"]+\.js)""#).expect("valid regex");
    let mut scripts: Vec<String> = script_re
        .captures_iter(&html)
        .filter_map(|cap| cap.get(1).map(|m| m.as_str().to_owned()))
        .collect();
    scripts.reverse();

    // Limit probes to at most 8 scripts to stay polite and fast.
    for path in scripts.into_iter().take(8) {
        let url = format!("https://discord.com{path}");
        let asset_resp = http
            .get(&url)
            .headers(script_headers(identity, locale))
            .send()
            .await;
        if let Ok(r) = asset_resp {
            if r.status().is_success() {
                if let Ok(js) = r.text().await {
                    if let Some(build) = extract_build_number(&js) {
                        return Ok(build);
                    }
                }
            }
        }
    }

    Err(Error::Protocol(
        "could not locate client_build_number in discord.com/login assets".to_owned(),
    ))
}

/// Extracts a numeric Discord web `buildNumber` / `build_number` from HTML or JS source.
pub fn extract_build_number(source: &str) -> Option<u64> {
    let patterns = [
        r#"["']?buildNumber["']?\s*[:=]\s*["']?(\d{5,8})["']?"#,
        r#"build_number["']?\s*[:=]\s*["']?(\d{5,8})["']?"#,
        r#"BUILD_NUMBER["']?\s*[:=]\s*["']?(\d{5,8})["']?"#,
        r#""build_number"\s*:\s*"(\d{5,8})""#,
    ];
    for pat in patterns {
        let re = Regex::new(pat).expect("valid regex");
        if let Some(cap) = re.captures(source) {
            if let Some(num) = cap.get(1).and_then(|m| m.as_str().parse::<u64>().ok()) {
                if num >= 100_000 {
                    return Some(num);
                }
            }
        }
    }
    None
}

fn truncate_for_log(text: &str, max_chars: usize) -> String {
    let compact = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if compact.chars().count() <= max_chars {
        compact
    } else {
        let mut s: String = compact.chars().take(max_chars).collect();
        s.push_str("...");
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_super_properties_roundtrip() {
        let props = ClientProperties::web(365_432, "en-US");
        let encoded = props.encode_header_value().expect("encode");
        let decoded_bytes = STANDARD.decode(encoded).expect("decode b64");
        let decoded: ClientProperties = serde_json::from_slice(&decoded_bytes).expect("parse json");
        assert_eq!(decoded, props);
    }

    #[test]
    fn extracts_build_number_from_bundle_snippets() {
        assert_eq!(
            extract_build_number(r#"var x={buildNumber:"368123",versionHash:"abc"};"#),
            Some(368_123)
        );
        assert_eq!(
            extract_build_number(r#"window.__ENV__ = {"build_number": 412345};"#),
            Some(412_345)
        );
        assert_eq!(extract_build_number("no build number here"), None);
    }
}

#[cfg(test)]
mod identity_tests {
    use super::*;

    /// The keys of the web client's properties, in its order (build 698700,
    /// `fast-connect` chunk: device properties, browser, referrers, then
    /// release channel, build, event source, launch id; `web` chunk adds the
    /// heartbeat session and app state).
    #[test]
    fn properties_have_the_web_clients_fields_in_its_order() {
        let props = ClientProperties::new(&WebIdentity::default(), 698_700, "en-US", Some("hb"));
        let json = serde_json::to_string(&props).expect("json");
        let keys: Vec<&str> = json
            .split('"')
            .collect::<Vec<_>>()
            .windows(3)
            .filter(|w| w[2].starts_with(':'))
            .map(|w| w[1])
            .collect();
        assert_eq!(
            keys,
            [
                "os",
                "browser",
                "device",
                "device_model_name",
                "system_locale",
                "has_client_mods",
                "browser_user_agent",
                "browser_version",
                "os_version",
                "referrer",
                "referring_domain",
                "referrer_current",
                "referring_domain_current",
                "release_channel",
                "client_build_number",
                "client_event_source",
                "client_launch_id",
                "client_heartbeat_session_id",
                "client_app_state",
            ]
        );
        assert_eq!(props.browser, "Chrome");
        assert_eq!(props.os, "Linux");
        assert_eq!(props.os_version, "");
        assert_eq!(props.browser_version, format!("{CHROME_MAJOR}.0.0.0"));
        assert_eq!(props.client_launch_id, client_launch_id());
    }

    #[test]
    fn user_agent_and_hints_name_the_same_chrome() {
        let identity = WebIdentity::default();
        let headers = web_headers(
            &ClientProperties::new(&identity, 1, "en-US", None),
            &identity,
            &RequestContext {
                locale: "en-US",
                timezone: "Europe/Kyiv",
                fingerprint: Some("fp"),
                installation_id: None,
            },
        )
        .expect("headers");
        let ua = headers["user-agent"].to_str().unwrap();
        let brands = headers["sec-ch-ua"].to_str().unwrap();
        assert!(ua.contains(&format!("Chrome/{CHROME_MAJOR}.0.0.0")));
        assert_eq!(browser::hinted_major(brands), Some(CHROME_MAJOR));
        assert!(brands.contains("\"Google Chrome\""));
        assert_eq!(headers["accept-language"], "en-US,en;q=0.9");
        assert_eq!(headers["sec-fetch-site"], "same-origin");
        assert_eq!(headers["x-fingerprint"], "fp");
        assert!(headers.get("x-installation-id").is_none());
        let decoded = STANDARD
            .decode(headers["x-super-properties"].to_str().unwrap())
            .unwrap();
        let props: ClientProperties = serde_json::from_slice(&decoded).unwrap();
        assert_eq!(props.browser_user_agent, ua);
    }

    #[test]
    fn an_old_presented_chrome_updates_and_a_captured_browser_stays() {
        let mut old = WebIdentity::chrome(131);
        assert!(old.follow_chrome());
        assert_eq!(old, WebIdentity::default());
        assert!(!old.follow_chrome());
        let webkit = "Mozilla/5.0 (X11; Ubuntu; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15";
        let mut captured = WebIdentity::captured(webkit.into(), Vec::new());
        assert!(!captured.follow_chrome());
        assert_eq!(captured.browser(), "Safari");
        assert_eq!(captured.browser_version(), "18.0");
        assert_eq!(captured.os(), "Linux");
        // A presented identity whose hints were lost is made whole again.
        let mut bare = WebIdentity::default();
        bare.client_hints.clear();
        assert!(bare.follow_chrome());
        assert_eq!(bare, WebIdentity::default());
    }

    #[test]
    fn windows_and_android_read_as_the_web_client_reads_them() {
        let windows = WebIdentity::captured(
            browser::chrome_user_agent(150, Platform::Windows),
            Vec::new(),
        );
        assert_eq!(
            (windows.os(), windows.os_version()),
            ("Windows", "10".into())
        );
        let android = WebIdentity::captured(
            "Mozilla/5.0 (Linux; Android 14; Pixel 8 Build/AP2A; wv) AppleWebKit/537.36 (KHTML, like Gecko) Version/4.0 Chrome/158.0.7000.10 Mobile Safari/537.36".into(),
            Vec::new(),
        );
        assert_eq!(android.os(), "Android");
        assert_eq!(android.browser(), "Android Chrome");
        assert_eq!(android.browser_version(), "158.0.7000.10");
        assert_eq!(android.os_version(), "14");
    }

    #[test]
    fn a_heartbeat_session_lives_thirty_minutes_after_its_last_use() {
        let first = HeartbeatSession::at(None, 1_000);
        let later = HeartbeatSession::at(Some(&first), 1_000 + HEARTBEAT_SESSION_TTL_MS - 1);
        assert_eq!(later.uuid, first.uuid);
        let still = HeartbeatSession::at(Some(&later), later.last_used_ms + 60_000);
        assert_eq!(still.uuid, first.uuid);
        let expired =
            HeartbeatSession::at(Some(&still), still.last_used_ms + HEARTBEAT_SESSION_TTL_MS);
        assert_ne!(expired.uuid, first.uuid);
        assert_eq!(expired.uuid.len(), 36);
        assert_eq!(&expired.uuid[14..15], "4");
    }
}
