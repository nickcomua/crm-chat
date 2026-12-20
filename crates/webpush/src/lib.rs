//! Web Push for crm-chat, in Rust only (`docs/plans/network-contract.md`,
//! decision 9): the subscription's keys, the decryption of both encodings a
//! push service hands over, and (feature `receiver`) a receiver on Mozilla's
//! push service, as Sunup uses it on the phone.
//!
//! - [`Keys`]: a P-256 key pair and the 16-byte auth secret of one
//!   subscription; [`Keys::p256dh`] and [`Keys::auth`] are what a network is
//!   given with the endpoint.
//! - [`decrypt`]: the plain text of a sealed push, `aes128gcm` (RFC 8291 over
//!   RFC 8188) or `aesgcm` (draft-ietf-webpush-encryption-04 over
//!   draft-ietf-httpbis-encryption-encoding-03) framed with its headers as
//!   the UnifiedPush gateways and the Sunup fork do:
//!
//!   ```text
//!   aesgcm
//!   Encryption: salt=...
//!   Crypto-Key: dh=...
//!   <body>
//!   ```
//!
//!   [`frame_aesgcm`] makes that frame from the headers and the body.
//! - [`encrypt_aes128gcm`] and [`encrypt_aesgcm`]: the sender's side, with a
//!   given sender key and salt, for tests and for a mock push service.
//! - `autopush` (feature `receiver`): [`autopush::Receiver`].
//! - [`mcs`]: the codec of Google's own push connection (FCM over
//!   `mtalk.google.com`), for a network that pushes through FCM only
//!   (`docs/plans/android-native-push.md`).
//!
//! This is a port of the app's Kotlin `Aesgcm` (Android `PushKeys.kt`) and
//! `integration/push-probe`, which it replaces.

use std::fmt;

use base64::Engine;

mod ece;
mod keys;
pub mod mcs;

#[cfg(feature = "receiver")]
pub mod autopush;

pub use ece::{
    decrypt, decrypt_aes128gcm, decrypt_aesgcm, encrypt_aes128gcm, encrypt_aesgcm, frame_aesgcm,
    is_framed, AesgcmHeaders,
};
pub use keys::Keys;

/// Why a push could not be read, or keys not made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(String);

impl Error {
    pub(crate) fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }

    /// What went wrong.
    pub fn text(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

/// A Web Push result.
pub type Result<T> = std::result::Result<T, Error>;

/// Base64url without padding, as Web Push writes keys.
pub fn base64url(bytes: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

/// Base64 in either alphabet, padded or not, as push services and networks
/// write it.
pub fn from_base64(text: &str) -> Result<Vec<u8>> {
    let clean = text
        .trim()
        .trim_end_matches('=')
        .replace('+', "-")
        .replace('/', "_");
    base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(clean)
        .map_err(|error| Error::new(format!("not base64: {error}")))
}
