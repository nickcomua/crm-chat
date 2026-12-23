//! A session the person pasted: the cookies (or the token) of a login they
//! made in their own browser, copied there by themselves. It becomes a
//! [`WindowLogin`], so a network checks and keeps it as it does what its
//! login window holds.
//!
//! Read are a cookie extension's JSON export (`[{name, value, domain}]`),
//! a plain `{name: value}`, a `Cookie` header, and "copy as cURL". Only the
//! cookies a network names are taken, and only those a browser would send
//! to its host; nothing else of the paste is kept.
//!
//! The paste acts as the person: no error here repeats any of it but the
//! names of cookies this app itself asks for.

use std::collections::BTreeMap;

use serde_json::Value;
use url::Url;

use crate::browser::{self, ChromeBrand, Platform};
use crate::{BrowserIdentity, Error, Keys, Result, WindowCookie, WindowLogin};

/// What a network takes from a paste.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wanted {
    /// The network's name, for the person.
    pub name: &'static str,
    /// A page of the logged-in network: its host is who the cookies are for.
    pub page: String,
    /// The domain a cookie without one belongs to (`instagram.com`).
    pub site: String,
    /// Without these there is no session.
    pub needed: &'static [&'static str],
    /// Taken too when they are there: how the network knows the browser.
    pub also: &'static [&'static str],
    /// Those of them that belong to the page's host alone.
    pub host_only: &'static [&'static str],
}

/// A session the network did not take.
pub fn refused(name: &str) -> Error {
    Error::new(format!(
        "{name} did not accept this session. It may have ended: log in to {name} in your browser and copy it again."
    ))
}

impl Wanted {
    /// The pasted session, as a login window that has just logged in. `keys`
    /// is the paste, then this device's time zone.
    pub fn login(&self, keys: &Keys) -> Result<WindowLogin> {
        let text = keys.0.first().map(|text| clean(text)).unwrap_or_default();
        if text.is_empty() {
            return Err(Error::new(format!(
                "Paste your {} session first.",
                self.name
            )));
        }
        let page = Url::parse(&self.page).map_err(|error| Error::new(error.to_string()))?;
        let host = page.host_str().unwrap_or_default().to_owned();
        let mut identity = None;
        let all = if let Some(request) = Request::read(text) {
            if request.host.as_deref().is_some_and(|at| !self.covers(at)) {
                return Err(self.elsewhere());
            }
            identity = request.identity();
            pairs(&request.cookies().ok_or_else(|| {
                Error::new(format!(
                    "This request carries no cookies. Copy one that {} answered while you were logged in.",
                    self.name
                ))
            })?)
        } else if text.starts_with(['[', '{']) {
            export(text).ok_or_else(|| self.unreadable())?
        } else {
            pairs(header(text))
        };
        if all.is_empty() {
            return Err(self.unreadable());
        }
        let any = all.len();
        let ours: Vec<Found> = all
            .into_iter()
            .filter(|cookie| cookie.goes_to(&host))
            .collect();
        if ours.is_empty() && any > 0 {
            return Err(self.elsewhere());
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |at| i64::try_from(at.as_secs()).unwrap_or(0));
        let secure = page.scheme() == "https";
        let cookies: Vec<WindowCookie> = ours
            .into_iter()
            .filter(|cookie| {
                let name = cookie.name.as_str();
                (self.needed.contains(&name) || self.also.contains(&name))
                    && !cookie.value.is_empty()
                    && cookie.expires.is_none_or(|at| at > now)
            })
            .map(|cookie| self.window_cookie(cookie, &host, secure))
            .collect();
        let missing: Vec<&str> = self
            .needed
            .iter()
            .copied()
            .filter(|name| !cookies.iter().any(|cookie| cookie.name == *name))
            .collect();
        if !missing.is_empty() {
            return Err(Error::new(format!(
                "Missing or expired: {}. Copy all cookies of {} while you are logged in there.",
                missing.join(", "),
                self.site
            )));
        }
        let mut identity = identity.unwrap_or_else(own_browser);
        identity.time_zone = keys.0.get(1).cloned().unwrap_or_default();
        Ok(WindowLogin {
            url: self.page.clone(),
            cookies,
            identity,
            stored: BTreeMap::new(),
            // What only the network's page stores is not in a paste.
            late: true,
        })
    }

    fn covers(&self, host: &str) -> bool {
        under(host, &self.site)
    }

    fn window_cookie(&self, cookie: Found, host: &str, secure: bool) -> WindowCookie {
        let alone = cookie.host_only
            || self.host_only.contains(&cookie.name.as_str())
            || cookie.name.starts_with("__Host-");
        let domain = match (alone, cookie.domain) {
            (true, _) => host.to_owned(),
            (false, Some(domain)) => format!(".{}", domain.trim_start_matches('.')),
            (false, None) => format!(".{}", self.site),
        };
        WindowCookie {
            name: cookie.name,
            value: cookie.value,
            domain,
            path: cookie.path.unwrap_or_else(|| "/".to_owned()),
            expires: cookie.expires,
            secure,
            http_only: cookie.http_only,
        }
    }

    fn elsewhere(&self) -> Error {
        Error::new(format!(
            "This is another site's. Copy the cookies of {}.",
            self.site
        ))
    }

    fn unreadable(&self) -> Error {
        Error::new(format!(
            "No {} session was found in this. Paste the cookies as JSON, a Cookie header, or a request copied as cURL.",
            self.name
        ))
    }
}

/// A pasted token, and the browser it came from where the paste says: the
/// token itself (with or without quotes), or a request copied as cURL,
/// which has it in its `Authorization` header. `None`: no token there.
pub fn token(keys: &Keys, site: &str) -> Option<(String, Option<BrowserIdentity>)> {
    let text = clean(keys.0.first()?);
    let (text, identity) = match Request::read(text) {
        Some(request) => {
            if !request
                .host
                .as_deref()
                .is_some_and(|host| under(host, site))
            {
                return None;
            }
            (
                request.header("authorization")?.to_owned(),
                request.identity(),
            )
        }
        None => (text.to_owned(), None),
    };
    let text = match text.split_once(':') {
        Some((name, value)) if name.eq_ignore_ascii_case("authorization") => value.to_owned(),
        _ => text,
    };
    let token = text.trim().trim_matches(['"', '\'']).trim();
    let whole = !token.is_empty()
        && token
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
    whole.then(|| (token.to_owned(), identity))
}

/// The browser this app is where a login came without one (a QR code, a
/// paste that does not say): the same as everywhere, not a guess at the
/// person's.
fn own_browser() -> BrowserIdentity {
    let user_agent = browser::chrome_user_agent(browser::CHROME_MAJOR, Platform::Linux);
    BrowserIdentity {
        client_hints: browser::client_hints(&user_agent, ChromeBrand::Chromium),
        user_agent,
        accept_language: "en-US,en;q=0.9".to_owned(),
        time_zone: String::new(),
    }
}

fn clean(text: &str) -> &str {
    text.trim_start_matches('\u{feff}').trim()
}

/// Whether `host` is `site` or below it.
fn under(host: &str, site: &str) -> bool {
    host.strip_suffix(site)
        .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
}

/// A cookie of the paste.
struct Found {
    name: String,
    value: String,
    domain: Option<String>,
    host_only: bool,
    path: Option<String>,
    expires: Option<i64>,
    http_only: bool,
}

impl Found {
    fn bare(name: &str, value: String) -> Self {
        Self {
            name: name.to_owned(),
            value,
            domain: None,
            host_only: false,
            path: None,
            expires: None,
            http_only: false,
        }
    }

    /// Whether a browser sends it to `host`; one without a domain was
    /// copied from there.
    fn goes_to(&self, host: &str) -> bool {
        self.domain.as_deref().is_none_or(|domain| {
            let domain = domain.trim_start_matches('.');
            host == domain || !self.host_only && under(host, domain)
        })
    }
}

/// `a=1; b=2`, less the header's name.
fn header(text: &str) -> &str {
    match text.split_once(':') {
        Some((name, rest)) if name.trim().eq_ignore_ascii_case("cookie") => rest,
        _ => text,
    }
}

fn pairs(text: &str) -> Vec<Found> {
    text.split(';')
        .filter_map(|pair| pair.trim().split_once('='))
        .map(|(name, value)| Found::bare(name.trim(), value.trim().to_owned()))
        .collect()
}

/// An extension's list (bare, or under `cookies`), or `{name: value}`.
fn export(text: &str) -> Option<Vec<Found>> {
    let list = match serde_json::from_str(text).ok()? {
        Value::Array(list) => list,
        Value::Object(mut map) => match map.get_mut("cookies").map(Value::take) {
            Some(Value::Array(list)) => list,
            _ => {
                return Some(
                    map.into_iter()
                        .filter_map(|(name, value)| Some(Found::bare(&name, plain(&value)?)))
                        .collect(),
                )
            }
        },
        _ => return None,
    };
    Some(list.iter().filter_map(listed).collect())
}

fn plain(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

fn listed(cookie: &Value) -> Option<Found> {
    let text = |key: &str| cookie[key].as_str().filter(|text| !text.is_empty());
    let flag = |key: &str| cookie[key].as_bool().unwrap_or(false);
    #[expect(clippy::cast_possible_truncation, reason = "seconds since 1970")]
    let expires = ["expirationDate", "expires"]
        .iter()
        .find_map(|key| cookie[*key].as_f64())
        .filter(|at| *at > 0.0 && !flag("session"))
        .map(|at| at as i64);
    Some(Found {
        name: text("name")?.to_owned(),
        value: plain(&cookie["value"])?,
        domain: text("domain").map(str::to_ascii_lowercase),
        host_only: flag("hostOnly"),
        path: text("path").map(str::to_owned),
        expires,
        http_only: flag("httpOnly"),
    })
}

/// A request copied as cURL.
struct Request {
    host: Option<String>,
    headers: Vec<(String, String)>,
}

impl Request {
    /// `None` when `text` is not a cURL command.
    fn read(text: &str) -> Option<Self> {
        let mut words = words(text).into_iter();
        let command = words.next()?;
        if !matches!(command.as_str(), "curl" | "curl.exe") {
            return None;
        }
        let mut request = Self {
            host: None,
            headers: Vec::new(),
        };
        while let Some(word) = words.next() {
            match word.as_str() {
                "-H" | "--header" => {
                    let line = words.next()?;
                    if let Some((name, value)) = line.split_once(':') {
                        request.set(name.trim(), value.trim());
                    }
                }
                "-b" | "--cookie" => request.set("cookie", &words.next()?),
                "-A" | "--user-agent" => request.set("user-agent", &words.next()?),
                "-X" | "--request" | "-d" | "--data" | "--data-raw" | "--data-binary"
                | "--data-urlencode" | "-F" | "--form" | "-o" | "--output" | "-e" | "--referer"
                | "-x" | "--proxy" => {
                    words.next();
                }
                word => {
                    if let Ok(url) = Url::parse(word) {
                        if request.host.is_none() {
                            request.host = url.host_str().map(str::to_owned);
                        }
                    }
                }
            }
        }
        Some(request)
    }

    fn set(&mut self, name: &str, value: &str) {
        self.headers
            .push((name.to_ascii_lowercase(), value.to_owned()));
    }

    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(found, value)| found == name && !value.is_empty())
            .map(|(_, value)| value.as_str())
    }

    /// A browser may send its cookies in several headers.
    fn cookies(&self) -> Option<String> {
        let all: Vec<&str> = self
            .headers
            .iter()
            .filter(|(name, _)| name == "cookie")
            .map(|(_, value)| value.as_str())
            .collect();
        (!all.is_empty()).then(|| all.join("; "))
    }

    /// The browser that made the request, as it said.
    fn identity(&self) -> Option<BrowserIdentity> {
        let user_agent = self.header("user-agent")?.to_owned();
        Some(BrowserIdentity {
            client_hints: ["sec-ch-ua", "sec-ch-ua-mobile", "sec-ch-ua-platform"]
                .iter()
                .filter_map(|name| Some(((*name).to_owned(), self.header(name)?.to_owned())))
                .collect(),
            user_agent,
            accept_language: self
                .header("accept-language")
                .unwrap_or("en-US,en;q=0.9")
                .to_owned(),
            time_zone: String::new(),
        })
    }
}

/// The words of a command as a shell reads them: `'…'`, `"…"`, `$'…'` and
/// `\`; and Windows' `^`, which its copies put before every quote.
fn words(text: &str) -> Vec<String> {
    let text = if text.contains("^\"") {
        let mut plain = String::with_capacity(text.len());
        let mut chars = text.chars();
        while let Some(c) = chars.next() {
            match c {
                '^' => match chars.next() {
                    Some('\r') => {
                        chars.next();
                    }
                    Some('\n') | None => {}
                    Some(c) => plain.push(c),
                },
                c => plain.push(c),
            }
        }
        plain
    } else {
        text.to_owned()
    };
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\'' => {
                let word = word.get_or_insert_default();
                word.extend(chars.by_ref().take_while(|c| *c != '\''));
            }
            '$' if chars.peek() == Some(&'\'') => {
                chars.next();
                quoted(&mut chars, '\'', true, word.get_or_insert_default());
            }
            '"' => quoted(&mut chars, '"', false, word.get_or_insert_default()),
            '\\' => match chars.next() {
                // The command goes on in the next line, whose start a one-line
                // field leaves out: copies quote every real space.
                Some(c) if c.is_whitespace() => words.extend(word.take()),
                None => {}
                Some(c) => word.get_or_insert_default().push(c),
            },
            c if c.is_whitespace() => words.extend(word.take()),
            c => word.get_or_insert_default().push(c),
        }
    }
    words.extend(word);
    words
}

/// Up to the closing `end`, with its escapes; `ansi`: also `\n`, `\u0021`.
fn quoted(chars: &mut impl Iterator<Item = char>, end: char, ansi: bool, word: &mut String) {
    while let Some(c) = chars.next() {
        if c == end {
            return;
        }
        if c != '\\' {
            word.push(c);
            continue;
        }
        let Some(c) = chars.next() else { return };
        let digits = match c {
            'u' if ansi => 4,
            'x' if ansi => 2,
            _ => 0,
        };
        if digits > 0 {
            let code: String = chars.by_ref().take(digits).collect();
            word.extend(u32::from_str_radix(&code, 16).ok().and_then(char::from_u32));
        } else {
            match c {
                'n' if ansi => word.push('\n'),
                'r' if ansi => word.push('\r'),
                't' if ansi => word.push('\t'),
                c if ansi || matches!(c, '"' | '\\' | '$' | '`') => word.push(c),
                c => word.extend(['\\', c]),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wanted() -> Wanted {
        Wanted {
            name: "Example",
            page: "https://chat.example.com/".into(),
            site: "example.com".into(),
            needed: &["sid", "token"],
            also: &["device", "OSID"],
            host_only: &["OSID"],
        }
    }

    fn read(text: &str) -> Result<WindowLogin> {
        wanted().login(&Keys(vec![text.into(), "Europe/Kyiv".into()]))
    }

    fn got(login: &WindowLogin) -> Vec<(&str, &str, &str)> {
        login
            .cookies
            .iter()
            .map(|c| (c.name.as_str(), c.value.as_str(), c.domain.as_str()))
            .collect()
    }

    fn error(text: &str) -> String {
        read(text).expect_err("not a session").to_string()
    }

    #[test]
    fn an_extensions_export_gives_the_wanted_cookies_only() {
        let login = read(
            r#"[
            {"name":"sid","value":"s","domain":".example.com","hostOnly":false,"path":"/","httpOnly":true,"expirationDate":4102444800.5},
            {"name":"token","value":"t","domain":"chat.example.com","hostOnly":true,"session":true,"expirationDate":1},
            {"name":"token","value":"other","domain":"mail.example.com","hostOnly":true},
            {"name":"ads","value":"x","domain":".example.com"},
            {"name":"sid","value":"stolen","domain":".example.org"},
            {"name":"sid","value":"stolen","domain":".notexample.com"},
            {"name":"device","value":"old","domain":".example.com","expirationDate":1}
        ]"#,
        )
        .expect("a session");
        assert_eq!(
            got(&login),
            [
                ("sid", "s", ".example.com"),
                ("token", "t", "chat.example.com")
            ]
        );
        assert_eq!(login.cookies[0].expires, Some(4_102_444_800));
        assert!(login.cookies[0].http_only && login.cookies[0].secure);
        assert_eq!(login.cookies[1].expires, None);
        assert_eq!(login.url, "https://chat.example.com/");
        assert_eq!(login.identity.time_zone, "Europe/Kyiv");
        assert!(login.late);
    }

    #[test]
    fn a_map_a_list_under_a_name_and_a_header_are_read() {
        let want = [
            ("sid", "a=b", ".example.com"),
            ("token", "\"t\"", ".example.com"),
        ];
        for text in [
            r#"{"sid":"a=b","token":"\"t\"","more":{"x":1}}"#,
            r#"{"cookies":[{"name":"sid","value":"a=b","domain":"example.com"},{"name":"token","value":"\"t\""}]}"#,
            "Cookie: x=1; sid=a=b; token=\"t\"",
            "cookie:sid=a=b; token=\"t\"; ",
            "\u{feff} sid=a=b;token=\"t\"\n",
        ] {
            assert_eq!(got(&read(text).expect(text)), want, "{text}");
        }
        let login = read("sid=1; token=2; OSID=3").expect("a session");
        assert_eq!(got(&login)[2], ("OSID", "3", "chat.example.com"));
    }

    #[test]
    fn a_copied_request_brings_its_browser() {
        let unix = "curl 'https://chat.example.com/api?a=1' \\\n  -H 'accept-language: uk-UA,uk;q=0.9' \\\n  -b $'sid=it\\'s\\u0021; token=t' \\\n  -H 'sec-ch-ua: \"Chromium\";v=\"150\"' \\\n  -H 'sec-ch-ua-platform: \"Windows\"' \\\n  -H 'user-agent: Real/1.0' \\\n  --data-raw 'https://elsewhere.org/'";
        let login = read(unix).expect("a session");
        assert_eq!(got(&login)[0].1, "it's!");
        assert_eq!(login.identity.user_agent, "Real/1.0");
        assert_eq!(login.identity.accept_language, "uk-UA,uk;q=0.9");
        assert_eq!(
            login.identity.client_hints,
            [
                ("sec-ch-ua".to_owned(), "\"Chromium\";v=\"150\"".to_owned()),
                ("sec-ch-ua-platform".to_owned(), "\"Windows\"".to_owned())
            ]
        );
        // A one-line field drops the ends of lines.
        for spaces in [" ", "  "] {
            let line = unix.replace("\n  ", spaces);
            assert_eq!(
                got(&read(&line).expect("a session")),
                got(&read(unix).expect("a session"))
            );
            assert_eq!(
                read(&line).expect("a session").identity.user_agent,
                "Real/1.0"
            );
        }
        let windows = "curl ^\"https://chat.example.com/^\" ^\r\n  -H ^\"cookie: sid=s^%^20; token=^\\^\"t^\\^\"^\" ^\r\n  -H ^\"User-Agent: Real/2.0^\"";
        let login = read(windows).expect("a session");
        assert_eq!(got(&login)[0].1, "s%20");
        assert_eq!(got(&login)[1].1, "\"t\"");
        assert_eq!(login.identity.user_agent, "Real/2.0");
    }

    #[test]
    fn without_a_browser_it_is_this_apps_own() {
        let login = read("sid=1; token=2").expect("a session");
        assert_eq!(login.identity.user_agent, own_browser().user_agent);
        assert!(browser::hints_agree(
            &login.identity.user_agent,
            &login.identity.client_hints
        ));
    }

    #[test]
    fn what_is_missing_is_said_and_no_value_repeated() {
        assert_eq!(
            error("sid=secret; other=secret"),
            "Missing or expired: token. Copy all cookies of example.com while you are logged in there."
        );
        assert!(
            error(r#"[{"name":"sid","value":"secret","domain":"example.org"}]"#)
                .starts_with("This is another site's.")
        );
        assert!(
            error("curl 'https://example.org/' -b 'sid=secret; token=secret'")
                .starts_with("This is another site's.")
        );
        assert!(error("curl 'https://chat.example.com/'").contains("no cookies"));
        assert!(error("  ").contains("first"));
        for text in ["secret", "[secret", "{\"secret\":", "[]", "curl"] {
            let error = error(text);
            assert!(!error.contains("secret"), "{error}");
        }
    }

    #[test]
    fn a_token_is_read_bare_quoted_or_from_a_request() {
        let read = |text: &str| token(&Keys(vec![text.into()]), "example.com");
        for text in [
            "abc.d-e.f_g",
            " \"abc.d-e.f_g\"\n",
            "Authorization: abc.d-e.f_g",
        ] {
            assert_eq!(read(text), Some(("abc.d-e.f_g".to_owned(), None)), "{text}");
        }
        let (token, identity) = read(
            "curl 'https://example.com/api/me' -H 'authorization: abc.d.e' -H 'user-agent: Real/1.0'",
        )
        .expect("a token");
        assert_eq!(token, "abc.d.e");
        assert_eq!(identity.expect("a browser").user_agent, "Real/1.0");
        assert_eq!(
            read("curl 'https://example.org/' -H 'authorization: abc.d.e'"),
            None
        );
        assert_eq!(read("sid=1; token=2"), None);
        assert_eq!(read(""), None);
    }
}
