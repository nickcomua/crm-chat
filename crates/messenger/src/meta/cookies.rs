//! A browser's cookies for Meta's sites, as one account's login.
//!
//! The login window (or, for development, a browser the owner logs into)
//! hands over the cookies Facebook set. They authenticate every request and
//! the gateway socket, so they are the account's session. Shared with
//! Instagram: nothing here is Messenger-specific.

use serde::{Deserialize, Serialize};
use url::Url;

use crate::Error;

/// One cookie, as a browser keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cookie {
    pub name: String,
    pub value: String,
    /// `.facebook.com` for a domain cookie, `www.facebook.com` for a host one.
    pub domain: String,
    #[serde(default = "root_path")]
    pub path: String,
    /// Unix seconds; `None` for a session cookie.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires: Option<i64>,
    #[serde(default)]
    pub secure: bool,
    #[serde(default)]
    pub http_only: bool,
}

fn root_path() -> String {
    "/".to_owned()
}

impl Cookie {
    fn matches(&self, url: &Url, now: i64) -> bool {
        let Some(host) = url.host_str() else {
            return false;
        };
        if self.expires.is_some_and(|at| at <= now) {
            return false;
        }
        if self.secure && url.scheme() != "https" && url.scheme() != "wss" {
            return false;
        }
        let domain = self.domain.trim_start_matches('.');
        let host_ok = if self.domain.starts_with('.') {
            host == domain || host.ends_with(&format!(".{domain}"))
        } else {
            host == domain
        };
        host_ok && url.path().starts_with(&self.path)
    }
}

/// The cookies of one account.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CookieJar {
    cookies: Vec<Cookie>,
}

/// A cookie export as a browser extension or the DevTools protocol writes it:
/// `expirationDate` (extensions) or `expires` (CDP, -1 for a session cookie).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExportedCookie {
    name: String,
    value: String,
    #[serde(default)]
    domain: Option<String>,
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    expiration_date: Option<f64>,
    #[serde(default)]
    expires: Option<f64>,
    #[serde(default)]
    secure: bool,
    #[serde(default)]
    http_only: bool,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum CookieExport {
    List(Vec<ExportedCookie>),
    /// `{"c_user": "…", "xs": "…"}`: names to values, all on `.facebook.com`.
    Map(std::collections::BTreeMap<String, String>),
}

impl CookieJar {
    pub fn new(cookies: Vec<Cookie>) -> Self {
        let mut jar = Self::default();
        for cookie in cookies {
            jar.set(cookie);
        }
        jar
    }

    /// Reads a cookie export. Accepted: a JSON list of cookie objects (the
    /// DevTools protocol's `Storage.getCookies`, or the Cookie-Editor and
    /// EditThisCookie extensions), a JSON object of names to values, a
    /// Netscape `cookies.txt`, or a `Cookie:` header (`a=b; c=d`). Cookies
    /// without a domain are put on `default_domain` (`.facebook.com`).
    pub fn import(text: &str, default_domain: &str) -> Result<Self, Error> {
        let trimmed = text.trim();
        let cookies = if trimmed.starts_with('[') || trimmed.starts_with('{') {
            let export: CookieExport = serde_json::from_str(trimmed)
                .map_err(|e| Error::Session(format!("cookie file is not a cookie export: {e}")))?;
            match export {
                CookieExport::List(list) => list
                    .into_iter()
                    .map(|c| Cookie {
                        name: c.name,
                        value: c.value,
                        domain: c.domain.unwrap_or_else(|| default_domain.to_owned()),
                        path: c.path.unwrap_or_else(root_path),
                        expires: c
                            .expiration_date
                            .or(c.expires)
                            .filter(|at| *at > 0.0)
                            .map(|at| at as i64),
                        secure: c.secure,
                        http_only: c.http_only,
                    })
                    .collect(),
                CookieExport::Map(map) => map
                    .into_iter()
                    .map(|(name, value)| Cookie {
                        name,
                        value,
                        domain: default_domain.to_owned(),
                        path: root_path(),
                        expires: None,
                        secure: true,
                        http_only: false,
                    })
                    .collect(),
            }
        } else if trimmed.lines().any(|line| line.split('\t').count() == 7) {
            netscape(trimmed)
        } else {
            let header = trimmed.strip_prefix("Cookie:").unwrap_or(trimmed);
            header
                .split(';')
                .filter_map(|pair| pair.trim().split_once('='))
                .map(|(name, value)| Cookie {
                    name: name.trim().to_owned(),
                    value: value.trim().to_owned(),
                    domain: default_domain.to_owned(),
                    path: root_path(),
                    expires: None,
                    secure: true,
                    http_only: false,
                })
                .collect()
        };
        Ok(Self::new(cookies))
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.cookies
            .iter()
            .find(|c| c.name == name)
            .map(|c| c.value.as_str())
    }

    pub fn cookies(&self) -> &[Cookie] {
        &self.cookies
    }

    /// Adds or replaces a cookie (same name, domain and path).
    pub fn set(&mut self, cookie: Cookie) {
        self.cookies.retain(|c| {
            !(c.name == cookie.name && c.domain == cookie.domain && c.path == cookie.path)
        });
        self.cookies.push(cookie);
    }

    /// The `Cookie` header for a request to `url`, or `None` when no cookie
    /// applies.
    pub fn header_for(&self, url: &Url) -> Option<String> {
        let now = unix_now();
        let header = self
            .cookies
            .iter()
            .filter(|c| c.matches(url, now))
            .map(|c| format!("{}={}", c.name, c.value))
            .collect::<Vec<_>>()
            .join("; ");
        (!header.is_empty()).then_some(header)
    }

    /// Applies one `Set-Cookie` header received from `url`. Returns whether
    /// the jar changed.
    pub fn apply_set_cookie(&mut self, url: &Url, header: &str) -> bool {
        let Some(cookie) = parse_set_cookie(url, header, unix_now()) else {
            return false;
        };
        let expired = cookie.expires.is_some_and(|at| at <= unix_now());
        let before = self.cookies.clone();
        if expired {
            self.cookies.retain(|c| {
                !(c.name == cookie.name && c.domain == cookie.domain && c.path == cookie.path)
            });
        } else {
            self.set(cookie);
        }
        before != self.cookies
    }
}

fn netscape(text: &str) -> Vec<Cookie> {
    text.lines()
        .filter_map(|line| {
            let (http_only, line) = match line.strip_prefix("#HttpOnly_") {
                Some(rest) => (true, rest),
                None if line.starts_with('#') => return None,
                None => (false, line),
            };
            let fields: Vec<&str> = line.split('\t').collect();
            let [domain, _subdomains, path, secure, expires, name, value] = fields[..] else {
                return None;
            };
            Some(Cookie {
                name: name.to_owned(),
                value: value.to_owned(),
                domain: domain.to_owned(),
                path: path.to_owned(),
                expires: expires.parse::<i64>().ok().filter(|at| *at > 0),
                secure: secure.eq_ignore_ascii_case("TRUE"),
                http_only,
            })
        })
        .collect()
}

pub(crate) fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn parse_set_cookie(url: &Url, header: &str, now: i64) -> Option<Cookie> {
    let mut parts = header.split(';');
    let (name, value) = parts.next()?.split_once('=')?;
    let mut cookie = Cookie {
        name: name.trim().to_owned(),
        value: value.trim().to_owned(),
        domain: url.host_str()?.to_owned(),
        path: root_path(),
        expires: None,
        secure: false,
        http_only: false,
    };
    let mut max_age = None;
    for attribute in parts {
        let (key, val) = attribute
            .split_once('=')
            .map_or((attribute.trim(), ""), |(k, v)| (k.trim(), v.trim()));
        match key.to_ascii_lowercase().as_str() {
            "domain" if !val.is_empty() => {
                cookie.domain = format!(".{}", val.trim_start_matches('.'));
            }
            "path" if !val.is_empty() => cookie.path = val.to_owned(),
            "expires" => cookie.expires = http_date(val),
            "max-age" => max_age = val.parse::<i64>().ok(),
            "secure" => cookie.secure = true,
            "httponly" => cookie.http_only = true,
            _ => {}
        }
    }
    if let Some(age) = max_age {
        cookie.expires = Some(now + age);
    }
    Some(cookie)
}

/// Parses an IMF-fixdate (`Thu, 01 Jan 1970 00:00:01 GMT`), also with
/// dashes between day, month and year as some servers write it.
fn http_date(text: &str) -> Option<i64> {
    let text = text.split_once(", ").map_or(text, |(_, rest)| rest);
    let mut fields = text.split([' ', '-', ':']).filter(|f| !f.is_empty());
    let day: i64 = fields.next()?.parse().ok()?;
    let month = match fields.next()?.to_ascii_lowercase().as_str() {
        "jan" => 1,
        "feb" => 2,
        "mar" => 3,
        "apr" => 4,
        "may" => 5,
        "jun" => 6,
        "jul" => 7,
        "aug" => 8,
        "sep" => 9,
        "oct" => 10,
        "nov" => 11,
        "dec" => 12,
        _ => return None,
    };
    let mut year: i64 = fields.next()?.parse().ok()?;
    if year < 100 {
        year += 2000;
    }
    let hour: i64 = fields.next()?.parse().ok()?;
    let minute: i64 = fields.next()?.parse().ok()?;
    let second: i64 = fields.next()?.parse().ok()?;
    Some(days_from_civil(year, month, day) * 86_400 + hour * 3600 + minute * 60 + second)
}

/// Days since 1970-01-01 of a proleptic Gregorian date.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let yoe = year - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    #[test]
    fn imports_a_devtools_export() {
        let jar = CookieJar::import(
            r#"[{"name":"c_user","value":"1000","domain":".facebook.com","path":"/","expires":1900000000.5,"secure":true,"httpOnly":false},
                {"name":"xs","value":"a%3Ab","domain":".facebook.com","path":"/","expires":-1,"secure":true,"httpOnly":true}]"#,
            ".facebook.com",
        )
        .unwrap();
        assert_eq!(jar.get("c_user"), Some("1000"));
        assert_eq!(jar.cookies()[1].expires, None);
        assert!(jar.cookies()[1].http_only);
    }

    #[test]
    fn imports_a_map_netscape_and_header() {
        let map = CookieJar::import(r#"{"c_user":"1","xs":"2"}"#, ".facebook.com").unwrap();
        assert_eq!(map.get("xs"), Some("2"));
        let txt = CookieJar::import(
            "# Netscape HTTP Cookie File\n.facebook.com\tTRUE\t/\tTRUE\t1900000000\tc_user\t7\n#HttpOnly_.facebook.com\tTRUE\t/\tTRUE\t0\txs\t8\n",
            ".facebook.com",
        )
        .unwrap();
        assert_eq!(txt.get("c_user"), Some("7"));
        assert!(txt.cookies()[1].http_only);
        let header = CookieJar::import("Cookie: c_user=9; xs=10", ".facebook.com").unwrap();
        assert_eq!(header.get("xs"), Some("10"));
    }

    #[test]
    fn sends_matching_cookies_only() {
        let jar = CookieJar::new(vec![
            Cookie {
                name: "c_user".into(),
                value: "1".into(),
                domain: ".facebook.com".into(),
                path: "/".into(),
                expires: None,
                secure: true,
                http_only: false,
            },
            Cookie {
                name: "sessionid".into(),
                value: "2".into(),
                domain: ".instagram.com".into(),
                path: "/".into(),
                expires: None,
                secure: true,
                http_only: true,
            },
        ]);
        assert_eq!(
            jar.header_for(&url("https://www.facebook.com/messages/")),
            Some("c_user=1".into())
        );
        assert_eq!(
            jar.header_for(&url("wss://gateway.facebook.com/ws/lightspeed")),
            Some("c_user=1".into())
        );
        assert_eq!(jar.header_for(&url("http://www.facebook.com/")), None);
        assert_eq!(jar.header_for(&url("https://notfacebook.com/")), None);
    }

    #[test]
    fn applies_set_cookie() {
        let mut jar = CookieJar::default();
        let from = url("https://www.facebook.com/");
        assert!(jar.apply_set_cookie(
            &from,
            "fr=abc; expires=Tue, 15-Mar-2033 10:00:00 GMT; Max-Age=7776000; path=/; domain=.facebook.com; secure; httponly"
        ));
        assert_eq!(jar.get("fr"), Some("abc"));
        assert_eq!(jar.cookies()[0].domain, ".facebook.com");
        assert!(jar.apply_set_cookie(
            &from,
            "fr=deleted; expires=Thu, 01-Jan-1970 00:00:01 GMT; Max-Age=0; path=/; domain=.facebook.com"
        ));
        assert_eq!(jar.get("fr"), None);
    }

    #[test]
    fn parses_http_dates() {
        assert_eq!(http_date("Thu, 01 Jan 1970 00:00:01 GMT"), Some(1));
        assert_eq!(
            http_date("Tue, 15-Mar-2033 10:00:00 GMT"),
            Some(1_994_493_600)
        );
    }
}
