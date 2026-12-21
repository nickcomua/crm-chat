//! Slack, on the account kit (`crates/account-kit`), the way Slack offers
//! it: the person makes a Slack app in their own workspace (the page gives
//! them its description, `web/src/slackManifest.json`) and gives this app
//! its two tokens. The user token (`xoxp-`) acts as the person through the
//! Web API ([`api`]); the app token (`xapp-`) opens Socket Mode, over which
//! events come ([`socket`]).
//!
//! Written from Slack's documentation, docs.slack.dev
//! (docs/plans/new-networks.md). Built without an account to try it on.

mod api;
mod client;
mod convert;
mod emoji;
#[cfg(test)]
mod fake;
mod socket;
#[cfg(test)]
mod tests;
mod text;

pub use client::{accounts, Slack};
