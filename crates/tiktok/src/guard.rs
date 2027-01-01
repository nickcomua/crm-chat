//! The page's "ticket guard": a proof, put on every sent message, that the
//! request comes from the browser the account was signed in with.
//!
//! The page makes a P-256 key at login and registers its public half; TikTok
//! answers with a ticket. The key and ticket stay in the browser's storage.
//! Each send carries the public key and a signature over the ticket, the
//! request's path and the time.

use crate::error::{Error, Result};
use base64::Engine;
use ring::rand::SystemRandom;
use ring::signature::{EcdsaKeyPair, KeyPair, ECDSA_P256_SHA256_ASN1_SIGNING};
use ring::{aead, pbkdf2};
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

/// The signing key and ticket of one login. Secret, like the cookies.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Guard {
    /// PKCS#8, PEM, as the page stores it.
    private_key: String,
    ticket: String,
    ts_sign: String,
}

/// Never prints the key or the ticket.
impl std::fmt::Debug for Guard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Guard(..)")
    }
}

/// The page wraps each stored value: `{"data": "<its JSON>"}`.
#[derive(Deserialize)]
struct Wrapped {
    data: String,
}

fn unwrap<T: serde::de::DeserializeOwned>(stored: &str) -> Option<T> {
    let wrapped: Wrapped = serde_json::from_str(stored).ok()?;
    serde_json::from_str(&wrapped.data).ok()
}

/// `security-sdk/s_sdk_crypt_sdk` in the page's storage.
#[derive(Deserialize)]
struct StoredKeys {
    #[serde(rename = "ec_privateKey")]
    private_key: String,
}

/// `security-sdk/s_sdk_sign_data_key/tt_fetch` in the page's storage.
#[derive(Deserialize)]
struct StoredTicket {
    ticket: Option<String>,
    /// What newer logins store in place of `ticket`.
    encrypt_ticket: Option<String>,
    ts_sign: String,
}

#[derive(Serialize)]
struct ClientData<'a> {
    ts_sign: &'a str,
    req_content: &'a str,
    req_sign: String,
    timestamp: u64,
}

impl Guard {
    /// The names the page keeps its keys and its ticket under.
    pub const KEYS: &'static str = "security-sdk/s_sdk_crypt_sdk";
    pub const TICKET: &'static str = "security-sdk/s_sdk_sign_data_key/tt_fetch";

    /// Reads the two values the page stored ([`Guard::KEYS`] and
    /// [`Guard::TICKET`]), and checks that the key works.
    pub fn from_storage(keys: &str, ticket: &str) -> Result<Guard> {
        let keys: StoredKeys = unwrap(keys).ok_or_else(|| bad("stored keys"))?;
        let stored: StoredTicket = unwrap(ticket).ok_or_else(|| bad("stored ticket"))?;
        let ticket = match (
            stored.ticket.filter(|t| !t.is_empty()),
            stored.encrypt_ticket,
        ) {
            (Some(ticket), _) => ticket,
            (None, Some(sealed)) => open_ticket(&sealed).ok_or_else(|| bad("stored ticket"))?,
            (None, None) => return Err(bad("stored ticket")),
        };
        if stored.ts_sign.is_empty() {
            return Err(bad("stored ticket"));
        }
        let guard = Guard {
            private_key: keys.private_key,
            ticket,
            ts_sign: stored.ts_sign,
        };
        guard.key()?;
        Ok(guard)
    }

    fn key(&self) -> Result<EcdsaKeyPair> {
        let body: String = self
            .private_key
            .lines()
            .filter(|l| !l.starts_with("-----"))
            .collect();
        let der = base64_decode(&body).ok_or_else(|| bad("key"))?;
        EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &der, &SystemRandom::new())
            .map_err(|_| bad("key"))
    }

    /// The headers for a request to `path` (with its leading `/`), now.
    pub fn headers(&self, path: &str) -> Result<Vec<(&'static str, String)>> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        self.headers_at(path, now)
    }

    fn headers_at(&self, path: &str, timestamp: u64) -> Result<Vec<(&'static str, String)>> {
        let key = self.key()?;
        let signed = format!("ticket={}&path={path}&timestamp={timestamp}", self.ticket);
        let signature = key
            .sign(&SystemRandom::new(), signed.as_bytes())
            .map_err(|_| bad("signature"))?;
        let data = ClientData {
            ts_sign: &self.ts_sign,
            req_content: "ticket,path,timestamp",
            req_sign: base64_encode(signature.as_ref()),
            timestamp,
        };
        Ok(vec![
            (
                "tt-ticket-guard-public-key",
                base64_encode(key.public_key().as_ref()),
            ),
            (
                "tt-ticket-guard-client-data",
                base64_encode(serde_json::to_string(&data)?.as_bytes()),
            ),
            ("tt-ticket-guard-version", "2".into()),
            ("tt-ticket-guard-iteration-version", "0".into()),
            ("tt-ticket-guard-web-version", "1".into()),
        ])
    }
}

fn bad(what: &str) -> Error {
    Error::Protocol(format!("ticket guard: unusable {what}"))
}

/// The key the page seals its stored ticket with: the same for everyone,
/// derived from constants in its script.
fn ticket_key() -> Option<aead::LessSafeKey> {
    let mut key = [0u8; 16];
    let rounds = std::num::NonZeroU32::new(1000)?;
    pbkdf2::derive(
        pbkdf2::PBKDF2_HMAC_SHA256,
        rounds,
        b"secure-salt",
        b"tt-ticket-guard-iv",
        &mut key,
    );
    Some(aead::LessSafeKey::new(
        aead::UnboundKey::new(&aead::AES_128_GCM, &key).ok()?,
    ))
}

/// Opens `encrypt_ticket`: base64 of a 12-byte nonce, then AES-128-GCM.
fn open_ticket(sealed: &str) -> Option<String> {
    let mut nonce = base64_decode(sealed)?;
    if nonce.len() < aead::NONCE_LEN {
        return None;
    }
    let mut sealed = nonce.split_off(aead::NONCE_LEN);
    let nonce = aead::Nonce::try_assume_unique_for_key(&nonce).ok()?;
    let ticket = ticket_key()?
        .open_in_place(nonce, aead::Aad::empty(), &mut sealed)
        .ok()?;
    String::from_utf8(ticket.to_vec())
        .ok()
        .filter(|t| !t.is_empty())
}

fn base64_encode(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn base64_decode(text: &str) -> Option<Vec<u8>> {
    base64::engine::general_purpose::STANDARD.decode(text).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{UnparsedPublicKey, ECDSA_P256_SHA256_ASN1};

    fn wrapped(json: &str) -> String {
        serde_json::json!({ "data": json }).to_string()
    }

    fn stored_keys() -> String {
        let key =
            EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &SystemRandom::new())
                .unwrap();
        let pem = format!(
            "-----BEGIN PRIVATE KEY-----\r\n{}\r\n-----END PRIVATE KEY-----",
            base64_encode(key.as_ref())
        );
        wrapped(
            &serde_json::json!({ "ec_privateKey": pem, "ec_publicKey": "", "ec_csr": "" })
                .to_string(),
        )
    }

    #[test]
    fn signs_ticket_path_and_time() {
        let guard = Guard::from_storage(
            &stored_keys(),
            &wrapped(r#"{"ticket":"tk","ts_sign":"ts.1"}"#),
        )
        .unwrap();
        let headers = guard.headers_at("/v1/message/send", 1_700_000_000).unwrap();
        let get = |name: &str| {
            headers
                .iter()
                .find(|(k, _)| *k == name)
                .map(|(_, v)| v.clone())
                .unwrap()
        };

        let public = base64_decode(&get("tt-ticket-guard-public-key")).unwrap();
        assert_eq!(
            (public.len(), public[0]),
            (65, 4),
            "an uncompressed P-256 point"
        );
        let data = base64_decode(&get("tt-ticket-guard-client-data")).unwrap();
        let data: serde_json::Value = serde_json::from_slice(&data).unwrap();
        assert_eq!(data["ts_sign"], "ts.1");
        assert_eq!(data["req_content"], "ticket,path,timestamp");
        assert_eq!(data["timestamp"], 1_700_000_000);
        let signature = base64_decode(data["req_sign"].as_str().unwrap()).unwrap();
        UnparsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, public)
            .verify(
                b"ticket=tk&path=/v1/message/send&timestamp=1700000000",
                &signature,
            )
            .unwrap();
    }

    #[test]
    fn refuses_unusable_storage_without_quoting_it() {
        let keys = stored_keys();
        let unusable = wrapped(r#"{"ec_privateKey":"secret"}"#);
        for (keys, ticket) in [
            (keys.as_str(), "{}"),
            (keys.as_str(), r#"{"ticket":"","ts_sign":"secret"}"#),
            (
                keys.as_str(),
                r#"{"encrypt_ticket":"c2VjcmV0","ts_sign":"secret"}"#,
            ),
            (
                unusable.as_str(),
                r#"{"ticket":"secret","ts_sign":"secret"}"#,
            ),
        ] {
            let error = Guard::from_storage(keys, &wrapped(ticket))
                .unwrap_err()
                .to_string();
            assert!(
                error.contains("unusable") && !error.contains("secret"),
                "{error}"
            );
        }
    }

    #[test]
    fn opens_a_sealed_ticket() {
        let mut sealed = b"tk".to_vec();
        let nonce = [7u8; aead::NONCE_LEN];
        ticket_key()
            .unwrap()
            .seal_in_place_append_tag(
                aead::Nonce::assume_unique_for_key(nonce),
                aead::Aad::empty(),
                &mut sealed,
            )
            .unwrap();
        let stored = base64_encode(&[&nonce[..], &sealed].concat());
        let ticket = serde_json::json!({ "encrypt_ticket": stored, "ts_sign": "ts" }).to_string();
        assert_eq!(
            Guard::from_storage(&stored_keys(), &wrapped(&ticket))
                .unwrap()
                .ticket,
            "tk"
        );
    }

    #[test]
    fn debug_hides_the_key() {
        let guard = Guard::from_storage(
            &stored_keys(),
            &wrapped(r#"{"ticket":"tk","ts_sign":"ts"}"#),
        )
        .unwrap();
        assert_eq!(format!("{guard:?}"), "Guard(..)");
    }
}
