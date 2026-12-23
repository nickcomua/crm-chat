//! Login, one state machine for every network (decision 5).
//!
//! [`Network::begin_login`](crate::Network::begin_login) starts a login
//! with a [`LoginMethod`] and answers an
//! [`AuthStep`](crm_chat_core::AuthStep): a QR link, a code wanted (from an
//! e-mail too), an e-mail address wanted, a password wanted, a page to open in a window of its own, an emoji to
//! pick on the phone, or done.
//! [`Network::submit`](crate::Network::submit) answers a code, an
//! e-mail address or a password with a [`LoginInput`], and [`Network::poll`](crate::Network::poll) says
//! where a QR or window login stands. A network whose login is its own web
//! page (Messenger, Instagram, TikTok) answers `AuthStep::Window`; the shell
//! opens [`LoginPage`] and hands what the window holds to
//! [`Network::finish_window`](crate::Network::finish_window) as a
//! [`WindowLogin`] until the network says the person is in, or that it goes
//! on without the window: Google Messages answers `AuthStep::Emoji` then,
//! first with no emoji while the phone has not answered, and `poll` says
//! the rest. WhatsApp, asked with a phone number, answers
//! `AuthStep::PairCode`: a code to type in its app there.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// How a login starts. The page asks for what the network offers
/// (`web/src/networkLogin.ts`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "_tag")]
pub enum LoginMethod {
    /// A QR code to scan with the network's app (Telegram, WhatsApp,
    /// Discord).
    Qr,
    /// A phone number; the network then wants a code (Telegram), or gives
    /// one to type on that phone (WhatsApp, `LoginKind::PairCode`).
    Phone { phone: String },
    /// The network's own login page in a window of the shell (Messenger,
    /// Instagram, TikTok).
    Window,
    /// Keys the network's own site gave the person for this app (Slack); or a
    /// login the person made in their own browser and pasted
    /// ([`paste`](crate::paste)): its text, then this device's time zone.
    Keys { keys: Keys },
}

/// Keys as the person pasted them, in any order. They act as the person, so
/// they never show in a log.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Keys(pub Vec<String>);

impl std::fmt::Debug for Keys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} keys", self.0.len())
    }
}

/// A way an account logs in, as the vocabulary names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LoginKind {
    /// [`LoginMethod::Qr`] (`loginQr`).
    Qr,
    /// [`LoginMethod::Phone`], then a code (`loginCode`).
    Code,
    /// [`LoginMethod::Phone`], then a code to type on the phone
    /// (`loginPairCode`).
    PairCode,
    /// A password after the code (`loginPassword`).
    Password,
    /// [`LoginMethod::Window`] (`loginWindow`).
    Window,
    /// [`LoginMethod::Keys`] (`loginKeys`).
    Keys,
}

/// What the person typed for the step the network asked for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "_tag")]
pub enum LoginInput {
    /// The code for `AuthStep::Code` and `AuthStep::EmailCode`.
    Code { code: String },
    /// The address for `AuthStep::Email`, where the network sends its codes
    /// from then on (Telegram).
    Email { address: String },
    /// The password for `AuthStep::Password` (Telegram's two-step
    /// verification).
    Password { password: String },
}

/// The page a window login opens, and what the shell reads from it for
/// [`WindowLogin`]. Decided while building, open to review: the shells'
/// login windows (`desktop/src/*_login.rs`) keep the URL and checks in
/// code today.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginPage {
    /// Where the window opens.
    pub url: String,
    /// The sites whose cookies the window hands over (`facebook.com`).
    pub cookie_sites: Vec<String>,
    /// Keys of the page's own storage to read and hand over in
    /// [`WindowLogin::stored`] (TikTok's signing keys); usually none.
    pub storage: Vec<String>,
}

/// A cookie from the login window, as the browser holds it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowCookie {
    pub name: String,
    pub value: String,
    /// `.facebook.com` for a domain cookie, `www.facebook.com` for a host
    /// one.
    pub domain: String,
    pub path: String,
    /// Unix seconds; `None` for a session cookie.
    pub expires: Option<i64>,
    pub secure: bool,
    pub http_only: bool,
}

/// The browser the login window is, so later requests present the same
/// one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserIdentity {
    pub user_agent: String,
    /// Client hint headers as the browser sent them (`sec-ch-ua`, …);
    /// empty for a browser without client hints (WebKit).
    pub client_hints: Vec<(String, String)>,
    pub accept_language: String,
    /// The browser's IANA time zone (`Europe/Amsterdam`), which TikTok
    /// signs with; empty when unknown.
    pub time_zone: String,
}

/// What a login window holds, for
/// [`Network::finish_window`](crate::Network::finish_window).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowLogin {
    /// Where the window is now: the network tells a finished login from one
    /// still on its login or checkpoint pages.
    pub url: String,
    /// The window's cookies for [`LoginPage::cookie_sites`].
    pub cookies: Vec<WindowCookie>,
    pub identity: BrowserIdentity,
    /// The values of [`LoginPage::storage`] the page has stored, by key.
    pub stored: BTreeMap<String, String>,
    /// The network has waited long enough for `stored` (TikTok's key can
    /// come late): finish without what is missing.
    pub late: bool,
}

#[cfg(test)]
mod tests {
    use super::{Keys, LoginInput, LoginMethod};

    #[test]
    fn methods_and_inputs_decode_as_the_page_sends_them() {
        let method: LoginMethod =
            serde_json::from_str(r#"{"_tag":"Phone","phone":"+31600000000"}"#).expect("decodes");
        assert_eq!(
            method,
            LoginMethod::Phone {
                phone: "+31600000000".into()
            }
        );
        let qr: LoginMethod = serde_json::from_str(r#"{"_tag":"Qr"}"#).expect("decodes");
        assert_eq!(qr, LoginMethod::Qr);
        let keys: LoginMethod =
            serde_json::from_str(r#"{"_tag":"Keys","keys":["secret"]}"#).expect("decodes");
        assert!(!format!("{keys:?}").contains("secret"));
        assert_eq!(
            keys,
            LoginMethod::Keys {
                keys: Keys(vec!["secret".into()])
            }
        );
        let input: LoginInput =
            serde_json::from_str(r#"{"_tag":"Code","code":"12345"}"#).expect("decodes");
        assert_eq!(
            input,
            LoginInput::Code {
                code: "12345".into()
            }
        );
    }
}
