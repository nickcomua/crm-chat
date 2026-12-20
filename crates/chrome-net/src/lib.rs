//! Every network connection of the app, shaped like Chrome's
//! (`docs/plans/client-identity.md`).
//!
//! A network's client already says it is a given Chrome in its headers (the
//! User-Agent and client hints from `crm_chat_network::browser`). This crate
//! makes the layers under the headers agree: the TLS ClientHello (ciphers,
//! extensions and their shuffling, GREASE, groups with the post-quantum key
//! share, ALPN and ALPS, certificate compression) and the HTTP/2 connection
//! (SETTINGS and their order, the window update, pseudo-header order and the
//! HEADERS priority). TLS is BoringSSL, Chrome's own library, through `btls`
//! and `wreq`; the same BoringSSL build is the one TDLib links
//! (`nix/boringssl.nix`).
//!
//! - [`client_builder`]: an HTTP client for a User-Agent.
//! - [`websocket::upgrade`]: a WebSocket over that client.
//! - [`fingerprint`] and [`capture`]: what a server sees, for the tests that
//!   pin our hello to a capture of real Chrome.

pub mod capture;
pub mod fingerprint;
mod profile;
pub mod websocket;

pub use profile::{Era, Profile};
pub use websocket::{upgrade as websocket, UpgradeError, Upgraded};
pub use wreq;

/// An HTTP client builder that connects like the Chrome a User-Agent names
/// (a User-Agent that names no Chrome gets the current one). It sets no
/// headers: each network's client sends its own, as it did before.
pub fn client_builder(user_agent: &str) -> wreq::ClientBuilder {
    wreq::Client::builder().emulation(Profile::for_user_agent(user_agent).emulation())
}

/// [`client_builder`] for the current Chrome ([`Profile::CURRENT`]).
pub fn current_client_builder() -> wreq::ClientBuilder {
    wreq::Client::builder().emulation(Profile::CURRENT.emulation())
}

/// One WebSocket client per Chrome version for the process, without
/// cookies: each upgrade carries its own headers. Like Chrome's WebSocket
/// pool it offers only HTTP/1.1 (no h2, no ALPS). Built once, so BoringSSL's
/// context is shared.
pub fn websocket_client(user_agent: &str) -> wreq::Client {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static CLIENTS: OnceLock<Mutex<HashMap<Profile, wreq::Client>>> = OnceLock::new();
    let profile = Profile::for_user_agent(user_agent);
    let mut clients = CLIENTS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    clients
        .entry(profile)
        .or_insert_with(|| {
            wreq::Client::builder()
                .emulation(profile.websocket_emulation())
                .build()
                .expect("a client with the built-in Chrome profile")
        })
        .clone()
}

pub use websocket::upgrade_request as websocket_request;
