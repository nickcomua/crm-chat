//! Official Discord web client properties (`X-Super-Properties`), HTTP headers,
//! and dynamic `client_build_number` discovery.

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use http::header::{HeaderMap, HeaderName, HeaderValue, ACCEPT_LANGUAGE, ORIGIN, REFERER, USER_AGENT};
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

/// Chrome version emulated in `User-Agent` and `X-Super-Properties`.
pub const BROWSER_VERSION: &str = "131.0.0.0";
/// User-Agent matching Chrome on Linux x86_64.
pub const WEB_USER_AGENT: &str =
    "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
/// Fallback build number used only when live discovery cannot reach `discord.com`.
pub const FALLBACK_CLIENT_BUILD_NUMBER: u64 = 694_462;

/// Typed payload serialized as base64 JSON in `X-Super-Properties` and inside Gateway `IDENTIFY.properties`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientProperties {
    pub os: String,
    pub browser: String,
    pub device: String,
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
}

impl ClientProperties {
    /// Constructs web-client properties for the given `client_build_number` and locale.
    pub fn web(client_build_number: u64, locale: &str) -> Self {
        Self {
            os: "Linux".to_owned(),
            browser: "Chrome".to_owned(),
            device: String::new(),
            system_locale: locale.to_owned(),
            has_client_mods: false,
            browser_user_agent: WEB_USER_AGENT.to_owned(),
            browser_version: BROWSER_VERSION.to_owned(),
            os_version: String::new(),
            referrer: String::new(),
            referring_domain: String::new(),
            referrer_current: String::new(),
            referring_domain_current: String::new(),
            release_channel: "stable".to_owned(),
            client_build_number,
            client_event_source: None,
        }
    }

    /// Encodes the properties struct as base64 JSON for the `X-Super-Properties` header.
    pub fn encode_header_value(&self) -> Result<String> {
        let json = serde_json::to_vec(self)
            .map_err(|err| Error::Protocol(format!("serialize X-Super-Properties: {err}")))?;
        Ok(STANDARD.encode(json))
    }
}

/// Builds the baseline HTTP headers sent by Discord's official web client.
pub fn web_headers(
    props: &ClientProperties,
    locale: &str,
    timezone: &str,
    fingerprint: Option<&str>,
) -> Result<HeaderMap> {
    let mut headers = HeaderMap::new();
    let super_props = props.encode_header_value()?;

    headers.insert(USER_AGENT, HeaderValue::from_static(WEB_USER_AGENT));
    headers.insert(
        ACCEPT_LANGUAGE,
        HeaderValue::from_str(&format!("{locale},en;q=0.9"))
            .unwrap_or_else(|_| HeaderValue::from_static("en-US,en;q=0.9")),
    );
    headers.insert(ORIGIN, HeaderValue::from_static("https://discord.com"));
    headers.insert(
        REFERER,
        HeaderValue::from_static("https://discord.com/channels/@me"),
    );
    headers.insert(
        HeaderName::from_static("x-super-properties"),
        HeaderValue::from_str(&super_props)
            .map_err(|err| Error::Protocol(format!("invalid X-Super-Properties header: {err}")))?,
    );
    headers.insert(
        HeaderName::from_static("x-discord-locale"),
        HeaderValue::from_str(locale)
            .unwrap_or_else(|_| HeaderValue::from_static("en-US")),
    );
    headers.insert(
        HeaderName::from_static("x-discord-timezone"),
        HeaderValue::from_str(timezone)
            .unwrap_or_else(|_| HeaderValue::from_static("UTC")),
    );
    headers.insert(
        HeaderName::from_static("x-debug-options"),
        HeaderValue::from_static("bugReporterEnabled"),
    );
    headers.insert(
        HeaderName::from_static("sec-ch-ua"),
        HeaderValue::from_static(
            "\"Chromium\";v=\"131\", \"Not_A Brand\";v=\"24\", \"Google Chrome\";v=\"131\"",
        ),
    );
    headers.insert(
        HeaderName::from_static("sec-ch-ua-mobile"),
        HeaderValue::from_static("?0"),
    );
    headers.insert(
        HeaderName::from_static("sec-ch-ua-platform"),
        HeaderValue::from_static("\"Linux\""),
    );
    if let Some(fp) = fingerprint {
        if let Ok(val) = HeaderValue::from_str(fp) {
            headers.insert(HeaderName::from_static("x-fingerprint"), val);
        }
    }

    Ok(headers)
}

/// Fetches the current `client_build_number` from Discord's public web app page and JS chunks.
///
/// This hits only public unauthenticated web pages (`https://discord.com/login` and its
/// linked `/assets/*.js` scripts), matching `discord.py-self`'s build-number discovery.
pub async fn fetch_client_build_number(http: &reqwest::Client) -> Result<u64> {
    let resp = http
        .get("https://discord.com/login")
        .header(USER_AGENT, WEB_USER_AGENT)
        .header(ACCEPT_LANGUAGE, "en-US,en;q=0.9")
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
            .header(USER_AGENT, WEB_USER_AGENT)
            .header(REFERER, "https://discord.com/login")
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
