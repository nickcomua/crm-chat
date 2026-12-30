//! What a network needs around its protocol, written once.
//!
//! [`Accounts`] implements the network contract
//! ([`crm_chat_network::Network`], `docs/plans/network-contract.md`) for any
//! [`Protocol`]: the accounts on disk, the chats and messages this device
//! keeps, live events, files and uploads, drafts, search, the login's
//! states, and the reconnect loop. A network's crate supplies the protocol:
//! how to log in ([`Protocol::login`]), and a [`Client`] that stays
//! connected, sends, and tells the [`Hub`] what happened.
//!
//! Signal (`crates/signal`), Google Messages (`crates/gmessages`), Google
//! Chat (`crates/gchat`), Slack (`crates/slack`), LinkedIn
//! (`crates/linkedin`) and X (`crates/x`) are built on it (`docs/plans/new-networks.md`).
//!
//! # On disk
//!
//! ```text
//! <root>/<account id>/
//!   account.json   who the account is; written once the login is through
//!   chats.db       chats, messages, people and the files they name
//!   files/         downloaded and sent files
//!   parts/         files the page is still handing over
//!   …              the protocol's own session files
//! ```

mod accounts;
pub mod care;
pub mod contacts;
pub mod crowd;
mod extras;
#[cfg(any(test, feature = "testing"))]
pub mod fake;
pub mod files;
pub mod folders;
mod forward;
mod guard;
mod hub;
pub mod model;
mod network;
mod outbox;
mod people;
pub mod polls;
mod private;
mod protocol;
mod push;
mod renewal;
pub mod rooms;
mod settings;
mod stickers;
mod store;

pub use accounts::{Accounts, ACCOUNT_FILE};
pub use hub::{Batch, Hub};
pub use protocol::{
    async_trait, Client, DeleteScope, End, Far, Features, Identity, LoginDesk, OutFile, Outgoing,
    Protocol, Sent,
};
pub use push::{has_push_address, taken_push_address};
