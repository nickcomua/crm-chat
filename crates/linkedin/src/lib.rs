//! LinkedIn messaging on the account kit (`crates/account-kit`), as
//! linkedin.com's own web client reaches it. The person logs in on
//! LinkedIn's page in a login window; its cookies are the session
//! (`crates/web-session`). Requests go to LinkedIn's internal API, called
//! Voyager ([`web`]); events come over one long answer ([`stream`]).
//!
//! LinkedIn has no messaging API for people, and does not allow other
//! clients. When it wants something of the person, a check or a
//! verification, the account stops and shows LinkedIn's page
//! (`End::ActionRequired`); nothing here answers one.
//!
//! What was read to write this is in docs/plans/new-networks.md. Built
//! without an account to try it on.

mod client;
mod convert;
#[cfg(test)]
mod fake;
mod stream;
#[cfg(test)]
mod tests;
mod urn;
mod web;

pub use client::{accounts, LinkedIn, COOKIE_SITE, LOGIN_PAGE};
