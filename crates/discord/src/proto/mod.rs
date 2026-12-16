//! Typed wire-protocol structs for Discord user-account APIs.
//!
//! Standard Discord objects (`Message`, `Attachment`, `Reaction`, `User`,
//! `ChannelType`, `MessageFlags`, `MessageReference`) come from `twilight-model`.
//! User-account payloads (`READY` with private channels and read states,
//! lazy guild subscriptions `op: 37` / `op: 14`, Remote Auth v2, 2-step
//! attachments upload, attachment URL refresh, `ack`) are defined here.

pub mod gateway;
pub mod remote_auth;
pub mod rest;
