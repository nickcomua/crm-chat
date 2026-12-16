use std::sync::{Arc, OnceLock};

use rustls::{ClientConfig, RootCertStore};
use tokio_tungstenite::Connector;

static CRYPTO_INIT: OnceLock<()> = OnceLock::new();

/// Installs `ring` as the default `rustls` cryptographic provider once per process.
///
/// Using `ring` + bundled Mozilla `webpki-roots` avoids OpenSSL symbol collisions
/// with TDLib and compiles cleanly for both Linux and Android targets.
pub fn ensure_crypto_provider() {
    CRYPTO_INIT.get_or_init(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

fn root_store() -> RootCertStore {
    let mut store = RootCertStore::empty();
    store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    store
}

/// Builds a `rustls::ClientConfig` for HTTPS requests (`h2` + `http/1.1`).
pub fn http_client_config() -> ClientConfig {
    ensure_crypto_provider();
    let mut config = ClientConfig::builder()
        .with_root_certificates(root_store())
        .with_no_client_auth();
    config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    config
}

/// Builds a `rustls::ClientConfig` for WebSocket upgrades (`http/1.1`).
pub fn ws_client_config() -> Arc<ClientConfig> {
    ensure_crypto_provider();
    let mut config = ClientConfig::builder()
        .with_root_certificates(root_store())
        .with_no_client_auth();
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    Arc::new(config)
}

/// Returns a `tokio-tungstenite` TLS connector backed by `rustls` (`ring` + `webpki-roots`).
pub fn ws_connector() -> Connector {
    Connector::Rustls(ws_client_config())
}
