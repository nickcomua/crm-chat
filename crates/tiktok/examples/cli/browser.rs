//! Development login window: a Chromium window with its own profile, driven
//! over the DevTools protocol, stands in for the in-app login window. The
//! owner logs into TikTok in it (TikTok runs its own identity check there);
//! this reads the `.tiktok.com` cookies TikTok set and the headers the
//! browser sent, which become the account's session.
//!
//! Adapted from the Messenger worker's window (crates/messenger, same repo).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crm_chat_tiktok::web::Jar;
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
struct CdpCookie {
    name: String,
    value: String,
    domain: String,
    expires: f64,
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

/// How the window's browser presents itself.
#[derive(Debug, Clone, Default)]
pub struct Identity {
    pub user_agent: String,
    /// `sec-ch-ua`, `sec-ch-ua-mobile`, `sec-ch-ua-platform`, as sent to
    /// tiktok.com; empty until the page has made a request.
    pub client_hints: Vec<(String, String)>,
    pub accept_language: String,
}

/// What one look at the window found.
pub enum Tick {
    /// The window is open; these are its `.tiktok.com` cookies now.
    Cookies(Jar),
    /// The window was closed.
    Closed,
    /// Ctrl-C.
    Interrupted,
}

type Socket = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

pub struct Window {
    child: tokio::process::Child,
    socket: Socket,
    next_id: u64,
    /// Events read while waiting for a response.
    events: Vec<(String, serde_json::Value)>,
    /// Ctrl-C, listened for from the start so none is missed between looks.
    interrupt: std::pin::Pin<Box<dyn std::future::Future<Output = std::io::Result<()>> + Send>>,
    pub identity: Identity,
}

async fn read(socket: &mut Socket) -> Result<Incoming, String> {
    loop {
        match socket.next().await {
            Some(Ok(WsMessage::Text(text))) => return serde_json::from_str(&text).map_err(|e| e.to_string()),
            Some(Ok(_)) => continue,
            Some(Err(e)) => return Err(format!("DevTools: {e}")),
            None => return Err("the browser closed".to_owned()),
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

/// The login window's profile directory for an account directory.
pub fn profile_dir(account_dir: &Path) -> PathBuf {
    account_dir.join("browser")
}

impl Window {
    /// Starts `chromium` with the profile in `profile` on `url` and attaches
    /// to it. `headless` only serves to test the window without a display.
    pub async fn open(chromium: &str, profile: &Path, url: &str, headless: bool) -> Result<Window, String> {
        std::fs::create_dir_all(profile).map_err(|e| e.to_string())?;
        let _ = std::fs::remove_file(profile.join("DevToolsActivePort"));
        let mut command = tokio::process::Command::new(chromium);
        command
            .arg(format!("--user-data-dir={}", profile.display()))
            .arg("--remote-debugging-port=0")
            .arg("--no-first-run")
            .arg("--no-default-browser-check")
            .arg("--new-window");
        if headless {
            command.arg("--headless=new");
        }
        let child = command
            .arg(url)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| format!("could not start {chromium}: {e}"))?;
        let mut found = None;
        for _ in 0..100 {
            if let Some(port) = devtools_port(profile) {
                found = Some(port);
                break;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        let (port, path) = found.ok_or("the browser did not open its DevTools port")?;
        let (socket, _) = tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}{path}"))
            .await
            .map_err(|e| format!("DevTools: {e}"))?;
        let mut window = Window {
            child,
            socket,
            next_id: 0,
            events: Vec::new(),
            interrupt: Box::pin(tokio::signal::ctrl_c()),
            identity: Identity::default(),
        };
        let version: Version = window.call("Browser.getVersion", NoParams {}, None).await?;
        window.identity.user_agent = version.user_agent;
        // Watch the page's requests for the client hints it sends.
        let targets: Targets = window.call("Target.getTargets", NoParams {}, None).await?;
        if let Some(page) = targets.target_infos.iter().find(|t| t.kind == "page") {
            let attached: Attached = window
                .call("Target.attachToTarget", AttachToTarget { target_id: &page.target_id, flatten: true }, None)
                .await?;
            let _: serde_json::Value = window.call("Network.enable", NoParams {}, Some(&attached.session_id)).await?;
        }
        Ok(window)
    }

    async fn call<P: Serialize, R: for<'de> Deserialize<'de>>(
        &mut self,
        method: &str,
        params: P,
        session_id: Option<&str>,
    ) -> Result<R, String> {
        self.next_id += 1;
        let id = self.next_id;
        let text = serde_json::to_string(&Command { id, method, params, session_id }).map_err(|e| e.to_string())?;
        self.socket.send(WsMessage::text(text)).await.map_err(|e| format!("DevTools: {e}"))?;
        loop {
            let incoming = self.read().await?;
            if incoming.id == Some(id) {
                if let Some(error) = incoming.error {
                    return Err(format!("{method}: {}", error.message));
                }
                return serde_json::from_value(incoming.result.unwrap_or_default()).map_err(|e| format!("{method}: {e}"));
            }
            if let (Some(method), Some(params)) = (incoming.method, incoming.params) {
                self.events.push((method, params));
            }
        }
    }

    async fn read(&mut self) -> Result<Incoming, String> {
        read(&mut self.socket).await
    }

    /// Takes client hints from requests the page sent to tiktok.com.
    fn note_headers(&mut self) {
        for (method, params) in std::mem::take(&mut self.events) {
            if method != "Network.requestWillBeSentExtraInfo" || !self.identity.client_hints.is_empty() {
                continue;
            }
            let Ok(extra) = serde_json::from_value::<ExtraInfo>(params) else {
                continue;
            };
            let header =
                |name: &str| extra.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.clone());
            let on_tiktok = header(":authority").or_else(|| header("host")).is_some_and(|host| host.ends_with("tiktok.com"));
            if !on_tiktok {
                continue;
            }
            for name in ["sec-ch-ua", "sec-ch-ua-mobile", "sec-ch-ua-platform"] {
                if let Some(value) = header(name) {
                    self.identity.client_hints.push((name.to_owned(), value));
                }
            }
            if let Some(language) = header("accept-language") {
                self.identity.accept_language = language;
            }
        }
    }

    /// Reads the window's `.tiktok.com` cookies, then waits about a second
    /// (reading the page's requests meanwhile) for the window to close or
    /// for Ctrl-C.
    pub async fn tick(&mut self) -> Tick {
        self.note_headers();
        let cookies: Cookies = match self.call("Storage.getCookies", NoParams {}, None).await {
            Ok(c) => c,
            Err(_) => return Tick::Closed,
        };
        let mut jar = Jar::default();
        for c in cookies.cookies.into_iter().filter(|c| c.domain.trim_start_matches('.').ends_with("tiktok.com")) {
            jar.insert(&c.domain, &c.name, &c.value, (c.expires > 0.0).then_some(c.expires as i64));
        }
        let deadline = tokio::time::Instant::now() + Duration::from_secs(1);
        loop {
            tokio::select! {
                read = tokio::time::timeout_at(deadline, read(&mut self.socket)) => match read {
                    Ok(Ok(incoming)) => {
                        if let (Some(method), Some(params)) = (incoming.method, incoming.params) {
                            self.events.push((method, params));
                        }
                    }
                    Ok(Err(_)) => return Tick::Closed,
                    Err(_) => return Tick::Cookies(jar),
                },
                _ = &mut self.interrupt => return Tick::Interrupted,
            }
        }
    }

    /// Closes the browser if it is still open.
    pub async fn close(mut self) {
        let _ = self.child.kill().await;
        let _ = self.child.wait().await;
    }
}
