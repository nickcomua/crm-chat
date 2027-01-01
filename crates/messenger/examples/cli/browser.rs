//! Development login: a Chromium window with its own profile, driven over
//! the DevTools protocol, stands in for the in-app login window. The owner
//! logs into Facebook in it; this reads the cookies Facebook set and the
//! headers the browser sent, which become the account's session.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crm_chat_messenger::{BrowserIdentity, Cookie, CookieJar};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use tokio_tungstenite::tungstenite::Message as WsMessage;

#[derive(Serialize)]
struct Command<'a, P: Serialize> {
    id: u64,
    method: &'a str,
    params: P,
    #[serde(rename = "sessionId", skip_serializing_if = "Option::is_none")]
    session_id: Option<&'a str>,
}

#[derive(Serialize)]
struct NoParams {}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AttachToTarget<'a> {
    target_id: &'a str,
    flatten: bool,
}

#[derive(Deserialize)]
struct Incoming {
    id: Option<u64>,
    method: Option<String>,
    #[serde(default)]
    result: Option<serde_json::Value>,
    #[serde(default)]
    params: Option<serde_json::Value>,
    #[serde(default)]
    error: Option<CdpError>,
}

#[derive(Deserialize, Debug)]
struct CdpError {
    message: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TargetInfo {
    target_id: String,
    #[serde(rename = "type")]
    kind: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Targets {
    target_infos: Vec<TargetInfo>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Attached {
    session_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CdpCookie {
    name: String,
    value: String,
    domain: String,
    path: String,
    expires: f64,
    secure: bool,
    http_only: bool,
}

#[derive(Deserialize)]
struct Cookies {
    cookies: Vec<CdpCookie>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Version {
    user_agent: String,
}

#[derive(Deserialize)]
struct ExtraInfo {
    headers: HashMap<String, String>,
}

/// What the login window produced.
pub struct BrowserLogin {
    pub cookies: CookieJar,
    pub identity: BrowserIdentity,
}

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

struct Cdp {
    socket: Socket,
    next_id: u64,
    /// Events read while waiting for a response.
    events: Vec<(String, serde_json::Value)>,
}

impl Cdp {
    async fn call<P: Serialize, R: for<'de> Deserialize<'de>>(
        &mut self,
        method: &str,
        params: P,
        session_id: Option<&str>,
    ) -> Result<R, String> {
        self.next_id += 1;
        let id = self.next_id;
        let text = serde_json::to_string(&Command {
            id,
            method,
            params,
            session_id,
        })
        .map_err(|e| e.to_string())?;
        self.socket
            .send(WsMessage::text(text))
            .await
            .map_err(|e| format!("DevTools: {e}"))?;
        loop {
            let incoming = self.read().await?;
            if incoming.id == Some(id) {
                if let Some(error) = incoming.error {
                    return Err(format!("{method}: {}", error.message));
                }
                return serde_json::from_value(incoming.result.unwrap_or_default())
                    .map_err(|e| format!("{method}: {e}"));
            }
            if let (Some(method), Some(params)) = (incoming.method, incoming.params) {
                self.events.push((method, params));
            }
        }
    }

    async fn read(&mut self) -> Result<Incoming, String> {
        loop {
            match self.socket.next().await {
                Some(Ok(WsMessage::Text(text))) => {
                    return serde_json::from_str(&text).map_err(|e| e.to_string())
                }
                Some(Ok(_)) => continue,
                Some(Err(e)) => return Err(format!("DevTools: {e}")),
                None => return Err("the browser closed".to_owned()),
            }
        }
    }
}

fn devtools_port(profile: &Path) -> Option<(u16, String)> {
    let text = std::fs::read_to_string(profile.join("DevToolsActivePort")).ok()?;
    let mut lines = text.lines();
    let port = lines.next()?.trim().parse().ok()?;
    let path = lines.next()?.trim().to_owned();
    Some((port, path))
}

/// Opens `url` in a Chromium window with the profile in `profile`, and
/// returns the facebook.com cookies once the owner has logged in and closed
/// the window. `on_login` runs once, when the login cookies first appear.
pub async fn login(
    chromium: &str,
    profile: &Path,
    url: &str,
    on_login: impl Fn(&str),
) -> Result<BrowserLogin, String> {
    std::fs::create_dir_all(profile).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(profile.join("DevToolsActivePort"));
    let mut child = tokio::process::Command::new(chromium)
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg("--remote-debugging-port=0")
        .arg("--no-first-run")
        .arg("--no-default-browser-check")
        .arg("--new-window")
        .arg(url)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("could not start {chromium}: {e}"))?;
    let (port, path) = {
        let mut found = None;
        for _ in 0..100 {
            if let Some(port) = devtools_port(profile) {
                found = Some(port);
                break;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        found.ok_or("the browser did not open its DevTools port")?
    };
    let (socket, _) = tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}{path}"))
        .await
        .map_err(|e| format!("DevTools: {e}"))?;
    let mut cdp = Cdp {
        socket,
        next_id: 0,
        events: Vec::new(),
    };
    let version: Version = cdp.call("Browser.getVersion", NoParams {}, None).await?;
    let mut identity = BrowserIdentity {
        user_agent: version.user_agent,
        client_hints: Vec::new(),
        ..BrowserIdentity::default()
    };
    // Watch the page's requests for the client hints it sends.
    let targets: Targets = cdp.call("Target.getTargets", NoParams {}, None).await?;
    if let Some(page) = targets.target_infos.iter().find(|t| t.kind == "page") {
        let attached: Attached = cdp
            .call(
                "Target.attachToTarget",
                AttachToTarget {
                    target_id: &page.target_id,
                    flatten: true,
                },
                None,
            )
            .await?;
        let _: serde_json::Value = cdp
            .call("Network.enable", NoParams {}, Some(&attached.session_id))
            .await?;
    }
    let mut jar = CookieJar::default();
    let mut announced = false;
    loop {
        for (method, params) in std::mem::take(&mut cdp.events) {
            if method != "Network.requestWillBeSentExtraInfo" {
                continue;
            }
            let Ok(extra) = serde_json::from_value::<ExtraInfo>(params) else {
                continue;
            };
            let header = |name: &str| {
                extra
                    .headers
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case(name))
                    .map(|(_, v)| v.clone())
            };
            // The page's own site: the hints Facebook asks for with Accept-CH
            // (full version list, platform version, model, dpr, viewport
            // width, colour scheme) come back to www.facebook.com only.
            let on_facebook = header(":authority")
                .or_else(|| header("host"))
                .is_some_and(|host| host == "www.facebook.com");
            if !on_facebook {
                continue;
            }
            let mut hints: Vec<(String, String)> = extra
                .headers
                .iter()
                .filter(|(k, _)| {
                    let k = k.to_ascii_lowercase();
                    k.starts_with("sec-ch-") || k == "dpr" || k == "viewport-width"
                })
                .map(|(k, v)| (k.to_ascii_lowercase(), v.clone()))
                .collect();
            hints.sort();
            // Later requests carry what Accept-CH asked for: keep the fullest.
            if hints.len() >= identity.client_hints.len() {
                identity.client_hints = hints;
            }
            if let Some(language) = header("accept-language") {
                identity.accept_language = language;
            }
        }
        let cookies: Result<Cookies, String> =
            cdp.call("Storage.getCookies", NoParams {}, None).await;
        let Ok(cookies) = cookies else {
            break;
        };
        jar = CookieJar::new(
            cookies
                .cookies
                .into_iter()
                .filter(|c| c.domain.trim_start_matches('.').ends_with("facebook.com"))
                .map(|c| Cookie {
                    name: c.name,
                    value: c.value,
                    domain: c.domain,
                    path: c.path,
                    expires: (c.expires > 0.0).then_some(c.expires as i64),
                    secure: c.secure,
                    http_only: c.http_only,
                })
                .collect(),
        );
        if !announced && jar.get("c_user").is_some() && jar.get("xs").is_some() {
            announced = true;
            on_login(jar.get("c_user").unwrap_or_default());
        }
        // Drain events for a second, then poll the cookies again. Ctrl-C
        // ends the login with the cookies read last.
        let deadline = tokio::time::Instant::now() + Duration::from_secs(1);
        loop {
            tokio::select! {
                read = tokio::time::timeout_at(deadline, cdp.read()) => match read {
                    Ok(Ok(incoming)) => {
                        if let (Some(method), Some(params)) = (incoming.method, incoming.params) {
                            cdp.events.push((method, params));
                        }
                    }
                    Ok(Err(_)) => {
                        let _ = child.wait().await;
                        return Ok(BrowserLogin { cookies: jar, identity });
                    }
                    Err(_) => break,
                },
                _ = tokio::signal::ctrl_c() => {
                    let _ = child.kill().await;
                    return Ok(BrowserLogin { cookies: jar, identity });
                }
            }
        }
    }
    let _ = child.wait().await;
    Ok(BrowserLogin {
        cookies: jar,
        identity,
    })
}

/// The login browser's profile directory for an account directory.
pub fn profile_dir(account_dir: &Path) -> PathBuf {
    account_dir.join("browser")
}
