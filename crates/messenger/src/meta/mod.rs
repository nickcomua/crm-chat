//! Pieces Messenger shares with Instagram: the cookie session, HTTP as the
//! login browser, the page's bootstrap values, GraphQL by `doc_id`, and the
//! gateway socket's framing. Nothing in here knows about Messenger's chats;
//! it is meant to move into a shared `crates/meta` later.

pub mod cookies;
pub mod dgw;
pub mod graphql;
pub mod http;
pub mod page;
