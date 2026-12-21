//! Messenger accounts: Meta's gateway and the encrypted Messenger chats,
//! mapped into the page model in `crm-chat-core`.
//!
//! Design: `docs/plans/networks.md`.

pub mod backup;
pub mod bootstrap;
pub mod client;
mod diag;
pub mod e2ee;
mod kept;
pub mod ls;
pub mod mailbox;
pub mod meta;
pub mod network;
pub mod page;
pub mod people;
mod push;
pub mod session;
mod store;
pub mod types;

pub use client::{Client, ClientOptions, ReceiptPolicy, Upload};
pub use meta::cookies::{Cookie, CookieJar};
pub use meta::http::BrowserIdentity;
pub use session::Session;
pub use types::*;

/// What went wrong, by where.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// The saved login is missing, unreadable, or not logged in.
    #[error("session: {0}")]
    Session(String),
    /// Facebook no longer accepts the login: log in again.
    #[error("logged out: {0}")]
    LoggedOut(String),
    #[error("http: {0}")]
    Http(String),
    /// Facebook wants the person to do something on its own page first
    /// (a checkpoint, a consent): this one.
    #[error("Facebook asks for something on its own page first")]
    Checkpoint(String),
    /// Facebook answered with another status than a success.
    #[error("http: {what} answered HTTP {status}")]
    Status { what: &'static str, status: u16 },
    /// Messenger did not do what the person asked for: why, in this crate's
    /// own words.
    #[error("{0}")]
    Refused(&'static str),
    /// A response did not have the expected shape.
    #[error("protocol: {0}")]
    Protocol(String),
    #[error("io: {0}")]
    Io(String),
}
