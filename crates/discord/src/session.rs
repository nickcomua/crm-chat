//! Account session persistence in a caller-supplied directory (never inside the repo).

use std::collections::BTreeMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::files;
use crate::properties::{HeartbeatSession, WebIdentity, FALLBACK_CLIENT_BUILD_NUMBER};

pub(crate) const SESSION_FILE: &str = "session.json";
/// There while the account stays hidden ([`SessionStore::hidden`]).
const HIDDEN_FILE: &str = "hidden";
/// Refresh cached `client_build_number` after 24 hours.
pub const BUILD_NUMBER_TTL_SECS: u64 = 24 * 60 * 60;

/// Persisted state for one logged-in Discord account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    /// Raw Discord user token (never prefixed with `Bot ` or `Bearer `).
    pub token: String,
    pub user_id: String,
    pub username: String,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub avatar_hash: Option<String>,
    /// Pre-auth `X-Fingerprint` from `/api/v9/experiments`, if captured.
    #[serde(default)]
    pub fingerprint: Option<String>,
    /// Persisted Discord/Cloudflare cookies (`__dcfduid`, `__sdcfduid`, `_cfuvid`, etc.).
    #[serde(default)]
    pub cookies: BTreeMap<String, String>,
    /// Last discovered web `client_build_number`.
    #[serde(default = "default_build_number")]
    pub client_build_number: u64,
    /// Unix seconds when `client_build_number` was last refreshed.
    #[serde(default)]
    pub build_number_fetched_at: u64,
    /// Preferred locale for `X-Discord-Locale` / `system_locale`.
    #[serde(default = "default_locale")]
    pub locale: String,
    /// Preferred timezone for `X-Discord-Timezone`.
    #[serde(default = "default_timezone")]
    pub timezone: String,
    /// Last `token` returned by `POST /channels/{id}/messages/{mid}/ack`.
    #[serde(default)]
    pub ack_token: Option<String>,
    /// Last Gateway session id for potential resume.
    #[serde(default)]
    pub gateway_session_id: Option<String>,
    /// Last Gateway resume URL provided in `READY`.
    #[serde(default)]
    pub resume_gateway_url: Option<String>,
    /// The browser this account's client is (User-Agent, client hints),
    /// the same on every request and after every restart.
    #[serde(default)]
    pub identity: WebIdentity,
    /// `X-Installation-ID`, from `/experiments`' `installation`.
    #[serde(default)]
    pub installation_id: Option<String>,
    /// The `client_heartbeat_session_id` in use.
    #[serde(default)]
    pub heartbeat_session: Option<HeartbeatSession>,
    /// READY's and `AUTH_SESSION_CHANGE`'s `auth_session_id_hash`: which of
    /// the account's logins this token belongs to.
    #[serde(default)]
    pub auth_session_id_hash: Option<String>,
}

fn default_build_number() -> u64 {
    FALLBACK_CLIENT_BUILD_NUMBER
}

fn default_locale() -> String {
    "en-US".to_owned()
}

fn default_timezone() -> String {
    "UTC".to_owned()
}

impl Session {
    /// Creates a new session after login.
    pub fn new(
        token: String,
        user_id: String,
        username: String,
        display_name: Option<String>,
        avatar_hash: Option<String>,
        client_build_number: u64,
    ) -> Self {
        Self {
            token,
            user_id,
            username,
            display_name,
            avatar_hash,
            fingerprint: None,
            cookies: BTreeMap::new(),
            client_build_number,
            build_number_fetched_at: now_unix_secs(),
            locale: default_locale(),
            timezone: default_timezone(),
            ack_token: None,
            gateway_session_id: None,
            resume_gateway_url: None,
            identity: WebIdentity::default(),
            installation_id: None,
            heartbeat_session: None,
            auth_session_id_hash: None,
        }
    }

    /// Returns whether the cached `client_build_number` should be refreshed.
    pub fn needs_build_number_refresh(&self) -> bool {
        let now = now_unix_secs();
        self.build_number_fetched_at == 0
            || now.saturating_sub(self.build_number_fetched_at) >= BUILD_NUMBER_TTL_SECS
    }

    /// The `client_heartbeat_session_id` to send now, renewed as the web
    /// client renews it (30 minutes after its last use).
    pub fn use_heartbeat_session(&mut self) -> String {
        let session = HeartbeatSession::at(self.heartbeat_session.as_ref(), now_unix_ms());
        let id = session.uuid.clone();
        self.heartbeat_session = Some(session);
        id
    }

    /// The properties this account's client sends now (`X-Super-Properties`
    /// and IDENTIFY's `properties`).
    pub fn client_properties(&mut self) -> crate::properties::ClientProperties {
        let heartbeat = self.use_heartbeat_session();
        crate::properties::ClientProperties::new(
            &self.identity,
            self.client_build_number,
            &self.locale,
            Some(&heartbeat),
        )
    }

    /// Records cookies parsed from HTTP `Set-Cookie` response headers.
    pub fn absorb_set_cookie(&mut self, header_value: &str) {
        if let Some(pair) = header_value.split(';').next() {
            if let Some((name, value)) = pair.split_once('=') {
                let name = name.trim();
                let value = value.trim();
                if !name.is_empty() && !value.is_empty() {
                    self.cookies.insert(name.to_owned(), value.to_owned());
                }
            }
        }
    }

    /// Formats the `Cookie` header value if any cookies are stored.
    pub fn cookie_header(&self) -> Option<String> {
        if self.cookies.is_empty() {
            return None;
        }
        let joined = self
            .cookies
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("; ");
        Some(joined)
    }
}

/// Whether the accounts stay hidden, by their directory, where the file does
/// not say it (yet): ghost mode holds also where the disk is full.
fn not_kept() -> MutexGuard<'static, BTreeMap<PathBuf, bool>> {
    static NOT_KEPT: Mutex<BTreeMap<PathBuf, bool>> = Mutex::new(BTreeMap::new());
    NOT_KEPT.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Manages session persistence on disk inside a caller-chosen directory.
#[derive(Debug, Clone)]
pub struct SessionStore {
    dir: PathBuf,
}

impl SessionStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn session_path(&self) -> PathBuf {
        self.dir.join(SESSION_FILE)
    }

    /// Whether the account stays hidden: it is then on the Gateway as
    /// invisible. Kept beside the session, for the next start.
    pub fn hidden(&self) -> bool {
        let not_kept = not_kept().get(&self.dir).copied();
        not_kept.unwrap_or_else(|| self.dir.join(HIDDEN_FILE).exists())
    }

    /// Whether the account stays hidden from now on, in the running app:
    /// [`keep_hidden`](Self::keep_hidden) keeps it. Answers whether that
    /// changed.
    pub fn hide(&self, hidden: bool) -> bool {
        let mut not_kept = not_kept();
        let kept = self.dir.join(HIDDEN_FILE).exists();
        let before = not_kept.insert(self.dir.clone(), hidden);
        before.unwrap_or(kept) != hidden
    }

    /// Keeps it for the next start. Where that fails it holds until the app
    /// is closed, and the next call tries again.
    pub async fn keep_hidden(&self) -> Result<()> {
        static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
        // Two at once could end in either order.
        let _one = ONE.lock().await;
        let path = self.dir.join(HIDDEN_FILE);
        loop {
            let Some(hidden) = not_kept().get(&self.dir).copied() else {
                return Ok(());
            };
            if path.exists() != hidden {
                let kept = if hidden {
                    tokio::fs::write(&path, b"").await
                } else {
                    tokio::fs::remove_file(&path).await
                };
                kept.map_err(|err| Error::Storage(format!("write {}: {err}", path.display())))?;
            }
            // Changed again meanwhile: that is to be kept.
            let mut not_kept = not_kept();
            if not_kept.get(&self.dir) == Some(&hidden) {
                not_kept.remove(&self.dir);
                return Ok(());
            }
        }
    }

    /// The account is removed: one that comes back starts anew.
    pub(crate) fn forget_hidden(&self) {
        not_kept().remove(&self.dir);
    }

    /// Loads an existing session from disk. Returns `Ok(None)` if not logged in yet.
    pub async fn load(&self) -> Result<Option<Session>> {
        let path = self.session_path();
        match tokio::fs::read(&path).await {
            Ok(bytes) => {
                let mut session: Session = serde_json::from_slice(&bytes).map_err(|err| {
                    Error::Storage(format!("parse session {}: {err}", path.display()))
                })?;
                // A presented Chrome updates as Chrome does; the change is
                // saved with the session's next save.
                session.identity.follow_chrome();
                Ok(Some(session))
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(err) => Err(Error::Storage(format!(
                "read session {}: {err}",
                path.display()
            ))),
        }
    }

    /// Atomically saves the session to disk with restricted file permissions (`0600` on Unix).
    /// A new login: its folder is made when it is not there.
    pub async fn save(&self, session: &Session) -> Result<()> {
        tokio::fs::create_dir_all(&self.dir)
            .await
            .map_err(|err| Error::Storage(format!("create {}: {err}", self.dir.display())))?;

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ =
                tokio::fs::set_permissions(&self.dir, std::fs::Permissions::from_mode(0o700)).await;
        }

        self.save_newest(async { Some(session.clone()) }).await
    }

    /// Saves the session of an account that is here, as it is once the savers
    /// before are done: an older one never takes the place of a renewed
    /// token. An account removed meanwhile does not come back by it.
    pub async fn save_newest(&self, session: impl Future<Output = Option<Session>>) -> Result<()> {
        let path = self.session_path();
        let bytes = async {
            let session = session.await?;
            Some(serde_json::to_vec_pretty(&session).expect("a session serializes"))
        };
        files::write_whole(&path, bytes)
            .await
            .map_err(|err| Error::Storage(format!("save {}: {err}", path.display())))
    }

    /// Removes the stored session file, if present.
    pub async fn clear(&self) -> Result<()> {
        let path = self.session_path();
        match tokio::fs::remove_file(&path).await {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(Error::Storage(format!("remove {}: {err}", path.display()))),
        }
    }
}

pub fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn roundtrips_session_and_cookies() {
        let dir = std::env::temp_dir().join(format!(
            "crm-chat-discord-session-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let store = SessionStore::new(&dir);
        assert!(store.load().await.unwrap().is_none());

        let mut session = Session::new(
            "test-token-value".into(),
            "123456789".into(),
            "alice".into(),
            Some("Alice".into()),
            Some("a_hash".into()),
            365_000,
        );
        session.absorb_set_cookie("__dcfduid=abc123; Path=/; HttpOnly; Secure");
        session.absorb_set_cookie("__sdcfduid=def456; Path=/; HttpOnly; Secure");
        assert_eq!(
            session.cookie_header().as_deref(),
            Some("__dcfduid=abc123; __sdcfduid=def456")
        );

        store.save(&session).await.unwrap();
        let loaded = store.load().await.unwrap().expect("saved session");
        assert_eq!(loaded, session);

        store.clear().await.unwrap();
        assert!(store.load().await.unwrap().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn hidden_holds_where_it_cannot_be_kept() {
        let dir =
            std::env::temp_dir().join(format!("crm-chat-discord-hidden-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // No folder: nothing can be written there.
        let store = SessionStore::new(&dir);
        assert!(!store.hidden());
        assert!(store.hide(true));
        assert!(store.keep_hidden().await.is_err());
        assert!(SessionStore::new(&dir).hidden(), "for the whole app");
        assert!(!store.hide(true), "as before");

        // Kept once that works.
        std::fs::create_dir_all(&dir).unwrap();
        store.keep_hidden().await.unwrap();
        assert!(dir.join(HIDDEN_FILE).exists() && not_kept().get(&dir).is_none());
        assert!(store.hidden());

        // Shown again, though the file cannot be removed: it is a folder.
        std::fs::remove_file(dir.join(HIDDEN_FILE)).unwrap();
        std::fs::create_dir(dir.join(HIDDEN_FILE)).unwrap();
        assert!(store.hide(false));
        assert!(store.keep_hidden().await.is_err());
        assert!(!store.hidden());
        std::fs::remove_dir(dir.join(HIDDEN_FILE)).unwrap();
        store.keep_hidden().await.unwrap();
        assert!(!store.hidden());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Marking chats read and the Gateway renewing the token save at once.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_renewed_token_outlives_saves_from_another_side() {
        let dir = std::env::temp_dir().join(format!(
            "crm-chat-discord-session-sides-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let store = SessionStore::new(&dir);
        let session = Session::new("t0".into(), "1".into(), "ann".into(), None, None, 1);
        store.save(&session).await.unwrap();
        let rest = crate::rest::RestClient::with_session(session).unwrap();
        for round in 1..=20 {
            let token = format!("t{round}");
            let savers: Vec<_> = (0..8)
                .map(|at| {
                    let (rest, store, token) = (rest.clone(), store.clone(), token.clone());
                    tokio::spawn(async move {
                        if at == 4 {
                            rest.update_session(|session| session.token = token).await;
                        }
                        rest.keep_session(&store).await
                    })
                })
                .collect();
            for saver in savers {
                saver.await.unwrap().expect("saved");
            }
            let kept = store.load().await.unwrap().expect("a session");
            assert_eq!(kept.token, token);
        }

        // The account is removed: a late save does not bring its login back.
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(rest.keep_session(&store).await.is_err());
        assert!(!dir.exists());
    }
}
