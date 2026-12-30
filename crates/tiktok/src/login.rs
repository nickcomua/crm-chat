//! QR login, as tiktok.com/login/qrcode does it: the page shows a QR code
//! for a link, the person scans it with the TikTok app and confirms, and the
//! polling request that sees the confirmation receives the session cookies.
//!
//! On a device or network TikTok does not yet trust, it answers the
//! confirmation with an identity check ([`LoginStep::Verify`]) instead of
//! finishing. TikTok's own page then hands the check to a separate SDK
//! (`AccountIDVSDK`, loaded on demand) that renders its own UI and calls its
//! own endpoints — not a signed request this client can reproduce. So when
//! TikTok asks for the check, this client stops and the person imports the
//! cookies of a browser where they signed in normally ([`import_cookies`]);
//! that touches no login endpoint and cannot trip TikTok's attempt limit.

use crate::error::{Error, Result};
use crate::session::{Domains, Me, Session};
use crate::web::{self, Browser, Jar, PageContext, Request, Web};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const PAGE: &str = "www.tiktok.com/login/qrcode";
const PAGE_URL: &str = "https://www.tiktok.com/login/qrcode";
/// The passport hosts the page polls at once (one per data-centre group).
const POLL_HOSTS: [&str; 3] = [
    "login-us.www.tiktok.com",
    "login-eu.www.tiktok.com",
    "web-sg.tiktok.com",
];

/// Where a QR login stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoginStep {
    /// Show this QR code: `link` is what it encodes, `png` an image of it,
    /// `text` the same code drawn with block characters for a terminal.
    Qr {
        link: String,
        png: Vec<u8>,
        text: String,
    },
    /// Nothing new: the code is still waiting to be scanned.
    Waiting,
    /// Scanned; the person still has to confirm in the app.
    Scanned,
    /// TikTok wants an identity check (a code to a masked email or phone,
    /// `to`) that its own page runs in a separate SDK. The QR login cannot
    /// go further; sign in with a browser and use [`import_cookies`]. The
    /// login is left here, not retried, so TikTok's attempt limit is not hit.
    Verify { to: String },
    /// Logged in; the session is saved in the account directory.
    Done(Me),
}

#[derive(Debug, Deserialize)]
struct Envelope<T> {
    message: String,
    data: T,
}

#[derive(Debug, Deserialize)]
struct QrData {
    token: String,
    qrcode_index_url: String,
    #[serde(default)]
    ttwid_migration_ticket: String,
}

#[derive(Debug, Default, Deserialize)]
struct PollData {
    #[serde(default)]
    status: String,
    #[serde(default)]
    error_code: i64,
    #[serde(default)]
    description: String,
    #[serde(default)]
    redirect_url: String,
    #[serde(default)]
    ttwid_migration_ticket: String,
}

#[derive(Debug, Deserialize)]
struct ShortenData {
    #[serde(default)]
    short_url: String,
}

#[derive(Debug, Deserialize)]
struct Shorten {
    code: i64,
    #[serde(default)]
    data: Vec<ShortenData>,
}

/// The identity check TikTok asks for (`x-tt-verify-idv-decision-conf`), read
/// only to tell the person where the code was sent.
#[derive(Debug, Clone, Default, Deserialize)]
struct Decision {
    #[serde(default)]
    extra: Vec<Channel>,
}

#[derive(Debug, Clone, Deserialize)]
struct Channel {
    /// 1 phone, 2 email, 3 password.
    #[serde(rename = "type")]
    kind: i64,
    #[serde(default)]
    info: String,
}

/// A QR login in progress for one account directory.
pub struct QrLogin {
    web: Arc<Web>,
    dir: PathBuf,
    token: String,
    ttwid_ticket: String,
}

/// Where TikTok says it sent the code: the email channel, else any non-password.
fn contact(decision: &Decision) -> String {
    decision
        .extra
        .iter()
        .find(|c| c.kind == 2)
        .or_else(|| decision.extra.iter().find(|c| c.kind != 3))
        .map(|c| c.info.clone())
        .unwrap_or_default()
}

impl QrLogin {
    /// Opens the login page and asks for a QR code. `time_zone` is the IANA
    /// name the browser reports (`Europe/Amsterdam`).
    pub async fn start(dir: &Path, time_zone: &str) -> Result<(QrLogin, LoginStep)> {
        let web = Arc::new(Web::new(Browser::new(time_zone), Jar::default())?);
        let html = web.page(PAGE_URL).await?;
        let context = PageContext::parse(&html);
        {
            let mut browser = web.browser.lock().expect("browser");
            browser.device_id = context
                .wid
                .unwrap_or_else(|| format!("7{}", web::random_text(18, b"0123456789")));
            if let Some(region) = context.region {
                browser.region = region;
            }
            if let Some(language) = context.language {
                browser.language = language;
            }
        }
        // The page checks its ttwid cookie before anything else.
        let mut check = Request::post(
            "https://www.tiktok.com/ttwid/check/",
            String::new(),
            br#"{"aid":1988,"service":"www.tiktok.com","union":false,"unionHost":"","needFid":false,"fid":"","migrate_priority":0}"#.to_vec(),
            "text/plain;charset=UTF-8",
        );
        check.referer = Some(PAGE_URL);
        let _ = web.send(check).await;

        let mut login = QrLogin {
            web,
            dir: dir.to_owned(),
            token: String::new(),
            ttwid_ticket: String::new(),
        };
        let step = login.new_code().await?;
        Ok((login, step))
    }

    /// The query the passport endpoints share; `shark_extra` is the
    /// browser's description as JSON.
    fn passport_query(&self, token: Option<&str>) -> String {
        let b = self.web.browser();
        let shark = serde_json::json!({
            "aid": 1459, "app_name": "Tik_Tok_Login", "channel": "tiktok_web",
            "device_platform": "web_pc", "device_id": b.device_id, "region": b.region,
            "priority_region": "", "os": "linux", "referer": "", "cookie_enabled": true,
            "screen_width": 1920, "screen_height": 1080, "browser_language": "en-US",
            "browser_platform": "Linux x86_64", "browser_name": "Mozilla",
            "browser_version": b.browser_version(), "browser_online": true,
            "verifyFp": b.verify_fp, "app_language": b.language, "webcast_language": b.language,
            "tz_name": b.time_zone, "is_page_visible": true, "focus_state": true,
            "is_fullscreen": false, "history_len": 2, "user_is_login": false,
            "data_collection_enabled": false
        });
        let mut pairs: Vec<(&str, String)> = vec![
            ("next", "https://www.tiktok.com".into()),
            ("multi_login", "1".into()),
            ("did", b.device_id.clone()),
            ("locale", b.language.clone()),
            ("app_language", b.language.clone()),
            ("aid", "1459".into()),
            ("account_sdk_source", "web".into()),
            ("sdk_version", "\"1.0.19\"".into()),
            ("language", b.language.clone()),
        ];
        if let Some(token) = token {
            pairs.push(("token", token.to_owned()));
        }
        pairs.extend([
            ("unified_sdk", "1".into()),
            ("verifyFp", b.verify_fp.clone()),
            ("target_aid", String::new()),
            ("standalone_aid", String::new()),
            ("shark_extra", shark.to_string()),
        ]);
        web::query_string(&pairs)
    }

    fn passport_headers(&self) -> Vec<(&'static str, String)> {
        let mut headers = vec![
            ("accept", "application/json, text/javascript".to_owned()),
            (
                "x-tt-passport-csrf-token",
                self.web.cookie("tt_csrf_token").unwrap_or_default(),
            ),
            ("tt-ticket-guard-version", "2".into()),
            ("tt-ticket-guard-iteration-version", "0".into()),
            ("tt-ticket-guard-web-version", "1".into()),
        ];
        if !self.ttwid_ticket.is_empty() {
            headers.push(("x-tt-passport-ttwid-ticket", self.ttwid_ticket.clone()));
        }
        headers
    }

    async fn new_code(&mut self) -> Result<LoginStep> {
        let mut request = Request::get(
            "https://www.tiktok.com/passport/web/get_qrcode/",
            self.passport_query(None),
        );
        request.sign_from = Some(PAGE);
        request.referer = Some(PAGE_URL);
        request.accept = "application/json, text/javascript";
        request.headers = self.passport_headers();
        let response = self.web.send(request).await?;
        let reply: Envelope<serde_json::Value> = response.json()?;
        if reply.message != "success" {
            return Err(Error::Refused {
                code: 0,
                message: format!("get_qrcode: {}", reply.data),
            });
        }
        let qr: QrData = serde_json::from_value(reply.data)?;
        self.token = qr.token;
        self.ttwid_ticket = qr.ttwid_migration_ticket;
        let link = self
            .shorten(&qr.qrcode_index_url)
            .await
            .unwrap_or(qr.qrcode_index_url);
        let (png, text) = crate::qr::render(&link)?;
        Ok(LoginStep::Qr { link, png, text })
    }

    /// The short `tiktok.com/t/…` link the page encodes in its QR code.
    async fn shorten(&self, index_url: &str) -> Result<String> {
        let secret = web::random_text(8, web::UPPER_DIGITS);
        let next =
            format!("https://www.tiktok.com/passport/web/scan_qrcode/?client_secret={secret}");
        let target = format!("{index_url}&app_type=m&next_url={}", web::encode(&next));
        let body = web::query_string(&[
            ("belong", "tiktok-webapp-qrcode"),
            ("persist", "0"),
            ("expired_time", "3600"),
            ("targets", target.as_str()),
        ]);
        let mut query = self.web.browser().common_query(false);
        let at = query
            .iter()
            .position(|(k, _)| *k == "screen_height")
            .unwrap_or(query.len());
        query.insert(at, ("safe_token", "true".into()));
        let mut request = Request::post(
            "https://www.tiktok.com/shorten/",
            web::query_string(&query),
            body.into_bytes(),
            "application/x-www-form-urlencoded",
        );
        request.sign_from = Some(PAGE);
        request.referer = Some(PAGE_URL);
        request.accept = "*/*";
        let reply: Shorten = self.web.send(request).await?.json()?;
        match reply.data.into_iter().next() {
            Some(d) if reply.code == 0 && !d.short_url.is_empty() => Ok(d.short_url),
            _ => Err(Error::Protocol("shorten gave no link".into())),
        }
    }

    /// Asks once (on every passport host, like the page) whether the code
    /// was scanned or confirmed. Call about every two seconds.
    pub async fn poll(&mut self) -> Result<LoginStep> {
        let query = self.passport_query(Some(&self.token));
        let headers = self.passport_headers();
        let urls: Vec<String> = POLL_HOSTS
            .iter()
            .map(|h| format!("https://{h}/passport/web/check_qrconnect/"))
            .collect();
        let requests = urls.iter().map(|url| {
            let mut request = Request::get(url, query.clone());
            request.sign_from = Some(PAGE);
            request.accept = "application/json, text/javascript";
            request.headers = headers.clone();
            self.web.send(request)
        });
        let responses = futures_util::future::join_all(requests).await;

        let mut step = LoginStep::Waiting;
        let mut answered = false;
        let mut last_error = None;
        for response in responses {
            let response = match response {
                Ok(r) => r,
                Err(e) => {
                    last_error = Some(e);
                    continue;
                }
            };
            let reply: Envelope<PollData> = match response.json() {
                Ok(r) => r,
                Err(e) => {
                    last_error = Some(e);
                    continue;
                }
            };
            if !reply.data.ttwid_migration_ticket.is_empty() {
                self.ttwid_ticket = reply.data.ttwid_migration_ticket.clone();
            }
            if reply.message != "success" {
                if reply.data.error_code == 2135 {
                    // TikTok wants its identity check. We cannot run it (its
                    // page uses a separate SDK), so stop and read only where
                    // the code was sent, to tell the person.
                    let decision = response
                        .header("x-tt-verify-idv-decision-conf")
                        .and_then(|conf| serde_json::from_str::<Decision>(conf).ok())
                        .unwrap_or_default();
                    return Ok(LoginStep::Verify {
                        to: contact(&decision),
                    });
                }
                last_error = Some(Error::Refused {
                    code: reply.data.error_code,
                    message: reply.data.description,
                });
                continue;
            }
            answered = true;
            match reply.data.status.as_str() {
                "confirmed" => {
                    if !reply.data.redirect_url.is_empty() {
                        let _ = self.web.page(&reply.data.redirect_url).await;
                    }
                    return self.finish().await.map(LoginStep::Done);
                }
                "scanned" => step = LoginStep::Scanned,
                "expired" => return self.new_code().await,
                _ => {}
            }
        }
        match last_error {
            Some(e) if !answered => Err(e),
            _ => Ok(step),
        }
    }

    /// Reads who logged in from the messages page and saves the session.
    async fn finish(&self) -> Result<Me> {
        if self.web.cookie("sessionid").is_none() && self.web.cookie("sessionid_ss").is_none() {
            return Err(Error::Protocol(
                "confirmed, but TikTok set no session cookie".into(),
            ));
        }
        let (me, domains) = whoami(&self.web).await?;
        let session = Session {
            browser: self.web.browser(),
            cookies: self.web.jar(),
            me: me.clone(),
            domains,
            cursors: Default::default(),
            guard: None,
        };
        session.save(&self.dir)?;
        Ok(me)
    }
}

/// Loads tiktok.com/messages and reads the account and its IM hosts.
pub async fn whoami(web: &Web) -> Result<(Me, Domains)> {
    let html = web.page("https://www.tiktok.com/messages?lang=en").await?;
    let context = PageContext::parse(&html);
    let user_id = context
        .user_id
        .filter(|id| !id.is_empty() && id != "0")
        .or_else(|| odin_id(&html))
        .ok_or(Error::LoggedOut)?;
    if let Some(wid) = context.wid {
        let mut browser = web.browser.lock().expect("browser");
        if browser.device_id.is_empty() {
            browser.device_id = wid;
        }
    }
    let me = Me {
        user_id,
        unique_id: context.unique_id.unwrap_or_default(),
        nickname: context.nickname.unwrap_or_default(),
        sec_uid: context.sec_uid.unwrap_or_default(),
    };
    let defaults = Domains::default();
    let domains = Domains {
        im_api: context.im_api.unwrap_or(defaults.im_api),
        im_frontier: context.im_frontier.unwrap_or(defaults.im_frontier),
    };
    Ok((me, domains))
}

/// The user id from anywhere in the page's HTML (`"odinId":"<digits>"`), when
/// it is not in the parsed app-context.
fn odin_id(html: &str) -> Option<String> {
    let at = html.find("\"odinId\":\"")? + "\"odinId\":\"".len();
    let digits: String = html[at..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    (digits.len() > 1).then_some(digits)
}

/// Takes the cookies of a browser already signed in to TikTok and saves them
/// as this account's session, after checking they really are signed in.
///
/// Use it when the QR login needs TikTok's identity check: sign in to TikTok
/// in a browser the normal way (the browser runs the check), then export the
/// `.tiktok.com` cookies and give them here. The `sessionid` cookie is the
/// login; `ttwid`, `msToken` and the rest come with it.
///
/// `cookies` is read in any of three shapes a browser or its extensions give:
/// a `name=value; name=value` string (as in `document.cookie`), a JSON object
/// `{"sessionid": "…", …}`, or a JSON array of `{"name", "value", "domain"}`
/// (Cookie-Editor and the like).
pub async fn import_cookies(dir: &Path, time_zone: &str, cookies: &str) -> Result<Me> {
    import_browser(dir, Browser::new(time_zone), parse_cookies(cookies)?).await
}

/// Saves the session of a browser signed in to TikTok: its `.tiktok.com`
/// cookies, and `browser` with that browser's user agent, client hints and
/// language, so this client presents the same browser afterwards.
///
/// Refuses, saving nothing, unless there is a `sessionid` cookie and
/// tiktok.com/messages shows a signed-in user with it.
pub async fn import_browser(dir: &Path, mut browser: Browser, jar: Jar) -> Result<Me> {
    if jar.get("sessionid").is_none() && jar.get("sessionid_ss").is_none() {
        return Err(Error::Protocol(
            "no sessionid cookie: not signed in to TikTok".into(),
        ));
    }
    if let Some(fp) = jar.get("s_v_web_id") {
        browser.verify_fp = fp.to_owned();
    }
    let web = Web::new(browser, jar)?;
    let (me, domains) = whoami(&web).await.map_err(|e| match e {
        Error::LoggedOut => Error::Protocol("those cookies are not signed in to TikTok".into()),
        other => other,
    })?;
    let session = Session {
        browser: web.browser(),
        cookies: web.jar(),
        me: me.clone(),
        domains,
        cursors: Default::default(),
        guard: None,
    };
    session.save(dir)?;
    Ok(me)
}

/// Reads cookies from a `document.cookie` string, a `{name: value}` object, or
/// a `[{name, value, domain}]` array.
fn parse_cookies(text: &str) -> Result<Jar> {
    let trimmed = text.trim();
    let mut jar = Jar::default();
    if trimmed.starts_with('[') {
        #[derive(Deserialize)]
        struct Entry {
            name: String,
            value: String,
            #[serde(default)]
            domain: String,
        }
        for e in serde_json::from_str::<Vec<Entry>>(trimmed)? {
            let domain = e.domain.trim_start_matches('.');
            let domain = if domain.is_empty() {
                "tiktok.com"
            } else {
                domain
            };
            jar.set(domain, &e.name, &e.value);
        }
    } else if trimmed.starts_with('{') {
        for (name, value) in
            serde_json::from_str::<std::collections::BTreeMap<String, String>>(trimmed)?
        {
            jar.set("tiktok.com", &name, &value);
        }
    } else {
        for part in trimmed.split(';') {
            if let Some((name, value)) = part.split_once('=') {
                let (name, value) = (name.trim(), value.trim());
                if !name.is_empty() {
                    jar.set("tiktok.com", name, value);
                }
            }
        }
    }
    Ok(jar)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_three_cookie_shapes() {
        let want = |jar: Jar| {
            assert_eq!(jar.get("sessionid"), Some("abc"));
            assert_eq!(jar.get("ttwid"), Some("1|xyz"));
        };
        want(parse_cookies("sessionid=abc; ttwid=1|xyz; ").unwrap());
        want(parse_cookies(r#"{"sessionid":"abc","ttwid":"1|xyz"}"#).unwrap());
        want(parse_cookies(r#"[{"name":"sessionid","value":"abc","domain":".tiktok.com"},{"name":"ttwid","value":"1|xyz"}]"#).unwrap());
    }

    #[tokio::test]
    async fn refuses_to_save_without_a_sessionid() {
        let dir =
            std::env::temp_dir().join(format!("crm-chat-tiktok-nosession-{}", std::process::id()));
        let mut jar = Jar::default();
        jar.set("tiktok.com", "ttwid", "1|abc");
        jar.set("tiktok.com", "msToken", "xyz");
        let result = import_browser(&dir, Browser::new("UTC"), jar).await;
        assert!(matches!(result, Err(Error::Protocol(ref m)) if m.contains("sessionid")));
        assert!(!crate::session::path(&dir).exists());
    }

    #[test]
    fn finds_odin_id_anywhere_in_the_html() {
        assert_eq!(
            odin_id(r#"<script>var x={"odinId":"6900000000000000001","a":1}</script>"#).as_deref(),
            Some("6900000000000000001")
        );
        assert_eq!(odin_id(r#"{"odinId":"0"}"#), None);
        assert_eq!(odin_id("no id here"), None);
    }
}
