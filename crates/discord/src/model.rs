//! Domain model for Discord accounts mapped into crm-chat's vocabulary (`GLOSSARY.md`).
//!
//! Mapping rules:
//! - A Discord DM is a [`ChatKind::Dialog`].
//! - A Discord group DM is a [`ChatKind::Group`].
//! - A Discord server (guild) is a [`ChatKind::Forum`], and its text channels and threads
//!   are its [`Topic`]s. A Discord channel is never called a `Channel`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use twilight_model::channel::message::{
    Embed, EmojiReactionType, Mention, MessageFlags, MessageReferenceType, Reaction as WireReaction,
};
use twilight_model::channel::{Attachment, AttachmentFlags, ChannelType, Message as WireMessage};
use twilight_model::user::User as WireUser;

use crate::proto::gateway::{
    MessageAckEvent, ReadyGuild, ReadyPayload, WireGuildChannel, WirePrivateChannel,
};
use crate::proto::remote_auth::ScannedUser;
use crate::quiet::Quiet;
use crate::server::Server;
use crate::session::now_unix_secs;
use crate::snowflake;
use crate::stickers::ServerStickers;
use crate::text::Names;
use crate::{polls, voice};

/// The logged-in Discord account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub id: String,
    pub username: String,
    pub display_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<String>,
}

/// Kind of chat in the chat list.
///
/// Discord servers are [`ChatKind::Forum`] (containing [`Topic`]s);
/// DMs are [`ChatKind::Dialog`]; group DMs are [`ChatKind::Group`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChatKind {
    Dialog,
    Group,
    Forum,
}

/// One row of the chat list: a Dialog, a Group, or a Forum (with its Topics).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatPreview {
    pub id: String,
    pub title: String,
    pub kind: ChatKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_message_id: Option<String>,
    /// How far this account has read a Dialog or Group. Not always a
    /// message's id: "Mark Unread" puts it just before one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_read_message_id: Option<String>,
    /// Unix seconds of the newest known message (or 0 if none).
    pub date: i64,
    pub unread: bool,
    pub mentions: u32,
    pub muted: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_url: Option<String>,
    /// Participant user IDs for a Dialog or Group.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recipient_ids: Vec<String>,
    /// Who has a group DM.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_id: Option<String>,
    /// The other side of a Dialog is a bot.
    #[serde(default)]
    pub bot: bool,
    /// Topics inside a Forum; empty for Dialogs and Groups.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub topics: Vec<Topic>,
}

/// Kind of topic inside a Discord Forum (server).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TopicKind {
    Text,
    Announcement,
    Thread,
    VoiceText,
    /// A forum or media channel: it holds posts, which are threads.
    Posts,
}

/// One text topic (channel or thread) inside a Discord Forum (server).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Topic {
    pub id: String,
    pub forum_id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    pub position: i32,
    pub kind: TopicKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_message_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_read_message_id: Option<String>,
    pub unread: bool,
    pub mentions: u32,
    pub muted: bool,
    /// In its server's list: not a post that was only looked up.
    #[serde(default = "yes")]
    pub listed: bool,
}

fn yes() -> bool {
    true
}

/// A message author.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sender {
    pub id: String,
    pub name: String,
    pub username: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<String>,
}

/// Quoted message metadata when a message is a reply.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reply {
    pub message_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_id: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sender: String,
    /// `user:<id>`, as a message's own sender.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sender_id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
}

/// Kind of media carried by a message, aligned with crm-chat's page model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MediaKind {
    Photo,
    Video,
    Animation,
    Sticker,
    Voice,
    Audio,
    Document,
}

/// Media attachment on a Discord message.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Media {
    pub id: String,
    pub kind: MediaKind,
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proxy_url: Option<String>,
    pub filename: String,
    pub mime: String,
    pub size: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_secs: Option<f64>,
    /// Discord voice message waveform samples (0..=255 per byte).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waveform: Vec<u8>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub spoiler: bool,
}

/// One emoji reaction on a message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reaction {
    pub emoji: String,
    pub count: u32,
    pub chosen: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_id: Option<String>,
}

/// One message in a Dialog, Group, or Forum Topic.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Message {
    pub id: String,
    /// Dialog ID, Group ID, or Forum ID.
    pub chat_id: String,
    /// Topic ID when inside a Forum; `None` for Dialogs and Groups.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub topic_id: Option<String>,
    pub text: String,
    pub outgoing: bool,
    /// Unix seconds.
    pub date: i64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub edited: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edited_date: Option<i64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pinned: bool,
    pub sender: Sender,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply: Option<Reply>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub media: Vec<Media>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reactions: Vec<Reaction>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub forwarded: bool,
    /// Sent without a notification ("@silent").
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub silent: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub poll: Option<crm_chat_core::Poll>,
    /// Its cards: what is behind its links, and what a bot wrote in one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub embeds: Vec<Embed>,
    /// Whom the text names, by user id, as far as Discord says.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub named: Vec<(String, String)>,
    /// What happened, where it is not something somebody wrote.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service: Option<crm_chat_core::ServiceEvent>,
    /// The name of a kind of message not shown yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unshown: Option<String>,
    /// A bot's buttons under it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extras: Option<Box<crm_chat_core::Extras>>,
    /// Whose the buttons are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<crate::bots::App>,
}

impl Message {
    /// Whether it names someone (a user id), or answers them with a ping.
    pub fn names(&self, user: &str) -> bool {
        self.named.iter().any(|(id, _)| id == user)
    }
}

/// A page of messages returned by [`crate::Client::history`], newest first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HistoryPage {
    pub messages: Vec<Message>,
    /// Pass as `before` to fetch the next older page (`None` when the page is empty).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_before: Option<String>,
}

/// Gateway connection lifecycle state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConnectionState {
    Connecting,
    Ready,
    Reconnecting,
    Disconnected,
    /// Discord refused the login: it is not tried again.
    LoggedOut,
}

/// Live events emitted from Discord's Gateway v9.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "_tag", rename_all_fields = "camelCase")]
pub enum LiveEvent {
    Connection {
        state: ConnectionState,
    },
    Message {
        chat_id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        topic_id: Option<String>,
        message: Box<Message>,
        /// The newest message known there before it: one that is not the
        /// newest counted says that some were missed.
        #[serde(skip_serializing_if = "Option::is_none")]
        after: Option<String>,
    },
    Edited {
        chat_id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        topic_id: Option<String>,
        message_id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        text: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        edited_date: Option<i64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        media: Option<Vec<Media>>,
        /// The message's poll as Discord sent it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        poll: Option<Box<twilight_model::poll::Poll>>,
        /// The whole message as it is now, when Discord sent all of it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message: Option<Box<Message>>,
        /// Its cards, when Discord sent those.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        embeds: Option<Vec<Embed>>,
    },
    /// Someone voted for a poll's answer (`added`), or took it back.
    PollVote {
        chat_id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        topic_id: Option<String>,
        message_id: String,
        user_id: String,
        answer_id: i32,
        added: bool,
    },
    Deleted {
        chat_id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        topic_id: Option<String>,
        message_ids: Vec<String>,
    },
    ReactionAdded {
        chat_id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        topic_id: Option<String>,
        message_id: String,
        user_id: String,
        emoji: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        custom_id: Option<String>,
    },
    ReactionRemoved {
        chat_id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        topic_id: Option<String>,
        message_id: String,
        user_id: String,
        emoji: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        custom_id: Option<String>,
    },
    Read {
        chat_id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        topic_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        last_read_message_id: Option<String>,
        mention_count: u32,
    },
    /// The other side of a DM came or went.
    There {
        chat_id: String,
    },
    /// Something about a chat's row is other than it was.
    Row {
        chat_id: String,
    },
    /// Something about the rows of these channels, and their server's, is.
    TopicRows {
        chat_id: String,
        topic_ids: Vec<String>,
    },
    /// A server's channel or thread is new, or called otherwise.
    Topic {
        chat_id: String,
        topic_id: String,
    },
    /// A server's channel or thread was deleted.
    TopicGone {
        chat_id: String,
        topic_id: String,
    },
    /// A button or command this account used came to an end.
    Interaction {
        nonce: String,
        outcome: crate::bots::Outcome,
    },
    /// This account's note on someone is another, on whichever device it
    /// was written.
    Note {
        user_id: String,
        text: String,
    },
    /// What this account may write in a server changed.
    Rules {
        chat_id: String,
    },
    Typing {
        chat_id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        topic_id: Option<String>,
        user_id: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        user_name: String,
        timestamp: i64,
    },
}

/// Progress updates during QR Remote Auth login.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QrLoginEvent {
    /// QR fingerprint is ready; user must scan `url` with the Discord phone app.
    Qr { url: String, fingerprint: String },
    /// Phone scanned the QR and displayed the confirmation prompt.
    Scanned(ScannedUser),
    /// Phone approved the login and the session was saved.
    Authorized(Account),
    /// User cancelled login on the phone.
    Cancelled,
}

/// Media payload to upload via Discord's 2-step cloud attachment flow.
#[derive(Debug, Clone)]
pub struct UploadMedia {
    pub filename: String,
    pub mime: String,
    pub bytes: Vec<u8>,
    pub description: Option<String>,
}

/// Constructs a Discord CDN user avatar URL when an avatar hash is present.
pub fn user_avatar_url(user_id: &str, avatar_hash: Option<&str>) -> Option<String> {
    let hash = avatar_hash?;
    let ext = if hash.starts_with("a_") { "gif" } else { "png" };
    Some(format!(
        "https://cdn.discordapp.com/avatars/{user_id}/{hash}.{ext}?size=128"
    ))
}

/// Constructs a Discord CDN forum (guild) icon URL when an icon hash is present.
pub fn forum_icon_url(forum_id: &str, icon_hash: Option<&str>) -> Option<String> {
    let hash = icon_hash?;
    let ext = if hash.starts_with("a_") { "gif" } else { "png" };
    Some(format!(
        "https://cdn.discordapp.com/icons/{forum_id}/{hash}.{ext}?size=128"
    ))
}

/// Constructs a Discord CDN group icon URL when an icon hash is present.
pub fn group_icon_url(group_id: &str, icon_hash: Option<&str>) -> Option<String> {
    let hash = icon_hash?;
    Some(format!(
        "https://cdn.discordapp.com/channel-icons/{group_id}/{hash}.png?size=128"
    ))
}

/// Formats a `twilight_model::user::User` into our [`Sender`] model.
pub fn sender_from_wire(user: &WireUser) -> Sender {
    let id = user.id.get().to_string();
    let avatar_str = user.avatar.map(|h| h.to_string());
    let name = user
        .global_name
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or(&user.name)
        .to_owned();
    Sender {
        avatar_url: user_avatar_url(&id, avatar_str.as_deref()),
        id,
        name,
        username: user.name.clone(),
    }
}

/// Converts a `twilight_model::user::User` into our [`Account`] model.
pub fn account_from_wire(user: &WireUser) -> Account {
    let id = user.id.get().to_string();
    let avatar_str = user.avatar.map(|h| h.to_string());
    let display_name = user
        .global_name
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or(&user.name)
        .to_owned();
    Account {
        avatar_url: user_avatar_url(&id, avatar_str.as_deref()),
        id,
        username: user.name.clone(),
        display_name,
    }
}

/// Converts a `twilight_model::channel::Attachment` into our [`Media`] model.
pub fn media_from_wire(att: &Attachment, is_voice_message: bool) -> Media {
    let mime = att
        .content_type
        .clone()
        .unwrap_or_else(|| guess_mime(&att.filename).to_owned());
    let mime_base = mime.split(';').next().unwrap_or(&mime).trim();
    let kind = if is_voice_message || att.waveform.is_some() {
        MediaKind::Voice
    } else if mime_base == "image/gif" {
        MediaKind::Animation
    } else if mime_base.starts_with("image/") {
        MediaKind::Photo
    } else if mime_base.starts_with("video/") {
        MediaKind::Video
    } else if mime_base.starts_with("audio/") {
        MediaKind::Audio
    } else {
        MediaKind::Document
    };
    let spoiler = att.filename.starts_with("SPOILER_")
        || att
            .flags
            .is_some_and(|flags| flags.contains(AttachmentFlags::IS_SPOILER));
    let waveform = att
        .waveform
        .as_deref()
        .map(voice::decode_waveform)
        .unwrap_or_default();

    Media {
        id: att.id.get().to_string(),
        kind,
        url: att.url.clone(),
        proxy_url: (!att.proxy_url.is_empty()).then(|| att.proxy_url.clone()),
        filename: att.filename.clone(),
        mime,
        size: att.size,
        width: att.width.and_then(|v| u32::try_from(v).ok()),
        height: att.height.and_then(|v| u32::try_from(v).ok()),
        duration_secs: att.duration_secs,
        waveform,
        spoiler,
    }
}

/// Converts a `twilight_model::channel::message::Reaction` into our [`Reaction`] model.
pub fn reaction_from_wire(reaction: &WireReaction) -> Reaction {
    let (emoji, custom_id) = emoji_parts(&reaction.emoji);
    Reaction {
        emoji,
        count: u32::try_from(reaction.count).unwrap_or(u32::MAX),
        chosen: reaction.me || reaction.me_burst,
        custom_id,
    }
}

/// Extracts `(emoji_name, optional_custom_id)` from `EmojiReactionType`.
pub fn emoji_parts(emoji: &EmojiReactionType) -> (String, Option<String>) {
    match emoji {
        EmojiReactionType::Unicode { name } => (name.clone(), None),
        EmojiReactionType::Custom { id, name, .. } => (
            name.clone().unwrap_or_else(|| id.get().to_string()),
            Some(id.get().to_string()),
        ),
    }
}

/// Converts a `twilight_model::channel::Message` into our domain [`Message`].
///
/// `forum_id_override` supplies the Forum ID when known from local state (for example
/// on REST history responses where Discord omits `guild_id`).
pub fn message_from_wire(
    wire: &WireMessage,
    self_user_id: &str,
    forum_id_override: Option<&str>,
) -> Message {
    let channel_id = wire.channel_id.get().to_string();
    let guild_id = wire
        .guild_id
        .map(|g| g.get().to_string())
        .or_else(|| forum_id_override.map(ToOwned::to_owned));

    let (chat_id, topic_id) = match guild_id {
        Some(forum_id) => (forum_id, Some(channel_id)),
        None => (channel_id, None),
    };

    let is_voice = wire
        .flags
        .is_some_and(|f| f.contains(MessageFlags::IS_VOICE_MESSAGE));
    let mut media: Vec<Media> = wire
        .attachments
        .iter()
        .map(|att| media_from_wire(att, is_voice))
        .collect();

    media.extend(wire.sticker_items.iter().map(crate::stickers::media));

    // A forward has its message in a snapshot, and is itself empty.
    let forwarded = wire
        .reference
        .as_ref()
        .is_some_and(|reference| reference.kind == MessageReferenceType::Forward);
    let service = crate::service::event_of(wire, self_user_id);
    // What a grey line has besides is in its words.
    let (mut text, mut embeds) = if service.is_some() {
        Default::default()
    } else {
        (wire.content.clone(), wire.embeds.clone())
    };
    // A bot may build its message of parts, and leave the text empty.
    let built = crate::bots::Built::of(&wire.components);
    if service.is_none() {
        if text.is_empty() {
            text.clone_from(&built.text);
        }
        let shown = |file: &&Media| !crate::bots::is_among(file, &media);
        let more: Vec<Media> = built.media.iter().filter(shown).cloned().collect();
        media.extend(more);
        let waits = wire
            .flags
            .is_some_and(|flags| flags.contains(MessageFlags::LOADING));
        if waits && text.is_empty() {
            text = crate::bots::THINKING.to_owned();
        }
    }
    let mut named: Vec<(String, String)> = wire.mentions.iter().map(name_of).collect();
    if let Some(shot) = wire.message_snapshots.first().map(|shot| &shot.message) {
        let is_voice = shot
            .flags
            .is_some_and(|flags| flags.contains(MessageFlags::IS_VOICE_MESSAGE));
        media.extend(
            shot.attachments
                .iter()
                .map(|att| media_from_wire(att, is_voice)),
        );
        media.extend(shot.sticker_items.iter().map(crate::stickers::media));
        if text.is_empty() {
            text.clone_from(&shot.content);
        }
        embeds.extend(shot.embeds.iter().cloned());
        named.extend(shot.mentions.iter().map(name_of));
    }

    let reply = wire
        .reference
        .as_ref()
        .filter(|_| !forwarded && service.is_none())
        .and_then(|reference| {
            let ref_msg_id = reference.message_id?.get().to_string();
            let ref_target_id = reference.channel_id.map(|c| c.get().to_string());
            let (sender, sender_id, text) = wire
                .referenced_message
                .as_ref()
                .map(|rm| {
                    let s = sender_from_wire(&rm.author).name;
                    (
                        s,
                        format!("user:{}", rm.author.id.get()),
                        rm.content.clone(),
                    )
                })
                .unwrap_or_default();
            Some(Reply {
                message_id: ref_msg_id,
                target_id: ref_target_id,
                sender,
                sender_id,
                text,
            })
        });

    let sender = sender_from_wire(&wire.author);
    let outgoing = sender.id == self_user_id;

    Message {
        id: wire.id.get().to_string(),
        chat_id,
        topic_id,
        text,
        outgoing,
        date: wire.timestamp.as_secs(),
        edited: wire.edited_timestamp.is_some(),
        edited_date: wire.edited_timestamp.map(|ts| ts.as_secs()),
        pinned: wire.pinned,
        sender,
        reply,
        media,
        reactions: wire.reactions.iter().map(reaction_from_wire).collect(),
        forwarded,
        silent: wire
            .flags
            .is_some_and(|flags| flags.contains(MessageFlags::SUPPRESS_NOTIFICATIONS)),
        poll: wire.poll.as_ref().map(|poll| {
            let id = wire.id.get().to_string();
            polls::poll_of(&id, poll, now_unix_secs() as i64)
        }),
        embeds,
        named,
        service,
        unshown: crate::service::unshown(wire).filter(|_| built.is_empty()),
        extras: built.extras(),
        app: crate::bots::app_of(wire),
    }
}

/// Someone a text names: as their server calls them, or by username, all
/// that comes with a message.
fn name_of(mention: &Mention) -> (String, String) {
    let nick = mention.member.as_ref().and_then(|own| own.nick.clone());
    let name = nick.unwrap_or_else(|| mention.name.clone());
    (mention.id.get().to_string(), name)
}

/// Guesses a reasonable MIME type from a filename extension.
pub fn guess_mime(filename: &str) -> &'static str {
    let ext = filename
        .rsplit('.')
        .next()
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "ogg" | "opus" => "audio/ogg",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "m4a" => "audio/mp4",
        "pdf" => "application/pdf",
        "txt" | "md" => "text/plain",
        "json" => "application/json",
        _ => "application/octet-stream",
    }
}

/// Read-state record cached per Dialog, Group, or Forum Topic.
#[derive(Debug, Clone, Default)]
pub struct CachedReadState {
    pub last_read_message_id: Option<String>,
    pub mention_count: u32,
}

/// In-memory synchronized state built from Gateway `READY` and kept fresh by live dispatches.
#[derive(Debug, Default)]
pub struct ClientStateCache {
    pub account: Option<Account>,
    pub users: HashMap<String, Sender>,
    /// The ids of those of them who are bots.
    pub bots: HashSet<String>,
    pub dialogs_and_groups: BTreeMap<String, ChatPreview>,
    pub forums: BTreeMap<String, ChatPreview>,
    /// Maps a Topic's snowflake ID to its owning Forum's snowflake ID.
    pub topic_to_forum: HashMap<String, String>,
    pub read_states: HashMap<String, CachedReadState>,
    /// The DMs that wait to be accepted.
    pub requests: HashSet<String>,
    /// Who is there, by user id.
    pub there: HashMap<String, crate::presence::There>,
    /// The account pays for Nitro.
    pub nitro: bool,
    /// What is muted, and what the account is told of.
    pub quiet: Quiet,
    /// The user ids of the account's friends.
    pub friends: HashSet<String>,
    /// What the account is to others, by their user id: Discord's
    /// relationship types (1 friend, 2 blocked, 3 asks, 4 asked).
    pub relationships: HashMap<String, u8>,
    /// The servers' own stickers, of those that have any.
    pub stickers: Vec<ServerStickers>,
    /// The servers' roles, emoji and rights, by server id.
    pub servers: HashMap<String, Server>,
    /// What the ids in texts are called; shared with who shows the texts.
    pub names: Arc<std::sync::RwLock<Names>>,
    /// The newest messages there are, by chat or channel.
    pub ends: HashMap<String, crate::ends::End>,
    /// The channels' newest messages that came with their servers, until
    /// they are taken (`Client::take_said`).
    pub said: Vec<Message>,
}

impl ChatPreview {
    /// Sums up a server from its channels: its newest message, and what is
    /// unread.
    fn sum_up(&mut self) {
        let ids = self.topics.iter().filter_map(|topic| {
            let id = topic.last_message_id.as_deref()?;
            Some((snowflake::parse_id(id).ok()?, id))
        });
        self.last_message_id = ids.max().map(|(_, id)| id.to_owned());
        // One with nothing written in it stands where it was made.
        let newest = self.last_message_id.as_deref();
        self.date = newest
            .or(Some(self.id.as_str()))
            .and_then(snowflake::timestamp_secs_str)
            .unwrap_or(0);
        self.unread = self.topics.iter().any(|topic| topic.unread && !topic.muted);
        self.mentions = self.topics.iter().map(|topic| topic.mentions).sum();
    }
}

impl ClientStateCache {
    /// Keeps who someone is.
    pub fn know(&mut self, person: Sender) {
        let mut names = self.names.write().expect("names lock");
        names.know(&person.id, &person.name, &person.username);
        drop(names);
        self.users.insert(person.id.clone(), person);
    }

    /// Keeps the name and picture of a user Discord sent along. A picture it
    /// left out is the one known.
    pub fn learn_user(&mut self, user: &serde_json::Value) {
        if user.is_null() {
            return;
        }
        // Only what is kept of someone is read: a field Discord leaves out or
        // changes elsewhere does not hide who it is.
        let mut plain = serde_json::json!({"discriminator": "0"});
        for field in ["id", "username", "global_name", "avatar"] {
            if let Some(value) = user.get(field) {
                plain[field] = value.clone();
            }
        }
        let Ok(wire) = serde_json::from_value::<WireUser>(plain) else {
            return;
        };
        let mut person = sender_from_wire(&wire);
        if user.get("avatar").is_none() {
            let known = self.users.get(&person.id);
            person.avatar_url = known.and_then(|known| known.avatar_url.clone());
        }
        for chat in self.dialogs_and_groups.values_mut() {
            if chat.kind == ChatKind::Dialog && chat.recipient_ids.first() == Some(&person.id) {
                chat.icon_url.clone_from(&person.avatar_url);
            }
        }
        self.know(person);
    }

    /// Populates the state cache from a Gateway `READY` payload.
    pub fn apply_ready(&mut self, ready: &ReadyPayload) {
        let account = account_from_wire(&ready.user);
        let self_id = account.id.clone();
        self.know(sender_from_wire(&ready.user));
        self.account = Some(account);

        for user in &ready.users {
            if user.bot {
                self.bots.insert(user.id.get().to_string());
            }
            self.know(sender_from_wire(user));
        }

        self.relationships = ready
            .relationships
            .iter()
            .map(|relationship| (relationship.id.clone(), relationship.kind))
            .collect();
        for relationship in &ready.relationships {
            self.learn_user(&relationship.user);
        }
        self.friends = ready
            .relationships
            .iter()
            .filter(|relationship| relationship.is_friend())
            .map(|relationship| relationship.id.clone())
            .collect();

        self.read_states.clear();
        if let Some(read_state) = &ready.read_state {
            for entry in read_state.entries() {
                // Skip non-channel read states (read_state_type != 0 when specified).
                if entry.read_state_type.is_some_and(|t| t != 0) {
                    continue;
                }
                self.read_states.insert(
                    entry.id.clone(),
                    CachedReadState {
                        last_read_message_id: entry
                            .last_message_id
                            .clone()
                            .or_else(|| entry.last_acked_id.clone()),
                        mention_count: u32::try_from(entry.mention_count.unwrap_or(0).max(0))
                            .unwrap_or(u32::MAX),
                    },
                );
            }
        }

        self.nitro = ready
            .user
            .premium_type
            .is_some_and(|kind| kind != twilight_model::user::PremiumType::None);
        self.quiet = Quiet::default();
        if let Some(settings) = &ready.user_guild_settings {
            for entry in settings.entries() {
                self.quiet.hear(entry);
            }
        }
        for guild in &ready.guilds {
            let usual = guild.properties.as_ref();
            let usual = usual.and_then(|own| own.default_message_notifications);
            self.quiet.hear_usual(&guild.id, usual);
        }

        self.dialogs_and_groups.clear();
        self.requests.clear();
        for ch in &ready.private_channels {
            self.hear_request(ch);
            if let Some(chat) = self.build_private_chat(ch, &self_id) {
                self.dialogs_and_groups.insert(chat.id.clone(), chat);
            }
        }

        self.forums.clear();
        self.topic_to_forum.clear();
        self.stickers.clear();
        self.servers.clear();
        for (at, guild) in ready.guilds.iter().enumerate() {
            if guild.unavailable {
                continue;
            }
            let members = ready.merged_members.get(at).map_or(&[][..], Vec::as_slice);
            self.add_server(guild, &self_id, members);
        }
    }

    /// A server with its channels, emoji and stickers.
    pub(crate) fn add_server(
        &mut self,
        guild: &ReadyGuild,
        self_id: &str,
        members: &[serde_json::Value],
    ) {
        let forum = self.build_forum(guild);
        self.names.write().expect("names lock").hear_server(guild);
        self.said
            .extend(guild.last_messages.iter().filter_map(|message| {
                let wire = WireMessage::deserialize(message).ok()?;
                Some(message_from_wire(&wire, self_id, Some(&guild.id)))
            }));
        let server = Server::of(guild, self_id, members);
        self.servers.insert(guild.id.clone(), server);
        for topic in &forum.topics {
            self.topic_to_forum
                .insert(topic.id.clone(), forum.id.clone());
        }
        self.stickers.retain(|known| known.server != guild.id);
        let stickers = crate::stickers::readable(&guild.stickers);
        if !stickers.is_empty() {
            self.stickers.push(ServerStickers {
                server: guild.id.clone(),
                title: guild.display_name(),
                stickers,
            });
        }
        self.forums.insert(forum.id.clone(), forum);
    }

    /// Merges REST-fetched private channels (`GET /users/@me/channels`) into the cache.
    pub fn merge_private_channels(&mut self, channels: &[WirePrivateChannel]) {
        let self_id = self
            .account
            .as_ref()
            .map(|a| a.id.clone())
            .unwrap_or_default();
        for ch in channels {
            for user in &ch.recipients {
                self.know(sender_from_wire(user));
            }
            self.hear_request(ch);
            if let Some(chat) = self.build_private_chat(ch, &self_id) {
                self.dialogs_and_groups.insert(chat.id.clone(), chat);
            }
        }
    }

    /// Someone came into a group DM, or left it.
    pub fn recipient(&mut self, channel: &str, user: &WireUser, here: bool) {
        let who = sender_from_wire(user);
        if let Some(chat) = self.dialogs_and_groups.get_mut(channel) {
            chat.recipient_ids.retain(|id| *id != who.id);
            if here {
                chat.recipient_ids.push(who.id.clone());
            }
        }
        self.users.insert(who.id.clone(), who);
    }

    fn build_private_chat(&self, ch: &WirePrivateChannel, self_id: &str) -> Option<ChatPreview> {
        let kind = match ch.kind {
            ChannelType::Private => ChatKind::Dialog,
            ChannelType::Group => ChatKind::Group,
            _ => return None,
        };

        let mut recipient_ids: Vec<String> = if !ch.recipient_ids.is_empty() {
            ch.recipient_ids.clone()
        } else {
            ch.recipients
                .iter()
                .map(|u| u.id.get().to_string())
                .collect()
        };
        recipient_ids.retain(|id| id != self_id);

        let resolve_name = |uid: &str| -> String {
            if let Some(u) = ch.recipients.iter().find(|u| u.id.get().to_string() == uid) {
                return sender_from_wire(u).name;
            }
            self.users
                .get(uid)
                .map(|s| s.name.clone())
                .unwrap_or_else(|| format!("User {uid}"))
        };

        let title = match kind {
            ChatKind::Dialog => recipient_ids
                .first()
                .map(|uid| resolve_name(uid))
                .unwrap_or_else(|| "Dialog".to_owned()),
            ChatKind::Group => ch
                .name
                .as_deref()
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| {
                    let names: Vec<String> =
                        recipient_ids.iter().map(|id| resolve_name(id)).collect();
                    if names.is_empty() {
                        format!("Group {}", ch.id)
                    } else {
                        names.join(", ")
                    }
                }),
            ChatKind::Forum => unreachable!(),
        };

        let icon_url = match kind {
            ChatKind::Dialog => recipient_ids.first().and_then(|uid| {
                ch.recipients
                    .iter()
                    .find(|u| u.id.get().to_string() == *uid)
                    .and_then(|u| sender_from_wire(u).avatar_url)
                    .or_else(|| self.users.get(uid).and_then(|u| u.avatar_url.clone()))
            }),
            ChatKind::Group => group_icon_url(&ch.id, ch.icon.as_deref()),
            ChatKind::Forum => None,
        };

        let bot = kind == ChatKind::Dialog
            && recipient_ids.first().is_some_and(|uid| {
                self.bots.contains(uid)
                    || ch
                        .recipients
                        .iter()
                        .any(|user| user.bot && user.id.get().to_string() == *uid)
            });

        let rs = self.read_states.get(&ch.id);
        let unread = is_unread(
            ch.last_message_id.as_deref(),
            rs.and_then(|r| r.last_read_message_id.as_deref()),
        );
        let mentions = rs.map_or(0, |r| r.mention_count);
        let date = ch
            .last_message_id
            .as_deref()
            .and_then(snowflake::timestamp_secs_str)
            .unwrap_or(0);

        Some(ChatPreview {
            id: ch.id.clone(),
            title,
            kind,
            last_message_id: ch.last_message_id.clone(),
            last_read_message_id: rs.and_then(|r| r.last_read_message_id.clone()),
            date,
            unread,
            mentions,
            muted: self.quiet.channel_muted(&ch.id),
            icon_url,
            recipient_ids,
            owner_id: ch.owner_id.clone(),
            bot,
            topics: Vec::new(),
        })
    }

    fn build_forum(&self, guild: &ReadyGuild) -> ChatPreview {
        let mut categories: HashMap<String, (i32, String)> = HashMap::new();
        for ch in &guild.channels {
            if is_hidden_channel(ch.name.as_deref()) {
                continue;
            }
            if ch.kind == ChannelType::GuildCategory {
                categories.insert(
                    ch.id.clone(),
                    (ch.position, ch.name.clone().unwrap_or_default()),
                );
            }
        }

        let forum_muted = self.quiet.server_muted(&guild.id);
        let mut topics = Vec::new();
        for ch in guild.channels.iter().chain(guild.threads.iter()) {
            if is_hidden_channel(ch.name.as_deref()) {
                continue;
            }
            let Some(kind) = topic_kind_of(ch.kind) else {
                continue;
            };
            let category = ch
                .parent_id
                .as_ref()
                .and_then(|pid| categories.get(pid).map(|(_, name)| name.clone()));
            let rs = self.read_states.get(&ch.id);
            let last_read = rs.and_then(|r| r.last_read_message_id.clone());
            // A forum's newest is its newest post, read in the post itself.
            let unread = kind != TopicKind::Posts
                && is_unread(ch.last_message_id.as_deref(), last_read.as_deref());
            let mentions = rs.map_or(0, |r| r.mention_count);

            topics.push(Topic {
                id: ch.id.clone(),
                forum_id: guild.id.clone(),
                name: ch.name.clone().unwrap_or_else(|| ch.id.clone()),
                description: ch.topic.clone().unwrap_or_default(),
                category,
                position: ch.position,
                kind,
                last_message_id: ch.last_message_id.clone(),
                last_read_message_id: last_read,
                unread,
                mentions,
                muted: forum_muted || self.quiet.channel_muted(&ch.id),
                listed: true,
            });
        }

        topics.sort_by(|a, b| {
            a.category
                .cmp(&b.category)
                .then_with(|| a.position.cmp(&b.position))
                .then_with(|| a.name.cmp(&b.name))
        });

        let mut forum = ChatPreview {
            id: guild.id.clone(),
            title: guild.display_name(),
            kind: ChatKind::Forum,
            last_message_id: None,
            // Its topics have their own.
            last_read_message_id: None,
            date: 0,
            unread: false,
            mentions: 0,
            muted: forum_muted,
            icon_url: forum_icon_url(&guild.id, guild.icon_hash()),
            recipient_ids: Vec::new(),
            owner_id: None,
            bot: false,
            topics,
        };
        forum.sum_up();
        forum
    }

    /// Whether a message counts as a mention of this account, as Discord's
    /// own client counts: by name or an answer, by one of its roles, or by
    /// everyone, where the account did not turn those off for the server.
    pub fn pings_me(&self, wire: &WireMessage, msg: &Message) -> bool {
        let me = self.account.as_ref().map_or("", |account| &account.id);
        if msg.outgoing {
            return false;
        }
        if msg.names(me) {
            return true;
        }
        if msg.topic_id.is_none() {
            return false;
        }
        let roles = self.servers.get(&msg.chat_id).map(|server| &server.mine);
        (wire.mention_everyone && !self.quiet.everyone_off(&msg.chat_id))
            || (!self.quiet.roles_off(&msg.chat_id)
                && roles.is_some_and(|mine| {
                    let mut named = wire.mention_roles.iter();
                    named.any(|role| mine.contains(&role.get().to_string()))
                }))
    }

    /// Updates cached unread/last-message state when a new message arrives;
    /// `pings`: it mentions this account. Answers the newest message known
    /// there before it.
    pub fn on_message(&mut self, msg: &Message, pings: bool) -> Option<String> {
        self.know(msg.sender.clone());
        let mut before = None;

        let target_id = msg.topic_id.as_deref().unwrap_or(&msg.chat_id);
        if msg.outgoing {
            let entry = self.read_states.entry(target_id.to_owned()).or_default();
            entry.last_read_message_id = Some(msg.id.clone());
            entry.mention_count = 0;
        } else if pings && msg.topic_id.is_some() {
            let entry = self.read_states.entry(target_id.to_owned()).or_default();
            entry.mention_count = entry.mention_count.saturating_add(1);
        }

        if let Some(chat) = self.dialogs_and_groups.get_mut(&msg.chat_id) {
            before = chat.last_message_id.replace(msg.id.clone());
            chat.date = msg.date;
            chat.unread = !msg.outgoing;
            if msg.outgoing {
                chat.last_read_message_id = Some(msg.id.clone());
            }
        } else if let Some(forum) = self.forums.get_mut(&msg.chat_id) {
            if let Some(topic_id) = &msg.topic_id {
                if let Some(topic) = forum.topics.iter_mut().find(|t| t.id == *topic_id) {
                    before = topic.last_message_id.replace(msg.id.clone());
                    if msg.outgoing {
                        topic.last_read_message_id = Some(msg.id.clone());
                        topic.unread = false;
                        topic.mentions = 0;
                    } else {
                        topic.unread = true;
                        topic.mentions = topic.mentions.saturating_add(pings.into());
                    }
                }
            }
            forum.last_message_id = Some(msg.id.clone());
            forum.date = forum.date.max(msg.date);
            forum.unread = forum.topics.iter().any(|t| t.unread && !t.muted);
            forum.mentions = forum.topics.iter().map(|t| t.mentions).sum();
        }
        self.end_heard(target_id, before.as_deref(), &msg.id, msg.outgoing);
        before
    }

    /// Updates cached read state on `MESSAGE_ACK`.
    /// This device read a channel up to `message`.
    pub fn on_read(&mut self, channel: &str, message: &str) {
        self.on_ack(&MessageAckEvent {
            channel_id: channel.to_owned(),
            message_id: Some(message.to_owned()),
            mention_count: Some(0),
        });
    }

    /// What of a chat is unread, or of `channel` of a server alone: each
    /// channel and the newest message in it.
    pub fn unread_ends(&self, chat: &str, channel: Option<&str>) -> Vec<(String, String)> {
        let end = |id: &str, last: &Option<String>, waits: bool| {
            Some((id.to_owned(), last.clone().filter(|_| waits)?))
        };
        if let Some(server) = self.forums.get(chat) {
            let asked = |topic: &&Topic| channel.is_none_or(|channel| channel == topic.id);
            let topics = server.topics.iter().filter(asked);
            return topics
                .filter_map(|topic| {
                    let waits = topic.unread || topic.mentions > 0;
                    end(&topic.id, &topic.last_message_id, waits)
                })
                .collect();
        }
        let chat = self.dialogs_and_groups.get(chat);
        chat.and_then(|chat| {
            let waits = chat.unread || chat.mentions > 0;
            end(&chat.id, &chat.last_message_id, waits)
        })
        .into_iter()
        .collect()
    }

    pub fn on_ack(&mut self, ack: &MessageAckEvent) -> (String, Option<String>) {
        let entry = self.read_states.entry(ack.channel_id.clone()).or_default();
        if ack.message_id.is_some() {
            entry.last_read_message_id = ack.message_id.clone();
        }
        if let Some(m) = ack.mention_count {
            entry.mention_count = m;
        } else {
            entry.mention_count = 0;
        }

        if let Some(chat) = self.dialogs_and_groups.get_mut(&ack.channel_id) {
            chat.unread = is_unread(
                chat.last_message_id.as_deref(),
                entry.last_read_message_id.as_deref(),
            );
            chat.mentions = entry.mention_count;
            chat.last_read_message_id
                .clone_from(&entry.last_read_message_id);
            return (chat.id.clone(), None);
        }

        if let Some(forum_id) = self.topic_to_forum.get(&ack.channel_id).cloned() {
            if let Some(forum) = self.forums.get_mut(&forum_id) {
                if let Some(topic) = forum.topics.iter_mut().find(|t| t.id == ack.channel_id) {
                    topic.last_read_message_id = entry.last_read_message_id.clone();
                    topic.unread = is_unread(
                        topic.last_message_id.as_deref(),
                        topic.last_read_message_id.as_deref(),
                    );
                    topic.mentions = entry.mention_count;
                }
                forum.unread = forum.topics.iter().any(|t| t.unread && !t.muted);
                forum.mentions = forum.topics.iter().map(|t| t.mentions).sum();
            }
            return (forum_id, Some(ack.channel_id.clone()));
        }

        (ack.channel_id.clone(), None)
    }

    /// Resolves `(chat_id, topic_id)` for a raw Discord channel ID and optional guild ID.
    pub fn resolve_route(
        &self,
        channel_id: &str,
        guild_id: Option<&str>,
    ) -> (String, Option<String>) {
        if let Some(gid) = guild_id {
            return (gid.to_owned(), Some(channel_id.to_owned()));
        }
        if let Some(forum_id) = self.topic_to_forum.get(channel_id) {
            return (forum_id.clone(), Some(channel_id.to_owned()));
        }
        (channel_id.to_owned(), None)
    }

    /// Upserts a newly created/updated guild topic in local cache.
    pub fn upsert_guild_topic(&mut self, ch: &WireGuildChannel) {
        if is_hidden_channel(ch.name.as_deref()) {
            return;
        }
        let Some(forum_id) = ch.guild_id.as_deref() else {
            return;
        };
        if let Some(server) = self.servers.get_mut(forum_id) {
            server.hear_channel(ch);
        }
        if ch.kind == ChannelType::GuildCategory {
            self.categorise(forum_id);
        }
        let Some(kind) = topic_kind_of(ch.kind) else {
            return;
        };
        let above = self.servers.get(forum_id);
        let above = above.and_then(|server| server.category_of(&ch.id));
        let Some(forum) = self.forums.get_mut(forum_id) else {
            return;
        };
        self.topic_to_forum
            .insert(ch.id.clone(), forum_id.to_owned());
        if let Some(name) = &ch.name {
            let mut names = self.names.write().expect("names lock");
            names.channels.insert(ch.id.clone(), name.clone());
        }
        if let Some(existing) = forum.topics.iter_mut().find(|t| t.id == ch.id) {
            if let Some(name) = &ch.name {
                existing.name = name.clone();
            }
            if let Some(desc) = &ch.topic {
                existing.description = desc.clone();
            }
            existing.position = ch.position;
            if kind != TopicKind::Thread {
                existing.category = above;
            }
            if ch.last_message_id.is_some() {
                existing.last_message_id = ch.last_message_id.clone();
            }
            existing.listed = true;
        } else {
            let channel = ch.parent_id.as_ref().filter(|_| ch.is_thread());
            let category = channel.map_or(above, |channel| {
                let names = self.names.read().expect("names lock");
                names.channels.get(channel).cloned()
            });
            forum.topics.push(Topic {
                id: ch.id.clone(),
                forum_id: forum_id.to_owned(),
                name: ch.name.clone().unwrap_or_else(|| ch.id.clone()),
                description: ch.topic.clone().unwrap_or_default(),
                category,
                position: ch.position,
                kind,
                last_message_id: ch.last_message_id.clone(),
                last_read_message_id: None,
                unread: false,
                mentions: 0,
                muted: forum.muted || self.quiet.channel_muted(&ch.id),
                listed: true,
            });
        }
    }

    /// Returns all chats (Dialogs, Groups, Forums) sorted by newest activity first.
    pub fn all_chats(&self) -> Vec<ChatPreview> {
        let mut chats: Vec<ChatPreview> = self
            .dialogs_and_groups
            .values()
            .filter(|chat| !self.requests.contains(&chat.id))
            .cloned()
            .chain(self.forums.values().map(|forum| self.seen(forum)))
            .collect();
        chats.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| a.title.cmp(&b.title)));
        chats
    }

    /// A server as this account sees it: a channel closed to it is not in
    /// it, and never leaves it unread.
    fn seen(&self, forum: &ChatPreview) -> ChatPreview {
        let mut seen = forum.clone();
        if let (Some(server), Some(own)) = (self.servers.get(&forum.id), &self.account) {
            seen.topics.retain(|topic| server.sees(&own.id, &topic.id));
            if seen.topics.len() < forum.topics.len() {
                seen.sum_up();
            }
        }
        seen
    }

    /// The Topics of a Forum that are in its list.
    pub fn forum_topics(&self, forum_id: &str) -> Vec<Topic> {
        let Some(forum) = self.forums.get(forum_id) else {
            return Vec::new();
        };
        let mut topics = self.seen(forum).topics;
        topics.retain(|topic| topic.listed);
        topics
    }
}

/// Discord replaces inaccessible guild channel names with `"___hidden___"` in
/// `READY` payloads when the user lacks `VIEW_CHANNEL`.
fn is_hidden_channel(name: Option<&str>) -> bool {
    name == Some("___hidden___")
}

fn topic_kind_of(kind: ChannelType) -> Option<TopicKind> {
    match kind {
        ChannelType::GuildText => Some(TopicKind::Text),
        ChannelType::GuildAnnouncement => Some(TopicKind::Announcement),
        ChannelType::PublicThread
        | ChannelType::PrivateThread
        | ChannelType::AnnouncementThread => Some(TopicKind::Thread),
        ChannelType::GuildVoice | ChannelType::GuildStageVoice => Some(TopicKind::VoiceText),
        ChannelType::GuildForum | ChannelType::GuildMedia => Some(TopicKind::Posts),
        _ => None,
    }
}

fn is_unread(last_message_id: Option<&str>, last_read_message_id: Option<&str>) -> bool {
    let Some(last) = last_message_id.and_then(|s| snowflake::parse_id(s).ok()) else {
        return false;
    };
    let read = last_read_message_id
        .and_then(|s| snowflake::parse_id(s).ok())
        .unwrap_or(0);
    last > read
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_ready_into_dialogs_groups_and_forums_with_topics() {
        let raw = r#"{
          "v": 9,
          "session_id": "s1",
          "user": {
            "id": "10",
            "username": "me",
            "discriminator": "0",
            "global_name": "Me",
            "avatar": null
          },
          "users": [
            { "id": "20", "username": "alice", "discriminator": "0", "global_name": "Alice", "avatar": null },
            { "id": "30", "username": "bob", "discriminator": "0", "global_name": "Bob", "avatar": null },
            { "id": "40", "username": "helper", "discriminator": "1234", "global_name": null, "avatar": null, "bot": true }
          ],
          "private_channels": [
            { "id": "100", "type": 1, "last_message_id": "500000000000000000", "recipient_ids": ["20"] },
            { "id": "102", "type": 1, "last_message_id": null, "recipient_ids": ["40"] },
            { "id": "101", "type": 3, "name": "Crew", "last_message_id": "600000000000000000", "recipient_ids": ["20", "30"] }
          ],
          "guilds": [
            {
              "id": "200",
              "properties": { "id": "200", "name": "Dev Server", "icon": null },
              "channels": [
                { "id": "201", "type": 4, "name": "Channels", "position": 0 },
                { "id": "202", "type": 0, "name": "general", "topic": "Main", "position": 1, "parent_id": "201", "last_message_id": "700000000000000000" },
                { "id": "203", "type": 5, "name": "news", "position": 2, "parent_id": "201", "last_message_id": "400000000000000000" }
              ]
            }
          ],
          "read_state": {
            "version": 1,
            "partial": false,
            "entries": [
              { "id": "100", "last_message_id": "400000000000000000", "mention_count": 1 },
              { "id": "202", "last_message_id": "700000000000000000", "mention_count": 0 }
            ]
          }
        }"#;
        let ready: ReadyPayload = serde_json::from_str(raw).unwrap();
        let mut cache = ClientStateCache::default();
        cache.apply_ready(&ready);

        let chats = cache.all_chats();
        assert_eq!(chats.len(), 4);
        let bots: Vec<&str> = chats
            .iter()
            .filter(|c| c.bot)
            .map(|c| c.id.as_str())
            .collect();
        assert_eq!(bots, ["102"]);

        let dialog = chats.iter().find(|c| c.id == "100").unwrap();
        assert_eq!(dialog.kind, ChatKind::Dialog);
        assert_eq!(dialog.title, "Alice");
        assert!(dialog.unread);
        assert_eq!(dialog.mentions, 1);

        let group = chats.iter().find(|c| c.id == "101").unwrap();
        assert_eq!(group.kind, ChatKind::Group);
        assert_eq!(group.title, "Crew");
        assert_eq!(group.recipient_ids, ["20", "30"]);

        let bob = r#"{ "id": "30", "username": "bob", "discriminator": "0", "avatar": null }"#;
        let bob: WireUser = serde_json::from_str(bob).unwrap();
        cache.recipient("101", &bob, false);
        let now = |cache: &ClientStateCache| cache.dialogs_and_groups["101"].recipient_ids.clone();
        assert_eq!(now(&cache), ["20"]);
        cache.recipient("101", &bob, true);
        cache.recipient("101", &bob, true);
        assert_eq!(now(&cache), ["20", "30"]);

        let forum = chats.iter().find(|c| c.id == "200").unwrap();
        assert_eq!(forum.kind, ChatKind::Forum);
        assert_eq!(forum.title, "Dev Server");
        assert_eq!(forum.topics.len(), 2);
        assert_eq!(forum.topics[0].name, "general");
        assert_eq!(forum.topics[0].category.as_deref(), Some("Channels"));
        assert!(!forum.topics[0].unread);
        assert_eq!(forum.topics[1].name, "news");
        assert_eq!(forum.topics[1].kind, TopicKind::Announcement);
        assert!(forum.topics[1].unread);
    }

    #[test]
    fn converts_twilight_message_with_voice_reply_and_reactions() {
        let raw = r#"{
          "id": "900000000000000001",
          "channel_id": "202",
          "guild_id": "200",
          "author": {
            "id": "20",
            "username": "alice",
            "discriminator": "0",
            "global_name": "Alice",
            "avatar": null
          },
          "content": "",
          "timestamp": "2026-01-15T12:00:00.000000+00:00",
          "edited_timestamp": null,
          "tts": false,
          "mention_everyone": false,
          "mentions": [],
          "mention_roles": [],
          "attachments": [
            {
              "id": "900000000000000002",
              "filename": "voice-message.ogg",
              "size": 12345,
              "url": "https://cdn.discordapp.com/attachments/202/900/voice-message.ogg?ex=1&is=2&hm=3",
              "proxy_url": "https://media.discordapp.net/attachments/202/900/voice-message.ogg",
              "content_type": "audio/ogg",
              "duration_secs": 3.5,
              "waveform": "AAECAw=="
            }
          ],
          "embeds": [],
          "reactions": [
            {
              "count": 2,
              "count_details": { "burst": 0, "normal": 2 },
              "me": true,
              "me_burst": false,
              "emoji": { "id": null, "name": "🔥" },
              "burst_colors": []
            }
          ],
          "pinned": false,
          "type": 19,
          "flags": 12288,
          "message_reference": {
            "type": 0,
            "message_id": "899999999999999999",
            "channel_id": "202",
            "guild_id": "200"
          },
          "referenced_message": {
            "id": "899999999999999999",
            "channel_id": "202",
            "author": {
              "id": "10",
              "username": "me",
              "discriminator": "0",
              "global_name": "Me",
              "avatar": null
            },
            "content": "ping",
            "timestamp": "2026-01-15T11:59:00.000000+00:00",
            "edited_timestamp": null,
            "tts": false,
            "mention_everyone": false,
            "mentions": [],
            "mention_roles": [],
            "attachments": [],
            "embeds": [],
            "pinned": false,
            "type": 0
          }
        }"#;

        let wire: WireMessage = serde_json::from_str(raw).expect("twilight message parse");
        let msg = message_from_wire(&wire, "10", None);
        assert_eq!(msg.chat_id, "200");
        assert_eq!(msg.topic_id.as_deref(), Some("202"));
        assert!(!msg.outgoing);
        assert_eq!(msg.media.len(), 1);
        assert_eq!(msg.media[0].kind, MediaKind::Voice);
        assert_eq!(msg.media[0].duration_secs, Some(3.5));
        assert_eq!(msg.media[0].waveform, vec![0, 1, 2, 3]);
        assert!(msg.silent);
        assert_eq!(msg.reactions.len(), 1);
        assert_eq!(msg.reactions[0].emoji, "🔥");
        assert!(msg.reactions[0].chosen);
        let reply = msg.reply.expect("reply");
        assert_eq!(reply.message_id, "899999999999999999");
        assert_eq!(reply.sender, "Me");
        assert_eq!(reply.text, "ping");
    }

    #[test]
    fn updates_read_states_and_routes_on_live_messages_and_acks() {
        let ready: ReadyPayload = serde_json::from_str(
            r#"{
              "v": 9,
              "session_id": "s2",
              "user": { "id": "10", "username": "me", "discriminator": "0", "avatar": null },
              "users": [
                { "id": "20", "username": "alice", "discriminator": "0", "avatar": null }
              ],
              "private_channels": [
                { "id": "100", "type": 1, "last_message_id": "500", "recipient_ids": ["20"] }
              ],
              "guilds": [
                {
                  "id": "200",
                  "properties": { "id": "200", "name": "Club", "icon": null },
                  "channels": [
                    { "id": "202", "type": 0, "name": "general", "position": 0, "last_message_id": "500" }
                  ]
                }
              ],
              "read_state": {
                "version": 1,
                "entries": [
                  { "id": "100", "last_message_id": "500", "mention_count": 0 },
                  { "id": "202", "last_message_id": "500", "mention_count": 0 }
                ]
              }
            }"#,
        )
        .unwrap();

        let mut cache = ClientStateCache::default();
        cache.apply_ready(&ready);
        assert_eq!(
            cache.resolve_route("202", None),
            ("200".into(), Some("202".into()))
        );
        assert_eq!(cache.resolve_route("100", None), ("100".into(), None));

        // Incoming message in forum topic marks topic and forum unread.
        let before = cache.on_message(
            &Message {
                id: "600".into(),
                chat_id: "200".into(),
                topic_id: Some("202".into()),
                text: "hi".into(),
                outgoing: false,
                date: 1_700_000_000,
                edited: false,
                edited_date: None,
                pinned: false,
                sender: Sender {
                    id: "20".into(),
                    name: "alice".into(),
                    username: "alice".into(),
                    avatar_url: None,
                },
                reply: None,
                media: Vec::new(),
                reactions: Vec::new(),
                forwarded: false,
                silent: false,
                poll: None,
                embeds: Vec::new(),
                named: Vec::new(),
                service: None,
                unshown: None,
                extras: None,
                app: None,
            },
            true,
        );
        assert_eq!(before.as_deref(), Some("500"));
        // It mentions the account.
        assert_eq!(cache.forum_topics("200")[0].mentions, 1);
        assert_eq!(cache.forums.get("200").unwrap().mentions, 1);
        assert!(cache.forum_topics("200")[0].unread);
        assert!(cache.forums.get("200").unwrap().unread);

        // Ack clears unread on both the topic and the owning forum.
        let routed = cache.on_ack(&MessageAckEvent {
            channel_id: "202".into(),
            message_id: Some("600".into()),
            mention_count: Some(0),
        });
        assert_eq!(routed, ("200".into(), Some("202".into())));
        assert!(!cache.forum_topics("200")[0].unread);
        assert!(!cache.forums.get("200").unwrap().unread);

        // Upserting a newly created topic adds it to the forum and topic_to_forum map.
        cache.upsert_guild_topic(&WireGuildChannel {
            id: "205".into(),
            kind: ChannelType::GuildText,
            guild_id: Some("200".into()),
            name: Some("random".into()),
            topic: Some("Off-topic".into()),
            position: 1,
            parent_id: None,
            last_message_id: None,
            rate_limit_per_user: 0,
            permission_overwrites: Vec::new(),
        });
        assert_eq!(cache.forum_topics("200").len(), 2);
        assert_eq!(
            cache.resolve_route("205", None),
            ("200".into(), Some("205".into()))
        );
    }

    #[test]
    fn hides_inaccessible_hidden_channels() {
        let ready: ReadyPayload = serde_json::from_str(
            r#"{
              "v": 9,
              "session_id": "s3",
              "user": { "id": "10", "username": "me", "discriminator": "0", "avatar": null },
              "users": [],
              "private_channels": [],
              "guilds": [
                {
                  "id": "300",
                  "properties": { "id": "300", "name": "Server", "icon": null },
                  "channels": [
                    { "id": "301", "type": 4, "name": "___hidden___", "position": 0 },
                    { "id": "302", "type": 0, "name": "___hidden___", "position": 1, "parent_id": "301" },
                    { "id": "303", "type": 0, "name": "general", "position": 2 }
                  ]
                }
              ]
            }"#,
        )
        .unwrap();

        let mut cache = ClientStateCache::default();
        cache.apply_ready(&ready);
        let topics = cache.forum_topics("300");
        assert_eq!(topics.len(), 1);
        assert_eq!(topics[0].id, "303");
        assert_eq!(topics[0].name, "general");
        assert!(!cache.topic_to_forum.contains_key("302"));

        cache.upsert_guild_topic(&WireGuildChannel {
            id: "304".into(),
            kind: ChannelType::GuildText,
            guild_id: Some("300".into()),
            name: Some("___hidden___".into()),
            topic: None,
            position: 3,
            parent_id: None,
            last_message_id: None,
            rate_limit_per_user: 0,
            permission_overwrites: Vec::new(),
        });
        assert_eq!(cache.forum_topics("300").len(), 1);
    }
}
