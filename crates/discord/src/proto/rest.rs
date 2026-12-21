//! Typed REST API v9 request and response structs.

use serde::{Deserialize, Deserializer, Serialize};

use crate::error::CaptchaChallenge;

/// `POST /api/v9/users/@me/channels` request body: a DM (one recipient) or
/// a group DM (none, or several).
#[derive(Debug, Clone, Serialize)]
pub struct CreatePrivateChannelRequest {
    pub recipients: Vec<String>,
}

/// `PATCH /api/v9/channels/{id}` request body naming a group DM.
#[derive(Debug, Clone, Serialize)]
pub struct RenameChannelRequest {
    pub name: String,
}

/// `POST /api/v9/channels/{id}/messages` request body.
#[derive(Debug, Clone, Serialize)]
pub struct CreateMessageRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    pub nonce: String,
    pub tts: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flags: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_reference: Option<MessageReferenceRequest>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<MessageAttachmentRequest>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sticker_ids: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed_mentions: Option<AllowedMentionsRequest>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub poll: Option<crate::polls::PollRequest>,
}

/// Reply (`type = 0`) or forward (`type = 1`) reference attached to `POST /messages`.
#[derive(Debug, Clone, Serialize)]
pub struct MessageReferenceRequest {
    #[serde(rename = "type")]
    pub kind: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel_id: Option<String>,
    pub message_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guild_id: Option<String>,
    pub fail_if_not_exists: bool,
}

/// Uploaded attachment metadata referenced in `POST /messages` after the 2-step GCS `PUT`.
#[derive(Debug, Clone, Serialize)]
pub struct MessageAttachmentRequest {
    pub id: String,
    pub filename: String,
    pub uploaded_filename: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_secs: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub waveform: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AllowedMentionsRequest {
    pub parse: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replied_user: Option<bool>,
}

/// `PATCH /api/v9/channels/{id}/messages/{mid}` request body.
#[derive(Debug, Clone, Serialize)]
pub struct EditMessageRequest {
    pub content: String,
}

/// `POST /api/v9/channels/{id}/attachments` request body (step 1 of 2-step cloud upload).
#[derive(Debug, Clone, Serialize)]
pub struct CreateAttachmentsRequest {
    pub files: Vec<AttachmentUploadSlot>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AttachmentUploadSlot {
    pub id: u64,
    pub filename: String,
    pub file_size: u64,
}

/// `POST /api/v9/channels/{id}/attachments` response body.
#[derive(Debug, Clone, Deserialize)]
pub struct CreateAttachmentsResponse {
    pub attachments: Vec<AttachmentUploadTarget>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AttachmentUploadTarget {
    #[serde(deserialize_with = "de_string_or_u64")]
    pub id: u64,
    pub upload_url: String,
    pub upload_filename: String,
}

/// `POST /api/v9/attachments/refresh-urls` request body.
#[derive(Debug, Clone, Serialize)]
pub struct RefreshUrlsRequest {
    pub attachment_urls: Vec<String>,
}

/// `POST /api/v9/attachments/refresh-urls` response body.
#[derive(Debug, Clone, Deserialize)]
pub struct RefreshUrlsResponse {
    pub refreshed_urls: Vec<RefreshedAttachmentUrl>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RefreshedAttachmentUrl {
    pub original: String,
    pub refreshed: String,
}

/// `POST /api/v9/channels/{id}/messages/{mid}/ack` request body.
#[derive(Debug, Clone, Serialize)]
pub struct AckRequest {
    pub token: Option<String>,
}

/// `POST /api/v9/channels/{id}/messages/{mid}/ack` response body.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct AckResponse {
    #[serde(default)]
    pub token: Option<String>,
}

/// `POST /api/v9/users/@me/remote-auth/login` request body.
#[derive(Debug, Clone, Serialize)]
pub struct RemoteAuthLoginRequest {
    pub ticket: String,
}

/// `POST /api/v9/users/@me/remote-auth/login` response body.
#[derive(Debug, Clone, Deserialize)]
pub struct RemoteAuthLoginResponse {
    pub encrypted_token: String,
}

/// `GET /api/v9/experiments` pre-auth response subset.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ExperimentsResponse {
    #[serde(default)]
    pub fingerprint: Option<String>,
    /// The installation id the web client then sends as `X-Installation-ID`.
    #[serde(default)]
    pub installation: Option<String>,
}

/// Structured Discord REST error payload (including rate limit and captcha fields).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct DiscordErrorBody {
    #[serde(default)]
    pub code: Option<u64>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub retry_after: Option<f64>,
    #[serde(default)]
    pub captcha_key: Option<Vec<String>>,
    #[serde(default)]
    pub captcha_service: Option<String>,
    #[serde(default)]
    pub captcha_sitekey: Option<String>,
    #[serde(default)]
    pub captcha_rqdata: Option<String>,
    #[serde(default)]
    pub captcha_rqtoken: Option<String>,
    #[serde(default)]
    pub captcha_session_id: Option<String>,
}

impl DiscordErrorBody {
    pub fn into_captcha(self) -> Option<CaptchaChallenge> {
        let captcha_key = self.captcha_key?;
        if captcha_key.is_empty() && self.captcha_service.is_none() {
            return None;
        }
        Some(CaptchaChallenge {
            captcha_key,
            captcha_service: self.captcha_service,
            captcha_sitekey: self.captcha_sitekey,
            captcha_rqdata: self.captcha_rqdata,
            captcha_rqtoken: self.captcha_rqtoken,
            captcha_session_id: self.captcha_session_id,
        })
    }
}

fn de_string_or_u64<'de, D>(deserializer: D) -> Result<u64, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum StringOrU64 {
        Num(u64),
        Str(String),
    }

    match StringOrU64::deserialize(deserializer)? {
        StringOrU64::Num(v) => Ok(v),
        StringOrU64::Str(s) => s.parse::<u64>().map_err(serde::de::Error::custom),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_create_attachments_and_refresh_urls() {
        let resp: CreateAttachmentsResponse = serde_json::from_str(
            r#"{
              "attachments": [{
                "id": "0",
                "upload_url": "https://discord-attachments-uploads-prd.storage.googleapis.com/abc",
                "upload_filename": "uuid/photo.png"
              }]
            }"#,
        )
        .unwrap();
        assert_eq!(resp.attachments.len(), 1);
        assert_eq!(resp.attachments[0].id, 0);
        assert_eq!(resp.attachments[0].upload_filename, "uuid/photo.png");

        let refreshed: RefreshUrlsResponse = serde_json::from_str(
            r#"{
              "refreshed_urls": [{
                "original": "https://cdn.discordapp.com/attachments/1/2/a.png",
                "refreshed": "https://cdn.discordapp.com/attachments/1/2/a.png?ex=6789&is=1234&hm=abcd"
              }]
            }"#,
        )
        .unwrap();
        assert_eq!(refreshed.refreshed_urls.len(), 1);
        assert!(refreshed.refreshed_urls[0].refreshed.contains("ex=6789"));
    }

    #[test]
    fn parses_captcha_error_body() {
        let body: DiscordErrorBody = serde_json::from_str(
            r#"{
              "captcha_key": ["captcha-required"],
              "captcha_sitekey": "site-key-123",
              "captcha_service": "hcaptcha",
              "captcha_rqdata": "rq",
              "captcha_rqtoken": "tok",
              "captcha_session_id": "sess"
            }"#,
        )
        .unwrap();
        let cap = body.into_captcha().expect("captcha");
        assert_eq!(cap.captcha_service.as_deref(), Some("hcaptcha"));
        assert_eq!(cap.captcha_sitekey.as_deref(), Some("site-key-123"));
    }
}
