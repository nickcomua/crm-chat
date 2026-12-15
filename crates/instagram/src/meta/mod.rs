//! Pieces Instagram shares with Messenger: the cookie session, HTTP as the
//! login browser, the page's bootstrap values, GraphQL by `doc_id`, and the
//! gateway socket's framing. Nothing in here knows about Instagram's chats;
//! the names and shapes match `crates/messenger/src/meta/`, so both can
//! move into one `crates/meta`.

pub mod cookies;
pub mod dgw;
pub mod graphql;
pub mod http;
pub mod page;
