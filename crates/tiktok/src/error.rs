use std::fmt;

/// What can go wrong talking to TikTok.
#[derive(Debug)]
pub enum Error {
    Http(crm_chat_chrome_net::wreq::Error),
    WebSocket(String),
    Io(std::io::Error),
    /// TikTok answered something this client does not understand.
    Protocol(String),
    /// TikTok refused: its code and message.
    Refused {
        code: i64,
        message: String,
    },
    /// The session is gone (logged out, expired, or revoked by TikTok).
    LoggedOut,
    /// No account is stored in the session directory.
    NoSession,
    /// The QR code expired before it was confirmed.
    QrExpired,
    /// TikTok wants the person to prove who they are (email or phone code).
    Verification(String),
    NotFound(String),
    Unsupported(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Http(e) => write!(f, "HTTP: {e}"),
            Error::WebSocket(e) => write!(f, "WebSocket: {e}"),
            Error::Io(e) => write!(f, "I/O: {e}"),
            Error::Protocol(e) => write!(f, "unexpected answer from TikTok: {e}"),
            Error::Refused { code, message } => write!(f, "TikTok refused ({code}): {message}"),
            Error::LoggedOut => write!(f, "the TikTok session has ended; log in again"),
            Error::NoSession => write!(f, "no TikTok account is stored here; log in first"),
            Error::QrExpired => write!(f, "the QR code expired"),
            Error::Verification(e) => write!(f, "TikTok asks to verify the login: {e}"),
            Error::NotFound(e) => write!(f, "not found: {e}"),
            Error::Unsupported(e) => write!(f, "not supported: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

impl From<prost::DecodeError> for Error {
    fn from(e: prost::DecodeError) -> Self {
        Error::Protocol(format!("protobuf: {e}"))
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Protocol(format!("JSON: {e}"))
    }
}
