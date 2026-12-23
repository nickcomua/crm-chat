//! Files in encrypted chats: encrypted with a per-file key before upload,
//! and kept encrypted on Meta's media servers.

use crm_chat_chrome_net::wreq;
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
    /// The upload's id, by which the backup names a fresh link to it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object_id: Option<String>,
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

impl MediaType {
    fn wacore(self) -> wacore::download::MediaType {
        match self {
            MediaType::Image => wacore::download::MediaType::Image,
            MediaType::Video => wacore::download::MediaType::Video,
            MediaType::Audio => wacore::download::MediaType::Audio,
            MediaType::Document => wacore::download::MediaType::Document,
            MediaType::Sticker => wacore::download::MediaType::Sticker,
        }
    }

    /// The upload's `media_type` header.
    fn upload_name(self) -> &'static str {
        match self {
            MediaType::Image => "image",
            MediaType::Video => "video",
            MediaType::Audio => "audio",
            MediaType::Document => "document",
            MediaType::Sticker => "sticker",
        }
    }
}

/// The CDN host that serves every encrypted file's direct path.
const DOWNLOAD_HOST: &str = "https://scontent.xx.fbcdn.net";

/// Downloads and decrypts an encrypted chat's file.
pub async fn download(
    http: &crate::meta::http::Http,
    media: &EncryptedMedia,
    report: &crate::meta::http::Report,
) -> Result<Vec<u8>, crate::Error> {
    let url = url::Url::parse(&format!("{DOWNLOAD_HOST}{}", media.direct_path))
        .map_err(|e| crate::Error::Protocol(format!("bad direct path: {e}")))?;
    let response = http
        .get_reporting(url, crate::meta::http::Fetch::Media, report)
        .await?;
    if response.status != 200 {
        return Err(crate::Error::Http(format!(
            "the file answered HTTP {}",
            response.status
        )));
    }
    let plain = wacore::download::DownloadUtils::verify_and_decrypt(
        &response.body,
        &media.media_key,
        media.media_type.wacore(),
    )
    .map_err(|e| crate::Error::Protocol(format!("could not decrypt the file: {e}")))?;
    if !media.file_sha256.is_empty() {
        use sha2::Digest;
        if sha2::Sha256::digest(&plain).as_slice() != media.file_sha256.as_slice() {
            return Err(crate::Error::Protocol(
                "the file does not match its hash".to_owned(),
            ));
        }
    }
    Ok(plain)
}

/// From this many bytes on, an upload says how far it is.
const REPORTED: usize = 1024 * 1024;

/// What an upload returns.
#[derive(Deserialize)]
struct UploadAnswer {
    direct_path: String,
    #[serde(default)]
    object_id: Option<String>,
}

/// Encrypts a file and uploads it as the web client does
/// (`/uploads/messenger_eb/<encrypted file hash>`). Returns the encrypted
/// file's description and its object id. A big one tells `report` how far it
/// is.
pub async fn upload(
    http: &crate::meta::http::Http,
    graphql: &crate::meta::graphql::GraphQl,
    plain: &[u8],
    media_type: MediaType,
    report: crate::meta::http::Report,
) -> Result<(EncryptedMedia, Option<String>), crate::Error> {
    use base64::Engine;
    let encrypted = wacore::upload::encrypt_media(plain, media_type.wacore())
        .map_err(|e| crate::Error::Protocol(format!("could not encrypt the file: {e}")))?;
    let b64 = |bytes: &[u8]| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes);
    let name = b64(&encrypted.file_enc_sha256);
    let token: [u8; 32] = rand::random();
    let mut url = http
        .origin()
        .join(&format!("/uploads/messenger_eb/{name}"))
        .map_err(|e| crate::Error::Protocol(format!("upload URL: {e}")))?;
    {
        let mut query = url.query_pairs_mut();
        query.append_pair("direct_ip", "0");
        query.append_pair("token", &b64(&token));
        for (key, value) in graphql.request_params() {
            if key != "av" {
                query.append_pair(&key, &value);
            }
        }
    }
    let length = encrypted.data_to_upload.len().to_string();
    let content_type = "application/octet-stream".to_owned();
    let data = encrypted.data_to_upload.clone();
    let body = if data.len() < REPORTED {
        crate::meta::http::Body::Bytes { content_type, data }
    } else {
        crate::meta::http::Body::Counted {
            content_type,
            data,
            report,
        }
    };
    let response = http
        .send(
            wreq::Method::POST,
            url,
            crate::meta::http::Fetch::Api,
            &[
                ("offset", "0".to_owned()),
                ("x-entity-length", length),
                ("x-entity-name", name.clone()),
                ("x-entity-type", "application/octet-stream".to_owned()),
                ("desired_upload_handler", "encrypted_backups".to_owned()),
                ("media_type", media_type.upload_name().to_owned()),
            ],
            Some(body),
        )
        .await?;
    let answer: UploadAnswer = serde_json::from_slice(&response.body).map_err(|e| {
        crate::Error::Protocol(format!(
            "the upload answered HTTP {}: {e}: {}",
            response.status,
            String::from_utf8_lossy(&response.body[..response.body.len().min(300)])
        ))
    })?;
    Ok((
        EncryptedMedia {
            direct_path: answer.direct_path,
            media_key: encrypted.media_key.to_vec(),
            file_sha256: encrypted.file_sha256.to_vec(),
            file_enc_sha256: encrypted.file_enc_sha256.to_vec(),
            media_type,
            object_id: answer.object_id.clone(),
        },
        answer.object_id,
    ))
}

pub(crate) mod base64_bytes {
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
