//! Files in encrypted chats: encrypted with a per-file key before upload,
//! and kept encrypted on Meta's media servers.

use serde::{Deserialize, Serialize};

/// What a message carries about an encrypted file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EncryptedMedia {
    /// The server path of the encrypted file.
    pub direct_path: String,
    /// The 32-byte key the file's encryption keys derive from.
    #[serde(with = "base64_bytes")]
    pub media_key: Vec<u8>,
    /// SHA-256 of the plain file.
    #[serde(with = "base64_bytes")]
    pub file_sha256: Vec<u8>,
    /// SHA-256 of the encrypted file.
    #[serde(with = "base64_bytes")]
    pub file_enc_sha256: Vec<u8>,
    /// Which key derivation the file uses (`WhatsApp Image Keys`, …).
    pub media_type: MediaType,
}

/// The HKDF info string of a file kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MediaType {
    Image,
    Video,
    Audio,
    Document,
    Sticker,
}

mod base64_bytes {
    use base64::Engine;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(bytes: &[u8], serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&base64::engine::general_purpose::STANDARD.encode(bytes))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<u8>, D::Error> {
        let text = String::deserialize(deserializer)?;
        base64::engine::general_purpose::STANDARD
            .decode(text)
            .map_err(serde::de::Error::custom)
    }
}
