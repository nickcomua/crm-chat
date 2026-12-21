//! A browser's cookies for Meta's sites, as one account's login.
//!
//! The login window (or, for development, a browser the owner logs into)
//! hands over the cookies the site set. They authenticate every request and
//! the gateway socket, so they are the account's session.
//!
//! Shared with Messenger: same types and methods as
//! `crates/messenger/src/meta/cookies.rs`, so both can move into one
//! `crates/meta`. Accepted exports (`CookieJar::import`):
//!
//! * a JSON list of cookie objects: the DevTools protocol's
//!   `Storage.getCookies`, the Cookie-Editor and EditThisCookie extensions;
//!   also wrapped as `{"cookies": [...]}`;
//! * a JSON object of names to values: `{"sessionid": "…", …}`;
//! * Netscape `cookies.txt`
//!   (`domain<TAB>subdomains<TAB>path<TAB>secure<TAB>expires<TAB>name<TAB>value`,
//!   `#HttpOnly_` before the domain of an HttpOnly cookie);
//! * a `Cookie:` header: `sessionid=…; csrftoken=…`.

use serde::{Deserialize, Serialize};
use crm_chat_chrome_net::wreq;
use url::Url;

use crate::Error;

/// One cookie, as a browser keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cookie {
    pub name: String,
    pub value: String,
    /// `.instagram.com` for a domain cookie, `www.instagram.com` for a host
    /// one.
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
        let path = url.path();
        let path_ok = path == self.path
            || (path.starts_with(&self.path)
                && (self.path.ends_with('/')
                    || path.as_bytes().get(self.path.len()) == Some(&b'/')));
        host_ok && path_ok
    }

    fn same_slot(&self, other: &Cookie) -> bool {
        self.name == other.name && self.domain == other.domain && self.path == other.path
    }
}

/// The cookies of one account.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CookieJar {
    cookies: Vec<Cookie>,
}

/// A cookie export as a browser extension or the DevTools protocol writes
/// it: `expirationDate` (extensions) or `expires` (CDP, -1 for a session
/// cookie).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExportedCookie {
    name: String,
    value: String,
    #[serde(default)]
    domain: Option<String>,
    /// Extensions say `hostOnly: false` for a domain cookie written
    /// without its leading dot.
    #[serde(default)]
    host_only: Option<bool>,
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    expiration_date: Option<f64>,
    #[serde(default)]
    expires: Option<f64>,
    #[serde(default)]
    session: bool,
    #[serde(default)]
    secure: bool,
    #[serde(default)]
    http_only: bool,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum CookieExport {
    List(Vec<ExportedCookie>),
    Wrapped { cookies: Vec<ExportedCookie> },
    Map(std::collections::BTreeMap<String, String>),
}

fn bare(name: String, value: String, default_domain: &str) -> Cookie {
    Cookie {
        name,
        value,
        domain: default_domain.to_owned(),
        path: root_path(),
        expires: None,
        secure: true,
        http_only: false,
    }
}

impl CookieJar {
    /// A jar of these cookies, expired ones dropped.
    pub fn new(cookies: Vec<Cookie>) -> Self {
        let now = unix_now();
        let mut jar = Self::default();
        for cookie in cookies {
            if cookie.expires.is_none_or(|at| at > now) {
                jar.set(cookie);
            }
        }
        jar
    }

    /// Reads a cookie export (formats in the module docs). Cookies without
    /// a domain are put on `default_domain` (`.instagram.com`).
    pub fn import(text: &str, default_domain: &str) -> Result<Self, Error> {
        let trimmed = text.trim_start_matches('\u{feff}').trim();
        if trimmed.is_empty() {
            return Err(Error::Session("the cookie file is empty".into()));
        }
        let cookies: Vec<Cookie> = if trimmed.starts_with('[') || trimmed.starts_with('{') {
            let export: CookieExport = serde_json::from_str(trimmed)
                .map_err(|e| Error::Session(format!("cookie file is not a cookie export: {e}")))?;
            match export {
                CookieExport::List(list) | CookieExport::Wrapped { cookies: list } => list
                    .into_iter()
                    .map(|c| {
                        let mut domain = c.domain.unwrap_or_else(|| default_domain.to_owned());
                        if c.host_only == Some(false) && !domain.starts_with('.') {
                            domain.insert(0, '.');
                        }
                        Cookie {
                            name: c.name,
                            value: c.value,
                            domain,
                            path: c.path.unwrap_or_else(root_path),
                            expires: if c.session {
                                None
                            } else {
                                c.expiration_date
                                    .or(c.expires)
                                    .filter(|at| *at > 0.0)
                                    .map(|at| at as i64)
                            },
                            secure: c.secure,
                            http_only: c.http_only,
                        }
                    })
                    .collect(),
                CookieExport::Map(map) => map
                    .into_iter()
                    .map(|(name, value)| bare(name, value, default_domain))
                    .collect(),
            }
        } else if trimmed.lines().any(|line| line.split('\t').count() == 7) {
            netscape(trimmed)?
        } else {
            let header = trimmed.strip_prefix("Cookie:").unwrap_or(trimmed);
            let pairs: Vec<Cookie> = header
                .split(';')
                .filter_map(|pair| pair.trim().split_once('='))
                .map(|(name, value)| {
                    bare(
                        name.trim().to_owned(),
                        value.trim().to_owned(),
                        default_domain,
                    )
                })
                .collect();
            if pairs.is_empty() {
                return Err(Error::Session(
                    "the cookie file is neither JSON, cookies.txt nor a Cookie header".into(),
                ));
            }
            pairs
        };
        let jar = Self::new(cookies);
        if jar.cookies.is_empty() {
            return Err(Error::Session(
                "every cookie in the file has expired".into(),
            ));
        }
        Ok(jar)
    }

    /// The value of the first cookie with this name (and a value).
    pub fn get(&self, name: &str) -> Option<&str> {
        self.cookies
            .iter()
            .find(|c| c.name == name && !c.value.is_empty())
            .map(|c| c.value.as_str())
    }

    pub fn cookies(&self) -> &[Cookie] {
        &self.cookies
    }

    /// Fails naming every one of `names` the jar lacks.
    pub fn require(&self, names: &[&str]) -> Result<(), Error> {
        let missing: Vec<&str> = names
            .iter()
            .copied()
            .filter(|name| self.get(name).is_none())
            .collect();
        if missing.is_empty() {
            Ok(())
        } else {
            Err(Error::Session(format!(
                "the cookies lack {}: export them from a logged-in browser",
                missing.join(", ")
            )))
        }
    }

    /// Adds or replaces a cookie (same name, domain and path).
    pub fn set(&mut self, cookie: Cookie) {
        self.cookies.retain(|c| !c.same_slot(&cookie));
        self.cookies.push(cookie);
    }

    /// The `Cookie` header for a request to `url`, or `None` when no cookie
    /// applies. Longer paths first, as browsers send them.
    pub fn header_for(&self, url: &Url) -> Option<String> {
        let now = unix_now();
        let mut matching: Vec<&Cookie> = self
            .cookies
            .iter()
            .filter(|c| c.matches(url, now))
            .collect();
        matching.sort_by_key(|c| std::cmp::Reverse(c.path.len()));
        let header = matching
            .iter()
            .map(|c| format!("{}={}", c.name, c.value))
            .collect::<Vec<_>>()
            .join("; ");
        (!header.is_empty()).then_some(header)
    }

    /// Applies one `Set-Cookie` header received from `url`. Returns whether
    /// the jar changed. A server may only set cookies for its own host or a
    /// parent domain.
    pub fn apply_set_cookie(&mut self, url: &Url, header: &str) -> bool {
        let Ok(parsed) = cookie::Cookie::parse(header.to_owned()) else {
            return false;
        };
        let Some(host) = url.host_str() else {
            return false;
        };
        let domain = match parsed.domain() {
            Some(domain) => {
                let bare = domain.trim_start_matches('.').to_ascii_lowercase();
                if host != bare && !host.ends_with(&format!(".{bare}")) {
                    return false;
                }
                format!(".{bare}")
            }
            None => host.to_owned(),
        };
        let now = unix_now();
        let expires = match (parsed.max_age(), parsed.expires_datetime()) {
            (Some(age), _) => Some(now + age.whole_seconds()),
            (None, Some(at)) => Some(at.unix_timestamp()),
            (None, None) => None,
        };
        let cookie = Cookie {
            name: parsed.name().to_owned(),
            value: parsed.value().to_owned(),
            domain,
            path: parsed.path().unwrap_or("/").to_owned(),
            expires,
            secure: parsed.secure().unwrap_or(false),
            http_only: parsed.http_only().unwrap_or(false),
        };
        let before = self.cookies.clone();
        if cookie.value.is_empty() || expires.is_some_and(|at| at <= now) {
            self.cookies.retain(|c| !c.same_slot(&cookie));
        } else {
            self.set(cookie);
        }
        before != self.cookies
    }

    /// Applies every `Set-Cookie` of a response from `url`.
    pub fn apply_response(&mut self, url: &Url, headers: &wreq::header::HeaderMap) -> bool {
        let mut changed = false;
        for value in headers.get_all(wreq::header::SET_COOKIE) {
            if let Ok(text) = value.to_str() {
                changed |= self.apply_set_cookie(url, text);
            }
        }
        changed
    }

    /// The jar as Netscape `cookies.txt`, for curl and other tools.
    pub fn to_netscape(&self) -> String {
        let mut out = String::from("# Netscape HTTP Cookie File\n");
        for c in &self.cookies {
            out.push_str(&format!(
                "{}{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                if c.http_only { "#HttpOnly_" } else { "" },
                c.domain,
                if c.domain.starts_with('.') {
                    "TRUE"
                } else {
                    "FALSE"
                },
                c.path,
                if c.secure { "TRUE" } else { "FALSE" },
                c.expires.unwrap_or(0),
                c.name,
                c.value
            ));
        }
        out
    }
}

fn netscape(text: &str) -> Result<Vec<Cookie>, Error> {
    let mut cookies = Vec::new();
    for line in text.lines() {
        let (http_only, line) = match line.strip_prefix("#HttpOnly_") {
            Some(rest) => (true, rest),
            None if line.starts_with('#') || line.trim().is_empty() => continue,
            None => (false, line),
        };
        let fields: Vec<&str> = line.split('\t').collect();
        let [domain, subdomains, path, secure, expires, name, value] = fields[..] else {
            return Err(Error::Session(format!(
                "a cookies.txt line has {} fields, not 7",
                fields.len()
            )));
        };
        let mut domain = domain.to_ascii_lowercase();
        if subdomains.eq_ignore_ascii_case("TRUE") && !domain.starts_with('.') {
            domain.insert(0, '.');
        }
        cookies.push(Cookie {
            name: name.to_owned(),
            value: value.to_owned(),
            domain,
            path: path.to_owned(),
            expires: expires.parse::<i64>().ok().filter(|at| *at > 0),
            secure: secure.eq_ignore_ascii_case("TRUE"),
            http_only,
        });
    }
    Ok(cookies)
}

pub(crate) fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FAR: i64 = 4_102_444_800; // 2100-01-01

    fn url(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    #[test]
    fn imports_netscape_cookies_txt() {
        let text = format!(
            "# Netscape HTTP Cookie File\n\
             .instagram.com\tTRUE\t/\tTRUE\t{FAR}\tcsrftoken\tabc\n\
             #HttpOnly_.instagram.com\tTRUE\t/\tTRUE\t{FAR}\tsessionid\t1%3Axyz\n\
             instagram.com\tTRUE\t/\tTRUE\t{FAR}\tds_user_id\t42\n\
             .instagram.com\tTRUE\t/\tTRUE\t1\told\tgone\n"
        );
        let jar = CookieJar::import(&text, ".instagram.com").unwrap();
        assert_eq!(jar.get("sessionid"), Some("1%3Axyz"));
        assert!(
            jar.cookies()
                .iter()
                .find(|c| c.name == "sessionid")
                .unwrap()
                .http_only
        );
        assert_eq!(jar.get("old"), None, "expired cookies are dropped");
        jar.require(&["sessionid", "csrftoken", "ds_user_id"])
            .unwrap();
        let header = jar
            .header_for(&url("https://www.instagram.com/api/graphql"))
            .unwrap();
        assert!(header.contains("sessionid=1%3Axyz"));
        assert!(
            header.contains("ds_user_id=42"),
            "subdomains TRUE makes a domain cookie"
        );
    }

    #[test]
    fn imports_devtools_and_extension_json() {
        let cdp = r#"{"cookies":[
            {"name":"sessionid","value":"s","domain":".instagram.com","path":"/","expires":4102444800.5,"httpOnly":true,"secure":true,"session":false},
            {"name":"csrftoken","value":"c","domain":".instagram.com","path":"/","expires":-1,"httpOnly":false,"secure":true,"session":true}
        ]}"#;
        let jar = CookieJar::import(cdp, ".instagram.com").unwrap();
        assert_eq!(jar.get("sessionid"), Some("s"));
        assert_eq!(jar.cookies()[1].expires, None);

        let extension = r#"[{"name":"ds_user_id","value":"42","domain":"instagram.com","hostOnly":false,"path":"/","expirationDate":4102444800,"secure":true,"httpOnly":false}]"#;
        let jar = CookieJar::import(extension, ".instagram.com").unwrap();
        assert_eq!(jar.cookies()[0].domain, ".instagram.com");
        assert!(jar.header_for(&url("https://i.instagram.com/")).is_some());
    }

    #[test]
    fn imports_a_map_and_a_header() {
        let jar =
            CookieJar::import(r#"{"sessionid":"s","csrftoken":"c"}"#, ".instagram.com").unwrap();
        assert_eq!(
            jar.header_for(&url("https://i.instagram.com/")).unwrap(),
            "csrftoken=c; sessionid=s"
        );
        let err = jar
            .require(&["sessionid", "ds_user_id", "mid"])
            .unwrap_err();
        assert!(err.to_string().contains("ds_user_id, mid"));
        let header =
            CookieJar::import("Cookie: sessionid=1; ds_user_id=2", ".instagram.com").unwrap();
        assert_eq!(header.get("ds_user_id"), Some("2"));
        assert!(CookieJar::import("  ", ".instagram.com").is_err());
        assert!(CookieJar::import("hello world", ".instagram.com").is_err());
    }

    #[test]
    fn scopes_by_host_path_and_scheme() {
        let jar = CookieJar::new(vec![Cookie {
            name: "host".into(),
            value: "1".into(),
            domain: "www.instagram.com".into(),
            path: "/direct".into(),
            expires: None,
            secure: true,
            http_only: false,
        }]);
        assert_eq!(jar.header_for(&url("https://i.instagram.com/direct")), None);
        assert_eq!(jar.header_for(&url("https://www.instagram.com/")), None);
        assert_eq!(
            jar.header_for(&url("https://www.instagram.com/directory")),
            None
        );
        assert_eq!(
            jar.header_for(&url("http://www.instagram.com/direct/x")),
            None
        );
        assert_eq!(
            jar.header_for(&url("wss://www.instagram.com/direct/inbox"))
                .as_deref(),
            Some("host=1")
        );
    }

    #[test]
    fn applies_set_cookie_updates_and_deletes() {
        let mut jar =
            CookieJar::import(r#"{"rur":"old","sessionid":"s"}"#, ".instagram.com").unwrap();
        let from = url("https://www.instagram.com/api/graphql");
        assert!(jar.apply_set_cookie(
            &from,
            "rur=\"CLN\\05442\\0541797\"; Domain=.instagram.com; expires=Thu, 01-Jan-2099 00:00:00 GMT; Path=/; Secure; HttpOnly; SameSite=Lax"
        ));
        assert_eq!(jar.get("rur"), Some("\"CLN\\05442\\0541797\""));
        assert!(jar.apply_set_cookie(
            &from,
            "sessionid=\"\"; Domain=.instagram.com; expires=Thu, 01-Jan-1970 00:00:00 GMT; Max-Age=0; Path=/; Secure; HttpOnly"
        ));
        assert_eq!(jar.get("sessionid"), None);
        assert!(!jar.apply_set_cookie(&from, "evil=1; Domain=.facebook.com; Path=/"));
        assert!(jar.apply_set_cookie(&from, "wd=1280x720; Path=/"));
        assert_eq!(
            jar.cookies()
                .iter()
                .find(|c| c.name == "wd")
                .unwrap()
                .domain,
            "www.instagram.com"
        );
    }

    #[test]
    fn round_trips_netscape() {
        let jar = CookieJar::import(
            r#"[{"name":"a","value":"1","domain":".instagram.com","path":"/","expires":4102444800,"httpOnly":true,"secure":true},
                {"name":"b","value":"2","domain":"www.instagram.com","path":"/","expires":4102444800,"httpOnly":false,"secure":true}]"#,
            ".instagram.com",
        )
        .unwrap();
        let again = CookieJar::import(&jar.to_netscape(), ".instagram.com").unwrap();
        assert_eq!(jar, again);
    }
}
