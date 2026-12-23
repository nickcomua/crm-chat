//! Wire structs for Discord Remote Auth Gateway v2 (`wss://remote-auth-gateway.discord.gg/?v=2`).

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

/// Outgoing client commands on the Remote Auth Gateway.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum RemoteAuthClientMessage {
    /// Sends the base64-encoded SPKI DER 2048-bit RSA public key.
    Init { encoded_public_key: String },
    /// Sends the URL-safe base64 (no padding) SHA-256 hash of the decrypted nonce.
    NonceProof { proof: String },
    /// Keepalive heartbeat.
    Heartbeat,
}

/// Incoming server events on the Remote Auth Gateway.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum RemoteAuthServerMessage {
    Hello {
        timeout_ms: u64,
        heartbeat_interval: u64,
    },
    NonceProof {
        encrypted_nonce: String,
    },
    PendingRemoteInit {
        fingerprint: String,
    },
    PendingTicket {
        encrypted_user_payload: String,
    },
    PendingLogin {
        ticket: String,
    },
    /// Legacy v1 direct finish event (handled gracefully if ever returned).
    Finish {
        encrypted_token: String,
    },
    Cancel,
    HeartbeatAck,
}

/// Decrypted user preview received in `pending_ticket` after the phone scans the QR.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScannedUser {
    pub user_id: String,
    pub discriminator: String,
    pub avatar_hash: Option<String>,
    pub username: String,
}

impl ScannedUser {
    /// Parses Discord's colon-delimited `encrypted_user_payload` plaintext:
    /// `<id>:<discriminator>:<avatar_hash>:<username>`.
    pub fn parse_payload(plaintext: &str) -> Result<Self> {
        let mut parts = plaintext.splitn(4, ':');
        let user_id = parts
            .next()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| Error::RemoteAuth(format!("malformed user payload: {plaintext:?}")))?
            .to_owned();
        let discriminator = parts
            .next()
            .ok_or_else(|| Error::RemoteAuth(format!("malformed user payload: {plaintext:?}")))?
            .to_owned();
        let avatar_raw = parts
            .next()
            .ok_or_else(|| Error::RemoteAuth(format!("malformed user payload: {plaintext:?}")))?;
        let username = parts
            .next()
            .ok_or_else(|| Error::RemoteAuth(format!("malformed user payload: {plaintext:?}")))?
            .to_owned();

        let avatar_hash = match avatar_raw {
            "" | "0" | "null" => None,
            other => Some(other.to_owned()),
        };

        Ok(Self {
            user_id,
            discriminator,
            avatar_hash,
            username,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deserializes_remote_auth_server_messages() {
        let hello: RemoteAuthServerMessage = serde_json::from_str(
            r#"{"op":"hello","timeout_ms":120000,"heartbeat_interval":41250}"#,
        )
        .unwrap();
        assert_eq!(
            hello,
            RemoteAuthServerMessage::Hello {
                timeout_ms: 120_000,
                heartbeat_interval: 41_250
            }
        );

        let init: RemoteAuthServerMessage = serde_json::from_str(
            r#"{"op":"pending_remote_init","fingerprint":"UZ0-kOVzXDZTFVV5_QlpURSO2BQHrtkKWHNpIGoDI0k"}"#,
        )
        .unwrap();
        assert_eq!(
            init,
            RemoteAuthServerMessage::PendingRemoteInit {
                fingerprint: "UZ0-kOVzXDZTFVV5_QlpURSO2BQHrtkKWHNpIGoDI0k".to_owned()
            }
        );

        let pending_login: RemoteAuthServerMessage =
            serde_json::from_str(r#"{"op":"pending_login","ticket":"tok_ticket_123"}"#).unwrap();
        assert_eq!(
            pending_login,
            RemoteAuthServerMessage::PendingLogin {
                ticket: "tok_ticket_123".to_owned()
            }
        );
    }

    #[test]
    fn parses_decrypted_user_payload() {
        let user = ScannedUser::parse_payload("123456789:0:a_avatar123:alice_test").unwrap();
        assert_eq!(user.user_id, "123456789");
        assert_eq!(user.discriminator, "0");
        assert_eq!(user.avatar_hash.as_deref(), Some("a_avatar123"));
        assert_eq!(user.username, "alice_test");

        let no_avatar = ScannedUser::parse_payload("123456789:0:0:bob").unwrap();
        assert_eq!(no_avatar.avatar_hash, None);
    }
}
