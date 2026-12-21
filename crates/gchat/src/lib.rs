//! Google Chat, on the account kit (`crates/account-kit`): the person logs
//! in on Google's own page, and this app goes on as that browser, with the
//! web client's API (`web`) and event channel (`channel`).
//!
//! Google documents none of it. The protocol was learned from the public
//! source of the mautrix-googlechat bridge, which is AGPL-3.0: read, not
//! copied (docs/plans/new-networks.md). Built without an account to try it
//! on.

mod channel;
mod client;
mod convert;
#[cfg(test)]
mod fake;
mod pblite;
use crm_chat_web_session as session;
#[cfg(test)]
mod tests;
mod web;
mod wire;

pub use client::{accounts, GoogleChat, COOKIE_SITES, LOGIN_PAGE};
