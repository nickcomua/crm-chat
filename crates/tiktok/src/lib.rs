//! TikTok accounts: TikTok's web IM protocol, mapped into the page model in `crm-chat-core`.
//!
//! Design: `docs/plans/networks.md`. The protocol is TikTok's own web client's
//! (tiktok.com/messages): QR login on the passport endpoints (signed like
//! webmssdk, `sign`), then protobuf IM requests to `im-api` and pushes over
//! the `im-ws` WebSocket, authenticated by the session cookie. TikTok direct
//! messages are not end-to-end encrypted; photos are stored encrypted on
//! TikTok's CDN with a key the message carries.

mod error;
pub mod guard;
pub mod im;
pub mod login;
pub mod network;
pub mod page;
pub mod people;
pub mod proto;
pub mod push;
mod qr;
pub mod session;
pub mod sign;
pub mod web;

pub use error::{Error, Result};
pub use guard::Guard;
pub use login::{LoginStep, QrLogin};
pub use session::{Me, Session};
