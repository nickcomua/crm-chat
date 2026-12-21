//! X's direct messages on the account kit (`crates/account-kit`), as x.com's
//! own web client reaches them. The person logs in on X's page in a login
//! window; its cookies are the session (`crates/web-session`).
//!
//! X has two kinds of messages. The older ones go through its web API
//! ([`web`]) and work here. The newer ones, X Chat, are encrypted between the
//! devices, with keys behind a PIN: this app lists those chats and says that
//! they are to be read in X ([`xchat`]), but has no keys to them.
//!
//! X does not allow other clients. Its page sends proofs with some requests
//! that a script of the page makes up from what it saw of the browser; this
//! app sends none rather than false ones. When X wants something of the
//! person, the account stops and shows X's page (`End::ActionRequired`).
//!
//! What was read to write this is in docs/plans/new-networks.md. Built
//! without an account to try it on.

mod client;
mod convert;
#[cfg(test)]
mod fake;
#[cfg(test)]
mod tests;
mod thrift;
mod web;
mod xchat;

pub use client::{accounts, COOKIE_SITE, LOGIN_PAGE, X};
