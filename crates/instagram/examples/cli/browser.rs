//! Development login: a Chromium window with its own profile, driven over
//! the DevTools protocol, stands in for the in-app login window. The owner
//! logs into Instagram in it; this reads the cookies Instagram set and the
//! headers the browser sent (user agent, client hints, language), which
//! become the account's session. Same flow as Messenger's CLI.

use std::path::{Path, PathBuf};
use std::time::Duration;

use crm_chat_instagram::{BrowserIdentity, Cookie, CookieJar, REQUIRED_COOKIES};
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

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SetAutoAttach {
    auto_attach: bool,
    wait_for_debugger_on_start: bool,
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

/// `Network.requestWillBeSentExtraInfo`: the headers really sent.
#[derive(Deserialize)]
struct ExtraInfo {
    headers: std::collections::HashMap<String, String>,
}

/// What the login window produced.
pub struct BrowserLogin {
    pub cookies: CookieJar,
    pub identity: BrowserIdentity,
}

type Socket = tokio_tungstenite::WebSocketStream<tokio::net::TcpStream>;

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
            self.keep_event(incoming).await;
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

    /// Keeps an event; a newly attached page gets its network watched.
    async fn keep_event(&mut self, incoming: Incoming) {
        let (Some(method), Some(params)) = (incoming.method, incoming.params) else {
            return;
        };
        if method == "Target.attachedToTarget" {
            if let Ok(attached) = serde_json::from_value::<Attached>(params.clone()) {
                // Sent without waiting: the answer is skipped as an event.
                self.next_id += 1;
                let enable = serde_json::to_string(&Command {
                    id: self.next_id,
                    method: "Network.enable",
                    params: NoParams {},
                    session_id: Some(&attached.session_id),
                })
                .unwrap_or_default();
                let _ = self.socket.send(WsMessage::text(enable)).await;
            }
        }
        self.events.push((method, params));
    }
}

fn devtools_port(profile: &Path) -> Option<(u16, String)> {
    let text = std::fs::read_to_string(profile.join("DevToolsActivePort")).ok()?;
    let mut lines = text.lines();
    let port = lines.next()?.trim().parse().ok()?;
    let path = lines.next()?.trim().to_owned();
    Some((port, path))
}

/// Takes the identity from headers the browser sent to instagram.com: the
/// user agent, every client hint, and the language.
fn read_identity(identity: &mut BrowserIdentity, extra: &ExtraInfo) {
    let header = |name: &str| {
        extra
            .headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.clone())
    };
    let host = header(":authority").or_else(|| header("host"));
    if !host.is_some_and(|host| host == "www.instagram.com") {
        return;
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
    // Later requests carry the hints the site asked for with Accept-CH, so
    // keep the fullest set seen.
    if hints.len() >= identity.client_hints.len() {
        identity.client_hints = hints;
    }
    if let Some(agent) = header("user-agent") {
        identity.user_agent = agent;
    }
    if let Some(language) = header("accept-language") {
        identity.accept_language = language;
    }
}

/// Opens `url` in a Chromium window with the profile in `profile`, and
/// returns the instagram.com cookies once the owner has logged in and closed
/// the window (or pressed Ctrl-C). `on_login` runs whenever the logged-in
/// cookies change, so the caller can save them before the window closes.
pub async fn login(
    chromium: &str,
    profile: &Path,
    url: &str,
    mut on_login: impl FnMut(&CookieJar, &BrowserIdentity),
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
    let tcp = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .map_err(|e| format!("DevTools: {e}"))?;
    let (socket, _) = tokio_tungstenite::client_async(format!("ws://127.0.0.1:{port}{path}"), tcp)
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
    // Watch the page's requests (and pages opened later) for the headers
    // they send.
    let targets: Targets = cdp.call("Target.getTargets", NoParams {}, None).await?;
    for page in targets.target_infos.iter().filter(|t| t.kind == "page") {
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
    let _: serde_json::Value = cdp
        .call(
            "Target.setAutoAttach",
            SetAutoAttach {
                auto_attach: true,
                wait_for_debugger_on_start: false,
                flatten: true,
            },
            None,
        )
        .await
        .unwrap_or_default();
    let mut jar = CookieJar::default();
    let mut reported = CookieJar::default();
    loop {
        for (method, params) in std::mem::take(&mut cdp.events) {
            if method != "Network.requestWillBeSentExtraInfo" {
                continue;
            }
            if let Ok(extra) = serde_json::from_value::<ExtraInfo>(params) {
                read_identity(&mut identity, &extra);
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
                .filter(|c| c.domain.trim_start_matches('.').ends_with("instagram.com"))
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
        if jar.require(REQUIRED_COOKIES).is_ok() && jar != reported {
            reported = jar.clone();
            on_login(&jar, &identity);
        }
        // Drain events for a second, then poll the cookies again. Ctrl-C
        // ends the login with the cookies read last.
        let deadline = tokio::time::Instant::now() + Duration::from_secs(1);
        loop {
            tokio::select! {
                read = tokio::time::timeout_at(deadline, cdp.read()) => match read {
                    Ok(Ok(incoming)) => cdp.keep_event(incoming).await,
                    Ok(Err(_)) => {
                        let _ = child.wait().await;
                        return Ok(BrowserLogin { cookies: jar, identity });
                    }
                    Err(_) => break,
                },
                _ = tokio::signal::ctrl_c() => {
                    // Close, not kill: a killed Chromium loses the cookies it
                    // has not written to its profile yet, and the window's
                    // profile is logged out next time.
                    let closed: Result<serde_json::Value, String> =
                        cdp.call("Browser.close", NoParams {}, None).await;
                    let exited = tokio::time::timeout(Duration::from_secs(10), child.wait()).await;
                    if closed.is_err() || exited.is_err() {
                        let _ = child.kill().await;
                    }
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
