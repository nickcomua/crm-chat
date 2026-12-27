//! Signal's number lookup (libsignal-net) speaks TLS and checks its server's
//! enclave through `boring`, whose raw layer is `boring-sys`. The app has its
//! BoringSSL already, as `btls-sys`; two of them cannot be linked into one
//! program, and Cargo refuses to try. This is that one under the other's
//! name (`[patch]` in the workspace's Cargo.toml).

pub use btls_sys::*;

/// Newer than the app's BoringSSL. With what this side signed the handshake:
/// 0, nothing, as this side shows no certificate here. libsignal does not ask.
///
/// # Safety
///
/// None is needed: `_ssl` is not read.
#[allow(non_snake_case)]
pub unsafe extern "C" fn SSL_get_signature_algorithm_used(_ssl: *const SSL) -> u16 {
    0
}
