//! Development login window: a Chromium window with its own profile stands
//! in for the in-app login window. The owner logs into TikTok in it (TikTok
//! runs its own identity check there); the `.tiktok.com` cookies TikTok set
//! and the browser's identity become the account's session.
//!
//! Two phases, because Google refuses "Continue with Google" in a browser
//! with DevTools attached: [`run_plain`] opens the window with nothing
//! attached and waits for it to close; then [`Window::open`] reopens the same
//! profile headless over the DevTools protocol to read it. [`Window`] can also
//! follow a visible window live (`--watch`).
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

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

pub struct Window {
    child: tokio::process::Child,
    socket: Socket,
    next_id: u64,
    /// Events read while waiting for a response.
    events: Vec<(String, serde_json::Value)>,
    /// Ctrl-C, listened for from the start so none is missed between looks.
    interrupt: std::pin::Pin<Box<dyn std::future::Future<Output = std::io::Result<()>> + Send>>,
    pub identity: Identity,
    /// The browser's DevTools port and the first page's DevTools session.
    port: u16,
    page_session: Option<String>,
}

async fn read(socket: &mut Socket) -> Result<Incoming, String> {
    loop {
        match socket.next().await {
            Some(Ok(WsMessage::Text(text))) => {
                return serde_json::from_str(&text).map_err(|e| e.to_string())
            }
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

/// Process ids whose command line has `--user-data-dir=<profile>`.
fn profile_processes(profile: &Path) -> Vec<u32> {
    let wanted = format!("--user-data-dir={}", profile.display());
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    entries
        .filter_map(|e| e.ok())
        .filter_map(|e| e.file_name().to_str().and_then(|n| n.parse::<u32>().ok()))
        .filter(|pid| {
            std::fs::read(format!("/proc/{pid}/cmdline"))
                .map(|cmd| cmd.split(|b| *b == 0).any(|arg| arg == wanted.as_bytes()))
                .unwrap_or(false)
        })
        .collect()
}

/// Waits until no browser process uses `profile`, so its singleton lock is
/// released and the profile can be opened again.
pub async fn wait_released(profile: &Path) -> Result<(), String> {
    for _ in 0..100 {
        if profile_processes(profile).is_empty() {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    Err(format!("the browser on {} did not exit", profile.display()))
}

/// Phase 1: opens `url` in a plain Chromium window on `profile`, with nothing
/// attached and no automation flags, and waits until the window is closed
/// and the browser has fully exited. `headless` only serves to test it.
pub async fn run_plain(
    chromium: &str,
    profile: &Path,
    url: &str,
    headless: bool,
) -> Result<(), String> {
    std::fs::create_dir_all(profile).map_err(|e| e.to_string())?;
    wait_released(profile).await?;
    let mut command = tokio::process::Command::new(chromium);
    command
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg("--no-first-run")
        .arg("--no-default-browser-check");
    if headless {
        command.arg("--headless=new");
    }
    let mut child = command
        .arg(url)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("could not start {chromium}: {e}"))?;
    child.wait().await.map_err(|e| e.to_string())?;
    wait_released(profile).await
}

/// `HeadlessChrome` as the visible browser says it.
pub fn unheadless(text: &str) -> String {
    text.replace("HeadlessChrome", "Chrome")
}

impl Window {
    /// Starts `chromium` with the profile in `profile` on `url` and attaches
    /// to it. `headless` only serves to test the window without a display.
    pub async fn open(
        chromium: &str,
        profile: &Path,
        url: &str,
        headless: bool,
    ) -> Result<Window, String> {
        Self::open_with(chromium, profile, url, headless, &[]).await
    }

    async fn open_with(
        chromium: &str,
        profile: &Path,
        url: &str,
        headless: bool,
        extra: &[&str],
    ) -> Result<Window, String> {
        std::fs::create_dir_all(profile).map_err(|e| e.to_string())?;
        let _ = std::fs::remove_file(profile.join("DevToolsActivePort"));
        let mut command = tokio::process::Command::new(chromium);
        command
            .arg(format!("--user-data-dir={}", profile.display()))
            .arg("--remote-debugging-port=0")
            .arg("--no-first-run")
            .arg("--no-default-browser-check")
            .arg("--new-window")
            .args(extra);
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
            port,
            page_session: None,
        };
        let version: Version = window.call("Browser.getVersion", NoParams {}, None).await?;
        window.identity.user_agent = version.user_agent;
        // Watch the page's requests for the client hints it sends.
        let targets: Targets = window.call("Target.getTargets", NoParams {}, None).await?;
        if let Some(page) = targets.target_infos.iter().find(|t| t.kind == "page") {
            let attached: Attached = window
                .call(
                    "Target.attachToTarget",
                    AttachToTarget {
                        target_id: &page.target_id,
                        flatten: true,
                    },
                    None,
                )
                .await?;
            let _: serde_json::Value = window
                .call("Network.enable", NoParams {}, Some(&attached.session_id))
                .await?;
            window.page_session = Some(attached.session_id);
        }
        Ok(window)
    }

    /// Phase 2 of the login: reads the `.tiktok.com` cookies and the
    /// browser's identity from a window opened headless on `about:blank`,
    /// without sending anything to TikTok. The client hints come from a
    /// request to the browser's own DevTools endpoint on 127.0.0.1, a secure
    /// context, so Chromium sends them there as it would to tiktok.com.
    /// `HeadlessChrome` is replaced by `Chrome` throughout.
    pub async fn read_profile(&mut self) -> Result<Jar, String> {
        let session = self
            .page_session
            .clone()
            .ok_or("the headless browser has no page")?;
        let url = format!("http://127.0.0.1:{}/json/version", self.port);
        let _: serde_json::Value = self
            .call(
                "Page.navigate",
                serde_json::json!({ "url": url }),
                Some(&session),
            )
            .await?;
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        loop {
            self.note_headers(|host| host.starts_with("127.0.0.1"));
            if !self.identity.client_hints.is_empty() {
                break;
            }
            match tokio::time::timeout_at(deadline, read(&mut self.socket)).await {
                Ok(Ok(incoming)) => {
                    if let (Some(method), Some(params)) = (incoming.method, incoming.params) {
                        self.events.push((method, params));
                    }
                }
                Ok(Err(e)) => return Err(e),
                Err(_) => return Err("the headless browser sent no client hints".to_owned()),
            }
        }
        self.identity.user_agent = unheadless(&self.identity.user_agent);
        for (_, value) in &mut self.identity.client_hints {
            *value = unheadless(value);
        }
        self.cookies().await
    }

    /// The window's `.tiktok.com` cookies now.
    async fn cookies(&mut self) -> Result<Jar, String> {
        let cookies: Cookies = self.call("Storage.getCookies", NoParams {}, None).await?;
        let mut jar = Jar::default();
        for c in cookies
            .cookies
            .into_iter()
            .filter(|c| c.domain.trim_start_matches('.').ends_with("tiktok.com"))
        {
            jar.insert(
                &c.domain,
                &c.name,
                &c.value,
                (c.expires > 0.0).then_some(c.expires as i64),
            );
        }
        Ok(jar)
    }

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
        read(&mut self.socket).await
    }

    /// Takes client hints from requests the page sent to a host `wanted`
    /// accepts.
    fn note_headers(&mut self, wanted: impl Fn(&str) -> bool) {
        for (method, params) in std::mem::take(&mut self.events) {
            if method != "Network.requestWillBeSentExtraInfo"
                || !self.identity.client_hints.is_empty()
            {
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
            let on_host = header(":authority")
                .or_else(|| header("host"))
                .is_some_and(|host| wanted(&host));
            if !on_host {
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
        self.note_headers(|host| host.ends_with("tiktok.com"));
        let Ok(jar) = self.cookies().await else {
            return Tick::Closed;
        };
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
        let _: Result<serde_json::Value, _> = self.call("Browser.close", NoParams {}, None).await;
        if tokio::time::timeout(Duration::from_secs(5), self.child.wait())
            .await
            .is_err()
        {
            let _ = self.child.kill().await;
            let _ = self.child.wait().await;
        }
    }
}

/// Finds one value in the page's IndexedDB databases, by its key.
const FIND_STORED: &str = r#"(async (wanted) => {
  const done = (r) => new Promise((ok, no) => { r.onsuccess = () => ok(r.result); r.onerror = () => no(r.error); });
  const found = wanted.map(() => null);
  for (const { name } of await indexedDB.databases()) {
    const db = await done(indexedDB.open(name));
    for (const store of db.objectStoreNames) {
      for (let i = 0; i < wanted.length; i++) {
        const objects = db.transaction(store).objectStore(store);
        const value = await done(objects.get(wanted[i])).catch(() => null);
        const text = typeof value === "string" ? value : value && value.value;
        if (typeof text === "string") found[i] = text;
      }
    }
    db.close();
  }
  return found;
})"#;

/// The values TikTok's page stored under `keys` in the login window's
/// profile. Works on a copy of the page's database alone (no cookies), in a
/// browser that can reach no host, so nothing is sent to TikTok.
pub async fn read_stored(
    chromium: &str,
    profile: &Path,
    keys: &[&str],
) -> Result<Vec<Option<String>>, String> {
    const DATABASE: &str = "Default/IndexedDB/https_www.tiktok.com_0.indexeddb.leveldb";
    wait_released(profile).await?;
    let copy = profile.with_file_name("browser-storage");
    let _ = std::fs::remove_dir_all(&copy);
    let copied = || -> std::io::Result<()> {
        std::fs::create_dir_all(copy.join(DATABASE))?;
        for file in std::fs::read_dir(profile.join(DATABASE))? {
            let file = file?;
            std::fs::copy(file.path(), copy.join(DATABASE).join(file.file_name()))?;
        }
        Ok(())
    };
    let result = match copied() {
        Ok(()) => read_copy(chromium, &copy, keys).await,
        Err(e) => Err(format!("the login window's storage: {e}")),
    };
    let released = wait_released(&copy).await;
    let _ = std::fs::remove_dir_all(&copy);
    released.and(result)
}

async fn read_copy(
    chromium: &str,
    profile: &Path,
    keys: &[&str],
) -> Result<Vec<Option<String>>, String> {
    let offline = "--host-resolver-rules=MAP * ~NOTFOUND , EXCLUDE 127.0.0.1";
    let mut window = Window::open_with(chromium, profile, "about:blank", true, &[offline]).await?;
    let read = tokio::time::timeout(Duration::from_secs(30), window.stored(keys)).await;
    window.close().await;
    read.map_err(|_| "reading the login window's storage took too long".to_owned())?
}

impl Window {
    /// Opens an empty page as www.tiktok.com, answered here, and reads its
    /// storage.
    async fn stored(&mut self, keys: &[&str]) -> Result<Vec<Option<String>>, String> {
        let session = self
            .page_session
            .clone()
            .ok_or("the headless browser has no page")?;
        let _: serde_json::Value = self
            .call("Fetch.enable", NoParams {}, Some(&session))
            .await?;
        // The navigation's answer comes only after its request is fulfilled,
        // so it is not waited for.
        self.next_id += 1;
        let navigate = Command {
            id: self.next_id,
            method: "Page.navigate",
            params: serde_json::json!({ "url": "https://www.tiktok.com/" }),
            session_id: Some(&session),
        };
        let navigation = self.next_id;
        let text = serde_json::to_string(&navigate).map_err(|e| e.to_string())?;
        self.socket
            .send(WsMessage::text(text))
            .await
            .map_err(|e| format!("DevTools: {e}"))?;
        loop {
            let incoming = self.read().await?;
            if incoming.id == Some(navigation) {
                break;
            }
            if incoming.method.as_deref() == Some("Fetch.requestPaused") {
                let request = incoming
                    .params
                    .as_ref()
                    .and_then(|p| p["requestId"].as_str())
                    .unwrap_or_default()
                    .to_owned();
                let answer =
                    serde_json::json!({ "requestId": request, "responseCode": 200, "body": "" });
                let _: serde_json::Value = self
                    .call("Fetch.fulfillRequest", answer, Some(&session))
                    .await?;
            }
        }
        let keys = serde_json::to_string(keys).map_err(|e| e.to_string())?;
        let script = serde_json::json!({
            "expression": format!("{FIND_STORED}({keys})"), "awaitPromise": true, "returnByValue": true,
        });
        let answer: serde_json::Value = self
            .call("Runtime.evaluate", script, Some(&session))
            .await?;
        serde_json::from_value(answer["result"]["value"].clone())
            .map_err(|_| "the login window's storage could not be read".to_owned())
    }
}
