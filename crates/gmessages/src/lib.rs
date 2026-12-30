//! Google Messages: the person's Android phone sends and receives (SMS, MMS
//! and RCS); this app is one of its paired computers, as Messages for web
//! (messages.google.com) is. The person logs in with their Google account
//! and picks an emoji on the phone. Google's relay carries encrypted
//! requests to the phone and its answers back, so nothing works while the
//! phone is off.
//!
//! The protocol was learned from what Messages for web sends and from the
//! public sources listed in `docs/plans/new-networks.md`; no code or
//! definition file was copied.
//!
//! - [`accounts`]: the network, on the shared account kit.
//! - `client`: a paired phone: the long poll, requests, updates.
//! - `google`: pairing through the Google account. `ukey2`: its handshake.
//!   `emoji`: what the person compares.
//! - `people`: contacts, typed numbers, conversations begun, groups, pictures.
//! - `check`: Google's own check, run in a browser window of the shell's.
//! - `profile`: the browser profile a Google login was made in, kept for it.
//! - [`self_test`]: a saved login tried up to the registration, by hand.
//! - `convert`: the phone's conversations and messages as the kit keeps them.
//! - `relay`: Google's relay over HTTP. `pblite`: its JSON form of protobuf.
//! - `crypto`: what only the phone and this app can read.
//! - `ways`: which of the phone's lines about RCS and SMS tell a change.
//! - `wire`: the messages inside.

mod check;
mod client;
mod convert;
mod crypto;
mod emoji;
#[cfg(test)]
mod fake;
mod google;
mod groups;
mod pblite;
mod people;
mod profile;
mod relay;
mod rich;
mod self_test;
mod service;
mod session;
mod sims;
mod spam;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_carrier;
#[cfg(test)]
mod tests_google;
#[cfg(test)]
mod tests_groups;
#[cfg(test)]
mod tests_messages;
#[cfg(test)]
mod tests_push;
#[cfg(test)]
mod tests_refused;
#[cfg(test)]
mod tests_rich;
#[cfg(test)]
mod tests_service;
#[cfg(test)]
mod tests_sims;
#[cfg(test)]
mod tests_spam;
mod ukey2;
mod ways;
mod wire;

pub use check::{CheckPage, CheckState, CheckWindow, Checked, NoCheck, CHECK_LISTENER};
pub use client::{accounts, accounts_with, GoogleMessages};
pub use google::{ARRIVAL, LOGIN_PAGE};
pub use profile::login_profile;
pub use self_test::{self_test, Outcome, Try};
