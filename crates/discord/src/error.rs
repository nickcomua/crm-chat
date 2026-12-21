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

    #[error("Discord API error (HTTP {status}, code {code:?}): {message}")]
    Api {
        status: u16,
        code: Option<u64>,
        message: String,
        retry_after: Option<f64>,
    },

    #[error("Discord requested a captcha challenge ({:?})", .0.captcha_service)]
    CaptchaRequired(Box<CaptchaChallenge>),

    #[error("Discord rejected authentication: {0}")]
    Unauthorized(String),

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

    #[error("Protocol error: {0}")]
    Protocol(String),

    #[error("Invalid input: {0}")]
    InvalidInput(String),

    #[error("Media error: {0}")]
    Media(String),
}

pub type Result<T> = std::result::Result<T, Error>;
