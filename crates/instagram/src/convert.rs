//! From Instagram's shapes (`api`) to the page model's (`model`).
//!
//! Instagram names a person three ways: the Instagram user id (`ds_user_id`,
//! `User::id`), the `17841…` id, and the interop id messages carry as
//! `sender_fbid`. The model uses the Instagram user id; `People` maps
//! interop ids to it.

use std::collections::HashMap;

use crate::api;
use crate::model::{Chat, ChatKind, Media, MediaKind, Message, Reaction, Reply, User};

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
    let title = thread
        .thread_title
        .clone()
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| {
            members
                .iter()
                .map(|m| if m.name.is_empty() { m.username.clone() } else { m.name.clone() })
                .collect::<Vec<_>>()
                .join(", ")
        });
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
                .unwrap_or_default()
        })
        .unwrap_or_default();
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
    let unread_by_receipt = match (last, my_watermark) {
        (Some(m), Some(watermark)) => m.sender_fbid != people.me && millis(&m.timestamp_ms) > watermark,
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
        members,
        text,
        date,
        unread: thread.marked_as_unread.unwrap_or(false) || unread_by_receipt,
        muted: thread.is_muted.unwrap_or(false),
        pinned: thread.is_pin.unwrap_or(false),
        request: folder == "PENDING",
        read_outbox,
    }
}

/// What a message this client cannot show was, in words.
fn unsupported(message: &api::SlideMessage) -> Option<String> {
    let fallback = match message.content.as_ref()? {
        api::Content::SlideMessageAnimatedMediaContent => "GIF or sticker",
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

fn media_from(content: &api::Content) -> Vec<Media> {
    let (kind, attachments) = match content {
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
        api::Content::SlideMessageMultiMediaContent { attachments } => (MediaKind::Photo, attachments),
        _ => return Vec::new(),
    };
    attachments
        .iter()
        .filter_map(|a| {
            let url = a.attachment_cdn_url.clone().or_else(|| a.preview_cdn_url.clone())?;
            let mime = a.mimetype.clone().unwrap_or_else(|| {
                match kind {
                    MediaKind::Photo => "image/jpeg",
                    MediaKind::Video => "video/mp4",
                    MediaKind::Voice => "audio/mp4",
                    _ => "application/octet-stream",
                }
                .to_owned()
            });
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
            Some(api::Content::SlideMessageAdminText { text_fragments, .. }) => {
                Some(text_fragments.iter().map(|f| f.plaintext.as_str()).collect())
            }
            _ => None,
        })
        .unwrap_or_default();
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
        reply,
        reactions: reactions_from(&message.reactions, people),
        edited: message
            .slide_edit_history
            .as_ref()
            .is_some_and(|h| !h.is_empty()),
        client_id: message.offline_threading_id.clone(),
        unsupported: unsupported(message),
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
        assert_eq!((message.media[0].width, message.media[0].height), (320, 240));
        assert_eq!(message.date, 1_797_361_191);
        assert_eq!(message.client_id.as_deref(), Some("7538679232622483861"));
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
