//! The HTTP client: rustls with the ring provider and the Mozilla roots
//! (no OpenSSL, no platform verifier, so it builds the same for Android),
//! browser-like headers, and the few request shapes the extractors use.

use std::sync::Arc;
use std::time::Duration;

use reqwest::header::{HeaderMap, HeaderName, HeaderValue, LOCATION, SET_COOKIE};
use reqwest::redirect::Policy;
use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::error::{Error, Result};

/// A current desktop Chrome on Windows, the most common browser the sites
/// see. Pages are fetched as this browser.
pub(crate) const BROWSER_UA: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/157.0.0.0 Safari/537.36";

/// Headers a browser sends when it opens a page from the address bar.
pub(crate) const NAVIGATE: &[(&str, &str)] = &[
    ("Accept", "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,*/*;q=0.8"),
    ("Accept-Language", "en-US,en;q=0.9"),
    ("Sec-Fetch-Dest", "document"),
    ("Sec-Fetch-Mode", "navigate"),
    ("Sec-Fetch-Site", "none"),
    ("Sec-Fetch-User", "?1"),
    ("Upgrade-Insecure-Requests", "1"),
];

/// A fetched page.
pub(crate) struct Page {
    /// The URL after redirects.
    pub url: String,
    pub status: u16,
    pub body: String,
    /// `name=value` of every `Set-Cookie` the final response carried.
    pub cookies: Vec<(String, String)>,
}

impl Page {
    /// The cookies as one `Cookie` request header value.
    pub fn cookie_header(&self) -> String {
        self.cookies
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect::<Vec<_>>()
            .join("; ")
    }
}

/// The shared HTTP client.
#[derive(Clone)]
pub(crate) struct Http {
    client: reqwest::Client,
    /// Same, but does not follow redirects (to read short links' targets).
    manual: reqwest::Client,
}

fn tls_config() -> rustls::ClientConfig {
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("the ring provider supports TLS 1.2 and 1.3")
        .with_root_certificates(roots)
        .with_no_client_auth();
    config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    config
}

fn builder(policy: Policy) -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .tls_backend_preconfigured(tls_config())
        .redirect(policy)
        .connect_timeout(Duration::from_secs(20))
        .read_timeout(Duration::from_secs(60))
}

fn header_map(headers: &[(&str, &str)]) -> Result<HeaderMap> {
    let mut map = HeaderMap::new();
    for (name, value) in headers {
        let name = HeaderName::from_bytes(name.as_bytes())
            .map_err(|e| Error::Request(format!("bad header name {name}: {e}")))?;
        let value = HeaderValue::from_str(value)
            .map_err(|e| Error::Request(format!("bad header value for {name}: {e}")))?;
        map.append(name, value);
    }
    Ok(map)
}

fn set_cookies(headers: &HeaderMap) -> Vec<(String, String)> {
    headers
        .get_all(SET_COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .filter_map(|cookie| {
            let pair = cookie.split(';').next()?.trim();
            let (name, value) = pair.split_once('=')?;
            (!value.is_empty()).then(|| (name.to_owned(), value.to_owned()))
        })
        .collect()
}

impl Http {
    pub fn new() -> Result<Self> {
        Ok(Http {
            client: builder(Policy::limited(10)).build()?,
            manual: builder(Policy::none()).build()?,
        })
    }

    /// GETs a page as text. Any status is returned; the caller decides.
    pub async fn get_page(&self, url: &str, headers: &[(&str, &str)]) -> Result<Page> {
        let response = self
            .client
            .get(url)
            .headers(header_map(headers)?)
            .send()
            .await?;
        let status = response.status().as_u16();
        let final_url = response.url().to_string();
        let cookies = set_cookies(response.headers());
        let body = response.text().await?;
        Ok(Page {
            url: final_url,
            status,
            body,
            cookies,
        })
    }

    /// GETs JSON, failing on a non-2xx status.
    pub async fn get_json<R: DeserializeOwned>(
        &self,
        url: &str,
        headers: &[(&str, &str)],
    ) -> Result<(String, R)> {
        let response = self
            .client
            .get(url)
            .headers(header_map(headers)?)
            .send()
            .await?;
        let status = response.status();
        let final_url = response.url().to_string();
        if !status.is_success() {
            return Err(Error::Status {
                url: final_url,
                status: status.as_u16(),
            });
        }
        let bytes = response.bytes().await?;
        Ok((final_url, serde_json::from_slice(&bytes)?))
    }

    /// POSTs a JSON body and reads a JSON answer, failing on a non-2xx status.
    pub async fn post_json<B: Serialize, R: DeserializeOwned>(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        body: &B,
    ) -> Result<R> {
        let response = self
            .client
            .post(url)
            .headers(header_map(headers)?)
            .header("Content-Type", "application/json")
            .body(serde_json::to_vec(body)?)
            .send()
            .await?;
        let status = response.status();
        if !status.is_success() {
            return Err(Error::Status {
                url: url.to_owned(),
                status: status.as_u16(),
            });
        }
        let bytes = response.bytes().await?;
        Ok(serde_json::from_slice(&bytes)?)
    }

    /// Where a short link redirects to, or `None` when it answers itself.
    pub async fn redirect_target(&self, url: &str, headers: &[(&str, &str)]) -> Result<Option<String>> {
        let response = self
            .manual
            .get(url)
            .headers(header_map(headers)?)
            .send()
            .await?;
        if !response.status().is_redirection() {
            return Ok(None);
        }
        let Some(location) = response.headers().get(LOCATION).and_then(|v| v.to_str().ok()) else {
            return Ok(None);
        };
        let base = url::Url::parse(url).map_err(|e| Error::Unsupported(format!("{url}: {e}")))?;
        Ok(Some(
            base.join(location)
                .map(|u| u.to_string())
                .unwrap_or_else(|_| location.to_owned()),
        ))
    }

    /// Starts a GET for a media file (the downloader reads the body).
    pub async fn get_media(
        &self,
        url: &str,
        headers: &[(String, String)],
        range: Option<(u64, u64)>,
    ) -> Result<reqwest::Response> {
        let mut request = self.client.get(url);
        for (name, value) in headers {
            request = request.header(name.as_str(), value.as_str());
        }
        if !headers.iter().any(|(name, _)| name.eq_ignore_ascii_case("user-agent")) {
            request = request.header("User-Agent", BROWSER_UA);
        }
        if let Some((start, end)) = range {
            request = request.header("Range", format!("bytes={start}-{end}"));
        }
        let response = request.send().await?;
        let status = response.status();
        if !status.is_success() {
            return Err(Error::Status {
                url: url.to_owned(),
                status: status.as_u16(),
            });
        }
        Ok(response)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_set_cookie_pairs() {
        let mut headers = HeaderMap::new();
        headers.append(
            SET_COOKIE,
            HeaderValue::from_static("tt_chain_token=abc==; path=/; domain=.tiktok.com; secure; httponly"),
        );
        headers.append(SET_COOKIE, HeaderValue::from_static("ttwid=1%7Cx; Path=/"));
        headers.append(SET_COOKIE, HeaderValue::from_static("gone=; Max-Age=0"));
        assert_eq!(
            set_cookies(&headers),
            vec![
                ("tt_chain_token".to_owned(), "abc==".to_owned()),
                ("ttwid".to_owned(), "1%7Cx".to_owned()),
            ]
        );
    }

    #[test]
    fn builds_the_client() {
        Http::new().expect("client builds without a platform verifier");
    }
}
