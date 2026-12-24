//! What a login leaves on this device, in `session.json`: the network's
//! cookies and the browser they were given to.

use std::path::Path;

use crm_chat_account_kit::files::{read_json, write_json};
use crm_chat_network::{BrowserIdentity, Error, Result, WindowCookie, WindowLogin};
use serde::{Deserialize, Serialize};
use url::Url;

pub const FILE: &str = "session.json";

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    cookies: Vec<WindowCookie>,
    pub browser: BrowserIdentity,
}

/// Whether a browser sends `cookie` to `url`.
fn goes_to(cookie: &WindowCookie, url: &Url) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    let domain = cookie.domain.trim_start_matches('.');
    let here = host == domain
        || cookie.domain.starts_with('.')
            && host
                .strip_suffix(domain)
                .is_some_and(|rest| rest.ends_with('.'));
    let path = cookie.path.trim_end_matches('/');
    let below = url
        .path()
        .strip_prefix(path)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'));
    here && below
        && (!cookie.secure || url.scheme() == "https")
        && cookie.expires.is_none_or(|at| at > now())
}

impl Session {
    /// `hosts` are the ones the window read its cookies for.
    pub fn new(login: WindowLogin, hosts: &[&str]) -> Self {
        let mut session = Self {
            cookies: Vec::new(),
            browser: login.identity,
        };
        session.add(login.cookies, hosts);
        session
    }

    /// Takes over what a window holds now, read for `hosts`.
    pub fn add(&mut self, cookies: Vec<WindowCookie>, hosts: &[&str]) {
        for mut cookie in cookies {
            // A window may leave out the dot of a domain cookie. One given for
            // a host under its domain can be nothing else.
            if !cookie.domain.starts_with('.') && !hosts.contains(&cookie.domain.as_str()) {
                cookie.domain = format!(".{}", cookie.domain);
            }
            self.set(cookie);
        }
    }

    pub fn load(dir: &Path) -> Result<Self> {
        Self::load_from(dir, FILE)
    }

    /// From a file of another name, for a network with a session of its own
    /// beside the cookies.
    pub fn load_from(dir: &Path, file: &str) -> Result<Self> {
        read_json(dir, file)?
            .ok_or_else(|| Error::new("The saved login cannot be read. Log in again"))
    }

    pub fn save(&self, dir: &Path) -> Result<()> {
        self.save_to(dir, FILE)
    }

    pub fn save_to(&self, dir: &Path, file: &str) -> Result<()> {
        write_json(dir, file, self)
    }

    /// The file's content.
    pub fn bytes(&self) -> Vec<u8> {
        serde_json::to_vec_pretty(self).expect("a session serializes")
    }

    /// The `Cookie` header for `url`; longer paths first, as browsers do.
    pub fn header(&self, url: &Url) -> String {
        let mut cookies: Vec<&WindowCookie> = self
            .cookies
            .iter()
            .filter(|cookie| goes_to(cookie, url))
            .collect();
        cookies.sort_by_key(|cookie| std::cmp::Reverse(cookie.path.len()));
        cookies
            .iter()
            .map(|cookie| format!("{}={}", cookie.name, cookie.value))
            .collect::<Vec<_>>()
            .join("; ")
    }

    /// All of them, for a browser window of the same login.
    pub fn cookies(&self) -> &[WindowCookie] {
        &self.cookies
    }

    pub fn has(&self, url: &Url, name: &str) -> bool {
        self.get(url, name).is_some()
    }

    /// The value of a cookie that goes to `url`: some networks want one
    /// back in a header (against forged requests).
    pub fn get(&self, url: &Url, name: &str) -> Option<&str> {
        self.cookies
            .iter()
            .find(|cookie| cookie.name == name && !cookie.value.is_empty() && goes_to(cookie, url))
            .map(|cookie| cookie.value.as_str())
    }

    fn set(&mut self, cookie: WindowCookie) {
        let same = |kept: &WindowCookie| {
            (&kept.name, &kept.domain, &kept.path) == (&cookie.name, &cookie.domain, &cookie.path)
        };
        if cookie.expires.is_some_and(|at| at <= now()) {
            self.cookies.retain(|kept| !same(kept));
        } else if let Some(kept) = self.cookies.iter_mut().find(|kept| same(kept)) {
            *kept = cookie;
        } else {
            self.cookies.push(cookie);
        }
    }

    /// Takes a `Set-Cookie` header of an answer from `url`.
    pub fn take(&mut self, url: &Url, header: &str) {
        if let Some(cookie) = parse(url, header) {
            self.set(cookie);
        }
    }
}

fn parse(url: &Url, header: &str) -> Option<WindowCookie> {
    let host = url.host_str()?;
    let mut parts = header.split(';').map(str::trim);
    let (name, value) = parts.next()?.split_once('=')?;
    let mut cookie = WindowCookie {
        name: name.trim().to_owned(),
        value: value.trim().to_owned(),
        domain: host.to_owned(),
        path: "/".to_owned(),
        expires: None,
        secure: false,
        http_only: false,
    };
    let mut lasts = None;
    for part in parts {
        let (key, value) = part.split_once('=').unwrap_or((part, ""));
        match key.to_ascii_lowercase().as_str() {
            "domain" => {
                let domain = value.trim_start_matches('.');
                let ours = host == domain
                    || host
                        .strip_suffix(domain)
                        .is_some_and(|rest| rest.ends_with('.'));
                // A site cannot set another's.
                if domain.is_empty() || !ours {
                    return None;
                }
                cookie.domain = format!(".{domain}");
            }
            "path" if value.starts_with('/') => value.clone_into(&mut cookie.path),
            "max-age" => lasts = value.parse::<i64>().ok(),
            "expires" => cookie.expires = date(value),
            "secure" => cookie.secure = true,
            "httponly" => cookie.http_only = true,
            _ => {}
        }
    }
    if let Some(lasts) = lasts {
        cookie.expires = Some(now().saturating_add(lasts));
    }
    Some(cookie)
}

/// `Tue, 21-Dec-2027 03:10:00 GMT`, with `-` or spaces, as Unix seconds.
fn date(text: &str) -> Option<i64> {
    let mut words = text
        .split([' ', '-', ','])
        .filter(|word| !word.is_empty())
        .skip(1);
    let day: i64 = words.next()?.parse().ok()?;
    let month = words.next()?;
    let month = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ]
    .iter()
    .position(|name| *name == month)?;
    let month = i64::try_from(month).ok()? + 1;
    let year: i64 = words.next()?.parse().ok()?;
    let mut clock = words.next()?.split(':').map(str::parse::<i64>);
    let mut next = || clock.next()?.ok();
    let (hour, minute, second) = (next()?, next()?, next()?);
    // Days since 1970, counting years from March.
    let (y, m) = if month <= 2 {
        (year - 1, month + 9)
    } else {
        (year, month - 3)
    };
    let days = y * 365 + y / 4 - y / 100 + y / 400 + (m * 153 + 2) / 5 + day - 1 - 719_468;
    Some(days * 86_400 + hour * 3600 + minute * 60 + second)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cookie(name: &str, domain: &str, path: &str) -> WindowCookie {
        WindowCookie {
            name: name.into(),
            value: format!("{name}-value"),
            domain: domain.into(),
            path: path.into(),
            expires: None,
            secure: true,
            http_only: true,
        }
    }

    fn session(cookies: Vec<WindowCookie>) -> Session {
        Session {
            cookies,
            browser: BrowserIdentity {
                user_agent: String::new(),
                client_hints: Vec::new(),
                accept_language: String::new(),
                time_zone: String::new(),
            },
        }
    }

    fn url(text: &str) -> Url {
        text.parse().unwrap()
    }

    #[test]
    fn cookies_go_only_where_a_browser_sends_them() {
        let session = session(vec![
            cookie("SID", ".google.com", "/"),
            cookie("OSID", "chat.google.com", "/"),
            cookie("COMPASS", "chat.google.com", "/u/0/webchannel"),
        ]);
        let sent = |to: &str| session.header(&url(to));
        assert_eq!(
            sent("https://chat.google.com/u/0/webchannel/events"),
            "COMPASS=COMPASS-value; SID=SID-value; OSID=OSID-value"
        );
        assert_eq!(
            sent("https://chat.google.com/u/0/webchannels"),
            "SID=SID-value; OSID=OSID-value"
        );
        assert_eq!(sent("https://mail.google.com/"), "SID=SID-value");
        for not_there in [
            "http://chat.google.com/",
            "https://lh3.googleusercontent.com/a",
            "https://notgoogle.com/",
            "https://google.com.example.org/",
        ] {
            assert_eq!(sent(not_there), "", "{not_there}");
        }
    }

    #[test]
    fn a_windows_domain_cookies_reach_every_host_of_the_domain() {
        let login = WindowLogin {
            url: String::new(),
            cookies: vec![
                cookie("SID", "google.com", "/"),
                cookie("OSID", "chat.google.com", "/"),
            ],
            identity: session(Vec::new()).browser,
            stored: std::collections::BTreeMap::new(),
            late: false,
        };
        let session = Session::new(login, &["chat.google.com", "accounts.google.com"]);
        assert_eq!(
            session.header(&url("https://chat.google.com/")),
            "SID=SID-value; OSID=OSID-value"
        );
        assert_eq!(
            session.header(&url("https://accounts.google.com/Logout")),
            "SID=SID-value"
        );
    }

    #[test]
    fn answers_renew_and_remove_cookies() {
        let chat = url("https://chat.google.com/u/0/api/x");
        let mut session = session(vec![cookie("SIDCC", ".google.com", "/")]);
        session.take(
            &chat,
            "SIDCC=new; Domain=.google.com; Path=/; Secure; Max-Age=60",
        );
        assert_eq!(session.header(&chat), "SIDCC=new");
        session.take(&chat, "OTHER=x; Domain=example.org");
        assert_eq!(session.header(&chat), "SIDCC=new");
        session.take(
            &chat,
            "SIDCC=EXPIRED; domain=google.com; path=/; expires=Mon, 01-Jan-1990 00:00:00 GMT",
        );
        assert_eq!(session.header(&chat), "");
    }

    #[test]
    fn dates_are_read() {
        assert_eq!(date("Thu, 01 Jan 1970 00:00:00 GMT"), Some(0));
        assert_eq!(date("Tue, 29-Feb-2028 12:34:56 GMT"), Some(1_835_440_496));
        assert_eq!(date("soon"), None);
    }
}
