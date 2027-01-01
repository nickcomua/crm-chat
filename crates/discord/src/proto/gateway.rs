//! Typed Gateway v9 user-account payloads (`IDENTIFY`, `READY`, read states,
//! lazy guild subscriptions `op: 37` / `op: 14`, and live dispatch events).

use std::collections::BTreeMap;
use std::fmt;

use serde::de::{self, Deserializer, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Serialize};
use twilight_model::channel::message::EmojiReactionType;
use twilight_model::channel::{Attachment, ChannelType};
use twilight_model::user::User;
use twilight_model::util::Timestamp;

use crate::properties::ClientProperties;

/// Gateway opcodes used by user clients.
pub mod opcode {
    pub const DISPATCH: u8 = 0;
    pub const HEARTBEAT: u8 = 1;
    pub const IDENTIFY: u8 = 2;
    pub const PRESENCE_UPDATE: u8 = 3;
    pub const RESUME: u8 = 6;
    pub const RECONNECT: u8 = 7;
    pub const INVALID_SESSION: u8 = 9;
    pub const HELLO: u8 = 10;
    pub const HEARTBEAT_ACK: u8 = 11;
    pub const GUILD_SUBSCRIPTION_LEGACY: u8 = 14;
    pub const GUILD_SUBSCRIPTIONS_BULK: u8 = 37;
    /// The heartbeat the web client sends, with its QoS state.
    pub const QOS_HEARTBEAT: u8 = 40;
}

/// Gateway `capabilities` bitflags sent in user-account `IDENTIFY`.
pub mod capabilities {
    pub const LAZY_USER_NOTES: u64 = 1 << 0;
    pub const NO_AFFINE_USER_IDS: u64 = 1 << 1;
    pub const VERSIONED_READ_STATES: u64 = 1 << 2;
    pub const VERSIONED_USER_GUILD_SETTINGS: u64 = 1 << 3;
    pub const DEDUPE_USER_OBJECTS: u64 = 1 << 4;
    pub const PRIORITIZED_READY_PAYLOAD: u64 = 1 << 5;
    pub const MULTIPLE_GUILD_EXPERIMENT_POPULATIONS: u64 = 1 << 6;
    pub const NON_CHANNEL_READ_STATES: u64 = 1 << 7;
    pub const AUTH_TOKEN_REFRESH: u64 = 1 << 8;
    pub const USER_SETTINGS_PROTO: u64 = 1 << 9;
    pub const CLIENT_STATE_V2: u64 = 1 << 10;

    /// Baseline modern web-client capability mask supported by our `READY` decoders.
    pub const DEFAULT_USER_CAPABILITIES: u64 = LAZY_USER_NOTES
        | NO_AFFINE_USER_IDS
        | VERSIONED_READ_STATES
        | VERSIONED_USER_GUILD_SETTINGS
        | DEDUPE_USER_OBJECTS
        | PRIORITIZED_READY_PAYLOAD
        | MULTIPLE_GUILD_EXPERIMENT_POPULATIONS
        | NON_CHANNEL_READ_STATES
        | AUTH_TOKEN_REFRESH
        | USER_SETTINGS_PROTO
        | CLIENT_STATE_V2;
}

/// Outgoing typed Gateway command envelope (`{"op": ..., "d": ...}`).
#[derive(Debug, Clone, Serialize)]
pub struct OutgoingGatewayFrame<T: Serialize> {
    pub op: u8,
    pub d: T,
}

/// Incoming Gateway envelope routed by `op` and dispatch event name `t`.
#[derive(Debug, Clone, Deserialize)]
pub struct IncomingGatewayFrame {
    pub op: u8,
    #[serde(default)]
    pub d: Option<serde_json::Value>,
    #[serde(default)]
    pub s: Option<u64>,
    #[serde(default)]
    pub t: Option<String>,
}

/// `op: 10` (`HELLO`) payload.
#[derive(Debug, Clone, Deserialize)]
pub struct HelloPayload {
    pub heartbeat_interval: u64,
}

/// `op: 2` (`IDENTIFY`) payload for user accounts.
#[derive(Debug, Clone, Serialize)]
pub struct IdentifyPayload {
    pub token: String,
    pub capabilities: u64,
    pub properties: IdentifyProperties,
    pub presence: IdentifyPresence,
    pub compress: bool,
    pub client_state: ClientState,
}

/// IDENTIFY's `properties`: the client's properties and what the web
/// client adds for the Gateway alone (`handleIdentify` in its `web` chunk).
#[derive(Debug, Clone, Serialize)]
pub struct IdentifyProperties {
    #[serde(flatten)]
    pub client: ClientProperties,
    pub is_fast_connect: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub installation_id: Option<String>,
}

/// `op: 40` (`QOS_HEARTBEAT`): the heartbeat of the web client, which says
/// whether the app is in use.
#[derive(Debug, Clone, Serialize)]
pub struct QosHeartbeatPayload {
    pub seq: Option<u64>,
    pub qos: Qos,
}

/// The QoS state the web client reports (`ver: 32`; `reasons` empty while
/// the window is not in the foreground and no call is on).
#[derive(Debug, Clone, Serialize)]
pub struct Qos {
    pub active: bool,
    pub ver: u32,
    pub reasons: Vec<String>,
}

impl Qos {
    /// An app in the background, as ours is unless the person looks.
    pub fn background() -> Self {
        Self {
            active: false,
            ver: 32,
            reasons: Vec::new(),
        }
    }
}

/// `AUTH_SESSION_CHANGE`: the token now belongs to another of the
/// account's logins.
#[derive(Debug, Clone, Deserialize)]
pub struct AuthSessionChangeEvent {
    #[serde(default)]
    pub auth_session_id_hash: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct IdentifyPresence {
    pub status: String,
    pub since: u64,
    pub activities: Vec<serde_json::Value>,
    pub afk: bool,
}

impl IdentifyPresence {
    /// On the Gateway without showing online, as Discord's "Invisible".
    pub fn invisible() -> Self {
        Self {
            status: "invisible".to_owned(),
            ..Self::default()
        }
    }
}

impl Default for IdentifyPresence {
    fn default() -> Self {
        Self {
            status: "unknown".to_owned(),
            since: 0,
            activities: Vec::new(),
            afk: false,
        }
    }
}

/// Client caching state sent with `CLIENT_STATE_V2`. The client keeps no
/// cache between connections, and the web client without one sends just
/// this: `{"guild_versions":{}}`.
#[derive(Debug, Clone, Default, Serialize)]
pub struct ClientState {
    pub guild_versions: BTreeMap<String, u64>,
}

/// `op: 6` (`RESUME`) payload.
#[derive(Debug, Clone, Serialize)]
pub struct ResumePayload {
    pub token: String,
    pub session_id: String,
    pub seq: u64,
}

/// `op: 37` (`GUILD_SUBSCRIPTIONS_BULK`) payload for lazy guild/topic subscriptions.
#[derive(Debug, Clone, Serialize)]
pub struct GuildSubscriptionsBulkPayload {
    pub subscriptions: BTreeMap<String, GuildSubscription>,
}

/// Per-guild lazy subscription specification inside `op: 37`.
#[derive(Debug, Clone, Default, Serialize)]
pub struct GuildSubscription {
    pub typing: bool,
    pub threads: bool,
    pub activities: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<String>,
    pub member_updates: bool,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub channels: BTreeMap<String, Vec<[u32; 2]>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub thread_member_lists: Vec<String>,
}

/// Legacy `op: 14` (`GUILD_SUBSCRIPTION`) payload kept for compatibility.
#[derive(Debug, Clone, Serialize)]
pub struct GuildSubscriptionLegacyPayload {
    pub guild_id: String,
    pub typing: bool,
    pub threads: bool,
    pub activities: bool,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub channels: BTreeMap<String, Vec<[u32; 2]>>,
}

/// User-account `READY` dispatch payload.
#[derive(Debug, Clone, Deserialize)]
pub struct ReadyPayload {
    #[serde(default)]
    pub v: u8,
    pub user: User,
    pub session_id: String,
    #[serde(default)]
    pub resume_gateway_url: Option<String>,
    /// Present when `AUTH_TOKEN_REFRESH` rotates the account token.
    #[serde(default)]
    pub auth_token: Option<String>,
    /// Which of the account's logins the token belongs to.
    #[serde(default)]
    pub auth_session_id_hash: Option<String>,
    /// Deduplicated user objects when `DEDUPE_USER_OBJECTS` is enabled.
    #[serde(default)]
    pub users: Vec<User>,
    /// DMs (`type: 1`) and group DMs (`type: 3`).
    #[serde(default)]
    pub private_channels: Vec<WirePrivateChannel>,
    /// Friends, requests and blocks.
    #[serde(default)]
    pub relationships: Vec<WireRelationship>,
    /// Servers (mapped to Forums in our domain model).
    #[serde(default)]
    pub guilds: Vec<ReadyGuild>,
    /// The members Discord sends of each server, in the servers' order: this
    /// account, with its roles.
    #[serde(default)]
    pub merged_members: Vec<Vec<serde_json::Value>>,
    /// Personal read state per channel/topic.
    #[serde(default)]
    pub read_state: Option<ReadStateField>,
    /// Per-guild / per-channel notification and mute overrides.
    #[serde(default)]
    pub user_guild_settings: Option<UserGuildSettingsField>,
    /// Base64-encoded `PreloadedUserSettings` protobuf, preserved for optional decoding.
    #[serde(default)]
    pub user_settings_proto: Option<String>,
    /// What the person has to do before the account goes on
    /// ([`required_action`]).
    #[serde(default)]
    pub required_action: serde_json::Value,
}

/// A relationship in `READY`, `RELATIONSHIP_ADD` and `RELATIONSHIP_REMOVE`.
/// Its id is the other person's.
#[derive(Debug, Clone, Deserialize)]
pub struct WireRelationship {
    pub id: String,
    #[serde(rename = "type", default)]
    pub kind: u8,
    /// Who it is, where Discord sends them along; read leniently, as a
    /// shape not known here must not lose the rest.
    #[serde(default)]
    pub user: serde_json::Value,
}

impl WireRelationship {
    /// `FRIEND`: accepted by both.
    pub fn is_friend(&self) -> bool {
        self.kind == 1
    }
}

/// `USER_REQUIRED_ACTION_UPDATE`: null once nothing is required any more.
#[derive(Debug, Clone, Deserialize)]
pub struct RequiredActionEvent {
    #[serde(default)]
    pub required_action: serde_json::Value,
}

/// Discord's name of a required action (`REQUIRE_VERIFIED_PHONE`, …). One in
/// a shape not known here is still required.
pub fn required_action(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::Null => None,
        serde_json::Value::String(name) if name.is_empty() => None,
        serde_json::Value::String(name) => Some(name.clone()),
        _ => Some("unknown".to_owned()),
    }
}

/// Private DM (`type: 1`) or group DM (`type: 3`) in `READY` or `GET /users/@me/channels`.
#[derive(Debug, Clone, Deserialize)]
pub struct WirePrivateChannel {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: ChannelType,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default, deserialize_with = "de_opt_string_or_int")]
    pub last_message_id: Option<String>,
    #[serde(default)]
    pub owner_id: Option<String>,
    #[serde(default)]
    pub is_message_request: bool,
    /// Present when `DEDUPE_USER_OBJECTS` is active in `READY`.
    #[serde(default)]
    pub recipient_ids: Vec<String>,
    /// Present in REST `GET /users/@me/channels` or non-deduped `READY`.
    #[serde(default)]
    pub recipients: Vec<User>,
}

/// Server (Forum) entry inside `READY`, supporting both `CLIENT_STATE_V2` nested
/// `properties` and legacy flat fields.
#[derive(Debug, Clone, Deserialize)]
pub struct ReadyGuild {
    pub id: String,
    #[serde(default)]
    pub properties: Option<ReadyGuildProperties>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub channels: Vec<WireGuildChannel>,
    #[serde(default)]
    pub threads: Vec<WireGuildChannel>,
    /// The newest message of some of its channels, where Discord sends them
    /// along. Read one by one, as the next ones are.
    #[serde(default)]
    pub last_messages: Vec<serde_json::Value>,
    /// Read one by one (`stickers::readable`).
    #[serde(default)]
    pub stickers: Vec<serde_json::Value>,
    /// Read one by one, as the next three are (`server`).
    #[serde(default)]
    pub emojis: Vec<serde_json::Value>,
    #[serde(default)]
    pub roles: Vec<serde_json::Value>,
    #[serde(default)]
    pub members: Vec<serde_json::Value>,
    #[serde(default)]
    pub owner_id: Option<String>,
    #[serde(default)]
    pub unavailable: bool,
}

impl ReadyGuild {
    pub fn display_name(&self) -> String {
        self.properties
            .as_ref()
            .map(|p| p.name.clone())
            .or_else(|| self.name.clone())
            .unwrap_or_else(|| format!("Server {}", self.id))
    }

    pub fn icon_hash(&self) -> Option<&str> {
        self.properties
            .as_ref()
            .and_then(|p| p.icon.as_deref())
            .or(self.icon.as_deref())
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReadyGuildProperties {
    pub id: String,
    /// 0 all messages, 1 only mentions.
    #[serde(default)]
    pub default_message_notifications: Option<u8>,
    pub name: String,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub owner_id: Option<String>,
}

/// Guild channel or thread wire struct (mapped to Forum `Topic` or category).
#[derive(Debug, Clone, Deserialize)]
pub struct WireGuildChannel {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: ChannelType,
    #[serde(default)]
    pub guild_id: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub topic: Option<String>,
    #[serde(default, deserialize_with = "de_i32_or_default")]
    pub position: i32,
    #[serde(default)]
    pub parent_id: Option<String>,
    #[serde(default, deserialize_with = "de_opt_string_or_int")]
    pub last_message_id: Option<String>,
    /// Slow mode: seconds between two messages of one person.
    #[serde(default, deserialize_with = "de_i32_or_default")]
    pub rate_limit_per_user: i32,
    /// Who may do more or less there (`server`).
    #[serde(default)]
    pub permission_overwrites: Vec<serde_json::Value>,
}

impl WireGuildChannel {
    pub fn is_thread(&self) -> bool {
        matches!(
            self.kind,
            ChannelType::PublicThread
                | ChannelType::PrivateThread
                | ChannelType::AnnouncementThread
        )
    }
}

/// Versioned (`VERSIONED_READ_STATES`) or flat read state container in `READY`.
#[derive(Debug, Clone)]
pub enum ReadStateField {
    Versioned {
        version: i64,
        partial: bool,
        entries: Vec<ReadStateEntry>,
    },
    Flat(Vec<ReadStateEntry>),
}

impl ReadStateField {
    pub fn entries(&self) -> &[ReadStateEntry] {
        match self {
            Self::Versioned { entries, .. } | Self::Flat(entries) => entries,
        }
    }
}

impl<'de> Deserialize<'de> for ReadStateField {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct ReadStateVisitor;

        impl<'de> Visitor<'de> for ReadStateVisitor {
            type Value = ReadStateField;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a read_state object or array")
            }

            fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
            where
                A: SeqAccess<'de>,
            {
                let mut entries = Vec::new();
                while let Some(item) = seq.next_element()? {
                    entries.push(item);
                }
                Ok(ReadStateField::Flat(entries))
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut version = 0i64;
                let mut partial = false;
                let mut entries = Vec::new();
                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "version" => {
                            version = map.next_value::<Option<i64>>()?.unwrap_or(0);
                        }
                        "partial" => {
                            partial = map.next_value::<Option<bool>>()?.unwrap_or(false);
                        }
                        "entries" => {
                            entries = map
                                .next_value::<Option<Vec<ReadStateEntry>>>()?
                                .unwrap_or_default();
                        }
                        _ => {
                            let _ = map.next_value::<de::IgnoredAny>()?;
                        }
                    }
                }
                Ok(ReadStateField::Versioned {
                    version,
                    partial,
                    entries,
                })
            }
        }

        deserializer.deserialize_any(ReadStateVisitor)
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReadStateEntry {
    #[serde(deserialize_with = "de_string_or_int")]
    pub id: String,
    #[serde(default, deserialize_with = "de_opt_string_or_int")]
    pub last_message_id: Option<String>,
    #[serde(default, deserialize_with = "de_opt_string_or_int")]
    pub last_acked_id: Option<String>,
    #[serde(default)]
    pub mention_count: Option<i64>,
    #[serde(default)]
    pub read_state_type: Option<i64>,
}

/// Versioned (`VERSIONED_USER_GUILD_SETTINGS`) or flat guild mute/notification settings.
#[derive(Debug, Clone)]
pub enum UserGuildSettingsField {
    Versioned {
        version: i64,
        partial: bool,
        entries: Vec<UserGuildSettingsEntry>,
    },
    Flat(Vec<UserGuildSettingsEntry>),
}

impl UserGuildSettingsField {
    pub fn entries(&self) -> &[UserGuildSettingsEntry] {
        match self {
            Self::Versioned { entries, .. } | Self::Flat(entries) => entries,
        }
    }
}

impl<'de> Deserialize<'de> for UserGuildSettingsField {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct SettingsVisitor;

        impl<'de> Visitor<'de> for SettingsVisitor {
            type Value = UserGuildSettingsField;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a user_guild_settings object or array")
            }

            fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
            where
                A: SeqAccess<'de>,
            {
                let mut entries = Vec::new();
                while let Some(item) = seq.next_element()? {
                    entries.push(item);
                }
                Ok(UserGuildSettingsField::Flat(entries))
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut version = 0i64;
                let mut partial = false;
                let mut entries = Vec::new();
                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "version" => {
                            version = map.next_value::<Option<i64>>()?.unwrap_or(0);
                        }
                        "partial" => {
                            partial = map.next_value::<Option<bool>>()?.unwrap_or(false);
                        }
                        "entries" => {
                            entries = map
                                .next_value::<Option<Vec<UserGuildSettingsEntry>>>()?
                                .unwrap_or_default();
                        }
                        _ => {
                            let _ = map.next_value::<de::IgnoredAny>()?;
                        }
                    }
                }
                Ok(UserGuildSettingsField::Versioned {
                    version,
                    partial,
                    entries,
                })
            }
        }

        deserializer.deserialize_any(SettingsVisitor)
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct UserGuildSettingsEntry {
    #[serde(default, deserialize_with = "de_opt_string_or_int")]
    pub guild_id: Option<String>,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub mute_config: Option<MuteConfig>,
    /// 0 all, 1 only mentions, 2 nothing, 3 as the server or its owner set.
    #[serde(default)]
    pub message_notifications: Option<u8>,
    /// "Suppress @everyone and @here", and "Suppress All Role @mentions".
    #[serde(default)]
    pub suppress_everyone: bool,
    #[serde(default)]
    pub suppress_roles: bool,
    #[serde(default)]
    pub channel_overrides: Vec<ChannelMuteOverride>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ChannelMuteOverride {
    #[serde(deserialize_with = "de_string_or_int")]
    pub channel_id: String,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub mute_config: Option<MuteConfig>,
    #[serde(default)]
    pub message_notifications: Option<u8>,
}

/// Until when something is muted; no end: until it is unmuted.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct MuteConfig {
    /// As it was written: the site writes "Z", others an offset.
    #[serde(default)]
    pub end_time: Option<String>,
}

impl MuteConfig {
    /// When it ends, in seconds since 1970.
    pub fn end(&self) -> Option<i64> {
        self.end_time.as_deref().and_then(seconds_of)
    }
}

/// A time as Discord writes it, in seconds since 1970.
pub fn seconds_of(time: &str) -> Option<i64> {
    time::OffsetDateTime::parse(time, &time::format_description::well_known::Rfc3339)
        .ok()
        .map(time::OffsetDateTime::unix_timestamp)
}

/// The embeds that can be read: one odd card loses no message.
fn de_readable_embeds<'de, D>(
    deserializer: D,
) -> Result<Option<Vec<twilight_model::channel::message::Embed>>, D::Error>
where
    D: Deserializer<'de>,
{
    let all = Option::<Vec<serde_json::Value>>::deserialize(deserializer)?;
    Ok(all.map(|all| {
        all.into_iter()
            .filter_map(|embed| serde_json::from_value(embed).ok())
            .collect()
    }))
}

fn de_string_or_int<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    struct StringOrInt;
    impl Visitor<'_> for StringOrInt {
        type Value = String;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("a string or integer id")
        }
        fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
            Ok(v.to_owned())
        }
        fn visit_string<E: de::Error>(self, v: String) -> Result<Self::Value, E> {
            Ok(v)
        }
        fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> {
            Ok(v.to_string())
        }
        fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> {
            Ok(v.to_string())
        }
    }
    deserializer.deserialize_any(StringOrInt)
}

fn de_opt_string_or_int<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    struct OptStringOrInt;
    impl<'de> Visitor<'de> for OptStringOrInt {
        type Value = Option<String>;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("an optional string or integer id")
        }
        fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_some<D2: Deserializer<'de>>(self, d: D2) -> Result<Self::Value, D2::Error> {
            de_string_or_int(d).map(Some)
        }
        fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
            Ok(Some(v.to_owned()))
        }
        fn visit_string<E: de::Error>(self, v: String) -> Result<Self::Value, E> {
            Ok(Some(v))
        }
        fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> {
            Ok(Some(v.to_string()))
        }
        fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> {
            Ok(Some(v.to_string()))
        }
    }
    deserializer.deserialize_option(OptStringOrInt)
}

fn de_i32_or_default<'de, D>(deserializer: D) -> Result<i32, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(Option::<i32>::deserialize(deserializer)?.unwrap_or(0))
}

/// `MESSAGE_UPDATE` dispatch payload (may be partial when Discord unfurls embeds).
#[derive(Debug, Clone, Deserialize)]
pub struct MessageUpdateEvent {
    pub id: String,
    pub channel_id: String,
    #[serde(default)]
    pub guild_id: Option<String>,
    #[serde(default)]
    pub content: Option<String>,
    #[serde(default)]
    pub edited_timestamp: Option<Timestamp>,
    #[serde(default)]
    pub attachments: Option<Vec<Attachment>>,
    #[serde(default)]
    pub poll: Option<Box<twilight_model::poll::Poll>>,
    #[serde(default)]
    pub pinned: Option<bool>,
    #[serde(default, deserialize_with = "de_readable_embeds")]
    pub embeds: Option<Vec<twilight_model::channel::message::Embed>>,
}

/// `MESSAGE_DELETE` dispatch payload.
#[derive(Debug, Clone, Deserialize)]
pub struct MessageDeleteEvent {
    pub id: String,
    pub channel_id: String,
    #[serde(default)]
    pub guild_id: Option<String>,
}

/// `MESSAGE_DELETE_BULK` dispatch payload.
#[derive(Debug, Clone, Deserialize)]
pub struct MessageDeleteBulkEvent {
    pub ids: Vec<String>,
    pub channel_id: String,
    #[serde(default)]
    pub guild_id: Option<String>,
}

/// `MESSAGE_REACTION_ADD` / `MESSAGE_REACTION_REMOVE` dispatch payload.
#[derive(Debug, Clone, Deserialize)]
pub struct ReactionUpdateEvent {
    pub user_id: String,
    pub channel_id: String,
    pub message_id: String,
    #[serde(default)]
    pub guild_id: Option<String>,
    pub emoji: EmojiReactionType,
}

/// `MESSAGE_ACK` dispatch payload (synced personal read state across devices).
#[derive(Debug, Clone, Deserialize)]
pub struct MessageAckEvent {
    pub channel_id: String,
    #[serde(default)]
    pub message_id: Option<String>,
    #[serde(default)]
    pub mention_count: Option<u32>,
}

/// `TYPING_START` dispatch payload.
#[derive(Debug, Clone, Deserialize)]
pub struct TypingStartEvent {
    pub channel_id: String,
    #[serde(default)]
    pub guild_id: Option<String>,
    pub user_id: String,
    pub timestamp: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deserializes_user_ready_with_v2_capabilities() {
        let raw = r#"{
          "v": 9,
          "session_id": "sess_abc",
          "resume_gateway_url": "wss://gateway-us-east1-b.discord.gg",
          "user": {
            "id": "100000000000000001",
            "username": "tester",
            "discriminator": "0",
            "global_name": "Tester One",
            "avatar": null,
            "bot": false
          },
          "users": [
            {
              "id": "100000000000000002",
              "username": "alice",
              "discriminator": "0",
              "global_name": "Alice",
              "avatar": "a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4"
            },
            {
              "id": "100000000000000003",
              "username": "bob",
              "discriminator": "0",
              "global_name": "Bob",
              "avatar": null
            }
          ],
          "private_channels": [
            {
              "id": "200000000000000001",
              "type": 1,
              "last_message_id": "300000000000000010",
              "recipient_ids": ["100000000000000002"]
            },
            {
              "id": "200000000000000002",
              "type": 3,
              "name": "Project Crew",
              "last_message_id": "300000000000000020",
              "recipient_ids": ["100000000000000002", "100000000000000003"]
            }
          ],
          "guilds": [
            {
              "id": "400000000000000001",
              "properties": {
                "id": "400000000000000001",
                "name": "Rust Lab",
                "icon": null
              },
              "channels": [
                {
                  "id": "400000000000000010",
                  "type": 4,
                  "name": "Text",
                  "position": 0
                },
                {
                  "id": "400000000000000011",
                  "type": 0,
                  "name": "general",
                  "topic": "General discussion",
                  "position": 1,
                  "parent_id": "400000000000000010",
                  "last_message_id": "300000000000000030"
                }
              ],
              "threads": []
            }
          ],
          "read_state": {
            "version": 42,
            "partial": false,
            "entries": [
              {
                "id": "200000000000000001",
                "last_message_id": "300000000000000005",
                "mention_count": 2
              }
            ]
          },
          "user_guild_settings": {
            "version": 5,
            "partial": false,
            "entries": [
              {
                "guild_id": "400000000000000001",
                "muted": false,
                "channel_overrides": [
                  { "channel_id": "400000000000000011", "muted": true }
                ]
              }
            ]
          }
        }"#;

        let ready: ReadyPayload = serde_json::from_str(raw).expect("parse ready");
        assert_eq!(ready.user.name, "tester");
        assert_eq!(ready.private_channels.len(), 2);
        assert_eq!(ready.guilds.len(), 1);
        assert_eq!(ready.guilds[0].display_name(), "Rust Lab");
        assert_eq!(ready.read_state.as_ref().unwrap().entries().len(), 1);
        assert_eq!(
            ready.user_guild_settings.as_ref().unwrap().entries().len(),
            1
        );
    }

    #[test]
    fn serializes_op37_guild_subscriptions_bulk() {
        let mut channels = BTreeMap::new();
        channels.insert("400000000000000011".to_owned(), vec![[0, 99]]);
        let mut subs = BTreeMap::new();
        subs.insert(
            "400000000000000001".to_owned(),
            GuildSubscription {
                typing: true,
                threads: true,
                activities: false,
                members: Vec::new(),
                member_updates: false,
                channels,
                thread_member_lists: Vec::new(),
            },
        );
        let frame = OutgoingGatewayFrame {
            op: opcode::GUILD_SUBSCRIPTIONS_BULK,
            d: GuildSubscriptionsBulkPayload {
                subscriptions: subs,
            },
        };
        let encoded = serde_json::to_string(&frame).unwrap();
        assert!(encoded.contains(r#""op":37"#));
        assert!(encoded.contains(r#""400000000000000011":[[0,99]]"#));
    }

    #[test]
    fn deserializes_partial_message_update_ack_typing_and_op14() {
        // Embed-unfurl MESSAGE_UPDATE omits content/author/timestamp.
        let partial: MessageUpdateEvent = serde_json::from_str(
            r#"{"id":"999","channel_id":"202","guild_id":"200","embeds":[{"title":"Link"}]}"#,
        )
        .unwrap();
        assert_eq!(partial.id, "999");
        assert!(partial.content.is_none());

        let ack: MessageAckEvent =
            serde_json::from_str(r#"{"channel_id":"202","message_id":"999","mention_count":0}"#)
                .unwrap();
        assert_eq!(ack.message_id.as_deref(), Some("999"));

        let typing: TypingStartEvent = serde_json::from_str(
            r#"{"channel_id":"202","guild_id":"200","user_id":"20","timestamp":1760000000}"#,
        )
        .unwrap();
        assert_eq!(typing.user_id, "20");

        let legacy = OutgoingGatewayFrame {
            op: opcode::GUILD_SUBSCRIPTION_LEGACY,
            d: GuildSubscriptionLegacyPayload {
                guild_id: "200".into(),
                typing: true,
                threads: true,
                activities: false,
                channels: BTreeMap::new(),
            },
        };
        assert!(serde_json::to_string(&legacy)
            .unwrap()
            .contains(r#""op":14"#));

        // Discord READY sends integer `0` for unset last_message_id in read_state entries.
        let rs: ReadStateField = serde_json::from_str(
            r#"{"version": 7, "partial": false, "entries": [{"id": "123", "last_message_id": 0, "mention_count": 0}]}"#,
        )
        .unwrap();
        assert_eq!(rs.entries().len(), 1);
        assert_eq!(rs.entries()[0].last_message_id.as_deref(), Some("0"));
    }
}
