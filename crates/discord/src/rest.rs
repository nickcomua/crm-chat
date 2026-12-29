//! Discord REST API v9 client over `wreq` (BoringSSL as Chrome, `crate::tls`) with official web headers,
//! cookie persistence, per-route rate-limit buckets, 2-step GCS attachment uploads, and CDN
//! URL refresh.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crm_chat_chrome_net::wreq::{self, Method, Response, StatusCode};
use http::header::{AUTHORIZATION, CONTENT_TYPE, COOKIE, SET_COOKIE};
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use serde::de::DeserializeOwned;
use serde::Serialize;
use tokio::sync::{watch, Mutex};
pub(crate) use twilight_model::channel::Message as WireMessage;
use twilight_model::user::User as WireUser;
use url::Url;

use crate::error::{Error, Result};
use crate::model::UploadMedia;
use crate::properties::{
    self, cross_site_headers, web_headers, ClientProperties, RequestContext, WebIdentity,
};
use crate::proto::gateway::WirePrivateChannel;
use crate::proto::rest::{
    AckRequest, AckResponse, AllowedMentionsRequest, AttachmentUploadSlot,
    CreateAttachmentsRequest, CreateAttachmentsResponse, CreateMessageRequest,
    CreatePrivateChannelRequest, DiscordErrorBody, EditMessageRequest, ExperimentsResponse,
    MessageAttachmentRequest, MessageReferenceRequest, RefreshUrlsRequest, RefreshUrlsResponse,
    RemoteAuthLoginRequest, RemoteAuthLoginResponse, RenameChannelRequest,
};
use crate::refused::{self, Refusals};
use crate::session::{now_unix_secs, Session, SessionStore};
use crate::snowflake;
use crate::tls;
use crate::voice;

/// How many channels one request marks read, at most.
pub(crate) const ACKS_AT_ONCE: usize = 100;

pub const API_BASE: &str = "https://discord.com/api/v9";

/// Where in its app the web client says a change of a relationship was made.
const PROFILE_CONTEXT: &str = "User Profile";

/// The `X-Context-Properties` header: where in the app something was done.
fn context(location: &str) -> String {
    let said = serde_json::json!({ "location": location }).to_string();
    base64::Engine::encode(&base64::engine::general_purpose::STANDARD, said)
}

/// The longest wait Discord may ask for, in seconds, before a request fails
/// instead: nothing is asked again earlier than it said.
const LONGEST_WAIT: f64 = 60.0;

#[derive(Debug, Default)]
struct RateLimitState {
    route_to_bucket: HashMap<String, String>,
    bucket_reset_at: HashMap<String, Instant>,
    global_reset_at: Option<Instant>,
}

/// Asynchronous HTTP client for Discord's REST API v9.
#[derive(Clone)]
pub struct RestClient {
    http: wreq::Client,
    /// Separate bare client for pre-signed Google Cloud Storage `PUT`s and CDN downloads
    /// (must not carry Discord `Authorization` or `X-Super-Properties` headers).
    raw_http: wreq::Client,
    session: Arc<Mutex<Option<Session>>>,
    preauth_cookies: Arc<Mutex<BTreeMap<String, String>>>,
    preauth_fingerprint: Arc<Mutex<Option<String>>>,
    preauth_installation: Arc<Mutex<Option<String>>>,
    rate_limits: Arc<Mutex<RateLimitState>>,
    fallback_build_number: Arc<Mutex<u64>>,
    locale: String,
    timezone: String,
    /// Where the session is kept: a 401 reads it again, in case another
    /// client of this account (a second process) took a rotated token.
    store: Option<SessionStore>,
    /// What Discord wants the person to do first, once it said so (the
    /// Gateway, or an answer here). Nothing is asked for the account then.
    asks: watch::Sender<Option<String>>,
    /// While Discord's edge refuses this connection, nothing is asked.
    refusals: Arc<std::sync::Mutex<Refusals>>,
    /// `API_BASE`; the tests have their own.
    pub(crate) api_base: String,
    /// The network half took the network away (`Network::lose_network`).
    #[cfg(any(test, feature = "testing"))]
    lost: Arc<std::sync::atomic::AtomicBool>,
}

/// Discord's code for "you need to verify your account in order to perform
/// this action".
const VERIFY_FIRST: u64 = 40_002;
/// Discord's code for "two factor is required for this operation": the
/// account's password, a code or a passkey, asked for this one request.
const PASSWORD_FIRST: u64 = 60_003;

/// Whether an answer says the account has to be verified first.
fn wants_person(body: &str) -> bool {
    serde_json::from_str::<DiscordErrorBody>(body)
        .is_ok_and(|error| error.code == Some(VERIFY_FIRST))
}

/// Whether a 401 is about this one request: Discord wants the password (or
/// a code) for it, and the login itself is good.
fn wants_password(body: &str) -> bool {
    serde_json::from_str::<DiscordErrorBody>(body)
        .is_ok_and(|error| error.code == Some(PASSWORD_FIRST))
}

impl RestClient {
    /// Creates an unauthenticated REST client (used for login, build-number discovery, and probes).
    pub fn unauthenticated() -> Result<Self> {
        let user_agent = WebIdentity::default().user_agent;
        let http = build_http_client(&user_agent)?;
        let raw_http = build_http_client(&user_agent)?;
        Ok(Self {
            http,
            raw_http,
            session: Arc::new(Mutex::new(None)),
            preauth_cookies: Arc::new(Mutex::new(BTreeMap::new())),
            preauth_fingerprint: Arc::new(Mutex::new(None)),
            preauth_installation: Arc::new(Mutex::new(None)),
            rate_limits: Arc::new(Mutex::new(RateLimitState::default())),
            fallback_build_number: Arc::new(Mutex::new(properties::FALLBACK_CLIENT_BUILD_NUMBER)),
            locale: "en-US".to_owned(),
            timezone: "UTC".to_owned(),
            store: None,
            asks: watch::Sender::new(None),
            refusals: Arc::default(),
            api_base: API_BASE.to_owned(),
            #[cfg(any(test, feature = "testing"))]
            lost: Arc::default(),
        })
    }

    /// Takes the network away, or gives it back: meanwhile every request
    /// and every new Gateway connection fails as unreachable.
    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn lose_network(&self, lost: bool) {
        self.lost.store(lost, std::sync::atomic::Ordering::SeqCst);
    }

    /// Fails while the network is taken away (tests only).
    pub(crate) fn reachable(&self) -> Result<()> {
        #[cfg(any(test, feature = "testing"))]
        if self.lost.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(Error::Unreachable("the network is away".to_owned()));
        }
        Ok(())
    }

    /// Creates an authenticated REST client bound to a [`Session`].
    pub fn with_session(session: Session) -> Result<Self> {
        let locale = session.locale.clone();
        let timezone = session.timezone.clone();
        let build_num = session.client_build_number;
        let http = build_http_client(&session.identity.user_agent)?;
        let raw_http = build_http_client(&session.identity.user_agent)?;
        Ok(Self {
            http,
            raw_http,
            session: Arc::new(Mutex::new(Some(session))),
            preauth_cookies: Arc::new(Mutex::new(BTreeMap::new())),
            preauth_fingerprint: Arc::new(Mutex::new(None)),
            preauth_installation: Arc::new(Mutex::new(None)),
            rate_limits: Arc::new(Mutex::new(RateLimitState::default())),
            fallback_build_number: Arc::new(Mutex::new(build_num)),
            locale,
            timezone,
            store: None,
            asks: watch::Sender::new(None),
            refusals: Arc::default(),
            api_base: API_BASE.to_owned(),
            #[cfg(any(test, feature = "testing"))]
            lost: Arc::default(),
        })
    }

    /// Returns any cookies collected during unauthenticated pre-auth calls.
    pub async fn preauth_cookies(&self) -> BTreeMap<String, String> {
        self.preauth_cookies.lock().await.clone()
    }

    /// Returns a snapshot of the current session (including updated cookies / ack_token).
    pub async fn session_snapshot(&self) -> Option<Session> {
        self.session.lock().await.clone()
    }

    /// Saves the session as it is now in `store`.
    pub(crate) async fn keep_session(&self, store: &SessionStore) -> Result<()> {
        store.save_newest(self.session_snapshot()).await
    }

    /// Replaces the stored session (e.g., after token rotation or build-number refresh).
    pub async fn set_session(&self, session: Session) {
        *self.fallback_build_number.lock().await = session.client_build_number;
        *self.session.lock().await = Some(session);
    }

    /// Keeps the session in `store` too: a refused token is read from there
    /// again before the account counts as logged out.
    pub fn with_store(mut self, store: SessionStore) -> Self {
        self.store = Some(store);
        self
    }

    /// What Discord wants the person to do first, as it says so: told again
    /// at every new connection.
    pub fn asks(&self) -> watch::Receiver<Option<String>> {
        self.asks.subscribe()
    }

    /// Discord says what it wants the person to do, or that it is nothing.
    pub(crate) fn set_asks(&self, action: Option<String>) {
        self.asks.send_replace(action);
    }

    /// The Gateway connected again, or the device says so: the network may be
    /// another one.
    pub(crate) fn connected_anew(&self) {
        self.refusals().connected_anew();
    }

    fn refusals(&self) -> std::sync::MutexGuard<'_, Refusals> {
        self.refusals.lock().expect("discord refusals lock")
    }

    /// Changes the session in place (the token READY rotated, the auth
    /// session's hash) and answers the session as it is now. The Gateway and
    /// this client share it, so both use the same token at once.
    pub async fn update_session<F: FnOnce(&mut Session)>(&self, change: F) -> Option<Session> {
        let mut guard = self.session.lock().await;
        let session = guard.as_mut()?;
        change(session);
        Some(session.clone())
    }

    /// The browser this client presents.
    pub async fn identity(&self) -> WebIdentity {
        self.session
            .lock()
            .await
            .as_ref()
            .map(|s| s.identity.clone())
            .unwrap_or_default()
    }

    /// Discovers the current `client_build_number` from `https://discord.com/login` assets
    /// and caches it in the active session (if any).
    pub async fn refresh_client_build_number(&self) -> Result<u64> {
        let identity = self.identity().await;
        let build =
            properties::fetch_client_build_number(&self.raw_http, &identity, &self.locale).await?;
        *self.fallback_build_number.lock().await = build;
        if let Some(sess) = self.session.lock().await.as_mut() {
            sess.client_build_number = build;
            sess.build_number_fetched_at = now_unix_secs();
        }
        Ok(build)
    }

    /// Returns the active `ClientProperties` (consistent across REST and Gateway `IDENTIFY`).
    pub async fn client_properties(&self) -> ClientProperties {
        let mut sess = self.session.lock().await;
        if let Some(s) = sess.as_mut() {
            s.client_properties()
        } else {
            let build = *self.fallback_build_number.lock().await;
            ClientProperties::web(build, &self.locale)
        }
    }

    /// Calls `GET /api/v9/experiments` to verify REST connectivity and capture `X-Fingerprint`
    /// plus initial Discord/Cloudflare cookies.
    pub async fn fetch_experiments(&self) -> Result<ExperimentsResponse> {
        let resp: ExperimentsResponse = self
            .request_json(
                Method::GET,
                "GET /experiments",
                "/experiments?with_guild_experiments=true",
                Option::<&()>::None,
                false,
            )
            .await?;
        if let Some(fp) = &resp.fingerprint {
            *self.preauth_fingerprint.lock().await = Some(fp.clone());
            if let Some(sess) = self.session.lock().await.as_mut() {
                sess.fingerprint = Some(fp.clone());
            }
        }
        if let Some(installation) = resp.installation.as_ref().filter(|i| !i.is_empty()) {
            *self.preauth_installation.lock().await = Some(installation.clone());
            if let Some(sess) = self.session.lock().await.as_mut() {
                sess.installation_id = Some(installation.clone());
            }
        }
        Ok(resp)
    }

    /// Exchanges a Remote Auth v2 `pending_login` ticket for an RSA-encrypted user token.
    pub async fn exchange_remote_auth_ticket(&self, ticket: String) -> Result<String> {
        let resp: RemoteAuthLoginResponse = self
            .request_json(
                Method::POST,
                "POST /users/@me/remote-auth/login",
                "/users/@me/remote-auth/login",
                Some(&RemoteAuthLoginRequest { ticket }),
                false,
            )
            .await?;
        Ok(resp.encrypted_token)
    }

    /// Fetches the logged-in account profile (`GET /api/v9/users/@me`).
    pub async fn current_user(&self) -> Result<WireUser> {
        self.request_json(
            Method::GET,
            "GET /users/@me",
            "/users/@me",
            Option::<&()>::None,
            true,
        )
        .await
    }

    /// Fetches all private Dialogs and Groups (`GET /api/v9/users/@me/channels`).
    pub async fn private_channels(&self) -> Result<Vec<WirePrivateChannel>> {
        self.request_json(
            Method::GET,
            "GET /users/@me/channels",
            "/users/@me/channels",
            Option::<&()>::None,
            true,
        )
        .await
    }

    /// Fetches a DM or group DM as it is now (`GET /api/v9/channels/{id}`).
    pub async fn private_channel(&self, channel_id: &str) -> Result<WirePrivateChannel> {
        let channel = snowflake::parse_id(channel_id)?;
        self.request_json(
            Method::GET,
            &format!("GET /channels/{channel}"),
            &format!("/channels/{channel}"),
            Option::<&()>::None,
            true,
        )
        .await
    }

    /// Makes a group DM (`POST /api/v9/users/@me/channels`). With no
    /// recipients it is a group of the account alone; with one it would be
    /// a DM, so recipients are added afterwards ([`add_recipient`](Self::add_recipient)).
    pub async fn create_group_dm(&self, recipients: &[String]) -> Result<WirePrivateChannel> {
        self.request_json(
            Method::POST,
            "POST /users/@me/channels",
            "/users/@me/channels",
            Some(&CreatePrivateChannelRequest {
                recipients: recipients.to_vec(),
            }),
            true,
        )
        .await
    }

    /// Adds a user to a group DM (`PUT /api/v9/channels/{id}/recipients/{uid}`):
    /// the account's friends only.
    pub async fn add_recipient(&self, channel_id: &str, user_id: &str) -> Result<()> {
        let channel = snowflake::parse_id(channel_id)?;
        let user = snowflake::parse_id(user_id)?;
        self.request_empty(
            Method::PUT,
            &format!("PUT /channels/{channel}/recipients/:id"),
            &format!("/channels/{channel}/recipients/{user}"),
            Option::<&()>::None,
            true,
        )
        .await
    }

    /// Removes a user from a group DM the account owns
    /// (`DELETE /api/v9/channels/{id}/recipients/{uid}`).
    pub async fn remove_recipient(&self, channel_id: &str, user_id: &str) -> Result<()> {
        let channel = snowflake::parse_id(channel_id)?;
        let user = snowflake::parse_id(user_id)?;
        self.request_empty(
            Method::DELETE,
            &format!("DELETE /channels/{channel}/recipients/:id"),
            &format!("/channels/{channel}/recipients/{user}"),
            Option::<&()>::None,
            true,
        )
        .await
    }

    /// Names a group DM (`PATCH /api/v9/channels/{id}`); answers it as it
    /// is now.
    pub async fn rename_group_dm(
        &self,
        channel_id: &str,
        name: &str,
    ) -> Result<WirePrivateChannel> {
        let channel = snowflake::parse_id(channel_id)?;
        self.request_json(
            Method::PATCH,
            &format!("PATCH /channels/{channel}"),
            &format!("/channels/{channel}"),
            Some(&RenameChannelRequest {
                name: name.to_owned(),
            }),
            true,
        )
        .await
    }

    /// Leaves a group DM (`DELETE /api/v9/channels/{id}`); its owner
    /// leaving hands it to another member, and the last one leaving ends
    /// it.
    pub async fn leave_group_dm(&self, channel_id: &str) -> Result<()> {
        let channel = snowflake::parse_id(channel_id)?;
        self.request_empty(
            Method::DELETE,
            &format!("DELETE /channels/{channel}"),
            &format!("/channels/{channel}?silent=false"),
            Option::<&()>::None,
            true,
        )
        .await
    }

    /// Fetches a page of messages in a Dialog, Group, or Forum Topic (newest first).
    pub async fn messages(
        &self,
        target_id: &str,
        before: Option<&str>,
        after: Option<&str>,
        limit: u8,
    ) -> Result<Vec<WireMessage>> {
        let (_, channel_id) = snowflake::parse_target_id(target_id)?;
        let clamped = limit.clamp(1, 100);
        let mut path = format!("/channels/{channel_id}/messages?limit={clamped}");
        if let Some(b) = before {
            let bid = snowflake::parse_id(b)?;
            path.push_str(&format!("&before={bid}"));
        }
        if let Some(a) = after {
            let aid = snowflake::parse_id(a)?;
            path.push_str(&format!("&after={aid}"));
        }
        self.request_json(
            Method::GET,
            &format!("GET /channels/{channel_id}/messages"),
            &path,
            Option::<&()>::None,
            true,
        )
        .await
    }

    /// Sends a plain text message or reply (`POST /api/v9/channels/{id}/messages`).
    /// Tried again, it goes under the same `nonce`.
    pub async fn send_text(
        &self,
        target_id: &str,
        content: &str,
        reply_to_message_id: Option<&str>,
        forum_id: Option<&str>,
        nonce: &str,
        silent: bool,
    ) -> Result<WireMessage> {
        let (parsed_forum, channel_id) = snowflake::parse_target_id(target_id)?;
        let guild_id = forum_id
            .map(ToOwned::to_owned)
            .or_else(|| parsed_forum.map(|f| f.to_string()));
        let message_reference = match reply_to_message_id {
            Some(mid) => {
                let mid = snowflake::parse_id(mid)?;
                Some(MessageReferenceRequest {
                    kind: 0,
                    channel_id: Some(channel_id.to_string()),
                    message_id: mid.to_string(),
                    guild_id,
                    fail_if_not_exists: false,
                })
            }
            None => None,
        };
        let allowed_mentions = message_reference.as_ref().map(|_| AllowedMentionsRequest {
            parse: vec![
                "users".to_owned(),
                "roles".to_owned(),
                "everyone".to_owned(),
            ],
            replied_user: Some(true),
        });
        let body = CreateMessageRequest {
            content: Some(content.to_owned()),
            nonce: nonce.to_owned(),
            tts: false,
            flags: silent.then_some(SILENT),
            message_reference,
            attachments: Vec::new(),
            sticker_ids: Vec::new(),
            allowed_mentions,
            poll: None,
        };
        self.request_json(
            Method::POST,
            &format!("POST /channels/{channel_id}/messages"),
            &format!("/channels/{channel_id}/messages"),
            Some(&body),
            true,
        )
        .await
    }

    /// Posts a message made elsewhere (`stickers.rs`).
    pub(crate) async fn create_message(
        &self,
        channel_id: u64,
        body: &CreateMessageRequest,
    ) -> Result<WireMessage> {
        self.request_json(
            Method::POST,
            &format!("POST /channels/{channel_id}/messages"),
            &format!("/channels/{channel_id}/messages"),
            Some(body),
            true,
        )
        .await
    }

    /// Edits one of this account's own messages (`PATCH /api/v9/channels/{id}/messages/{mid}`).
    pub async fn edit_message(
        &self,
        target_id: &str,
        message_id: &str,
        content: &str,
    ) -> Result<WireMessage> {
        let (_, channel_id) = snowflake::parse_target_id(target_id)?;
        let mid = snowflake::parse_id(message_id)?;
        self.request_json(
            Method::PATCH,
            &format!("PATCH /channels/{channel_id}/messages/:id"),
            &format!("/channels/{channel_id}/messages/{mid}"),
            Some(&EditMessageRequest {
                content: content.to_owned(),
            }),
            true,
        )
        .await
    }

    /// Keeps only these files of one of this account's own messages: an edit
    /// that names the attachments that stay, as the web client takes one off.
    pub(crate) async fn keep_attachments(
        &self,
        target_id: &str,
        message_id: &str,
        keep: &[String],
    ) -> Result<WireMessage> {
        let (_, channel_id) = snowflake::parse_target_id(target_id)?;
        let mid = snowflake::parse_id(message_id)?;
        let keep: Vec<_> = keep
            .iter()
            .map(|id| serde_json::json!({ "id": id }))
            .collect();
        self.request_json(
            Method::PATCH,
            &format!("PATCH /channels/{channel_id}/messages/:id"),
            &format!("/channels/{channel_id}/messages/{mid}"),
            Some(&serde_json::json!({ "attachments": keep })),
            true,
        )
        .await
    }

    /// Deletes a message (`DELETE /api/v9/channels/{id}/messages/{mid}`).
    pub async fn delete_message(&self, target_id: &str, message_id: &str) -> Result<()> {
        let (_, channel_id) = snowflake::parse_target_id(target_id)?;
        let mid = snowflake::parse_id(message_id)?;
        self.request_empty(
            Method::DELETE,
            &format!("DELETE /channels/{channel_id}/messages/:id"),
            &format!("/channels/{channel_id}/messages/{mid}"),
            Option::<&()>::None,
            true,
        )
        .await
    }

    /// Uploads files via Discord's 2-step cloud attachment flow and sends one message with all of
    /// them.
    pub async fn send_files(
        &self,
        target_id: &str,
        uploads: &[UploadMedia],
        caption: Option<&str>,
        reply_to_message_id: Option<&str>,
        forum_id: Option<&str>,
        silent: bool,
    ) -> Result<WireMessage> {
        let (parsed_forum, channel_id) = snowflake::parse_target_id(target_id)?;
        let mut attachments = Vec::with_capacity(uploads.len());
        for (at, upload) in uploads.iter().enumerate() {
            let uploaded_filename = self
                .upload_to_cloud(channel_id, &upload.filename, &upload.mime, &upload.bytes)
                .await?;
            attachments.push(MessageAttachmentRequest {
                id: at.to_string(),
                filename: upload.filename.clone(),
                uploaded_filename,
                description: upload.description.clone(),
                duration_secs: None,
                waveform: None,
            });
        }

        let guild_id = forum_id
            .map(ToOwned::to_owned)
            .or_else(|| parsed_forum.map(|f| f.to_string()));
        let message_reference = match reply_to_message_id {
            Some(mid) => {
                let mid = snowflake::parse_id(mid)?;
                Some(MessageReferenceRequest {
                    kind: 0,
                    channel_id: Some(channel_id.to_string()),
                    message_id: mid.to_string(),
                    guild_id,
                    fail_if_not_exists: false,
                })
            }
            None => None,
        };

        let body = CreateMessageRequest {
            content: caption.filter(|s| !s.is_empty()).map(ToOwned::to_owned),
            nonce: snowflake::generate_nonce(),
            tts: false,
            flags: silent.then_some(SILENT),
            message_reference,
            attachments,
            sticker_ids: Vec::new(),
            allowed_mentions: None,
            poll: None,
        };

        self.request_json(
            Method::POST,
            &format!("POST /channels/{channel_id}/messages"),
            &format!("/channels/{channel_id}/messages"),
            Some(&body),
            true,
        )
        .await
    }

    /// Sends a Discord voice message (`IS_VOICE_MESSAGE` flag, OGG/Opus attachment with duration and waveform).
    pub async fn send_voice_message(
        &self,
        target_id: &str,
        ogg_opus_bytes: &[u8],
        duration_secs: Option<f64>,
        waveform: Option<&[u8]>,
        reply_to_message_id: Option<&str>,
        forum_id: Option<&str>,
    ) -> Result<WireMessage> {
        let (parsed_forum, channel_id) = snowflake::parse_target_id(target_id)?;
        let filename = "voice-message.ogg";
        let uploaded_filename = self
            .upload_to_cloud(channel_id, filename, "audio/ogg", ogg_opus_bytes)
            .await?;

        let duration = duration_secs
            .or_else(|| voice::ogg_opus_duration_secs(ogg_opus_bytes))
            .unwrap_or(1.0);
        let samples = match waveform {
            Some(w) if !w.is_empty() => w.to_vec(),
            _ => voice::estimate_waveform(ogg_opus_bytes, 64),
        };
        let encoded_waveform = voice::encode_waveform(&samples);

        let guild_id = forum_id
            .map(ToOwned::to_owned)
            .or_else(|| parsed_forum.map(|f| f.to_string()));
        let message_reference = match reply_to_message_id {
            Some(mid) => {
                let mid = snowflake::parse_id(mid)?;
                Some(MessageReferenceRequest {
                    kind: 0,
                    channel_id: Some(channel_id.to_string()),
                    message_id: mid.to_string(),
                    guild_id,
                    fail_if_not_exists: false,
                })
            }
            None => None,
        };

        // Discord requires empty content and `flags: 1 << 13` (IS_VOICE_MESSAGE) for voice messages.
        let body = CreateMessageRequest {
            content: None,
            nonce: snowflake::generate_nonce(),
            tts: false,
            flags: Some(voice::IS_VOICE_MESSAGE_FLAG),
            message_reference,
            attachments: vec![MessageAttachmentRequest {
                id: "0".to_owned(),
                filename: filename.to_owned(),
                uploaded_filename,
                description: None,
                duration_secs: Some((duration * 100.0).round() / 100.0),
                waveform: Some(encoded_waveform),
            }],
            sticker_ids: Vec::new(),
            allowed_mentions: None,
            poll: None,
        };

        self.request_json(
            Method::POST,
            &format!("POST /channels/{channel_id}/messages"),
            &format!("/channels/{channel_id}/messages"),
            Some(&body),
            true,
        )
        .await
    }

    async fn upload_to_cloud(
        &self,
        channel_id: u64,
        filename: &str,
        mime: &str,
        bytes: &[u8],
    ) -> Result<String> {
        let slot_resp: CreateAttachmentsResponse = self
            .request_json(
                Method::POST,
                &format!("POST /channels/{channel_id}/attachments"),
                &format!("/channels/{channel_id}/attachments"),
                Some(&CreateAttachmentsRequest {
                    files: vec![AttachmentUploadSlot {
                        id: 0,
                        filename: filename.to_owned(),
                        file_size: bytes.len() as u64,
                    }],
                }),
                true,
            )
            .await?;

        let target =
            slot_resp.attachments.into_iter().next().ok_or_else(|| {
                Error::Media("Discord returned no attachment upload slot".to_owned())
            })?;

        self.reachable()?;
        let put_resp = self
            .raw_http
            .put(&target.upload_url)
            .headers(cross_site_headers(&self.identity().await, &self.locale))
            .header(CONTENT_TYPE, mime)
            .body(bytes.to_vec())
            .send()
            .await?;

        if !put_resp.status().is_success() {
            let status = put_resp.status().as_u16();
            let detail = put_resp.text().await.unwrap_or_default();
            return Err(Error::Media(format!(
                "cloud upload PUT failed (HTTP {status}): {detail}"
            )));
        }

        Ok(target.upload_filename)
    }

    /// Refreshes expiring Discord CDN attachment URLs (`POST /api/v9/attachments/refresh-urls`).
    pub async fn refresh_attachment_urls(
        &self,
        urls: &[String],
    ) -> Result<HashMap<String, String>> {
        if urls.is_empty() {
            return Ok(HashMap::new());
        }
        let resp: RefreshUrlsResponse = self
            .request_json(
                Method::POST,
                "POST /attachments/refresh-urls",
                "/attachments/refresh-urls",
                Some(&RefreshUrlsRequest {
                    attachment_urls: urls.to_vec(),
                }),
                true,
            )
            .await?;
        Ok(resp
            .refreshed_urls
            .into_iter()
            .map(|r| (r.original, r.refreshed))
            .collect())
    }

    /// Downloads media bytes from a Discord CDN URL, automatically refreshing signed URLs
    /// via `POST /api/v9/attachments/refresh-urls` when expired or rejected.
    pub async fn download_media_url(&self, url: &str) -> Result<Vec<u8>> {
        let effective_url = if is_cdn_url_expired(url) {
            let refreshed = self.refresh_attachment_urls(&[url.to_owned()]).await?;
            refreshed
                .get(url)
                .cloned()
                .unwrap_or_else(|| url.to_owned())
        } else {
            url.to_owned()
        };

        self.reachable()?;
        let first = self
            .raw_http
            .get(&effective_url)
            .headers(cross_site_headers(&self.identity().await, &self.locale))
            .send()
            .await?;

        if first.status().is_success() {
            return Ok(first.bytes().await?.to_vec());
        }

        // If the signed URL expired in transit (403/404/410), refresh once and retry.
        if matches!(
            first.status(),
            StatusCode::FORBIDDEN | StatusCode::NOT_FOUND | StatusCode::GONE
        ) && is_discord_cdn_attachment(url)
        {
            let refreshed = self.refresh_attachment_urls(&[url.to_owned()]).await?;
            if let Some(new_url) = refreshed.get(url) {
                let retry = self
                    .raw_http
                    .get(new_url)
                    .headers(cross_site_headers(&self.identity().await, &self.locale))
                    .send()
                    .await?;
                if retry.status().is_success() {
                    return Ok(retry.bytes().await?.to_vec());
                }
                return Err(Error::Media(format!(
                    "CDN download failed after refresh (HTTP {})",
                    retry.status().as_u16()
                )));
            }
        }

        Err(Error::Media(format!(
            "CDN download failed (HTTP {})",
            first.status().as_u16()
        )))
    }

    /// Adds a reaction (`PUT /api/v9/channels/{id}/messages/{mid}/reactions/{emoji}/@me`).
    ///
    /// Pass either a Unicode emoji (e.g. `"🔥"`) or a custom guild emoji (`"name:id"`).
    pub async fn add_reaction(&self, target_id: &str, message_id: &str, emoji: &str) -> Result<()> {
        let (_, channel_id) = snowflake::parse_target_id(target_id)?;
        let mid = snowflake::parse_id(message_id)?;
        let encoded = encode_reaction_emoji(emoji);
        self.request_empty(
            Method::PUT,
            &format!("PUT /channels/{channel_id}/messages/:id/reactions"),
            &format!("/channels/{channel_id}/messages/{mid}/reactions/{encoded}/@me"),
            Option::<&()>::None,
            true,
        )
        .await
    }

    /// Removes this account's own reaction (`DELETE /api/v9/channels/{id}/messages/{mid}/reactions/{emoji}/@me`).
    pub async fn remove_reaction(
        &self,
        target_id: &str,
        message_id: &str,
        emoji: &str,
    ) -> Result<()> {
        let (_, channel_id) = snowflake::parse_target_id(target_id)?;
        let mid = snowflake::parse_id(message_id)?;
        let encoded = encode_reaction_emoji(emoji);
        self.request_empty(
            Method::DELETE,
            &format!("DELETE /channels/{channel_id}/messages/:id/reactions"),
            &format!("/channels/{channel_id}/messages/{mid}/reactions/{encoded}/@me"),
            Option::<&()>::None,
            true,
        )
        .await
    }

    /// Marks messages up to `message_id` as read (`POST /api/v9/channels/{id}/messages/{mid}/ack`).
    pub async fn ack(&self, target_id: &str, message_id: &str) -> Result<Option<String>> {
        let (_, channel_id) = snowflake::parse_target_id(target_id)?;
        let mid = snowflake::parse_id(message_id)?;
        let current_token = self
            .session
            .lock()
            .await
            .as_ref()
            .and_then(|s| s.ack_token.clone());

        let resp: AckResponse = self
            .request_json(
                Method::POST,
                &format!("POST /channels/{channel_id}/messages/:id/ack"),
                &format!("/channels/{channel_id}/messages/{mid}/ack"),
                Some(&AckRequest {
                    token: current_token,
                }),
                true,
            )
            .await?;

        if let Some(sess) = self.session.lock().await.as_mut() {
            if resp.token.is_some() {
                sess.ack_token = resp.token.clone();
            }
        }
        Ok(resp.token)
    }

    /// Marks each channel read up to the message named with it, at most
    /// [`ACKS_AT_ONCE`] of them (`POST /api/v9/read-states/ack-bulk`): what
    /// "Mark As Read" on a server sends.
    pub async fn ack_many(&self, ends: &[(String, String)]) -> Result<()> {
        let mut states = Vec::with_capacity(ends.len());
        for (channel, message) in ends {
            states.push(serde_json::json!({
                "channel_id": snowflake::parse_id(channel)?.to_string(),
                "message_id": snowflake::parse_id(message)?.to_string(),
                "read_state_type": 0,
            }));
        }
        self.request_empty(
            Method::POST,
            "POST /read-states/ack-bulk",
            "/read-states/ack-bulk",
            Some(&serde_json::json!({ "read_states": states })),
            true,
        )
        .await
    }

    /// A channel's pinned messages, newest pinned first
    /// (`GET /api/v9/channels/{id}/messages/pins`).
    pub async fn pins(&self, target_id: &str) -> Result<Vec<WireMessage>> {
        let (_, channel_id) = snowflake::parse_target_id(target_id)?;
        #[derive(serde::Deserialize)]
        struct Pins {
            items: Vec<Pin>,
        }
        #[derive(serde::Deserialize)]
        struct Pin {
            message: WireMessage,
        }
        let pins: Pins = self
            .request_json(
                Method::GET,
                &format!("GET /channels/{channel_id}/messages/pins"),
                &format!("/channels/{channel_id}/messages/pins?limit=50"),
                Option::<&()>::None,
                true,
            )
            .await?;
        Ok(pins.items.into_iter().map(|pin| pin.message).collect())
    }

    /// Who gave one reaction, at most `limit` after `after`
    /// (`GET /api/v9/channels/{id}/messages/{mid}/reactions/{emoji}`).
    pub async fn reactors(
        &self,
        target_id: &str,
        message_id: &str,
        emoji: &str,
        after: Option<&str>,
        limit: usize,
    ) -> Result<Vec<serde_json::Value>> {
        let (_, channel_id) = snowflake::parse_target_id(target_id)?;
        let mid = snowflake::parse_id(message_id)?;
        let emoji = encode_reaction_emoji(emoji);
        let after = match after {
            Some(user) => format!("&after={}", snowflake::parse_id(user)?),
            None => String::new(),
        };
        self.request_json(
            Method::GET,
            &format!("GET /channels/{channel_id}/messages/:id/reactions"),
            &format!(
                "/channels/{channel_id}/messages/{mid}/reactions/{emoji}?limit={limit}&type=0{after}"
            ),
            Option::<&()>::None,
            true,
        )
        .await
    }

    /// Sends a poll (`polls.rs`).
    pub async fn send_poll(
        &self,
        target_id: &str,
        poll: crate::polls::PollRequest,
    ) -> Result<WireMessage> {
        let (_, channel_id) = snowflake::parse_target_id(target_id)?;
        let body = CreateMessageRequest {
            content: None,
            nonce: snowflake::generate_nonce(),
            tts: false,
            flags: None,
            message_reference: None,
            attachments: Vec::new(),
            allowed_mentions: None,
            sticker_ids: Vec::new(),
            poll: Some(poll),
        };
        self.request_json(
            Method::POST,
            &format!("POST /channels/{channel_id}/messages"),
            &format!("/channels/{channel_id}/messages"),
            Some(&body),
            true,
        )
        .await
    }

    /// Pins (`PUT`) or unpins (`DELETE`) a message
    /// (`/api/v9/channels/{id}/messages/pins/{mid}`).
    pub async fn set_pinned(&self, target_id: &str, message_id: &str, pinned: bool) -> Result<()> {
        let (_, channel_id) = snowflake::parse_target_id(target_id)?;
        let mid = snowflake::parse_id(message_id)?;
        let method = if pinned { Method::PUT } else { Method::DELETE };
        self.request_empty(
            method.clone(),
            &format!("{method} /channels/{channel_id}/messages/pins/:id"),
            &format!("/channels/{channel_id}/messages/pins/{mid}"),
            Option::<&()>::None,
            true,
        )
        .await
    }

    /// Sends a typing indicator (`POST /api/v9/channels/{id}/typing`).
    pub async fn trigger_typing(&self, target_id: &str) -> Result<()> {
        let (_, channel_id) = snowflake::parse_target_id(target_id)?;
        self.request_empty(
            Method::POST,
            &format!("POST /channels/{channel_id}/typing"),
            &format!("/channels/{channel_id}/typing"),
            Option::<&()>::None,
            true,
        )
        .await
    }

    /// "Mark Unread": the read mark goes to `message_id`, by hand
    /// (`POST /api/v9/channels/{id}/messages/{mid}/ack` with `manual`).
    pub async fn ack_by_hand(&self, channel_id: &str, message_id: &str) -> Result<()> {
        let channel = snowflake::parse_id(channel_id)?;
        let mid = snowflake::parse_id(message_id)?;
        let body = serde_json::json!({ "manual": true, "mention_count": 0 });
        self.request_empty(
            Method::POST,
            &format!("POST /channels/{channel}/messages/:id/ack"),
            &format!("/channels/{channel}/messages/{mid}/ack"),
            Some(&body),
            true,
        )
        .await
    }

    /// Someone's profile as the web client's popout asks for it
    /// (`GET /api/v9/users/{id}/profile`).
    pub async fn user_profile(&self, user_id: &str) -> Result<serde_json::Value> {
        let user = snowflake::parse_id(user_id)?;
        self.request_json(
            Method::GET,
            "GET /users/:id/profile",
            &format!(
                "/users/{user}/profile?type=popout&with_mutual_guilds=true\
                 &with_mutual_friends=true&with_mutual_friends_count=false"
            ),
            Option::<&()>::None,
            true,
        )
        .await
    }

    /// Changes this account's "About Me", as the web client's profile
    /// settings do (`PATCH /api/v9/users/@me/profile`); the fields not
    /// named stay.
    pub async fn set_bio(&self, bio: &str) -> Result<serde_json::Value> {
        self.request_json(
            Method::PATCH,
            "PATCH /users/@me/profile",
            "/users/@me/profile",
            Some(&serde_json::json!({ "bio": bio })),
            true,
        )
        .await
    }

    /// Changes this account's picture, or takes it away, as the web client's
    /// profile settings do (`PATCH /api/v9/users/@me`): `picture` is a
    /// `data:` URL of a JPEG, PNG or GIF.
    pub async fn set_avatar(&self, picture: Option<&str>) -> Result<serde_json::Value> {
        self.request_json(
            Method::PATCH,
            "PATCH /users/@me",
            "/users/@me",
            Some(&serde_json::json!({ "avatar": picture })),
            true,
        )
        .await
    }

    /// Asks to be friends, accepts someone's asking (an empty body), or
    /// blocks them (`type` 2): `PUT /api/v9/users/@me/relationships/{id}`,
    /// with where in the app it was done, as the web client says it.
    pub async fn put_relationship(&self, user_id: &str, kind: Option<u8>) -> Result<()> {
        let user = snowflake::parse_id(user_id)?;
        let body = match kind {
            Some(kind) => serde_json::json!({ "type": kind }),
            None => serde_json::json!({}),
        };
        self.request_in(
            Method::PUT,
            "PUT /users/@me/relationships/:id",
            &format!("/users/@me/relationships/{user}"),
            &body,
            PROFILE_CONTEXT,
        )
        .await
    }

    /// Unfriends, takes a request back, turns one down or unblocks
    /// (`DELETE /api/v9/users/@me/relationships/{id}`).
    pub async fn delete_relationship(&self, user_id: &str) -> Result<()> {
        let user = snowflake::parse_id(user_id)?;
        let _ = self
            .send_with_ratelimit(
                Method::DELETE,
                "DELETE /users/@me/relationships/:id",
                &format!("/users/@me/relationships/{user}"),
                Option::<&()>::None,
                true,
                Some(&context(PROFILE_CONTEXT)),
            )
            .await?;
        Ok(())
    }

    /// With where in the site's app it was asked, as the site says it.
    pub(crate) async fn request_from(
        &self,
        method: Method,
        route_key: &str,
        path: &str,
        body: &serde_json::Value,
        place: &serde_json::Value,
    ) -> Result<()> {
        let context = base64::Engine::encode(
            &base64::engine::general_purpose::STANDARD,
            place.to_string(),
        );
        let _ = self
            .send_with_ratelimit(method, route_key, path, Some(body), true, Some(&context))
            .await?;
        Ok(())
    }

    /// As [`request_from`](Self::request_from), for its answer.
    pub(crate) async fn request_json_from<T: DeserializeOwned>(
        &self,
        method: Method,
        route_key: &str,
        path: &str,
        body: &serde_json::Value,
        place: &serde_json::Value,
    ) -> Result<T> {
        let context = base64::Engine::encode(
            &base64::engine::general_purpose::STANDARD,
            place.to_string(),
        );
        let answer = self
            .send_with_ratelimit(method, route_key, path, Some(body), true, Some(&context))
            .await?;
        serde_json::from_str(&answer.text().await?)
            .map_err(|err| Error::Protocol(format!("the answer of {route_key}: {err}")))
    }

    async fn request_in(
        &self,
        method: Method,
        route_key: &str,
        path: &str,
        body: &serde_json::Value,
        location: &str,
    ) -> Result<()> {
        let context = context(location);
        let _ = self
            .send_with_ratelimit(method, route_key, path, Some(body), true, Some(&context))
            .await?;
        Ok(())
    }

    pub(crate) async fn request_json<B, T>(
        &self,
        method: Method,
        route_key: &str,
        path: &str,
        body: Option<&B>,
        auth: bool,
    ) -> Result<T>
    where
        B: Serialize,
        T: DeserializeOwned,
    {
        let resp = self
            .send_with_ratelimit(method, route_key, path, body, auth, None)
            .await?;
        let text = resp.text().await?;
        serde_json::from_str(&text).map_err(|err| {
            Error::Protocol(format!(
                "failed to decode Discord response for {route_key}: {err}; body={}",
                truncate(&text, 300)
            ))
        })
    }

    pub(crate) async fn request_empty<B>(
        &self,
        method: Method,
        route_key: &str,
        path: &str,
        body: Option<&B>,
        auth: bool,
    ) -> Result<()>
    where
        B: Serialize,
    {
        let _ = self
            .send_with_ratelimit(method, route_key, path, body, auth, None)
            .await?;
        Ok(())
    }

    async fn send_with_ratelimit<B: Serialize>(
        &self,
        method: Method,
        route_key: &str,
        path: &str,
        body: Option<&B>,
        auth: bool,
        context: Option<&str>,
    ) -> Result<Response> {
        let url = format!("{}{path}", self.api_base);
        let mut reread = false;

        for attempt in 0..3u8 {
            self.wait_for_bucket(route_key).await;
            if auth {
                if let Some(action) = self.asks.borrow().clone() {
                    return Err(Error::ActionRequired(action));
                }
            }

            if let Some(wait) = self.refusals().left(Instant::now()) {
                return Err(Error::EdgeRefused { wait });
            }

            let (headers, auth_token, cookie_header) = self.build_request_headers(auth).await?;
            let sent_token = auth_token.clone();
            let mut req = self.http.request(method.clone(), &url).headers(headers);
            if let Some(tok) = auth_token {
                req = req.header(AUTHORIZATION, tok);
            }
            if let Some(cookie) = cookie_header {
                req = req.header(COOKIE, cookie);
            }
            if let Some(context) = context {
                req = req.header("x-context-properties", context);
            }
            if let Some(payload) = body {
                req = req.json(payload);
            }

            self.reachable()?;
            let resp = req.send().await.map_err(Error::unanswered)?;
            self.absorb_response_metadata(route_key, &resp).await;

            let status = resp.status();
            if status.is_success() {
                self.refusals().passed();
                return Ok(resp);
            }

            let content_type = resp
                .headers()
                .get(CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_owned();
            let retry_after_header = resp
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.parse::<f64>().ok());
            let body_text = resp.text().await.unwrap_or_default();

            if refused::is_refusal(status.as_u16(), &content_type, &body_text) {
                let wait = self.refusals().refused(Instant::now());
                eprintln!(
                    "discord: {route_key} refused at the edge, nothing is asked for {} s: HTTP {status}: {}",
                    wait.as_secs(),
                    truncate(&body_text, 300)
                );
                return Err(Error::EdgeRefused { wait });
            }
            self.refusals().passed();

            if auth && wants_person(&body_text) {
                let action = "verify".to_owned();
                self.set_asks(Some(action.clone()));
                return Err(Error::ActionRequired(action));
            }

            if status == StatusCode::TOO_MANY_REQUESTS {
                let parsed = serde_json::from_str::<DiscordErrorBody>(&body_text).ok();
                let wait_secs = parsed
                    .as_ref()
                    .and_then(|e| e.retry_after)
                    .or(retry_after_header)
                    .unwrap_or(1.5)
                    .max(0.25);
                eprintln!("discord: rate limited on {route_key}, for {wait_secs} s");
                if attempt < 2 && wait_secs <= LONGEST_WAIT {
                    tokio::time::sleep(Duration::from_secs_f64(wait_secs)).await;
                    continue;
                }
                return Err(Error::Api {
                    status: 429,
                    code: parsed.as_ref().and_then(|e| e.code),
                    message: parsed
                        .and_then(|e| e.message)
                        .unwrap_or_else(|| "rate limited".to_owned()),
                    retry_after: Some(wait_secs),
                });
            }

            if auth && wants_password(&body_text) {
                return Err(Error::Told(
                    "Discord asks for your password for this. Do it in Discord itself.".to_owned(),
                ));
            }

            if status == StatusCode::UNAUTHORIZED {
                // Another client of this account may hold a newer token (READY
                // rotates it): take the saved one and ask once more before
                // the login counts as over.
                if auth && !reread && self.adopt_saved_token(sent_token.as_deref()).await {
                    reread = true;
                    continue;
                }
                return Err(Error::Unauthorized(truncate(&body_text, 300)));
            }

            // Detect non-JSON Cloudflare / WAF / TLS blocks clearly.
            if status == StatusCode::SERVICE_UNAVAILABLE
                && !content_type.contains("application/json")
            {
                return Err(Error::TlsOrCloudflareRejected {
                    status: status.as_u16(),
                    detail: format!(
                        "{route_key} returned non-JSON HTTP {} ({content_type}): {}",
                        status.as_u16(),
                        truncate(&body_text, 300)
                    ),
                });
            }

            if let Ok(err_body) = serde_json::from_str::<DiscordErrorBody>(&body_text) {
                let code = err_body.code;
                let message = err_body.message.clone();
                let retry_after = err_body.retry_after;
                if let Some(captcha) = err_body.into_captcha() {
                    return Err(Error::CaptchaRequired(Box::new(captcha)));
                }
                return Err(Error::Api {
                    status: status.as_u16(),
                    code,
                    message: message.unwrap_or_else(|| truncate(&body_text, 300)),
                    retry_after,
                });
            }

            return Err(Error::Api {
                status: status.as_u16(),
                code: None,
                message: truncate(&body_text, 300),
                retry_after: retry_after_header,
            });
        }

        Err(Error::Api {
            status: 429,
            code: None,
            message: "rate limit retries exhausted".to_owned(),
            retry_after: None,
        })
    }

    /// After a 401: whether the saved session has a token other than the one
    /// refused, now taken into use.
    async fn adopt_saved_token(&self, refused: Option<&str>) -> bool {
        let Some(store) = &self.store else {
            return false;
        };
        let Ok(Some(saved)) = store.load().await else {
            return false;
        };
        if refused == Some(saved.token.as_str()) || saved.token.is_empty() {
            return false;
        }
        let mut guard = self.session.lock().await;
        match guard.as_mut() {
            Some(session) if session.user_id == saved.user_id || session.user_id.is_empty() => {
                session.token = saved.token;
                true
            }
            _ => false,
        }
    }

    async fn build_request_headers(
        &self,
        auth: bool,
    ) -> Result<(http::HeaderMap, Option<String>, Option<String>)> {
        let mut sess_guard = self.session.lock().await;
        if let Some(s) = sess_guard.as_mut() {
            let props = s.client_properties();
            let headers = web_headers(
                &props,
                &s.identity,
                &RequestContext {
                    locale: &s.locale,
                    timezone: &s.timezone,
                    fingerprint: s.fingerprint.as_deref(),
                    installation_id: s.installation_id.as_deref(),
                },
            )?;
            return Ok((headers, auth.then(|| s.token.clone()), s.cookie_header()));
        }
        drop(sess_guard);
        if auth {
            return Err(Error::Unauthorized("no session token loaded".to_owned()));
        }
        let build_num = *self.fallback_build_number.lock().await;
        let fingerprint = self.preauth_fingerprint.lock().await.clone();
        let installation = self.preauth_installation.lock().await.clone();
        let cookies = {
            let cookies = self.preauth_cookies.lock().await;
            (!cookies.is_empty()).then(|| {
                cookies
                    .iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect::<Vec<_>>()
                    .join("; ")
            })
        };
        let identity = WebIdentity::default();
        let props = ClientProperties::new(&identity, build_num, &self.locale, None);
        let headers = web_headers(
            &props,
            &identity,
            &RequestContext {
                locale: &self.locale,
                timezone: &self.timezone,
                fingerprint: fingerprint.as_deref(),
                installation_id: installation.as_deref(),
            },
        )?;
        Ok((headers, None, cookies))
    }

    async fn wait_for_bucket(&self, route_key: &str) {
        let sleep_until = {
            let state = self.rate_limits.lock().await;
            let now = Instant::now();
            let global = state.global_reset_at.filter(|&t| t > now);
            let bucket = state
                .route_to_bucket
                .get(route_key)
                .and_then(|b| state.bucket_reset_at.get(b))
                .copied()
                .filter(|&t| t > now);
            match (global, bucket) {
                (Some(a), Some(b)) => Some(a.max(b)),
                (a, b) => a.or(b),
            }
        };
        if let Some(until) = sleep_until {
            tokio::time::sleep_until(tokio::time::Instant::from_std(until)).await;
        }
    }

    async fn absorb_response_metadata(&self, route_key: &str, resp: &Response) {
        // Persist any cookies Discord/Cloudflare updates.
        let set_cookies: Vec<String> = resp
            .headers()
            .get_all(SET_COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok().map(ToOwned::to_owned))
            .collect();
        if !set_cookies.is_empty() {
            let mut sess_guard = self.session.lock().await;
            if let Some(sess) = sess_guard.as_mut() {
                for sc in &set_cookies {
                    sess.absorb_set_cookie(sc);
                }
            } else {
                let mut cookies = self.preauth_cookies.lock().await;
                for sc in &set_cookies {
                    if let Some(pair) = sc.split(';').next() {
                        if let Some((name, value)) = pair.split_once('=') {
                            let name = name.trim();
                            let value = value.trim();
                            if !name.is_empty() && !value.is_empty() {
                                cookies.insert(name.to_owned(), value.to_owned());
                            }
                        }
                    }
                }
            }
        }

        // Update per-bucket rate limits.
        let bucket = resp
            .headers()
            .get("x-ratelimit-bucket")
            .and_then(|v| v.to_str().ok())
            .map(ToOwned::to_owned);
        let remaining = resp
            .headers()
            .get("x-ratelimit-remaining")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u32>().ok());
        let reset_after = resp
            .headers()
            .get("x-ratelimit-reset-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<f64>().ok());
        let is_global = resp
            .headers()
            .get("x-ratelimit-global")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|s| s.eq_ignore_ascii_case("true"));

        if bucket.is_some() || is_global {
            let mut rl = self.rate_limits.lock().await;
            if let Some(bucket_id) = bucket {
                rl.route_to_bucket
                    .insert(route_key.to_owned(), bucket_id.clone());
                if remaining == Some(0) {
                    if let Some(secs) = reset_after {
                        let wait = Duration::from_secs_f64(secs.clamp(0.05, 60.0));
                        rl.bucket_reset_at.insert(bucket_id, Instant::now() + wait);
                    }
                }
            }
            if is_global {
                if let Some(secs) = reset_after {
                    let wait = Duration::from_secs_f64(secs.clamp(0.05, 60.0));
                    rl.global_reset_at = Some(Instant::now() + wait);
                }
            }
        }
    }
}

fn build_http_client(user_agent: &str) -> Result<wreq::Client> {
    tls::http_client(user_agent)
}

/// Encodes a Unicode or custom (`name:id`) reaction emoji for Discord's URL path.
pub fn encode_reaction_emoji(emoji: &str) -> String {
    let trimmed = emoji.trim().trim_matches(':');
    if let Some((name, id)) = trimmed.split_once(':') {
        let enc_name = utf8_percent_encode(name, NON_ALPHANUMERIC);
        let enc_id = utf8_percent_encode(id, NON_ALPHANUMERIC);
        format!("{enc_name}:{enc_id}")
    } else {
        utf8_percent_encode(trimmed, NON_ALPHANUMERIC).to_string()
    }
}

/// A text as a part of an address.
pub(crate) fn utf8_encoded(text: &str) -> String {
    utf8_percent_encode(text, NON_ALPHANUMERIC).to_string()
}

/// `SUPPRESS_NOTIFICATIONS`: "@silent".
pub(crate) const SILENT: u64 = 1 << 12;

/// Returns whether a Discord CDN attachment URL carries an expired (or nearly expired) `ex=` hex timestamp.
pub fn is_cdn_url_expired(raw_url: &str) -> bool {
    let Ok(parsed) = Url::parse(raw_url) else {
        return false;
    };
    if !is_discord_cdn_attachment(raw_url) {
        return false;
    }
    let Some((_, ex_hex)) = parsed.query_pairs().find(|(k, _)| k == "ex") else {
        // Unsigned CDN attachment URLs require refresh.
        return true;
    };
    let Ok(ex_secs) = u64::from_str_radix(ex_hex.as_ref(), 16) else {
        return true;
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // Treat links expiring within 60 seconds as expired.
    ex_secs <= now.saturating_add(60)
}

fn is_discord_cdn_attachment(raw_url: &str) -> bool {
    let Ok(parsed) = Url::parse(raw_url) else {
        return false;
    };
    let host = parsed.host_str().unwrap_or("");
    (host == "cdn.discordapp.com" || host == "media.discordapp.net")
        && parsed.path().starts_with("/attachments/")
}

fn truncate(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_owned()
    } else {
        let mut out: String = s.chars().take(max_chars).collect();
        out.push_str("...");
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_verification_asks_for_the_person() {
        let verify = r#"{"code":40002,"message":"You need to verify your account"}"#;
        assert!(wants_person(verify));
        for other in [
            r#"{"code":50001,"message":"Missing Access"}"#,
            r#"{"captcha_key":["captcha-required"],"captcha_service":"hcaptcha"}"#,
            "<html>40002</html>",
        ] {
            assert!(!wants_person(other), "{other}");
        }
    }

    #[test]
    fn encodes_unicode_and_custom_reaction_emojis() {
        assert_eq!(encode_reaction_emoji("🔥"), "%F0%9F%94%A5");
        assert_eq!(encode_reaction_emoji("parrot:123456"), "parrot:123456");
    }

    #[test]
    fn detects_expired_cdn_urls() {
        // ex=60000000 -> year 2021 (expired)
        assert!(is_cdn_url_expired(
            "https://cdn.discordapp.com/attachments/1/2/photo.png?ex=60000000&is=5ffff000&hm=abc"
        ));
        // Unsigned attachment URL -> needs refresh
        assert!(is_cdn_url_expired(
            "https://cdn.discordapp.com/attachments/1/2/photo.png"
        ));
        // Far future ex=ffffffff -> year 2106 (not expired)
        assert!(!is_cdn_url_expired(
            "https://cdn.discordapp.com/attachments/1/2/photo.png?ex=ffffffff&is=60000000&hm=abc"
        ));
        // Non-attachment CDN avatar URL -> does not expire
        assert!(!is_cdn_url_expired(
            "https://cdn.discordapp.com/avatars/1/hash.png?size=128"
        ));
    }
}

#[cfg(test)]
mod token_tests {
    use super::*;

    fn session(token: &str) -> Session {
        Session::new(token.into(), "1".into(), "me".into(), None, None, 698_700)
    }

    #[tokio::test]
    async fn a_refused_token_is_swapped_for_the_saved_one_once() {
        let dir = std::env::temp_dir().join(format!(
            "crm-chat-discord-token-{}-{}",
            std::process::id(),
            line!()
        ));
        let _ = tokio::fs::remove_dir_all(&dir).await;
        let store = SessionStore::new(&dir);
        let rest = RestClient::with_session(session("old"))
            .expect("rest")
            .with_store(store.clone());
        // Nothing saved: the refusal stands.
        assert!(!rest.adopt_saved_token(Some("old")).await);
        // The same token saved: still refused.
        store.save(&session("old")).await.expect("saved");
        assert!(!rest.adopt_saved_token(Some("old")).await);
        // Another client of the account saved the token READY gave it.
        store.save(&session("rotated")).await.expect("saved");
        assert!(rest.adopt_saved_token(Some("old")).await);
        assert_eq!(
            rest.session_snapshot().await.expect("session").token,
            "rotated"
        );
        // Another account's session is never taken.
        let mut other = session("theirs");
        other.user_id = "2".into();
        store.save(&other).await.expect("saved");
        assert!(!rest.adopt_saved_token(Some("rotated")).await);
        let _ = tokio::fs::remove_dir_all(&dir).await;
    }

    #[tokio::test]
    async fn requests_present_the_sessions_browser_and_heartbeat_session() {
        let mut s = session("t");
        s.installation_id = Some("inst".into());
        let rest = RestClient::with_session(s).expect("rest");
        let (headers, token, _) = rest.build_request_headers(true).await.expect("headers");
        assert_eq!(token.as_deref(), Some("t"));
        assert_eq!(headers["x-installation-id"], "inst");
        let props: ClientProperties = serde_json::from_slice(
            &base64::Engine::decode(
                &base64::engine::general_purpose::STANDARD,
                headers["x-super-properties"].to_str().unwrap(),
            )
            .unwrap(),
        )
        .unwrap();
        let kept = rest
            .session_snapshot()
            .await
            .unwrap()
            .heartbeat_session
            .unwrap();
        assert_eq!(
            props.client_heartbeat_session_id.as_deref(),
            Some(kept.uuid.as_str())
        );
        assert_eq!(
            props.browser_user_agent,
            headers["user-agent"].to_str().unwrap()
        );
    }
}

/// The requests of chats and people as they leave, against a stand-in on
/// this machine that answers each with `204`, or a profile.
#[cfg(test)]
mod people_tests {
    use std::sync::{Arc, Mutex as StdMutex};

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;

    #[derive(Debug, Clone)]
    struct Heard {
        line: String,
        context: Option<String>,
        body: serde_json::Value,
    }

    async fn stand_in() -> (String, Arc<StdMutex<Vec<Heard>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
        let base = format!("http://{}/api/v9", listener.local_addr().expect("address"));
        let heard: Arc<StdMutex<Vec<Heard>>> = Arc::default();
        let keep = heard.clone();
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let keep = keep.clone();
                tokio::spawn(async move {
                    let mut held = Vec::new();
                    let end = loop {
                        if let Some(end) = held.windows(4).position(|w| w == b"\r\n\r\n") {
                            break end;
                        }
                        let mut buf = [0u8; 4096];
                        let n = stream.read(&mut buf).await.unwrap_or(0);
                        if n == 0 {
                            return;
                        }
                        held.extend_from_slice(&buf[..n]);
                    };
                    let head = String::from_utf8_lossy(&held[..end]).to_string();
                    let length: usize = head
                        .lines()
                        .find_map(|line| {
                            let (name, value) = line.split_once(": ")?;
                            name.eq_ignore_ascii_case("content-length")
                                .then(|| value.trim().parse().ok())?
                        })
                        .unwrap_or(0);
                    let mut body = held[end + 4..].to_vec();
                    while body.len() < length {
                        let mut buf = [0u8; 4096];
                        let n = stream.read(&mut buf).await.unwrap_or(0);
                        if n == 0 {
                            break;
                        }
                        body.extend_from_slice(&buf[..n]);
                    }
                    let line = head.lines().next().unwrap_or_default().to_owned();
                    let context = head.lines().find_map(|line| {
                        let (name, value) = line.split_once(": ")?;
                        name.eq_ignore_ascii_case("x-context-properties")
                            .then(|| value.to_owned())
                    });
                    let profile = line.contains("/profile")
                        || line.starts_with("PATCH /api/v9/users/@me HTTP");
                    keep.lock().unwrap().push(Heard {
                        line,
                        context,
                        body: serde_json::from_slice(&body).unwrap_or(serde_json::Value::Null),
                    });
                    let reactors = keep
                        .lock()
                        .unwrap()
                        .last()
                        .is_some_and(|last| last.line.contains("/reactions/"));
                    let answer = if reactors {
                        "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: 2\r\nconnection: close\r\n\r\n[]".to_owned()
                    } else if profile {
                        let body = r#"{"user":{"id":"20","username":"ann","global_name":"Ann","avatar":null,"discriminator":"0"},"user_profile":{"bio":"Grows tomatoes"}}"#;
                        format!(
                            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                            body.len()
                        )
                    } else {
                        "HTTP/1.1 204 No Content\r\nconnection: close\r\n\r\n".to_owned()
                    };
                    let _ = stream.write_all(answer.as_bytes()).await;
                    let _ = stream.shutdown().await;
                });
            }
        });
        (base, heard)
    }

    fn rest(base: &str) -> RestClient {
        let session = Session::new("t".into(), "1".into(), "me".into(), None, None, 698_700);
        let mut rest = RestClient::with_session(session).expect("rest");
        rest.api_base = base.to_owned();
        rest
    }

    fn location(context: Option<&str>) -> String {
        let bytes = base64::Engine::decode(
            &base64::engine::general_purpose::STANDARD,
            context.expect("a context"),
        )
        .expect("base64");
        let said: serde_json::Value = serde_json::from_slice(&bytes).expect("json");
        said["location"].as_str().unwrap_or_default().to_owned()
    }

    #[tokio::test]
    async fn chats_and_people_go_out_as_the_web_client_sends_them() {
        let (base, heard) = stand_in().await;
        let rest = rest(&base);
        rest.reactors("100", "7", "party:50", Some("20"), 50)
            .await
            .expect("reactors");
        rest.ack_by_hand("100", "4194304000").await.expect("marked");
        rest.put_relationship("20", None).await.expect("asked");
        rest.put_relationship("20", Some(2)).await.expect("blocked");
        rest.delete_relationship("20").await.expect("ended");
        let profile = rest.user_profile("20").await.expect("profile");
        assert_eq!(profile["user_profile"]["bio"], "Grows tomatoes");
        rest.leave_group_dm("100").await.expect("closed");
        rest.set_bio("Grows\ntomatoes").await.expect("bio");
        let picture = "data:image/png;base64,iVBORw==";
        rest.set_avatar(Some(picture)).await.expect("picture");

        let heard = heard.lock().unwrap().clone();
        let lines: Vec<&str> = heard.iter().map(|one| one.line.as_str()).collect();
        assert_eq!(
            lines,
            [
                "GET /api/v9/channels/100/messages/7/reactions/party:50?limit=50&type=0&after=20 HTTP/1.1",
                "POST /api/v9/channels/100/messages/4194304000/ack HTTP/1.1",
                "PUT /api/v9/users/@me/relationships/20 HTTP/1.1",
                "PUT /api/v9/users/@me/relationships/20 HTTP/1.1",
                "DELETE /api/v9/users/@me/relationships/20 HTTP/1.1",
                "GET /api/v9/users/20/profile?type=popout&with_mutual_guilds=true&with_mutual_friends=true&with_mutual_friends_count=false HTTP/1.1",
                "DELETE /api/v9/channels/100?silent=false HTTP/1.1",
                "PATCH /api/v9/users/@me/profile HTTP/1.1",
                "PATCH /api/v9/users/@me HTTP/1.1",
            ]
        );
        assert_eq!(heard[1].body["manual"], true);
        assert_eq!(heard[2].body, serde_json::json!({}));
        assert_eq!(heard[3].body, serde_json::json!({ "type": 2 }));
        for one in &heard[2..5] {
            assert_eq!(location(one.context.as_deref()), "User Profile");
        }
        assert!(heard[0].context.is_none());
        assert_eq!(
            heard[7].body,
            serde_json::json!({ "bio": "Grows\ntomatoes" })
        );
        assert_eq!(heard[8].body, serde_json::json!({ "avatar": picture }));
    }
}

#[cfg(test)]
mod password_tests {
    use super::wants_password;

    #[test]
    fn a_password_wanted_for_one_request_is_not_a_lost_login() {
        assert!(wants_password(
            r#"{"message": "Two factor is required for this operation", "code": 60003,
                "mfa": {"ticket": "t", "methods": [{"type": "password"}]}}"#
        ));
        assert!(!wants_password(
            r#"{"message": "401: Unauthorized", "code": 0}"#
        ));
        assert!(!wants_password("not JSON"));
    }
}
