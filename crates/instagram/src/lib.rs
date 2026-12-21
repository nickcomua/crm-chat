//! Instagram accounts: Instagram Direct over Instagram's web protocol,
//! mapped into the page model in `crm-chat-core` by `page`.
//!
//! Design: `docs/plans/networks.md`. The client logs in with the cookies of
//! a browser session on www.instagram.com and then talks to Instagram as
//! that browser's page does.
//!
//! `meta` holds what Instagram shares with Messenger (cookies, browser
//! identity, HTTP, page configuration); the rest is Instagram's own.

/// A line for the app's log (logcat on Android, stderr on the desktop):
/// steps, kinds of errors and counts only, never cookies, ids, names or
/// contents. The shell has no `tracing` subscriber, so a `tracing` line is
/// seen in the examples only.
macro_rules! diag {
    ($($arg:tt)*) => {{
        #[cfg(not(test))]
        eprintln!("crm-chat: instagram: {}", format_args!($($arg)*));
        #[cfg(test)]
        let _ = || {
            let _ = format_args!($($arg)*);
        };
    }};
}

pub mod api;
pub mod live;
pub mod meta;
pub mod model;
pub mod network;
pub mod page;
pub mod session;

mod client;
mod convert;
mod push;
pub mod resume;
mod store;

#[cfg(test)]
mod fake;

pub use client::{Client, Upload, UploadKind, Viewer};
pub use meta::cookies::{Cookie, CookieJar};
pub use meta::http::BrowserIdentity;
pub use model::*;
pub use session::{Session, REQUIRED_COOKIES};

/// The site the session belongs to.
pub const ORIGIN: &str = "https://www.instagram.com";

/// What went wrong, by where. The first five match Messenger's `Error`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// The saved login is missing, unreadable, or not logged in.
    #[error("session: {0}")]
    Session(String),
    /// Instagram no longer accepts the login: log in again.
    #[error("logged out: {0}")]
    LoggedOut(String),
    #[error("http: {0}")]
    Http(String),
    /// A response did not have the expected shape.
    #[error("protocol: {0}")]
    Protocol(String),
    #[error("io: {0}")]
    Io(String),
    /// Instagram wants the person to confirm something on its own page
    /// first ("suspected automated behaviour", a new-login check, a
    /// captcha): open this URL in the login window.
    #[error("checkpoint: Instagram asks for a check at {0}")]
    Checkpoint(String),
}

impl Error {
    /// What kind of error it is, for the app's log: its text may carry ids.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Session(_) => "session",
            Self::LoggedOut(_) => "logged out",
            Self::Http(_) => "http",
            Self::Protocol(_) => "protocol",
            Self::Io(_) => "io",
            Self::Checkpoint(_) => "checkpoint",
        }
    }
}
