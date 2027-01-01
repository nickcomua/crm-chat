//! From Instagram's shapes (`api`) to the page model's (`model`).
//!
//! Instagram names a person three ways: the Instagram user id (`ds_user_id`,
//! `User::id`), the `17841…` id, and the interop id messages carry as
//! `sender_fbid`. The model uses the Instagram user id; `People` maps
//! interop ids to it.

use std::collections::HashMap;

use crm_chat_core::ServiceEvent;

use crate::api;
use crate::model::{
    Chat, ChatKind, Media, MediaKind, Message, Named, Reaction, Reply, Share, User,
};

/// Who is who, by interop id: the account itself and everyone seen in
/// threads.
#[derive(Debug, Clone, Default)]
pub struct People {
    /// The account's own interop id.
    pub me: String,
    /// The account's Instagram user id.
    pub me_user_id: String,
    users: HashMap<String, User>,
}

impl People {
    pub fn new(me: String, me_user_id: String) -> Self {
        Self {
            me,
            me_user_id,
            users: HashMap::new(),
        }
    }

    pub fn learn(&mut self, user: &api::User) {
        if let Some(interop) = &user.interop_messaging_user_fbid {
            self.users.insert(interop.clone(), user_from(user));
        }
    }

    /// Someone a kept chat list has, unless Instagram told of them since.
    pub fn recall(&mut self, user: &User) {
        if !user.interop.is_empty() {
            self.users
                .entry(user.interop.clone())
                .or_insert_with(|| user.clone());
        }
    }

    /// The interop id of a user id, once known.
    pub fn interop_of(&self, user_id: &str) -> Option<&str> {
        let known = self.users.iter().find(|(_, user)| user.id == user_id);
        known.map(|(interop, _)| interop.as_str())
    }

    /// What a line about the chat calls the person of an interop id: "You"
    /// for the account itself, "" when unknown.
    fn called(&self, interop: &str) -> String {
        if interop == self.me {
            return crm_chat_core::ChatPreview::ME.to_owned();
        }
        let user = self.users.get(interop);
        user.map(|user| user.shown_name().to_owned())
            .unwrap_or_default()
    }

    /// The Instagram user id of an interop id (itself when unknown).
    pub fn user_id(&self, interop: &str) -> String {
        if interop == self.me {
            return self.me_user_id.clone();
        }
        self.users
            .get(interop)
            .map(|u| u.id.clone())
            .unwrap_or_else(|| interop.to_owned())
    }
}

pub fn user_from(user: &api::User) -> User {
    User {
        id: user.id.clone(),
        username: user.username.clone().unwrap_or_default(),
        name: user.full_name.clone().unwrap_or_default(),
        picture: user.profile_pic_url.clone(),
        interop: user.interop_messaging_user_fbid.clone().unwrap_or_default(),
    }
}

fn millis(text: &str) -> i64 {
    text.parse::<i64>().unwrap_or_default()
}

fn seconds(text: &str) -> i64 {
    millis(text) / 1000
}

/// A chat-list row from a thread.
pub fn chat_from(thread: &api::Thread, people: &mut People) -> Chat {
    for user in &thread.users {
        people.learn(user);
    }
    let members: Vec<User> = thread
        .users
        .iter()
        .filter(|u| u.id != people.me_user_id)
        .map(user_from)
        .collect();
    let named = filled(&thread.thread_title);
    let untitled = named.is_none();
    let title = named.unwrap_or_else(|| Chat::named_by(&members));
    let last = thread
        .slide_messages
        .as_ref()
        .and_then(|c| c.edges.first())
        .map(|e| &e.node);
    let text = last
        .map(|m| {
            m.text_body
                .clone()
                .or_else(|| m.igd_snippet.clone())
                .filter(|text| !text.is_empty())
                .or_else(|| share_from(m.content.as_ref()?).map(|s| share_label(&s).to_owned()))
                .unwrap_or_default()
        })
        .unwrap_or_default();
    let empty = |text: &Option<String>| text.as_deref().unwrap_or_default().is_empty();
    let label = last.is_some_and(|m| empty(&m.text_body) && empty(&m.igd_snippet));
    let date = thread
        .last_activity_timestamp_ms
        .as_deref()
        .map(seconds)
        .or_else(|| last.map(|m| seconds(&m.timestamp_ms)))
        .unwrap_or_default();
    let my_watermark = thread
        .slide_read_receipts
        .iter()
        .find(|r| r.participant_fbid == people.me)
        .map(|r| millis(&r.watermark_timestamp_ms));
    // Someone else's newest read mark: up to there this account's messages
    // are read.
    let read_outbox = thread
        .slide_read_receipts
        .iter()
        .filter(|r| r.participant_fbid != people.me)
        .map(|r| seconds(&r.watermark_timestamp_ms))
        .max()
        .unwrap_or_default();
    // Unread when someone else's newest message is past this account's
    // read mark. A reaction's log line doesn't count: the chat doesn't show
    // it, so opening the chat marks an older message read and it would
    // stay unread for good.
    let newest_shown = thread
        .slide_messages
        .iter()
        .flat_map(|c| &c.edges)
        .map(|e| &e.node)
        .find(|m| !m.is_reaction_log());
    let unread_by_receipt = match (newest_shown, my_watermark) {
        (Some(m), Some(watermark)) => {
            m.sender_fbid != people.me && millis(&m.timestamp_ms) > watermark
        }
        _ => false,
    };
    let folder = thread
        .system_folder
        .as_deref()
        .or(thread.folder.as_deref())
        .unwrap_or_default();
    Chat {
        id: thread.thread_fbid.clone(),
        kind: if thread.is_group {
            ChatKind::Group
        } else {
            ChatKind::Dialog
        },
        title,
        untitled,
        picture: filled(&thread.thread_image_url),
        members,
        text,
        label,
        service_line: newest_shown.is_some_and(api::SlideMessage::is_service),
        shared: newest_shown.is_some_and(|m| m.sender_fbid != people.me && m.is_shared()),
        date,
        unread: thread.marked_as_unread.unwrap_or(false) || unread_by_receipt,
        muted: thread.is_muted.unwrap_or(false),
        pinned: thread.is_pin.unwrap_or(false),
        request: folder == "PENDING",
        read_outbox,
        read_at_ms: my_watermark.unwrap_or_default(),
        last_outgoing: newest_shown.is_some_and(|m| m.sender_fbid == people.me),
        last_by: last
            // A line about the chat names who did it itself.
            .filter(|m| !m.is_reaction_log() && !m.is_service())
            .and_then(|m| {
                if m.sender_fbid == people.me {
                    return Some(crm_chat_core::ChatPreview::ME.to_owned());
                }
                let user = people.users.get(&m.sender_fbid)?;
                Some(user.shown_name().to_owned())
            })
            .unwrap_or_default(),
        last_by_id: last
            .filter(|m| !m.is_reaction_log() && !m.is_service() && m.sender_fbid != people.me)
            .and_then(|m| people.users.get(&m.sender_fbid))
            .map(|user| user.id.clone())
            .unwrap_or_default(),
        mentions: 0,
        admins: thread.admin_user_ids.clone(),
        legacy_id: thread.thread_id.clone().unwrap_or_default(),
    }
}

/// A share as a chat-list row names it.
pub fn share_label(share: &Share) -> &'static str {
    if share.reel {
        "Reel"
    } else {
        "Shared link"
    }
}

fn filled(text: &Option<String>) -> Option<String> {
    text.as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

/// A card's link as the page shows and downloads it: out of Instagram's
/// redirect, and a post's or reel's without its tracking parameters (so
/// the same reel is the same link). Web links only.
fn share_url(target: &str) -> Option<String> {
    let mut url = url::Url::parse(target).ok()?;
    if url.host_str() == Some("l.instagram.com") {
        let to = url
            .query_pairs()
            .find(|(key, _)| key == "u")?
            .1
            .into_owned();
        url = url::Url::parse(&to).ok()?;
    }
    if !matches!(url.scheme(), "https" | "http") {
        return None;
    }
    let instagram = matches!(url.host_str(), Some("www.instagram.com" | "instagram.com"));
    let kind = url.path_segments().and_then(|mut path| path.next());
    if instagram && matches!(kind, Some("reel" | "reels" | "p" | "tv")) {
        url.set_query(None);
        url.set_fragment(None);
    }
    Some(url.into())
}

/// What a message shares, when it is a card with a link.
fn share_from(content: &api::Content) -> Option<Share> {
    let api::Content::SlideMessageXMAContent { xma: Some(xma) } = content else {
        return None;
    };
    let url = share_url(xma.target_url.as_deref()?)?;
    let mut lines = [
        &xma.header_title_text,
        &xma.title_text,
        &xma.subtitle_text,
        &xma.caption_body_text,
    ]
    .into_iter()
    .filter_map(filled);
    let title = lines.next().unwrap_or_default();
    let description = lines.collect::<Vec<_>>().join("\n");
    let image = xma.preview_image.as_ref();
    Some(Share {
        reel: image.and_then(|i| i.preview_image_decoration_type.as_deref()) == Some("REEL")
            || url.contains("instagram.com/reel"),
        url,
        title,
        description,
        picture: image.and_then(|i| filled(&i.url)),
        width: image.and_then(|i| i.width).unwrap_or_default(),
        height: image.and_then(|i| i.height).unwrap_or_default(),
    })
}

/// What a card without a link says: Instagram's words for a post that is
/// gone or that this account may not see.
fn card_words(content: &api::Content) -> Option<String> {
    let api::Content::SlideMessageXMAContent { xma: Some(xma) } = content else {
        return None;
    };
    let words: Vec<String> = [&xma.title_text, &xma.caption_body_text]
        .into_iter()
        .filter_map(filled)
        .collect();
    (!words.is_empty()).then(|| words.join("\n"))
}

/// What a message this client cannot show was, in words.
fn unsupported(message: &api::SlideMessage) -> Option<String> {
    let fallback = match message.content.as_ref()? {
        api::Content::SlideMessageAnimatedMediaContent { .. }
        | api::Content::SlideMessageStoreStickerContent { .. }
            if media_from(message.content.as_ref()?).is_empty() =>
        {
            "GIF or sticker"
        }
        api::Content::SlideMessageXMAContent { .. }
            if share_from(message.content.as_ref()?).is_none() =>
        {
            "Shared post"
        }
        api::Content::Other => "Message",
        _ => return None,
    };
    Some(
        message
            .igd_snippet
            .clone()
            .filter(|snippet| !snippet.trim().is_empty())
            .unwrap_or_else(|| fallback.to_owned()),
    )
}

/// A GIF or sticker as a file: the page plays a GIF's MP4 and draws a
/// sticker's WebP, which may move. `None` without an address for it.
fn animated_from(animated: &api::AnimatedMedia) -> Option<Media> {
    let mp4 = filled(&animated.attachment_mp4_url);
    let webp = filled(&animated.attachment_webp_url);
    let still = filled(&animated.preview_cdn_url);
    let sticker = animated.is_sticker == Some(true) || mp4.is_none();
    let (kind, url, mime) = if sticker {
        let url = webp.or_else(|| still.clone())?;
        (MediaKind::Sticker, url, "image/webp")
    } else {
        (MediaKind::Animation, mp4?, "video/mp4")
    };
    Some(Media {
        kind,
        url,
        preview: still,
        width: animated.preview_width.unwrap_or_default(),
        height: animated.preview_height.unwrap_or_default(),
        duration: 0,
        name: filled(&animated.alt_text).unwrap_or_default(),
        mime: mime.to_owned(),
        size: 0,
        waveform: Vec::new(),
        attachment: String::new(),
    })
}

fn media_from(content: &api::Content) -> Vec<Media> {
    let (kind, attachments) = match content {
        api::Content::SlideMessageAnimatedMediaContent { animated_media } => {
            let animated = animated_media.iter().flatten();
            return animated.filter_map(animated_from).collect();
        }
        api::Content::SlideMessageStoreStickerContent { sticker } => {
            let picture = api::AnimatedMedia {
                attachment_webp_url: sticker.preview_url.clone(),
                preview_width: sticker.preview_width,
                preview_height: sticker.preview_height,
                alt_text: sticker.alt_text.clone(),
                ..api::AnimatedMedia::default()
            };
            return animated_from(&picture).into_iter().collect();
        }
        api::Content::SlideMessageImageContent { attachments } => (MediaKind::Photo, attachments),
        api::Content::SlideMessageVideosContent { video_attachments } => {
            (MediaKind::Video, video_attachments)
        }
        api::Content::SlideMessageAudiosContent { audio_attachments } => {
            (MediaKind::Voice, audio_attachments)
        }
        api::Content::SlideMessageFilesContent { file_attachments } => {
            (MediaKind::Document, file_attachments)
        }
        api::Content::SlideMessageMultiMediaContent { attachments } => {
            (MediaKind::Photo, attachments)
        }
        _ => return Vec::new(),
    };
    attachments
        .iter()
        .filter_map(|a| {
            let url = a
                .attachment_cdn_url
                .clone()
                .or_else(|| a.preview_cdn_url.clone())?;
            let mime = a.mimetype.clone().unwrap_or_else(|| {
                match kind {
                    MediaKind::Photo => "image/jpeg",
                    MediaKind::Video => "video/mp4",
                    MediaKind::Voice => "audio/mp4",
                    _ => crate::page::mime_of(
                        a.filename.as_deref().unwrap_or_default(),
                        crm_chat_core::MediaKind::Document,
                    ),
                }
                .to_owned()
            });
            // A song is a file like any other to Instagram.
            let kind = match kind {
                MediaKind::Document if mime.starts_with("audio/") => MediaKind::Audio,
                kind => kind,
            };
            Some(Media {
                kind,
                url,
                preview: a.preview_cdn_url.clone(),
                width: a.original_width.or(a.preview_width).unwrap_or_default(),
                height: a.original_height.or(a.preview_height).unwrap_or_default(),
                duration: a
                    .playable_duration_ms
                    .map(|ms| ms.div_ceil(1000) as u32)
                    .unwrap_or_default(),
                name: a.filename.clone().unwrap_or_default(),
                mime,
                size: a.filesize.unwrap_or_default(),
                waveform: a
                    .waveform_data
                    .as_deref()
                    .unwrap_or_default()
                    .iter()
                    .map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
                    .collect(),
                attachment: a.attachment_fbid.clone().unwrap_or_default(),
            })
        })
        .collect()
}

/// Groups reactions by emoji, in the order first seen.
pub fn reactions_from(reactions: &[api::MessageReaction], people: &People) -> Vec<Reaction> {
    let mut out: Vec<Reaction> = Vec::new();
    for r in reactions {
        let sender = people.user_id(&r.sender_fbid);
        let mine = r.sender_fbid == people.me;
        match out.iter_mut().find(|x| x.emoji == r.reaction) {
            Some(existing) => {
                existing.count += 1;
                existing.chosen |= mine;
                existing.senders.push(sender);
            }
            None => out.push(Reaction {
                emoji: r.reaction.clone(),
                count: 1,
                chosen: mine,
                senders: vec![sender],
            }),
        }
    }
    out
}

/// How Instagram begins a line that leaves out who did it.
const DEEDS: [&str; 22] = [
    "added", "accepted", "changed", "created", "declined", "ended", "joined", "left", "liked",
    "made", "missed", "named", "pinned", "reacted", "removed", "renamed", "sent", "set", "shared",
    "started", "turned", "unpinned",
];

/// The words of a line about the chat. Instagram's own mostly name who did
/// it; one that begins with what was done ("named the group") gets the name
/// put before it.
fn service_words(message: &api::SlideMessage, people: &People) -> Option<String> {
    let Some(api::Content::SlideMessageAdminText { text_fragments, .. }) = &message.content else {
        return None;
    };
    let words: String = text_fragments
        .iter()
        .map(|f| f.plaintext.as_str())
        .collect();
    let words = [
        Some(words),
        message.text_body.clone(),
        message.igd_snippet.clone(),
    ]
    .into_iter()
    .flatten()
    .map(|words| words.trim().to_owned())
    .find(|words| !words.is_empty())?;
    let deed = words.split_whitespace().next().unwrap_or_default();
    let name = people.called(&message.sender_fbid);
    Some(if DEEDS.contains(&deed) && !name.is_empty() {
        format!("{name} {words}")
    } else {
        words
    })
}

/// A message of `chat_id`.
pub fn message_from(message: &api::SlideMessage, chat_id: &str, people: &mut People) -> Message {
    if let Some(user) = message.sender.as_ref().and_then(|s| s.user_dict.as_ref()) {
        people.learn(user);
    }
    let sender = message
        .sender
        .as_ref()
        .and_then(|s| s.igid.clone())
        .unwrap_or_else(|| people.user_id(&message.sender_fbid));
    let text = message
        .text_body
        .clone()
        .or_else(|| match &message.content {
            Some(api::Content::SlideMessageText { text_body }) => text_body.clone(),
            _ => None,
        })
        .unwrap_or_default();
    let mentions = message.mentions.iter().flatten();
    let mentions = mentions
        .filter_map(|mention| {
            let everybody = mention.profile_range_type.as_deref() == Some("THREAD");
            let user = match &mention.user_fbid {
                _ if everybody => String::new(),
                Some(user) => people.user_id(user),
                None => return None,
            };
            Some(Named {
                offset: mention.offset,
                length: mention.length,
                user,
            })
        })
        .collect();
    let told = service_words(message, people);
    let text = told.clone().unwrap_or(text);
    let share = message.content.as_ref().and_then(share_from);
    let text = match message.content.as_ref() {
        Some(content) if text.is_empty() && share.is_none() => {
            card_words(content).unwrap_or_default()
        }
        _ => text,
    };
    let reply = message.replied_to_message.as_ref().map(|r| Reply {
        message_id: r
            .message_id
            .clone()
            .or_else(|| message.replied_to_message_id.clone())
            .unwrap_or_default(),
        sender: r
            .sender_fbid
            .as_deref()
            .map(|s| people.user_id(s))
            .unwrap_or_default(),
        text: r
            .text_body
            .clone()
            .or_else(|| r.igd_snippet.clone())
            .unwrap_or_default(),
    });
    let reply = reply.or_else(|| {
        message.replied_to_message_id.as_ref().map(|id| Reply {
            message_id: id.clone(),
            sender: String::new(),
            text: String::new(),
        })
    });
    Message {
        id: message.mid().to_owned(),
        chat_id: message
            .thread_fbid
            .clone()
            .unwrap_or_else(|| chat_id.to_owned()),
        outgoing: message.sender_fbid == people.me,
        sender,
        text,
        date: seconds(&message.timestamp_ms),
        media: message.content.as_ref().map(media_from).unwrap_or_default(),
        share,
        reply,
        reactions: reactions_from(&message.reactions, people),
        edited: message
            .slide_edit_history
            .as_ref()
            .is_some_and(|h| !h.is_empty()),
        client_id: message.offline_threading_id.clone(),
        unsupported: unsupported(message),
        service: told.map(|text| ServiceEvent::Note { text }),
        forwarded: message.igd_is_forwarded == Some(true),
        wordless: message.is_shared(),
        mentions,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn people() -> People {
        let mut people = People::new("18000000000000001".into(), "1001".into());
        people.learn(&api::User {
            id: "2002".into(),
            username: Some("bob".into()),
            full_name: Some("Bob".into()),
            profile_pic_url: None,
            interop_messaging_user_fbid: Some("17000000000000002".into()),
        });
        people
    }

    #[test]
    fn maps_a_received_photo() {
        let mut people = people();
        let raw: api::SlideMessage = serde_json::from_str(
            &crate::api::tests::PHOTO_MESSAGE.replace("18000000000000001", "17000000000000002"),
        )
        .unwrap();
        let message = message_from(&raw, "900000000000001", &mut people);
        assert!(!message.outgoing);
        assert_eq!(message.media.len(), 1);
        assert_eq!(message.media[0].kind, MediaKind::Photo);
        assert_eq!(
            (message.media[0].width, message.media[0].height),
            (320, 240)
        );
        assert_eq!(message.date, 1_797_361_191);
        assert_eq!(message.client_id.as_deref(), Some("7538679232622483861"));
    }

    /// As Instagram answered for a video and a file sent from this app
    /// (2026-12-21).
    #[test]
    fn a_video_and_a_file_have_their_media() {
        let mut people = people();
        let mut media = |content: &str| {
            let raw: api::SlideMessage = serde_json::from_str(&format!(
                r#"{{"message_id":"mid.$v","sender_fbid":"1","timestamp_ms":"1","content":{content}}}"#
            ))
            .unwrap();
            message_from(&raw, "9", &mut people).media.remove(0)
        };
        let video = media(
            r#"{"__typename":"SlideMessageVideosContent","videos":[{"__typename":"XFBSlideVideoAttachment","attachment_cdn_fallback_url":null,"attachment_cdn_url":"https://video.example/v.mp4","attachment_fbid":"1","attachment_type":4,"preview_cdn_url":"https://scontent.example/v.jpg","preview_height":64,"preview_width":48}]}"#,
        );
        assert_eq!(video.kind, MediaKind::Video);
        assert_eq!(video.url, "https://video.example/v.mp4");
        assert_eq!((video.width, video.height), (48, 64));
        let file = media(
            r#"{"__typename":"SlideMessageFilesContent","file_attachments":[{"attachment_cdn_url":"https://cdn.example/f","attachment_fbid":"2","file_extension":"gif","file_size_bytes":154645,"filename":"sticker.gif"}]}"#,
        );
        assert_eq!(file.kind, MediaKind::Document);
        assert_eq!((file.name.as_str(), file.size), ("sticker.gif", 154_645));
        assert_eq!(file.mime, "image/gif");
        let song = media(
            r#"{"__typename":"SlideMessageFilesContent","file_attachments":[{"attachment_cdn_url":"https://cdn.example/s","attachment_fbid":"3","file_extension":"mp3","file_size_bytes":12384,"filename":"music.mp3"}]}"#,
        );
        assert_eq!(song.kind, MediaKind::Audio);
        assert_eq!(song.mime, "audio/mpeg");
    }

    fn of_content(content: &str) -> Message {
        let raw: api::SlideMessage = serde_json::from_str(&format!(
            r#"{{"message_id":"mid.$v","sender_fbid":"17000000000000002","timestamp_ms":"1","content":{content}}}"#
        ))
        .unwrap();
        message_from(&raw, "9", &mut people())
    }

    #[test]
    fn a_gif_plays_and_a_sticker_is_drawn() {
        let gif = of_content(
            r#"{"__typename":"SlideMessageAnimatedMediaContent","animated_media":[{"preview_cdn_url":"https://scontent.example/g.jpg","alt_text":"a cat","attachment_webp_url":"https://media.example/g.webp","preview_height":200,"preview_width":300,"is_sticker":false,"attachment_mp4_url":"https://media.example/g.mp4"}]}"#,
        );
        assert_eq!(gif.unsupported, None);
        let media = &gif.media[0];
        assert_eq!(media.kind, MediaKind::Animation);
        assert_eq!(media.url, "https://media.example/g.mp4");
        assert_eq!(
            media.preview.as_deref(),
            Some("https://scontent.example/g.jpg")
        );
        assert_eq!(
            (media.width, media.height, media.mime.as_str()),
            (300, 200, "video/mp4")
        );

        let moving = of_content(
            r#"{"__typename":"SlideMessageAnimatedMediaContent","animated_media":[{"attachment_webp_url":"https://media.example/s.webp","is_sticker":true,"attachment_mp4_url":"https://media.example/s.mp4"}]}"#,
        );
        assert_eq!(moving.media[0].kind, MediaKind::Sticker);
        assert_eq!(moving.media[0].url, "https://media.example/s.webp");

        for kind in [
            "SlideMessageStoreStickerContent",
            "SlideMessageAvatarStickerXMAContent",
            "SlideMessageCutoutStickerXMAContent",
            "SlideMessageAIStickerXMAContent",
        ] {
            let sticker = of_content(&format!(
                r#"{{"__typename":"{kind}","alt_text":"Hi","preview_url":"https://media.example/h.webp","preview_height":120,"preview_width":120}}"#
            ));
            assert_eq!(sticker.media[0].kind, MediaKind::Sticker, "{kind}");
            assert_eq!(sticker.media[0].name, "Hi");
            assert_eq!(sticker.unsupported, None);
        }
    }

    #[test]
    fn what_happened_in_the_chat_is_a_line_and_not_the_persons_words() {
        let line = |sender: &str, parts: &str| {
            let raw: api::SlideMessage = serde_json::from_str(&format!(
                r#"{{"message_id":"mid.$l","sender_fbid":"{sender}","timestamp_ms":"1","content":{{"__typename":"SlideMessageAdminText","is_reaction_action_log":false,"text_fragments":[{parts}]}}}}"#
            ))
            .unwrap();
            message_from(&raw, "9", &mut people())
        };
        let bob = "17000000000000002";
        let named = line(
            bob,
            r#"{"plaintext":"Bob","link_fragment":null},{"plaintext":" named the group Trip."}"#,
        );
        assert_eq!(named.text, "Bob named the group Trip.");
        let note = |text: &str| Some(ServiceEvent::Note { text: text.into() });
        assert_eq!(named.service, note("Bob named the group Trip."));
        assert_eq!(named.unsupported, None);
        // Without a name of its own the line gets it.
        let left = r#"{"plaintext":"left the group."}"#;
        assert_eq!(line(bob, left).text, "Bob left the group.");
        assert_eq!(line("18000000000000001", left).text, "You left the group.");
        assert_eq!(line("1700", left).text, "left the group.");
        // Somebody's user name stays the first word.
        let other = r#"{"plaintext":"bob_test named the group"}"#;
        assert_eq!(line(bob, other).text, "bob_test named the group");
        let written = of_content(r#"{"__typename":"SlideMessageText","text_body":"left"}"#);
        assert_eq!((written.text.as_str(), written.service), ("left", None));
    }

    #[test]
    fn a_gif_without_an_address_says_what_it_was() {
        for media in ["null", "[]", r#"[{"alt_text":"x"}]"#, r#""odd""#] {
            let gif = of_content(&format!(
                r#"{{"__typename":"SlideMessageAnimatedMediaContent","animated_media":{media}}}"#
            ));
            assert!(gif.media.is_empty());
            assert_eq!(gif.unsupported.as_deref(), Some("GIF or sticker"));
        }
        let listed = of_content(r#"{"__typename":"SlideMessageAnimatedMediaContent"}"#);
        assert_eq!(listed.unsupported.as_deref(), Some("GIF or sticker"));
    }

    #[test]
    fn a_shared_reel_is_a_card() {
        let mut people = people();
        let raw: api::SlideMessage = serde_json::from_str(crate::api::tests::REEL_MESSAGE).unwrap();
        let message = message_from(&raw, "900000000000001", &mut people);
        assert_eq!(message.unsupported, None);
        assert_eq!(message.text, "https://www.instagram.com/reel/DhBEiNEouMO/");
        assert_eq!(
            message.share,
            Some(Share {
                url: "https://www.instagram.com/reel/DhBEiNEouMO/".into(),
                title: "isekaifinds".into(),
                description: String::new(),
                reel: true,
                picture: Some("https://scontent.example/r.jpg".into()),
                width: 640,
                height: 1136,
            })
        );
    }

    #[test]
    fn a_card_without_a_link_says_instagrams_words() {
        let mut people = people();
        let mut card = |xma: &str| {
            let raw: api::SlideMessage = serde_json::from_str(&format!(
                r#"{{"message_id":"mid.$x","sender_fbid":"1","timestamp_ms":"1","content":{{"__typename":"SlideMessageXMAContent","xma":{xma}}}}}"#
            ))
            .unwrap();
            message_from(&raw, "9", &mut people)
        };
        let gone =
            card(r#"{"title_text":"Message unavailable","caption_body_text":"It was deleted."}"#);
        assert_eq!(gone.text, "Message unavailable\nIt was deleted.");
        assert_eq!(gone.share, None);
        assert_eq!(card("null").unsupported.as_deref(), Some("Shared post"));
        assert_eq!(card(r#"{"target_url":"javascript:alert(1)"}"#).share, None);
    }

    #[test]
    fn links_lose_redirects_and_tracking() {
        let cases = [
            (
                "https://www.instagram.com/p/AbC/?id=1&x=2",
                Some("https://www.instagram.com/p/AbC/"),
            ),
            (
                "https://l.instagram.com/?u=https%3A%2F%2Fa.example%2Fb%3Fc%3D1&e=x",
                Some("https://a.example/b?c=1"),
            ),
            (
                "https://www.instagram.com/stories/bob/12/?x=1",
                Some("https://www.instagram.com/stories/bob/12/?x=1"),
            ),
            ("instagram://reel", None),
        ];
        for (from, to) in cases {
            assert_eq!(share_url(from).as_deref(), to, "{from}");
        }
    }

    #[test]
    fn a_reaction_after_the_read_mark_leaves_the_chat_read() {
        let mut people = people();
        let thread = |messages: &str| -> api::Thread {
            serde_json::from_str(&format!(
                r#"{{"thread_fbid":"9","is_group":false,"users":[],"slide_read_receipts":[{{"participant_fbid":"18000000000000001","watermark_timestamp_ms":"2000","read_action_timestamp_ms":"2000"}}],"slide_messages":{{"edges":[{messages}]}}}}"#
            ))
            .unwrap()
        };
        let reaction = r#"{"node":{"message_id":"mid.$l","sender_fbid":"17000000000000002","timestamp_ms":"3000","content_type":"REACTION_LOG_XMAT","igd_snippet":"Reacted to your message","content":{"__typename":"SlideMessageAdminText"}}}"#;
        let read = r#"{"node":{"message_id":"mid.$t","sender_fbid":"17000000000000002","timestamp_ms":"1999","content_type":"TEXT","text_body":"hi"}}"#;
        let new = r#"{"node":{"message_id":"mid.$n","sender_fbid":"17000000000000002","timestamp_ms":"2500","content_type":"TEXT","text_body":"new"}}"#;
        assert!(!chat_from(&thread(&format!("{reaction},{read}")), &mut people).unread);
        assert!(chat_from(&thread(&format!("{reaction},{new}")), &mut people).unread);
    }

    #[test]
    fn a_groups_row_names_who_wrote_its_newest_message() {
        let mut people = people();
        let mut by = |sender: &str, kind: &str| {
            let thread: api::Thread = serde_json::from_str(&format!(
                r#"{{"thread_fbid":"9","is_group":true,"users":[{{"id":"2002","username":"bob","full_name":"Bob","interop_messaging_user_fbid":"17000000000000002"}}],"slide_read_receipts":[],"slide_messages":{{"edges":[{{"node":{{"message_id":"mid.$t","sender_fbid":"{sender}","timestamp_ms":"1999","content_type":"{kind}","text_body":"hi"}}}}]}}}}"#
            ))
            .unwrap();
            chat_from(&thread, &mut people).last_by
        };
        assert_eq!(by("17000000000000002", "TEXT"), "Bob");
        assert_eq!(by("18000000000000001", "TEXT"), "You");
        // Somebody the thread does not list: nobody is named.
        assert_eq!(by("17000000000000099", "TEXT"), "");
    }

    #[test]
    fn groups_reactions() {
        let people = people();
        let reactions = reactions_from(
            &[
                api::MessageReaction {
                    reaction: "👍".into(),
                    sender_fbid: "18000000000000001".into(),
                    reaction_timestamp_ms: None,
                },
                api::MessageReaction {
                    reaction: "👍".into(),
                    sender_fbid: "17000000000000002".into(),
                    reaction_timestamp_ms: None,
                },
            ],
            &people,
        );
        assert_eq!(reactions.len(), 1);
        assert_eq!(reactions[0].count, 2);
        assert!(reactions[0].chosen);
        assert_eq!(reactions[0].senders, vec!["1001", "2002"]);
    }

    #[test]
    fn a_dialog_is_titled_by_the_other_person() {
        let mut people = people();
        let thread: api::Thread = serde_json::from_str(
            r#"{"thread_fbid":"900000000000001","thread_id":"340282366841710300000000000000000000001","thread_title":null,"is_group":false,"system_folder":"PENDING","last_activity_timestamp_ms":"1797360838671","users":[{"id":"2002","username":"bob","full_name":"Bob","interop_messaging_user_fbid":"17000000000000002"}],"slide_read_receipts":[]}"#,
        )
        .unwrap();
        let chat = chat_from(&thread, &mut people);
        assert_eq!(chat.title, "Bob");
        assert_eq!(chat.kind, ChatKind::Dialog);
        assert!(chat.request);
        assert_eq!(chat.date, 1_797_360_838);
        assert_eq!(chat.read_outbox, 0);
    }

    #[test]
    fn the_other_sides_read_mark_is_the_chats() {
        let mut people = people();
        let thread: api::Thread = serde_json::from_str(
            r#"{"thread_fbid":"900000000000001","is_group":false,"users":[],"slide_read_receipts":[
                {"participant_fbid":"18000000000000001","watermark_timestamp_ms":"1797360900000"},
                {"participant_fbid":"17000000000000002","watermark_timestamp_ms":"1797360800999"}]}"#,
        )
        .unwrap();
        assert_eq!(chat_from(&thread, &mut people).read_outbox, 1_797_360_800);
    }
}
