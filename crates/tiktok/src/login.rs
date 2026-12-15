//! QR login, as tiktok.com/login/qrcode does it: the page shows a QR code
//! for a link, the person scans it with the TikTok app and confirms, and the
//! polling request that sees the confirmation receives the session cookies.
//!
//! TikTok may then ask the person to prove who they are with a code sent to
//! their email or phone ([`LoginStep::Verify`]).

use crate::error::{Error, Result};
use crate::session::{Domains, Me, Session};
use crate::web::{self, Browser, Jar, PageContext, Request, Web, UPPER_DIGITS};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const PAGE: &str = "www.tiktok.com/login/qrcode";
const PAGE_URL: &str = "https://www.tiktok.com/login/qrcode";
/// The passport hosts the page polls at once (one per data-centre group).
const POLL_HOSTS: [&str; 3] = ["login-us.www.tiktok.com", "login-eu.www.tiktok.com", "web-sg.tiktok.com"];

/// Where a QR login stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoginStep {
    /// Show this QR code: `link` is what it encodes, `png` an image of it,
    /// `text` the same code drawn with block characters for a terminal.
    Qr { link: String, png: Vec<u8>, text: String },
    /// Nothing new: the code is still waiting to be scanned.
    Waiting,
    /// Scanned; the person still has to confirm in the app.
    Scanned,
    /// TikTok wants a code it sends to `to` (a masked email or phone);
    /// call [`QrLogin::send_code`], then [`QrLogin::submit_code`].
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

/// The identity check TikTok asks for (`x-tt-verify-idv-decision-conf`).
#[derive(Debug, Clone, Deserialize)]
struct Decision {
    passport_ticket: String,
    #[serde(default)]
    extra: Vec<Channel>,
}

#[derive(Debug, Clone, Deserialize)]
struct Channel {
    /// 1 phone, 2 email, 3 password.
    #[serde(rename = "type")]
    kind: i64,
    #[serde(default)]
    pseudo_id: String,
    #[serde(default)]
    info: String,
}

/// A QR login in progress for one account directory.
pub struct QrLogin {
    web: Arc<Web>,
    dir: PathBuf,
    token: String,
    ttwid_ticket: String,
    decision: Option<Decision>,
    verified: bool,
}

/// Prefers an email code, as the web page does.
fn channel(decision: &Decision) -> Option<&Channel> {
    decision.extra.iter().find(|c| c.kind == 2).or_else(|| decision.extra.iter().find(|c| c.kind != 3))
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
            browser.device_id = context.wid.unwrap_or_else(|| format!("7{}", web::random_text(18, b"0123456789")));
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
            decision: None,
            verified: false,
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
        if let Some(decision) = self.decision.as_ref().filter(|_| self.verified) {
            pairs.push(("passport_ticket", decision.passport_ticket.clone()));
        }
        web::query_string(&pairs)
    }

    fn passport_headers(&self) -> Vec<(&'static str, String)> {
        let mut headers = vec![
            ("accept", "application/json, text/javascript".to_owned()),
            ("x-tt-passport-csrf-token", self.web.cookie("tt_csrf_token").unwrap_or_default()),
            ("tt-ticket-guard-version", "2".into()),
            ("tt-ticket-guard-iteration-version", "0".into()),
            ("tt-ticket-guard-web-version", "1".into()),
        ];
        if !self.ttwid_ticket.is_empty() {
            headers.push(("x-tt-passport-ttwid-ticket", self.ttwid_ticket.clone()));
        }
        if let Some(decision) = self.decision.as_ref().filter(|_| self.verified) {
            headers.push(("x-tt-passport-ticket", decision.passport_ticket.clone()));
        }
        headers
    }

    async fn new_code(&mut self) -> Result<LoginStep> {
        let mut request = Request::get("https://www.tiktok.com/passport/web/get_qrcode/", self.passport_query(None));
        request.sign_from = Some(PAGE);
        request.referer = Some(PAGE_URL);
        request.accept = "application/json, text/javascript";
        request.headers = self.passport_headers();
        let response = self.web.send(request).await?;
        let reply: Envelope<serde_json::Value> = response.json()?;
        if reply.message != "success" {
            return Err(Error::Refused { code: 0, message: format!("get_qrcode: {}", reply.data) });
        }
        let qr: QrData = serde_json::from_value(reply.data)?;
        self.token = qr.token;
        self.ttwid_ticket = qr.ttwid_migration_ticket;
        let link = self.shorten(&qr.qrcode_index_url).await.unwrap_or(qr.qrcode_index_url);
        let (png, text) = crate::qr::render(&link)?;
        Ok(LoginStep::Qr { link, png, text })
    }

    /// The short `tiktok.com/t/…` link the page encodes in its QR code.
    async fn shorten(&self, index_url: &str) -> Result<String> {
        let secret = web::random_text(8, UPPER_DIGITS);
        let next = format!("https://www.tiktok.com/passport/web/scan_qrcode/?client_secret={secret}");
        let target = format!("{index_url}&app_type=m&next_url={}", web::encode(&next));
        let body = web::query_string(&[
            ("belong", "tiktok-webapp-qrcode"),
            ("persist", "0"),
            ("expired_time", "3600"),
            ("targets", target.as_str()),
        ]);
        let mut query = self.web.browser().common_query(false);
        let at = query.iter().position(|(k, _)| *k == "screen_height").unwrap_or(query.len());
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
        let urls: Vec<String> = POLL_HOSTS.iter().map(|h| format!("https://{h}/passport/web/check_qrconnect/")).collect();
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
                    let conf = response.header("x-tt-verify-idv-decision-conf").unwrap_or_default();
                    let decision: Decision = serde_json::from_str(conf)
                        .map_err(|_| Error::Verification("TikTok asked for a check it did not describe".into()))?;
                    let to = channel(&decision).map(|c| c.info.clone()).unwrap_or_default();
                    self.decision = Some(decision);
                    self.verified = false;
                    return Ok(LoginStep::Verify { to });
                }
                last_error = Some(Error::Refused { code: reply.data.error_code, message: reply.data.description });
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

    async fn authenticate(&self, body: String) -> Result<()> {
        let b = self.web.browser();
        let query = web::query_string(&[
            ("verifyFp", b.verify_fp.as_str()),
            ("locale", b.language.as_str()),
            ("app_language", b.language.as_str()),
        ]);
        let mut request = Request::post(
            "https://web-sg.tiktok.com/passport/aaas/authenticate/",
            query,
            body.into_bytes(),
            "application/x-www-form-urlencoded",
        );
        request.sign_from = Some(PAGE);
        request.accept = "application/json, text/javascript";
        request.headers = self.passport_headers();
        let reply: Envelope<serde_json::Value> = self.web.send(request).await?.json()?;
        if reply.message != "success" {
            return Err(Error::Verification(reply.data.to_string()));
        }
        Ok(())
    }

    /// Has TikTok send the verification code.
    pub async fn send_code(&mut self) -> Result<()> {
        let decision = self.decision.clone().ok_or_else(|| Error::Verification("no check pending".into()))?;
        let pseudo = channel(&decision).map(|c| c.pseudo_id.clone()).unwrap_or_default();
        let body = web::query_string(&[
            ("mix_mode", "0"),
            ("pseudo_id", pseudo.as_str()),
            ("challenge_type", "2"),
            ("action", "3"),
            ("passport_ticket", decision.passport_ticket.as_str()),
            ("aid", "1459"),
            ("fixed_mix_mode", "0"),
        ]);
        self.authenticate(body).await
    }

    /// Submits the code; polling then goes on with TikTok's ticket.
    pub async fn submit_code(&mut self, code: &str) -> Result<()> {
        let decision = self.decision.clone().ok_or_else(|| Error::Verification("no check pending".into()))?;
        let pseudo = channel(&decision).map(|c| c.pseudo_id.clone()).unwrap_or_default();
        // The page sends each byte XORed with 5, in hex.
        let mixed: String = code.trim().bytes().map(|b| format!("{:x}", b ^ 5)).collect();
        let body = web::query_string(&[
            ("mix_mode", "1"),
            ("code", mixed.as_str()),
            ("pseudo_id", pseudo.as_str()),
            ("challenge_type", "2"),
            ("action", "4"),
            ("passport_ticket", decision.passport_ticket.as_str()),
            ("aid", "1459"),
            ("fixed_mix_mode", "1"),
        ]);
        self.authenticate(body).await?;
        self.verified = true;
        Ok(())
    }

    /// Reads who logged in from the messages page and saves the session.
    async fn finish(&self) -> Result<Me> {
        if self.web.cookie("sessionid").is_none() && self.web.cookie("sessionid_ss").is_none() {
            return Err(Error::Protocol("confirmed, but TikTok set no session cookie".into()));
        }
        let (me, domains) = whoami(&self.web).await?;
        let session = Session { browser: self.web.browser(), cookies: self.web.jar(), me: me.clone(), domains, cursors: Default::default() };
        session.save(&self.dir)?;
        Ok(me)
    }
}

/// Loads tiktok.com/messages and reads the account and its IM hosts.
pub async fn whoami(web: &Web) -> Result<(Me, Domains)> {
    let html = web.page("https://www.tiktok.com/messages?lang=en").await?;
    let context = PageContext::parse(&html);
    let user_id = context.user_id.filter(|id| !id.is_empty() && id != "0").ok_or(Error::LoggedOut)?;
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
