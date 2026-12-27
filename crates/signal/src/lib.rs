//! Signal: this app as a linked device of the person's phone.
//!
//! **Off by default.** Without the feature `agpl-signal` this crate is empty
//! and pulls in nothing. The protocol is done by presage, on Signal's own
//! libsignal: all of it AGPL-3.0-only, so a build with it may only be handed
//! out under the AGPL. No part of Signal's cryptography is written here.
//! See `docs/plans/new-networks.md`.
//!
//! - [`accounts`]: the network, on the shared account kit.
//! - `archive`: the archive a phone makes of its messages.
//! - `asks`: strangers let in or turned down, and blocking.
//! - `calls`: the lines about calls.
//! - `care`: a group as its admins see it.
//! - `client`: a thread per account on which presage runs (its futures stay
//!   on one thread).
//! - `contacts`: contacts sent in a message.
//! - `convert`: Signal's messages to and from the kit's.
//! - `erase`: deleting for this account only, messages and whole chats.
//! - `folders`: chat folders, and notes on people.
//! - `fresh`: other people's profiles, read again while the app runs.
//! - `groups`: changing a group.
//! - `history`: the older messages a phone passes on when it links this
//!   device.
//! - `lines`: what happened in a chat, as grey lines.
//! - `members`: into a group and out of it.
//! - `numbers`: finding someone by their phone number.
//! - `own_username`: the account's own username set, changed and given up.
//! - `phone`: what the account's devices share of each chat.
//! - `pins`: pinned messages.
//! - `polls`: polls.
//! - `profile`: the account's own name, "about" and picture; its devices.
//! - `rights`: what this account may do in a group.
//! - `sending`: whether this build may send at all.
//! - `rooms`: groups made and looked after, and their links.
//! - `rules`: what Signal's apps ask of what the devices share.
//! - `stickers`: packs, and stickers of them.
//! - `store`: what presage keeps (keys, sessions, contacts, groups), in
//!   `signal.db` in the account's directory.
//! - `stories`: the stories of others, read without a word to them.
//! - `timer`: disappearing messages, which stay here marked expired.
//! - `usernames`: finding someone by username.
//! - `vault`: Signal's storage service, which holds what they share.
//! - `wire`: one field of an encoded record changed, the rest left.

#[cfg(feature = "agpl-signal")]
mod archive;
#[cfg(feature = "agpl-signal")]
mod asks;
#[cfg(feature = "agpl-signal")]
mod calls;
#[cfg(feature = "agpl-signal")]
mod care;
#[cfg(feature = "agpl-signal")]
mod client;
#[cfg(feature = "agpl-signal")]
mod contacts;
#[cfg(feature = "agpl-signal")]
mod convert;
#[cfg(feature = "agpl-signal")]
mod erase;
#[cfg(feature = "agpl-signal")]
mod folders;
#[cfg(feature = "agpl-signal")]
mod fresh;
#[cfg(feature = "agpl-signal")]
mod groups;
#[cfg(feature = "agpl-signal")]
mod history;
#[cfg(feature = "agpl-signal")]
mod lines;
#[cfg(feature = "agpl-signal")]
mod members;
#[cfg(feature = "agpl-signal")]
mod numbers;
#[cfg(feature = "agpl-signal")]
mod own_username;
#[cfg(feature = "agpl-signal")]
mod people;
#[cfg(feature = "agpl-signal")]
mod phone;
#[cfg(feature = "agpl-signal")]
mod pins;
#[cfg(feature = "agpl-signal")]
mod polls;
#[cfg(feature = "agpl-signal")]
mod profile;
#[cfg(feature = "agpl-signal")]
mod rights;
#[cfg(feature = "agpl-signal")]
mod rooms;
#[cfg(feature = "agpl-signal")]
mod rules;
#[cfg(feature = "agpl-signal")]
mod sending;
#[cfg(feature = "agpl-signal")]
mod stickers;
#[cfg(feature = "agpl-signal")]
mod store;
#[cfg(feature = "agpl-signal")]
mod stories;
#[cfg(feature = "agpl-signal")]
mod timer;
#[cfg(feature = "agpl-signal")]
mod told;
#[cfg(feature = "agpl-signal")]
mod usernames;
#[cfg(feature = "agpl-signal")]
mod vault;
#[cfg(feature = "agpl-signal")]
mod wire;

#[cfg(feature = "agpl-signal")]
pub use client::{accounts, Signal};
#[cfg(feature = "agpl-signal")]
pub use crm_chat_account_kit::Accounts;

/// Whether this build has Signal at all.
pub const BUILT: bool = cfg!(feature = "agpl-signal");
