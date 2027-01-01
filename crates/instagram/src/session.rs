//! One account's saved login: the cookies and the browser they came from.
//! Kept as `session.json` in the account's directory, readable by this
//! user only. Same shape as Messenger's `Session`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::meta::cookies::{Cookie, CookieJar};
use crate::meta::http::BrowserIdentity;
use crate::Error;

/// The cookies Instagram knows a browser by, whoever is logged in there.
pub const DEVICE_COOKIES: &[&str] = &["datr", "mid", "ig_did"];

/// Cookies an Instagram web session cannot work without: the session,
/// the anti-forgery token the requests repeat, and the user id.
pub const REQUIRED_COOKIES: &[&str] = &["sessionid", "csrftoken", "ds_user_id"];

/// The saved login of one Instagram account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    /// Instagram's user id (the `ds_user_id` cookie).
    pub user_id: String,
    pub cookies: CookieJar,
    pub identity: BrowserIdentity,
}

pub(crate) const FILE: &str = "session.json";

impl Session {
    /// A session from a browser's cookies. Fails without the cookies a
    /// logged-in browser always has (`REQUIRED_COOKIES`).
    pub fn from_cookies(cookies: CookieJar, mut identity: BrowserIdentity) -> Result<Self, Error> {
        cookies.require(REQUIRED_COOKIES)?;
        identity.repair();
        let user_id = cookies.get("ds_user_id").unwrap_or_default().to_owned();
        Ok(Self {
            user_id,
            cookies,
            identity,
        })
    }

    pub fn path(dir: &Path) -> PathBuf {
        dir.join(FILE)
    }

    /// The saved session in `dir`, if there is one.
    pub fn load(dir: &Path) -> Result<Option<Self>, Error> {
        let mut session: Option<Self> = crate::store::read_json(&Self::path(dir))?;
        if let Some(session) = session.as_mut() {
            // Saved before the hints were made per version: made again.
            session.identity.repair();
        }
        Ok(session)
    }

    /// The cookies Instagram knows this device by (`DEVICE_COOKIES`), without
    /// the login.
    pub fn device_cookies(&self) -> Vec<Cookie> {
        self.cookies
            .cookies()
            .iter()
            .filter(|cookie| DEVICE_COOKIES.contains(&cookie.name.as_str()))
            .cloned()
            .collect()
    }

    /// Writes the session, readable by this user only.
    pub fn save(&self, dir: &Path) -> Result<(), Error> {
        std::fs::create_dir_all(dir)
            .map_err(|e| crate::Error::Io(format!("{}: {e}", dir.display())))?;
        crate::store::write_private(&Self::path(dir), &self.bytes())
    }

    /// The file's content.
    pub(crate) fn bytes(&self) -> Vec<u8> {
        serde_json::to_vec_pretty(self).expect("a session serializes")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_device_cookies_leave_the_login_out() {
        let jar = CookieJar::import(r#"{"sessionid":"s","csrftoken":"c","ds_user_id":"1001","mid":"m","ig_did":"d","datr":"t"}"#, ".instagram.com").unwrap();
        let session = Session::from_cookies(jar, BrowserIdentity::default()).unwrap();
        let mut names: Vec<String> = session
            .device_cookies()
            .into_iter()
            .map(|cookie| cookie.name)
            .collect();
        names.sort();
        assert_eq!(names, ["datr", "ig_did", "mid"]);
    }

    #[test]
    fn saves_and_loads_privately() {
        let dir =
            std::env::temp_dir().join(format!("crm-chat-ig-session-{}", uuid::Uuid::new_v4()));
        assert_eq!(Session::load(&dir).unwrap(), None);
        let cookies = CookieJar::import(
            r#"{"sessionid":"s","csrftoken":"c","ds_user_id":"42"}"#,
            ".instagram.com",
        )
        .unwrap();
        let session = Session::from_cookies(cookies, BrowserIdentity::default()).unwrap();
        assert_eq!(session.user_id, "42");
        session.save(&dir).unwrap();
        assert_eq!(Session::load(&dir).unwrap(), Some(session));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(Session::path(&dir))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn refuses_a_logged_out_browser() {
        let cookies =
            CookieJar::import(r#"{"csrftoken":"c","mid":"m"}"#, ".instagram.com").unwrap();
        assert!(Session::from_cookies(cookies, BrowserIdentity::default()).is_err());
    }
}
