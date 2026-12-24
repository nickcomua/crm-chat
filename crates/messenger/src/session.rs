//! One account's saved login: the cookies and the browser they came from.
//! Kept as `session.json` in the account's directory.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::meta::cookies::{Cookie, CookieJar};
use crate::meta::http::BrowserIdentity;
use crate::Error;

/// The cookies Facebook knows a browser by, whoever is logged in there.
pub const DEVICE_COOKIES: &[&str] = &["datr"];

/// The saved login of one Messenger account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    /// The Facebook user id (the `c_user` cookie).
    pub user_id: String,
    pub cookies: CookieJar,
    pub identity: BrowserIdentity,
}

pub(crate) const FILE: &str = "session.json";

impl Session {
    /// A session from a browser's cookies. Fails without the two cookies a
    /// logged-in browser always has: `c_user` and `xs`.
    pub fn from_cookies(cookies: CookieJar, mut identity: BrowserIdentity) -> Result<Self, Error> {
        identity.repair();
        let user_id = cookies
            .get("c_user")
            .ok_or_else(|| Error::Session("no c_user cookie: not logged in".to_owned()))?
            .to_owned();
        if cookies.get("xs").is_none() {
            return Err(Error::Session("no xs cookie: not logged in".to_owned()));
        }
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
        match std::fs::read(Self::path(dir)) {
            Ok(bytes) => serde_json::from_slice::<Self>(&bytes)
                .map(|mut session| {
                    // Saved before the hints were made per version: made again.
                    session.identity.repair();
                    Some(session)
                })
                .map_err(|e| Error::Session(format!("{}: {e}", Self::path(dir).display()))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(Error::Io(format!("{}: {e}", Self::path(dir).display()))),
        }
    }

    /// The cookies Facebook knows this device by (`DEVICE_COOKIES`), without
    /// the login.
    pub fn device_cookies(&self) -> Vec<Cookie> {
        self.cookies
            .cookies()
            .iter()
            .filter(|cookie| DEVICE_COOKIES.contains(&cookie.name.as_str()))
            .cloned()
            .collect()
    }

    /// Writes a new login, readable by this user only.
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
