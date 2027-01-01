//! Discord user-account client for `crm-chat`.
//!
//! Covers personal Discord accounts over Gateway v9 (`zlib-stream`), REST API v9,
//! and QR Remote Auth v2 (`wss://remote-auth-gateway.discord.gg/?v=2`) over BoringSSL with
//! Chrome's TLS and HTTP/2 fingerprint (`crm-chat-chrome-net`).
//!
//! Vocabulary (`GLOSSARY.md` and `docs/plans/networks.md`):
//! - A Discord DM is a [`ChatKind::Dialog`].
//! - A Discord group DM is a [`ChatKind::Group`].
//! - A Discord server (guild) is a [`ChatKind::Forum`] and its text channels and
//!   threads are its [`Topic`]s. A Discord channel is never called a `Channel`.
//!
//! [`page::Accounts`] is Discord as the page sees it (the page model of
//! `crm-chat-core`, with no shell in it), and [`network`] puts it behind the
//! network contract (`crm-chat-network`).

pub mod account;
pub mod audit;
pub mod bots;
pub mod client;
pub mod embeds;
pub mod ends;
pub mod error;
mod files;
pub mod gateway;
pub mod gifs;
pub mod inbox;
pub mod joining;
pub mod making;
pub mod members;
pub mod model;
pub mod network;
pub mod page;
pub mod polls;
pub mod presence;
pub mod properties;
pub mod proto;
pub mod qr;
pub mod quiet;
mod refused;
pub mod remote_auth;
pub mod requests;
pub mod rest;
pub mod rules;
mod search;
pub mod server;
pub mod service;
pub mod session;
pub mod settings;
pub mod snowflake;
pub mod stickers;
pub mod strangers;
pub mod text;
pub mod threads;
pub mod tls;
pub mod voice;
pub mod window_login;

pub use client::{probe_unauthenticated, Client, ProbeReport};
pub use error::{CaptchaChallenge, Error, Result};
pub use model::{
    Account, ChatKind, ChatPreview, ConnectionState, HistoryPage, LiveEvent, Media, MediaKind,
    Message, QrLoginEvent, Reaction, Reply, Sender, Topic, TopicKind, UploadMedia,
};
pub use properties::ClientProperties;
pub use proto::remote_auth::ScannedUser;
pub use qr::{render_qr_terminal, write_qr_png};
pub use remote_auth::{PendingQrLogin, QrPollState};
pub use session::{Session, SessionStore};
