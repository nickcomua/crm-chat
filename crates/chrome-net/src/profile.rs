//! Chrome's TLS and HTTP/2 settings, by major version.
//!
//! Chrome's network stack changes its fingerprint rarely; the versions in
//! between share one. The eras here are the changes that show on the wire:
//!
//! - up to 130: X25519Kyber768Draft00 as the post-quantum key share (124+;
//!   older majors are rare enough that they share it);
//! - 131: X25519MLKEM768 in its place;
//! - 132 on: ALPS on its new codepoint (17613).
//!
//! On top of what BoringSSL does by itself, every era sends what Chromium
//! 159 sends and the vendored BoringSSL does not make: a GREASE signature
//! algorithm, the ML-DSA ones, and the trust anchor IDs. When Chrome began
//! each of these was not traced; older eras may differ there.
//!
//! The current era was checked against Chromium 159 on this project's
//! development machine (`tests/fixtures/chromium-159-*.json`,
//! `tests/fingerprint.rs`).

use std::borrow::Cow;

use crm_chat_network::browser;
use wreq::http2::{
    Http2Options, PseudoId, PseudoOrder, SettingId, SettingsOrder, StreamDependency, StreamId,
};
use wreq::tls::compress::{CertificateCompressionAlgorithm, CertificateCompressor, Codec};
use wreq::tls::{AlpnProtocol, AlpsProtocol, TlsOptions, TlsVersion};
use wreq::{Emulation, Group};

/// A span of Chrome versions with one fingerprint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Era {
    /// Up to Chrome 130: the Kyber draft key share.
    Kyber,
    /// Chrome 131: ML-KEM, ALPS on the old codepoint.
    MlKem,
    /// Chrome 132 on: ML-KEM, ALPS on the new codepoint.
    Current,
}

/// The Chrome a connection looks like.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Profile {
    pub major: u32,
}

const CIPHERS: &str = concat!(
    "TLS_AES_128_GCM_SHA256:",
    "TLS_AES_256_GCM_SHA384:",
    "TLS_CHACHA20_POLY1305_SHA256:",
    "TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256:",
    "TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256:",
    "TLS_ECDHE_ECDSA_WITH_AES_256_GCM_SHA384:",
    "TLS_ECDHE_RSA_WITH_AES_256_GCM_SHA384:",
    "TLS_ECDHE_ECDSA_WITH_CHACHA20_POLY1305_SHA256:",
    "TLS_ECDHE_RSA_WITH_CHACHA20_POLY1305_SHA256:",
    "TLS_ECDHE_RSA_WITH_AES_128_CBC_SHA:",
    "TLS_ECDHE_RSA_WITH_AES_256_CBC_SHA:",
    "TLS_RSA_WITH_AES_128_GCM_SHA256:",
    "TLS_RSA_WITH_AES_256_GCM_SHA384:",
    "TLS_RSA_WITH_AES_128_CBC_SHA:",
    "TLS_RSA_WITH_AES_256_CBC_SHA"
);

const SIGALGS: &str = concat!(
    "ecdsa_secp256r1_sha256:",
    "rsa_pss_rsae_sha256:",
    "rsa_pkcs1_sha256:",
    "ecdsa_secp384r1_sha384:",
    "rsa_pss_rsae_sha384:",
    "rsa_pkcs1_sha384:",
    "rsa_pss_rsae_sha512:",
    "rsa_pkcs1_sha512"
);

/// Brotli, the one certificate compression Chrome offers. Only
/// decompression is ever used by a client.
#[derive(Debug)]
struct Brotli;

impl CertificateCompressor for Brotli {
    fn compress(&self) -> Codec {
        Codec::Pointer(|_, _| Err(std::io::Error::other("a client never compresses")))
    }
    fn decompress(&self) -> Codec {
        Codec::Pointer(|input, output| {
            let mut reader = brotli_decompressor::Decompressor::new(input, 4096);
            std::io::copy(&mut reader, output)?;
            Ok(())
        })
    }
    fn algorithm(&self) -> CertificateCompressionAlgorithm {
        CertificateCompressionAlgorithm::BROTLI
    }
}

static COMPRESSORS: &[&'static dyn CertificateCompressor] = &[&Brotli];

/// ML-DSA-44, -65 and -87: the post-quantum signature algorithms Chrome
/// offers ahead of the classic ones (advertised only; no server presents an
/// ML-DSA certificate).
const EXTRA_SIGALGS: [u16; 3] = [0x0904, 0x0905, 0x0906];

/// The trust anchor IDs Chrome asks for (`trust_anchors`, 0xca34): the
/// roots of its root store, as Chromium 159 sends them
/// (`tests/fixtures/chromium-159-https.json`).
const TRUST_ANCHORS: &str = concat!(
    "0582df1302010582df1302060582df13020d0582df13020e0582df13020f0582df130212",
    "0582df1302130582df13021408839a648c9b2d010708839a648c9b2d010808839a648c9b",
    "2d010908839a648c9b2d010a08839a648c9b2d010b08839a648c9b2d010c08839a648c9b",
    "2d010d08839a648c9b2d011208839a648c9b2d011304d679090104d679090404d6790905",
    "04d679090604d679090704d679090804d679090a04d679090b04d679090c04d679090d04",
    "d679090f"
);

/// Hands BoringSSL the parts of Chrome's hello it does not make itself
/// (`nix/boringssl-chrome.patch`): a GREASE signature algorithm, ML-DSA,
/// and the trust anchor IDs. They go into every hello of a context with
/// GREASE on, which only this profile turns on. Once per process.
fn install_hello_extras() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let anchors: Vec<u8> = (0..TRUST_ANCHORS.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&TRUST_ANCHORS[i..i + 2], 16).expect("hex"))
            .collect();
        // SAFETY: plain pointers and lengths of live slices; BoringSSL copies
        // them before returning.
        let ok = unsafe {
            btls_sys::SSL_set_chrome_client_hello_extras(
                EXTRA_SIGALGS.as_ptr(),
                EXTRA_SIGALGS.len(),
                anchors.as_ptr(),
                anchors.len(),
            )
        };
        assert_eq!(ok, 1, "the hello extras fit BoringSSL's buffers");
    });
}

impl Profile {
    /// The Chrome a client says it is when nothing told it otherwise
    /// (`crm_chat_network::browser::CHROME_MAJOR`).
    pub const CURRENT: Profile = Profile {
        major: browser::CHROME_MAJOR,
    };

    /// The Chrome a User-Agent names; [`Profile::CURRENT`] for one that
    /// names none (a WebKit window's, Firefox's).
    pub fn for_user_agent(user_agent: &str) -> Self {
        browser::chrome_major(user_agent)
            .map(|major| Profile { major })
            .unwrap_or(Self::CURRENT)
    }

    pub fn era(self) -> Era {
        match self.major {
            0..=130 => Era::Kyber,
            131 => Era::MlKem,
            _ => Era::Current,
        }
    }

    /// The TLS settings: BoringSSL configured as Chrome configures it.
    pub fn tls_options(self) -> TlsOptions {
        self.tls_options_with(true)
    }

    /// The TLS settings of Chrome's WebSocket connections: a pool of their
    /// own that offers only `http/1.1`, so no ALPS either (the Chromium 159
    /// capture, `tests/fixtures/chromium-159-wss.json`).
    pub fn websocket_tls_options(self) -> TlsOptions {
        self.tls_options_with(false)
    }

    fn tls_options_with(self, h2: bool) -> TlsOptions {
        let curves = match self.era() {
            Era::Kyber => "X25519Kyber768Draft00:X25519:P-256:P-384",
            Era::MlKem | Era::Current => "X25519MLKEM768:X25519:P-256:P-384",
        };
        let builder = if h2 {
            TlsOptions::builder()
                .alpn_protocols([AlpnProtocol::HTTP2, AlpnProtocol::HTTP1])
                .alps_protocols([AlpsProtocol::HTTP2])
                .alps_use_new_codepoint(self.era() == Era::Current)
        } else {
            TlsOptions::builder().alpn_protocols([AlpnProtocol::HTTP1])
        };
        builder
            .grease_enabled(true)
            .permute_extensions(true)
            .enable_ech_grease(true)
            .pre_shared_key(true)
            .enable_ocsp_stapling(true)
            .enable_signed_cert_timestamps(true)
            .curves_list(curves)
            .sigalgs_list(SIGALGS)
            .cipher_list(CIPHERS)
            .min_tls_version(TlsVersion::TLS_1_2)
            .max_tls_version(TlsVersion::TLS_1_3)
            .aes_hw_override(true)
            .certificate_compressors(Cow::Borrowed(COMPRESSORS))
            .build()
    }

    /// The HTTP/2 settings: Chrome's SETTINGS frame, connection window and
    /// HEADERS shape.
    pub fn http2_options(self) -> Http2Options {
        Http2Options::builder()
            .header_table_size(65536)
            .enable_push(false)
            .initial_window_size(6291456)
            .max_header_list_size(262144)
            .initial_connection_window_size(15728640)
            .headers_stream_dependency(StreamDependency::new(StreamId::zero(), 255, true))
            .headers_pseudo_order(
                PseudoOrder::builder()
                    .extend([
                        PseudoId::Method,
                        PseudoId::Authority,
                        PseudoId::Scheme,
                        PseudoId::Path,
                    ])
                    .build(),
            )
            .settings_order(
                SettingsOrder::builder()
                    .extend([
                        SettingId::HeaderTableSize,
                        SettingId::EnablePush,
                        SettingId::MaxConcurrentStreams,
                        SettingId::InitialWindowSize,
                        SettingId::MaxFrameSize,
                        SettingId::MaxHeaderListSize,
                        SettingId::EnableConnectProtocol,
                        SettingId::NoRfc7540Priorities,
                    ])
                    .build(),
            )
            .build()
    }

    /// TLS and HTTP/2 together, for `wreq::ClientBuilder::emulation`. No
    /// default headers: the network clients set their own.
    pub fn emulation(self) -> Emulation {
        install_hello_extras();
        Emulation::builder()
            .tls_options(self.tls_options())
            .http2_options(self.http2_options())
            .build(Group::new(format!("chrome-{}", self.major)))
    }

    /// [`Profile::emulation`] for WebSocket connections: HTTP/1.1 only.
    pub fn websocket_emulation(self) -> Emulation {
        install_hello_extras();
        Emulation::builder()
            .tls_options(self.websocket_tls_options())
            .build(Group::new(format!("chrome-{}-websocket", self.major)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eras() {
        assert_eq!(Profile { major: 124 }.era(), Era::Kyber);
        assert_eq!(Profile { major: 131 }.era(), Era::MlKem);
        assert_eq!(Profile { major: 159 }.era(), Era::Current);
        assert_eq!(Profile::CURRENT.era(), Era::Current);
    }

    #[test]
    fn user_agents() {
        let chrome_157 = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/157.0.0.0 Safari/537.36";
        assert_eq!(Profile::for_user_agent(chrome_157).major, 157);
        let webkit = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Safari/605.1.15";
        assert_eq!(Profile::for_user_agent(webkit), Profile::CURRENT);
    }
}
