//! Discord QR Remote Auth v2 (`wss://remote-auth-gateway.discord.gg/?v=2`).
//!
//! Performs the ephemeral RSA-2048 OAEP-SHA256 handshake, emits the QR URL
//! (`https://discord.com/ra/<fingerprint>`), waits for the user to scan and approve
//! with the Discord phone app, exchanges the `pending_login` ticket at
//! `POST /api/v9/users/@me/remote-auth/login`, decrypts `encrypted_token`, and
//! verifies the resulting session.

use std::time::Duration;

use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine as _;
use futures_util::{SinkExt, StreamExt};
use http::header::{ORIGIN, USER_AGENT};
use rsa::pkcs8::EncodePublicKey;
use rsa::{Oaep, RsaPrivateKey, RsaPublicKey};
use sha2::{Digest, Sha256};
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message as WsMessage;

use crate::error::{Error, Result};
use crate::model::{account_from_wire, QrLoginEvent};
use crate::properties::WEB_USER_AGENT;
use crate::proto::remote_auth::{RemoteAuthClientMessage, RemoteAuthServerMessage, ScannedUser};
use crate::rest::RestClient;
use crate::session::Session;
use crate::tls;

pub const REMOTE_AUTH_GATEWAY_URL: &str = "wss://remote-auth-gateway.discord.gg/?v=2";
pub const REMOTE_AUTH_QR_PREFIX: &str = "https://discord.com/ra/";

/// Ephemeral 2048-bit RSA keypair used for one Remote Auth v2 session.
pub struct EphemeralRsaKey {
    private: RsaPrivateKey,
    encoded_public_key: String,
}

impl EphemeralRsaKey {
    /// Generates a fresh 2048-bit RSA keypair on a blocking worker thread.
    pub async fn generate() -> Result<Self> {
        tokio::task::spawn_blocking(Self::generate_sync)
            .await
            .map_err(|err| Error::Crypto(format!("RSA keygen task failed: {err}")))?
    }

    pub fn generate_sync() -> Result<Self> {
        let mut rng = rand::rngs::OsRng;
        let private = RsaPrivateKey::new(&mut rng, 2048)
            .map_err(|err| Error::Crypto(format!("RSA-2048 keygen failed: {err}")))?;
        let public = RsaPublicKey::from(&private);
        let spki_der = public
            .to_public_key_der()
            .map_err(|err| Error::Crypto(format!("encode SPKI DER failed: {err}")))?;
        let encoded_public_key = STANDARD.encode(spki_der.as_bytes());
        Ok(Self {
            private,
            encoded_public_key,
        })
    }

    pub fn encoded_public_key(&self) -> &str {
        &self.encoded_public_key
    }

    /// Decrypts a base64 RSA-OAEP-SHA256 ciphertext with the ephemeral private key.
    pub fn decrypt_base64(&self, b64: &str) -> Result<Vec<u8>> {
        let ciphertext = STANDARD
            .decode(b64)
            .map_err(|err| Error::Crypto(format!("invalid base64 ciphertext: {err}")))?;
        self.private
            .decrypt(Oaep::new::<Sha256>(), &ciphertext)
            .map_err(|err| Error::Crypto(format!("RSA-OAEP-SHA256 decrypt failed: {err}")))
    }

    /// Computes Discord's Remote Auth `nonce_proof`:
    /// `base64url_nopad(sha256(rsa_oaep_sha256_decrypt(encrypted_nonce)))`.
    pub fn solve_nonce_proof(&self, encrypted_nonce: &str) -> Result<String> {
        let decrypted = self.decrypt_base64(encrypted_nonce)?;
        let digest = Sha256::digest(&decrypted);
        Ok(URL_SAFE_NO_PAD.encode(digest))
    }
}

/// Connects to `wss://remote-auth-gateway.discord.gg/?v=2` with `Origin: https://discord.com`.
async fn connect_remote_auth() -> Result<
    tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
> {
    let mut req = REMOTE_AUTH_GATEWAY_URL
        .into_client_request()
        .map_err(|err| Error::RemoteAuth(format!("build WS request: {err}")))?;
    let headers = req.headers_mut();
    headers.insert(ORIGIN, "https://discord.com".parse().expect("origin"));
    headers.insert(USER_AGENT, WEB_USER_AGENT.parse().expect("ua"));

    let (ws, _resp) =
        tokio_tungstenite::connect_async_tls_with_config(req, None, false, Some(tls::ws_connector()))
            .await
            .map_err(|err| Error::RemoteAuth(format!("connect remote auth gateway: {err}")))?;
    Ok(ws)
}

/// Runs the unauthenticated Remote Auth v2 handshake through `pending_remote_init` and closes
/// immediately, returning the generated QR URL (`https://discord.com/ra/<fingerprint>`).
///
/// Touches no user account; verifies TLS, WebSocket `Origin`, RSA-OAEP decryption, and
/// `nonce_proof` calculation against Discord's live Remote Auth gateway.
pub async fn probe_remote_auth_handshake() -> Result<String> {
    let key = EphemeralRsaKey::generate().await?;
    let mut ws = connect_remote_auth().await?;

    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline {
        let remaining = deadline.saturating_duration_since(Instant::now());
        let next = tokio::time::timeout(remaining, ws.next())
            .await
            .map_err(|_| Error::RemoteAuth("timed out waiting for remote auth handshake".into()))?;
        let Some(frame) = next else {
            return Err(Error::RemoteAuth("remote auth socket closed early".into()));
        };
        let frame = frame.map_err(|err| Error::RemoteAuth(format!("WS read error: {err}")))?;
        let WsMessage::Text(text) = frame else {
            continue;
        };
        let msg: RemoteAuthServerMessage = serde_json::from_str(&text)
            .map_err(|err| Error::RemoteAuth(format!("parse remote auth frame: {err}; raw={text}")))?;

        match msg {
            RemoteAuthServerMessage::Hello { .. } => {
                send_client_msg(
                    &mut ws,
                    &RemoteAuthClientMessage::Init {
                        encoded_public_key: key.encoded_public_key().to_owned(),
                    },
                )
                .await?;
            }
            RemoteAuthServerMessage::NonceProof { encrypted_nonce } => {
                let proof = key.solve_nonce_proof(&encrypted_nonce)?;
                send_client_msg(&mut ws, &RemoteAuthClientMessage::NonceProof { proof }).await?;
            }
            RemoteAuthServerMessage::PendingRemoteInit { fingerprint } => {
                let _ = ws.close(None).await;
                return Ok(format!("{REMOTE_AUTH_QR_PREFIX}{fingerprint}"));
            }
            RemoteAuthServerMessage::Cancel => {
                return Err(Error::RemoteAuth("remote auth cancelled by server".into()));
            }
            _ => {}
        }
    }

    Err(Error::RemoteAuth("remote auth handshake timed out".into()))
}

/// Runs the full interactive QR Remote Auth v2 login flow.
///
/// Calls `on_event` for [`QrLoginEvent::Qr`], [`QrLoginEvent::Scanned`],
/// [`QrLoginEvent::Authorized`], or [`QrLoginEvent::Cancelled`], and returns the
/// persisted-ready [`Session`] on approval.
pub async fn run_qr_login<F>(mut on_event: F) -> Result<Session>
where
    F: FnMut(QrLoginEvent),
{
    let rest = RestClient::unauthenticated()?;
    // Refresh build number and capture initial cookies/fingerprint before login.
    let build_number = match rest.refresh_client_build_number().await {
        Ok(b) => b,
        Err(_) => crate::properties::FALLBACK_CLIENT_BUILD_NUMBER,
    };
    let fingerprint_preauth = rest
        .fetch_experiments()
        .await
        .ok()
        .and_then(|e| e.fingerprint);

    let key = EphemeralRsaKey::generate().await?;
    let mut ws = connect_remote_auth().await?;

    let mut heartbeat_interval = Duration::from_millis(41_250);
    let mut next_heartbeat = Instant::now() + heartbeat_interval;
    let mut deadline = Instant::now() + Duration::from_secs(120);

    loop {
        if Instant::now() >= deadline {
            return Err(Error::RemoteAuth("QR login timed out before confirmation".into()));
        }

        tokio::select! {
            _ = tokio::time::sleep_until(next_heartbeat) => {
                send_client_msg(&mut ws, &RemoteAuthClientMessage::Heartbeat).await?;
                next_heartbeat = Instant::now() + heartbeat_interval;
            }
            frame = ws.next() => {
                let Some(frame) = frame else {
                    return Err(Error::RemoteAuth("remote auth WebSocket closed before completion".into()));
                };
                let frame = frame.map_err(|err| Error::RemoteAuth(format!("WS read error: {err}")))?;
                let text = match frame {
                    WsMessage::Text(t) => t,
                    WsMessage::Close(cf) => {
                        return Err(Error::RemoteAuth(format!("remote auth closed: {cf:?}")));
                    }
                    _ => continue,
                };

                let msg: RemoteAuthServerMessage = serde_json::from_str(&text)
                    .map_err(|err| Error::RemoteAuth(format!("parse remote auth message: {err}; raw={text}")))?;

                match msg {
                    RemoteAuthServerMessage::Hello {
                        timeout_ms,
                        heartbeat_interval: hb_ms,
                    } => {
                        heartbeat_interval = Duration::from_millis(hb_ms.max(5_000));
                        next_heartbeat = Instant::now() + heartbeat_interval;
                        deadline = Instant::now() + Duration::from_millis(timeout_ms.max(30_000));

                        send_client_msg(
                            &mut ws,
                            &RemoteAuthClientMessage::Init {
                                encoded_public_key: key.encoded_public_key().to_owned(),
                            },
                        )
                        .await?;
                    }
                    RemoteAuthServerMessage::NonceProof { encrypted_nonce } => {
                        let proof = key.solve_nonce_proof(&encrypted_nonce)?;
                        send_client_msg(&mut ws, &RemoteAuthClientMessage::NonceProof { proof })
                            .await?;
                    }
                    RemoteAuthServerMessage::PendingRemoteInit { fingerprint } => {
                        let url = format!("{REMOTE_AUTH_QR_PREFIX}{fingerprint}");
                        on_event(QrLoginEvent::Qr { url, fingerprint });
                    }
                    RemoteAuthServerMessage::PendingTicket {
                        encrypted_user_payload,
                    } => {
                        let raw_bytes = key.decrypt_base64(&encrypted_user_payload)?;
                        let plaintext = String::from_utf8(raw_bytes).map_err(|err| {
                            Error::RemoteAuth(format!("invalid UTF-8 in user payload: {err}"))
                        })?;
                        let scanned = ScannedUser::parse_payload(&plaintext)?;
                        on_event(QrLoginEvent::Scanned(scanned));
                    }
                    RemoteAuthServerMessage::PendingLogin { ticket } => {
                        let encrypted_token = rest.exchange_remote_auth_ticket(ticket).await?;
                        let token_bytes = key.decrypt_base64(&encrypted_token)?;
                        let token = String::from_utf8(token_bytes).map_err(|err| {
                            Error::RemoteAuth(format!("invalid UTF-8 in decrypted token: {err}"))
                        })?;
                        let _ = ws.close(None).await;
                        let cookies = rest.preauth_cookies().await;
                        return finalize_session(
                            token,
                            build_number,
                            fingerprint_preauth,
                            cookies,
                            &mut on_event,
                        )
                        .await;
                    }
                    RemoteAuthServerMessage::Finish { encrypted_token } => {
                        let token_bytes = key.decrypt_base64(&encrypted_token)?;
                        let token = String::from_utf8(token_bytes).map_err(|err| {
                            Error::RemoteAuth(format!("invalid UTF-8 in decrypted token: {err}"))
                        })?;
                        let _ = ws.close(None).await;
                        let cookies = rest.preauth_cookies().await;
                        return finalize_session(
                            token,
                            build_number,
                            fingerprint_preauth,
                            cookies,
                            &mut on_event,
                        )
                        .await;
                    }
                    RemoteAuthServerMessage::Cancel => {
                        on_event(QrLoginEvent::Cancelled);
                        let _ = ws.close(None).await;
                        return Err(Error::RemoteAuth("login cancelled on mobile device".into()));
                    }
                    RemoteAuthServerMessage::HeartbeatAck => {}
                }
            }
        }
    }
}

async fn finalize_session<F>(
    token: String,
    build_number: u64,
    fingerprint_preauth: Option<String>,
    preauth_cookies: std::collections::BTreeMap<String, String>,
    on_event: &mut F,
) -> Result<Session>
where
    F: FnMut(QrLoginEvent),
{
    let mut provisional = Session::new(token, String::new(), String::new(), None, None, build_number);
    provisional.fingerprint = fingerprint_preauth;
    provisional.cookies = preauth_cookies;
    let authed_rest = RestClient::with_session(provisional)?;
    let wire_user = authed_rest.current_user().await?;
    let account = account_from_wire(&wire_user);

    let mut session = authed_rest
        .session_snapshot()
        .await
        .ok_or_else(|| Error::RemoteAuth("missing session after user fetch".into()))?;
    session.user_id = account.id.clone();
    session.username = account.username.clone();
    session.display_name = Some(account.display_name.clone());
    session.avatar_hash = wire_user.avatar.map(|h| h.to_string());

    on_event(QrLoginEvent::Authorized(account));
    Ok(session)
}

/// Non-blocking poll result for an in-progress QR Remote Auth v2 login.
#[derive(Debug, Clone)]
pub enum QrPollState {
    Pending { url: String },
    Authorized(Box<Session>),
    Failed(String),
}

#[derive(Debug, Clone)]
enum InternalQrState {
    Starting,
    Pending { url: String },
    Authorized(Box<Session>),
    Failed(String),
}

/// An in-progress QR Remote Auth v2 login driven by a background task.
///
/// Dropping this handle aborts the background Remote Auth WebSocket cleanly.
pub struct PendingQrLogin {
    qr_url: String,
    rx: tokio::sync::watch::Receiver<InternalQrState>,
    task: tokio::task::JoinHandle<()>,
    /// The phone has scanned the code (and shows its confirmation).
    scanned: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl PendingQrLogin {
    /// Connects to Discord's Remote Auth v2 gateway, completes the RSA-OAEP handshake,
    /// and resolves once the QR link (`https://discord.com/ra/<fingerprint>`) is ready.
    pub async fn start() -> Result<Self> {
        let (tx, mut rx) = tokio::sync::watch::channel(InternalQrState::Starting);
        let scanned = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let seen = std::sync::Arc::clone(&scanned);
        let task = tokio::spawn(async move {
            let tx_events = tx.clone();
            let outcome = run_qr_login(|event| {
                match event {
                    QrLoginEvent::Qr { url, .. } => {
                        let _ = tx_events.send(InternalQrState::Pending { url });
                    }
                    QrLoginEvent::Scanned(_) => {
                        seen.store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                    _ => {}
                }
            })
            .await;
            match outcome {
                Ok(session) => {
                    let _ = tx.send(InternalQrState::Authorized(Box::new(session)));
                }
                Err(err) => {
                    let _ = tx.send(InternalQrState::Failed(err.to_string()));
                }
            }
        });

        let wait = tokio::time::timeout(Duration::from_secs(25), async {
            loop {
                {
                    let state = rx.borrow();
                    match &*state {
                        InternalQrState::Starting => {}
                        InternalQrState::Pending { url } => return Ok(url.clone()),
                        InternalQrState::Authorized(_) => {
                            return Err(Error::RemoteAuth(
                                "remote auth finished before QR init".into(),
                            ));
                        }
                        InternalQrState::Failed(msg) => return Err(Error::RemoteAuth(msg.clone())),
                    }
                }
                if rx.changed().await.is_err() {
                    return Err(Error::RemoteAuth("remote auth task ended early".into()));
                }
            }
        })
        .await;

        match wait {
            Ok(Ok(qr_url)) => Ok(Self {
                qr_url,
                rx,
                task,
                scanned,
            }),
            Ok(Err(err)) => {
                task.abort();
                Err(err)
            }
            Err(_) => {
                task.abort();
                Err(Error::RemoteAuth(
                    "timed out waiting for Discord QR code".into(),
                ))
            }
        }
    }

    pub fn qr_url(&self) -> &str {
        &self.qr_url
    }

    /// Whether the phone has scanned the code: the person is confirming
    /// the login there.
    pub fn scanned(&self) -> bool {
        self.scanned.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub fn poll(&self) -> QrPollState {
        match &*self.rx.borrow() {
            InternalQrState::Starting => QrPollState::Pending {
                url: self.qr_url.clone(),
            },
            InternalQrState::Pending { url } => QrPollState::Pending { url: url.clone() },
            InternalQrState::Authorized(session) => QrPollState::Authorized(session.clone()),
            InternalQrState::Failed(msg) => QrPollState::Failed(msg.clone()),
        }
    }

    pub fn cancel(self) {
        self.task.abort();
    }
}

impl Drop for PendingQrLogin {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn send_client_msg(
    ws: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    msg: &RemoteAuthClientMessage,
) -> Result<()> {
    let text = serde_json::to_string(msg)
        .map_err(|err| Error::RemoteAuth(format!("encode client frame: {err}")))?;
    ws.send(WsMessage::Text(text.into()))
        .await
        .map_err(|err| Error::RemoteAuth(format!("send WS frame: {err}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rsa_oaep_sha256_nonce_proof_roundtrip() {
        let key = EphemeralRsaKey::generate_sync().expect("keygen");
        assert!(!key.encoded_public_key().is_empty());

        let pub_key = RsaPublicKey::from(&key.private);
        let nonce = b"random-server-nonce-32-bytes!!!!";
        let mut rng = rand::rngs::OsRng;
        let encrypted = pub_key
            .encrypt(&mut rng, Oaep::new::<Sha256>(), nonce)
            .expect("encrypt");
        let b64 = STANDARD.encode(encrypted);

        let proof = key.solve_nonce_proof(&b64).expect("solve proof");
        let expected = URL_SAFE_NO_PAD.encode(Sha256::digest(nonce));
        assert_eq!(proof, expected);
        assert!(!proof.contains('='));
    }
}
