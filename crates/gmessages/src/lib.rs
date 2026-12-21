//! Google Messages: the person's Android phone sends and receives (SMS, MMS
//! and RCS); this app is one of its paired computers, as Messages for web
//! (messages.google.com) is. Pairing is by QR code. Google's relay carries
//! encrypted requests to the phone and its answers back, so nothing works
//! while the phone is off.
//!
//! The protocol was learned from what Messages for web sends and from the
//! public sources listed in `docs/plans/new-networks.md`; no code or
//! definition file was copied.
//!
//! - [`accounts`]: the network, on the shared account kit.
//! - `client`: a paired phone: the long poll, requests, updates.
//! - `convert`: the phone's conversations and messages as the kit keeps them.
//! - `relay`: Google's relay over HTTP. `pblite`: its JSON form of protobuf.
//! - `crypto`: what only the phone and this app can read.
//! - `wire`: the messages inside.

mod client;
mod convert;
mod crypto;
#[cfg(test)]
mod fake;
mod pblite;
mod relay;
mod session;
#[cfg(test)]
mod tests;
mod wire;

pub use client::{accounts, GoogleMessages};
