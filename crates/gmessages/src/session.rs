//! What a pairing leaves on this device, in `session.json`; the cookies of
//! one through a Google account are beside it, in `google.json`.

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use crm_chat_network::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::crypto::{Keys, RenewalKey};
use crate::pblite;
use crate::wire;

pub const FILE: &str = "session.json";
/// Google's cookies, as `crates/web-session` keeps them.
pub const COOKIES: &str = "google.json";
/// The network a pairing through a Google account is on.
pub const BY_ACCOUNT: &str = "GDitto";
/// A login is renewed this long before it runs out, in milliseconds.
const EARLY: i64 = 60 * 60 * 1000;
/// How long a login lasts when the relay does not say, in microseconds.
const DAY: i64 = 24 * 60 * 60 * 1_000_000;

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(0))
}

/// One end of a pairing, as the relay names it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    pub user: i64,
    pub source: String,
    pub network: String,
}

impl Device {
    pub fn pblite(&self) -> Value {
        json!([self.user.to_string(), self.source, self.network])
    }

    pub fn wire(&self) -> wire::Device {
        wire::Device {
            user: self.user,
            source: self.source.clone(),
            network: self.network.clone(),
        }
    }
}

impl From<wire::Device> for Device {
    fn from(device: wire::Device) -> Self {
        Self {
            user: device.user,
            source: device.source,
            network: device.network,
        }
    }
}

/// What a pairing through a Google account has more than one by QR code.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ByAccount {
    /// The phone's registration with the relay: requests go to it.
    pub registration: String,
    /// The pairing's name on the phone.
    pub attempt: String,
    /// The Google account and the phone, for telling whose login this is.
    pub user: String,
}

#[derive(Serialize, Deserialize)]
struct Saved {
    aes: String,
    hmac: String,
    renewal: String,
    token: String,
    token_until: i64,
    token_life: i64,
    browser: Device,
    phone: Device,
    /// Absent in a pairing by QR code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    account: Option<ByAccount>,
}

#[derive(Clone)]
pub struct Session {
    pub keys: Keys,
    pub renewal: RenewalKey,
    /// What the relay knows this login by.
    pub token: Vec<u8>,
    /// Until when, in Unix milliseconds.
    pub token_until: i64,
    /// How long it was given for, in microseconds.
    pub token_life: i64,
    /// This app.
    pub browser: Device,
    pub phone: Device,
    pub account: Option<ByAccount>,
}

impl Session {
    pub fn new() -> Self {
        Self {
            keys: Keys::new(),
            renewal: RenewalKey::new(),
            token: Vec::new(),
            token_until: 0,
            token_life: 0,
            browser: Device::default(),
            phone: Device::default(),
            account: None,
        }
    }

    /// The network the relay is told where it wants one; none for a pairing
    /// by QR code.
    pub fn network(&self) -> &'static str {
        if self.account.is_some() {
            BY_ACCOUNT
        } else {
            ""
        }
    }

    pub fn set_token(&mut self, token: Vec<u8>, life: i64) {
        self.token = token;
        self.token_life = if life > 0 { life } else { DAY };
        self.token_until = now() + self.token_life / 1000;
    }

    pub fn wants_renewal(&self) -> bool {
        self.token_until - now() < EARLY
    }

    pub fn save(&self, dir: &std::path::Path) -> Result<()> {
        let saved = Saved {
            aes: BASE64.encode(self.keys.aes),
            hmac: BASE64.encode(self.keys.hmac),
            renewal: BASE64.encode(self.renewal.to_bytes()),
            token: BASE64.encode(&self.token),
            token_until: self.token_until,
            token_life: self.token_life,
            browser: self.browser.clone(),
            phone: self.phone.clone(),
            account: self.account.clone(),
        };
        crm_chat_account_kit::files::write_json(dir, FILE, &saved)
    }

    pub fn load(dir: &std::path::Path) -> Result<Self> {
        let unreadable = || Error::new("The saved pairing cannot be read. Pair again");
        let saved: Saved =
            crm_chat_account_kit::files::read_json(dir, FILE)?.ok_or_else(unreadable)?;
        let key = |text: &str| -> Result<[u8; 32]> {
            pblite::read_bytes(&Value::from(text))
                .try_into()
                .map_err(|_| unreadable())
        };
        Ok(Self {
            keys: Keys {
                aes: key(&saved.aes)?,
                hmac: key(&saved.hmac)?,
            },
            renewal: RenewalKey::from_bytes(&key(&saved.renewal)?).ok_or_else(unreadable)?,
            token: BASE64.decode(&saved.token).map_err(|_| unreadable())?,
            token_until: saved.token_until,
            token_life: saved.token_life,
            browser: saved.browser,
            phone: saved.phone,
            account: saved.account,
        })
    }
}
