use crm_chat_chrome_net::wreq;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Captcha challenge returned by Discord on protected endpoints (`400 Bad Request`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptchaChallenge {
    #[serde(default)]
    pub captcha_key: Vec<String>,
    #[serde(default)]
    pub captcha_service: Option<String>,
    #[serde(default)]
    pub captcha_sitekey: Option<String>,
    #[serde(default)]
    pub captcha_rqdata: Option<String>,
    #[serde(default)]
    pub captcha_rqtoken: Option<String>,
    #[serde(default)]
    pub captcha_session_id: Option<String>,
}

/// Errors produced by `crm-chat-discord`.
#[derive(Debug, Error)]
pub enum Error {
    #[error("HTTP transport error: {0}")]
    Http(#[from] wreq::Error),

    /// Nothing of the request left this device: it may be sent again.
    #[error("Discord cannot be reached: {0}")]
    Unreachable(String),

    #[error("Discord API error (HTTP {status}, code {code:?}): {message}")]
    Api {
        status: u16,
        code: Option<u64>,
        message: String,
        retry_after: Option<f64>,
    },

    /// Only this request's failure: the person does it in Discord itself.
    /// Never answered, and never asked again by the app.
    #[error("Discord asks for a captcha for this. Do it in Discord itself.")]
    CaptchaRequired(Box<CaptchaChallenge>),

    /// Discord wants the person to do something (verify the account, agree
    /// to new terms) before the account goes on: its name for it.
    #[error("Discord wants you to confirm something on its own site first")]
    ActionRequired(String),

    #[error("Discord rejected authentication: {0}")]
    Unauthorized(String),

    /// Discord's edge refuses this connection, whatever is asked
    /// (`refused.rs`): nothing is asked for `wait`.
    #[error(
        "Discord refused this connection. A VPN or the network you are on can be the reason. Try again in {}.",
        crate::refused::minutes(*wait)
    )]
    EdgeRefused { wait: std::time::Duration },

    #[error("Discord/Cloudflare rejected the request (HTTP {status}): {detail}")]
    TlsOrCloudflareRejected { status: u16, detail: String },

    #[error("Gateway error: {0}")]
    Gateway(String),

    #[error("Remote auth error: {0}")]
    RemoteAuth(String),

    #[error("Cryptography error: {0}")]
    Crypto(String),

    #[error("Session storage error: {0}")]
    Storage(String),

    /// In words for the person.
    #[error("{0}")]
    Told(String),

    #[error("Protocol error: {0}")]
    Protocol(String),

    #[error("Invalid input: {0}")]
    InvalidInput(String),

    #[error("Media error: {0}")]
    Media(String),
}

impl Error {
    /// The error of a request that got no answer.
    pub(crate) fn unanswered(error: wreq::Error) -> Self {
        if error.is_connect() {
            Self::Unreachable(error.to_string())
        } else {
            Self::Http(error)
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;
