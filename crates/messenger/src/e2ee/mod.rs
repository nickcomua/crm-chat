//! Messenger's end-to-end encrypted chats: a device on the WhatsApp
//! protocol at `web-chat-e2ee.facebook.com`, with Signal sessions and
//! Meta's "Armadillo" message payloads.

pub mod client;
pub(crate) mod history;
pub mod media;
pub mod payload;
pub mod proto;
pub mod register;
pub mod socket;
pub mod stanza;
pub mod store;
