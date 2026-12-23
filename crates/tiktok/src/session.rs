//! What an account keeps between runs, in one JSON file in the account's
//! directory: the browser identity, TikTok's cookies (the login is the
//! `sessionid` cookie), who the account is, and the sync cursors.

use crate::error::{Error, Result};
use crate::guard::Guard;
use crate::web::{Browser, Jar};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const FILE: &str = "session.json";

/// The logged-in TikTok user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Me {
    pub user_id: String,
    pub unique_id: String,
    pub nickname: String,
    #[serde(default)]
    pub sec_uid: String,
}

/// Where the account's IM servers are (from the page's `api-domains`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Domains {
    pub im_api: String,
    pub im_frontier: String,
}

impl Default for Domains {
    fn default() -> Self {
        Domains {
            im_api: "https://im-api.tiktok.com".into(),
            im_frontier: "wss://im-ws.tiktok.com/ws/v2".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    pub browser: Browser,
    pub cookies: Jar,
    pub me: Me,
    #[serde(default)]
    pub domains: Domains,
    /// The newest message cursor seen, per inbox (0 dialogs, 1 groups,
    /// 3 requests); sync resumes from here.
    #[serde(default)]
    pub cursors: BTreeMap<i32, i64>,
    /// Signs sent messages, when the login gave a key and ticket for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guard: Option<Guard>,
}

pub fn path(dir: &Path) -> PathBuf {
    dir.join(FILE)
}

/// Writes `name` in `dir` whole or not at all, readable only by this user.
/// Who writes a state that others change meanwhile holds its lock.
pub(crate) fn write_private(dir: &Path, name: &str, bytes: &[u8]) -> Result<()> {
    Ok(crm_chat_network::whole::write(&dir.join(name), bytes)?)
}

impl Session {
    pub fn load(dir: &Path) -> Result<Session> {
        let path = path(dir);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(Error::NoSession),
            Err(e) => return Err(e.into()),
        };
        Ok(serde_json::from_str(&text)?)
    }

    /// Writes the file, readable only by this user: it holds the login.
    pub fn save(&self, dir: &Path) -> Result<()> {
        std::fs::create_dir_all(dir)?;
        write_private(dir, FILE, serde_json::to_string_pretty(self)?.as_bytes())
    }

    pub fn remove(dir: &Path) -> Result<()> {
        match std::fs::remove_file(path(dir)) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_and_loads() {
        let dir =
            std::env::temp_dir().join(format!("crm-chat-tiktok-session-{}", std::process::id()));
        let mut jar = Jar::default();
        jar.set("tiktok.com", "sessionid", "abc");
        let session = Session {
            browser: Browser::new("UTC"),
            cookies: jar,
            me: Me {
                user_id: "1".into(),
                unique_id: "me".into(),
                nickname: "Me".into(),
                sec_uid: String::new(),
            },
            domains: Domains::default(),
            cursors: [(0, 42)].into_iter().collect(),
            guard: None,
        };
        session.save(&dir).unwrap();
        assert_eq!(Session::load(&dir).unwrap(), session);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(path(&dir)).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        Session::remove(&dir).unwrap();
        assert!(matches!(Session::load(&dir), Err(Error::NoSession)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn saves_side_by_side_work_and_a_failed_one_leaves_the_old_file() {
        let dir =
            std::env::temp_dir().join(format!("crm-chat-tiktok-saves-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // As `Live::save_session` and `Live::save` do: the state's lock is
        // held over the write.
        let state = std::sync::Mutex::new(0);
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    for _ in 0..10 {
                        let mut state = state.lock().unwrap();
                        *state += 1;
                        write_private(&dir, FILE, state.to_string().as_bytes()).unwrap();
                    }
                });
            }
        });
        assert_eq!(std::fs::read_to_string(path(&dir)).unwrap(), "80");
        let taken = dir.join(format!("{FILE}.{}.tmp", std::process::id()));
        std::fs::create_dir(&taken).unwrap();
        assert!(write_private(&dir, FILE, b"new").is_err());
        assert_eq!(std::fs::read_to_string(path(&dir)).unwrap(), "80");
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(write_private(&dir, FILE, b"new").is_err());
        assert!(!dir.exists());
    }
}
