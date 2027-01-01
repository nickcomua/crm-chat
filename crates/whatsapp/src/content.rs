//! What a WhatsApp message carries, read from its protobuf: text, media,
//! the quoted message, an album, or what it does to another message (an
//! edit, a deletion, a reaction).

use whatsapp_rust::proto_helpers::MessageExt;
use whatsapp_rust::waproto::protobuf::MessageField;
use whatsapp_rust::waproto::whatsapp as wa;

use crate::model::{Media, MediaKind};
use crate::{buttons, packs, pins, places, polls};

/// What one received message is.
#[derive(Debug)]
pub enum Content<'a> {
    /// Something to show in the chat: text, media, or both.
    Shown,
    /// A reaction on the message `key` names; "" takes a reaction back.
    Reaction {
        key: &'a wa::MessageKey,
        emoji: &'a str,
    },
    /// New content for the message `key` names.
    Edit {
        key: &'a wa::MessageKey,
        message: &'a wa::Message,
    },
    /// A message was pinned, or its pin taken off.
    Pin(pins::Pin<'a>),
    /// A vote in a poll.
    Vote {
        update: &'a wa::message::PollUpdateMessage,
    },
    /// An answer to an event.
    Answer {
        answer: &'a wa::message::EncEventResponseMessage,
    },
    /// The message `key` names was deleted for everyone.
    Revoke { key: &'a wa::MessageKey },
    /// The chat's disappearing-messages setting changed: how long new
    /// messages stay, in seconds (0: for ever).
    Timer { seconds: u32 },
    /// Nothing to show: key distribution, app-state keys, history-sync
    /// notices and other traffic between devices.
    Nothing,
}

/// Reads what a decrypted message is. Wrappers (ephemeral, view once,
/// sent from another device) are looked through.
pub fn classify(message: &wa::Message) -> Content<'_> {
    let base = message.get_base_message();
    if let Some(protocol) = base.protocol_message.as_option() {
        use wa::message::protocol_message::Type;
        return match (protocol.r#type, protocol.key.as_option()) {
            (Some(Type::REVOKE), Some(key)) => Content::Revoke { key },
            (Some(Type::MESSAGE_EDIT), Some(key)) => match protocol.edited_message.as_option() {
                Some(edited) => Content::Edit {
                    key,
                    message: edited,
                },
                None => Content::Nothing,
            },
            (Some(Type::EPHEMERAL_SETTING), _) => Content::Timer {
                seconds: protocol.ephemeral_expiration.unwrap_or(0),
            },
            _ => Content::Nothing,
        };
    }
    if let Some(reaction) = base.reaction_message.as_option() {
        return match reaction.key.as_option() {
            Some(key) => Content::Reaction {
                key,
                emoji: reaction.text.as_deref().unwrap_or(""),
            },
            None => Content::Nothing,
        };
    }
    if let Some(update) = base.poll_update_message.as_option() {
        return Content::Vote { update };
    }
    if let Some(answer) = base.enc_event_response_message.as_option() {
        return Content::Answer { answer };
    }
    if let Some(pin) = pins::of(message) {
        return Content::Pin(pin);
    }
    if is_shown(base) {
        Content::Shown
    } else {
        Content::Nothing
    }
}

/// Whether a (base) message has anything to show: text, media, or a kind
/// this client names as unsupported.
fn is_shown(base: &wa::Message) -> bool {
    !text_of(base).is_empty() || media_of(base).is_some() || unsupported(base).is_some()
}

/// The text of a message: its text, its media's caption, or the words of a
/// business's message and of an answer to one.
pub fn text_of(message: &wa::Message) -> String {
    let base = message.get_base_message();
    if let Some(text) = base.text_content() {
        return text.to_owned();
    }
    if let Some(pack) = packs::words(base) {
        return pack;
    }
    match base.get_caption() {
        Some(caption) => caption.to_owned(),
        None => buttons::words(base).unwrap_or_default(),
    }
}

/// What an edit to `text` sends in place of a message: a text, or the same
/// photo, video or file with other words under it. `None` for what has no
/// words (a voice message, a sticker, a poll).
pub fn rewritten(message: &wa::Message, text: &str) -> Option<wa::Message> {
    let base = message.get_base_message();
    let words = Some(text.to_owned());
    let mut edited = wa::Message::default();
    if let Some(image) = base.image_message.as_option() {
        let mut image = image.clone();
        image.caption = words;
        edited.image_message = MessageField::some(image);
    } else if let Some(video) = base.video_message.as_option() {
        let mut video = video.clone();
        video.caption = words;
        edited.video_message = MessageField::some(video);
    } else if let Some(document) = base.document_message.as_option() {
        let mut document = document.clone();
        document.caption = words;
        edited.document_message = MessageField::some(document);
    } else if base.text_content().is_some() {
        edited.conversation = words;
    } else {
        return None;
    }
    Some(edited)
}

/// A text as a person reads it, and its formatting: WhatsApp sends
/// formatting as marks in the text (`*bold*`).
pub fn formatted(text: &str) -> (String, Vec<crm_chat_core::Entity>) {
    crm_chat_network::markup::read(text, crm_chat_network::Markup::WhatsApp)
}

/// A message's media, as the page model describes it.
pub fn media_of(message: &wa::Message) -> Option<Media> {
    let view_once = message.is_view_once();
    let message = buttons::pictured(message);
    let base = message.get_base_message();
    if let Some(image) = base.image_message.as_option() {
        return Some(Media {
            kind: MediaKind::Photo,
            mime: image
                .mimetype
                .clone()
                .unwrap_or_else(|| "image/jpeg".into()),
            size: image.file_length.unwrap_or(0),
            width: image.width.unwrap_or(0),
            height: image.height.unwrap_or(0),
            duration: 0,
            name: String::new(),
            thumbnail: image.jpeg_thumbnail.clone(),
            waveform: Vec::new(),
            view_once,
            set: None,
        });
    }
    for (video, round) in [
        (base.video_message.as_option(), false),
        (base.ptv_message.as_option(), true),
    ] {
        if let Some(video) = video {
            let kind = if round {
                MediaKind::VideoNote
            } else if video.gif_playback == Some(true) {
                MediaKind::Animation
            } else {
                MediaKind::Video
            };
            return Some(Media {
                kind,
                mime: video.mimetype.clone().unwrap_or_else(|| "video/mp4".into()),
                size: video.file_length.unwrap_or(0),
                width: video.width.unwrap_or(0),
                height: video.height.unwrap_or(0),
                duration: video.seconds.unwrap_or(0),
                name: String::new(),
                thumbnail: video.jpeg_thumbnail.clone(),
                waveform: Vec::new(),
                view_once,
                set: None,
            });
        }
    }
    if let Some(audio) = base.audio_message.as_option() {
        let voice = audio.ptt == Some(true);
        return Some(Media {
            kind: if voice {
                MediaKind::Voice
            } else {
                MediaKind::Audio
            },
            mime: audio
                .mimetype
                .clone()
                .unwrap_or_else(|| "audio/ogg; codecs=opus".into()),
            size: audio.file_length.unwrap_or(0),
            width: 0,
            height: 0,
            duration: audio.seconds.unwrap_or(0),
            name: String::new(),
            thumbnail: None,
            waveform: audio.waveform.clone().unwrap_or_default(),
            view_once,
            set: None,
        });
    }
    if let Some(document) = base.document_message.as_option() {
        return Some(Media {
            kind: MediaKind::Document,
            mime: document
                .mimetype
                .clone()
                .unwrap_or_else(|| "application/octet-stream".into()),
            size: document.file_length.unwrap_or(0),
            width: 0,
            height: 0,
            duration: 0,
            name: document
                .file_name
                .clone()
                .or_else(|| document.title.clone())
                .unwrap_or_default(),
            thumbnail: document.jpeg_thumbnail.clone(),
            waveform: Vec::new(),
            view_once: false,
            set: None,
        });
    }
    if let Some(sticker) = base.sticker_message.as_option() {
        return Some(Media {
            kind: MediaKind::Sticker,
            mime: sticker
                .mimetype
                .clone()
                .unwrap_or_else(|| "image/webp".into()),
            size: sticker.file_length.unwrap_or(0),
            width: sticker.width.unwrap_or(0),
            height: sticker.height.unwrap_or(0),
            duration: 0,
            name: String::new(),
            thumbnail: None,
            waveform: Vec::new(),
            view_once: false,
            set: None,
        });
    }
    packs::media(base)
}

/// The line for a poll, a location, contacts, an event or an invite, as
/// lists show it.
pub fn line_of(message: &wa::Message) -> Option<String> {
    if let Some(question) = polls::question(message) {
        return Some(if question.is_empty() {
            "Poll".into()
        } else {
            question
        });
    }
    if let Some(location) = places::location_of(message, 0) {
        return Some(location.line());
    }
    places::contacts_of(message)
        .first()
        .map(|contact| contact.line())
        .or_else(|| buttons::line_of(message))
}

/// A kind of message without text or media, by WhatsApp's name. Polls,
/// locations, contacts, events and invites are among them: this client
/// draws those (`line_of`) unless they are malformed.
pub fn unsupported(message: &wa::Message) -> Option<&'static str> {
    let base = message.get_base_message();
    let kinds: [(bool, &'static str); 10] = [
        (base.location_message.is_set(), "location"),
        (base.live_location_message.is_set(), "liveLocation"),
        (base.contact_message.is_set(), "contact"),
        (base.contacts_array_message.is_set(), "contacts"),
        (
            base.poll_creation_message.is_set()
                || base.poll_creation_message_v2.is_set()
                || base.poll_creation_message_v3.is_set()
                || base.poll_creation_message_v5.is_set()
                || base.poll_creation_message_v6.is_set(),
            "poll",
        ),
        (base.event_message.is_set(), "event"),
        (base.group_invite_message.is_set(), "groupInvite"),
        (base.call.is_set() || base.bcall_message.is_set(), "call"),
        // Seen once, and only on the phone (`albums::on_phone_only`).
        (base.view_once_message_v2.is_set(), "viewOnce"),
        (buttons::is_business(base), "interactive"),
    ];
    kinds
        .into_iter()
        .find_map(|(present, name)| present.then_some(name))
}

/// Whether the message was forwarded.
pub fn forwarded(message: &wa::Message) -> bool {
    message.is_forwarded()
}

/// The quoted message: its id, its author's JID and the quoted text.
pub fn quote(message: &wa::Message) -> Option<(String, String, String)> {
    let context = message.context_info()?;
    let id = context.stanza_id.clone()?;
    let sender = context.participant.clone().unwrap_or_default();
    let text = context
        .quoted_message
        .as_option()
        .map(summary)
        .unwrap_or_default();
    Some((id, sender, text))
}

/// Whether [`summary`] says what a message carries, as nothing is written in
/// it.
pub fn is_label(message: &wa::Message) -> bool {
    text_of(message).is_empty()
}

/// The same of the message this one quotes.
pub fn quotes_label(message: &wa::Message) -> bool {
    message
        .context_info()
        .and_then(|context| context.quoted_message.as_option())
        .is_some_and(is_label)
}

/// The album a message belongs to: the id of the album's first message.
pub fn album(message: &wa::Message) -> Option<String> {
    let association = message
        .message_context_info
        .as_option()?
        .message_association
        .as_option()?;
    if association.association_type != Some(wa::message_association::AssociationType::MEDIA_ALBUM) {
        return None;
    }
    association.parent_message_key.as_option()?.id.clone()
}

/// One line for the chat list or a quote: the text, else what the message
/// carries.
pub fn summary(message: &wa::Message) -> String {
    let text = text_of(message);
    if !text.is_empty() {
        return formatted(&text).0;
    }
    if let Some(media) = media_of(message) {
        return match media.kind {
            MediaKind::Photo => "Photo".into(),
            MediaKind::Video => "Video".into(),
            MediaKind::Animation => "GIF".into(),
            MediaKind::Sticker => "Sticker".into(),
            MediaKind::Voice => "Voice message".into(),
            MediaKind::VideoNote => "Video message".into(),
            MediaKind::Audio => "Audio".into(),
            MediaKind::Document if media.name.is_empty() => "File".into(),
            MediaKind::Document => media.name,
        };
    }
    if let Some(line) = line_of(message) {
        return line;
    }
    match unsupported(message) {
        Some("location") | Some("liveLocation") => "Location".into(),
        Some("contact") | Some("contacts") => "Contact".into(),
        Some("poll") => "Poll".into(),
        Some("event") => "Event".into(),
        Some("groupInvite") => "Group invite".into(),
        Some("call") => "Call".into(),
        Some("viewOnce") => "View-once message".into(),
        Some(_) => "Message".into(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use whatsapp_rust::proto_helpers::{build_quote_context, MessageBuilderExt};
    use whatsapp_rust::waproto::protobuf::MessageField;

    /// A sender picks how deep quotes and wrappers nest. The library reads
    /// 100 levels of protobuf and no more; that has to fit any thread.
    #[test]
    fn quotes_in_quotes_need_little_stack() {
        use whatsapp_rust::waproto::protobuf::Message as _;
        fn field(number: u32, inner: &[u8]) -> Vec<u8> {
            let mut out = Vec::new();
            for mut rest in [number << 3 | 2, u32::try_from(inner.len()).unwrap()] {
                while rest > 127 {
                    out.push((rest & 127) as u8 | 128);
                    rest >>= 7;
                }
                out.push(rest as u8);
            }
            out.extend(inner);
            out
        }
        let read_all = || {
            // A text's context's quoted message; a disappearing one's.
            for path in [&[6, 17, 3][..], &[40, 1]] {
                for levels in [100 / path.len(), 2000] {
                    let mut bytes = field(1, b"hi");
                    for number in path.iter().rev().cycle().take(levels * path.len()) {
                        bytes = field(*number, &bytes);
                    }
                    let read = wa::Message::decode_from_slice(&bytes);
                    assert_eq!(read.is_ok(), levels < 2000);
                    if let Ok(message) = read {
                        let _ = (classify(&message), text_of(&message), message.clone());
                    }
                }
            }
        };
        std::thread::Builder::new()
            .stack_size(1024 * 1024)
            .spawn(read_all)
            .unwrap()
            .join()
            .unwrap();
    }

    fn key(id: &str) -> wa::MessageKey {
        let mut key = wa::MessageKey::default();
        key.remote_jid = Some("15552223333@s.whatsapp.net".into());
        key.id = Some(id.into());
        key.from_me = Some(false);
        key
    }

    #[test]
    fn text_and_reply() {
        let plain = wa::Message::text("hello");
        assert!(matches!(classify(&plain), Content::Shown));
        assert_eq!(text_of(&plain), "hello");
        assert_eq!(quote(&plain), None);

        let context = build_quote_context("ABC", "15552223333@s.whatsapp.net", &plain);
        let reply = wa::Message::text_with_context("answer", context);
        assert_eq!(text_of(&reply), "answer");
        assert_eq!(
            quote(&reply),
            Some((
                "ABC".into(),
                "15552223333@s.whatsapp.net".into(),
                "hello".into()
            ))
        );
    }

    #[test]
    fn voice_photo_document() {
        let mut voice = wa::Message::default();
        voice.audio_message = MessageField::some({
            let mut audio = wa::message::AudioMessage::default();
            audio.ptt = Some(true);
            audio.seconds = Some(7);
            audio.mimetype = Some("audio/ogg; codecs=opus".into());
            audio.file_length = Some(1234);
            audio
        });
        let media = media_of(&voice).unwrap();
        assert_eq!(media.kind, MediaKind::Voice);
        assert_eq!(media.duration, 7);
        assert_eq!(summary(&voice), "Voice message");

        let mut photo = wa::Message::default();
        photo.image_message = MessageField::some({
            let mut image = wa::message::ImageMessage::default();
            image.caption = Some("look".into());
            image.width = Some(640);
            image.height = Some(480);
            image
        });
        assert_eq!(text_of(&photo), "look");
        assert_eq!(media_of(&photo).unwrap().kind, MediaKind::Photo);
        assert_eq!(summary(&photo), "look");

        let mut file = wa::Message::default();
        file.document_message = MessageField::some({
            let mut document = wa::message::DocumentMessage::default();
            document.file_name = Some("report.pdf".into());
            document.mimetype = Some("application/pdf".into());
            document
        });
        assert_eq!(summary(&file), "report.pdf");
    }

    #[test]
    fn an_edit_keeps_the_file_and_changes_its_words() {
        let mut photo = wa::Message::default();
        photo.image_message = MessageField::some({
            let mut image = wa::message::ImageMessage::default();
            image.width = Some(640);
            image
        });
        let edited = rewritten(&photo, "later").unwrap();
        assert_eq!(text_of(&edited), "later");
        assert_eq!(media_of(&edited).unwrap().width, 640);
        assert_eq!(text_of(&rewritten(&edited, "").unwrap()), "");
        let edited = rewritten(&wa::Message::text("a"), "b").unwrap();
        assert_eq!(text_of(&edited), "b");
        let mut voice = wa::Message::default();
        voice.audio_message = MessageField::some(wa::message::AudioMessage::default());
        assert!(rewritten(&voice, "no").is_none());
    }

    #[test]
    fn reactions_edits_revokes() {
        let mut reaction = wa::Message::default();
        reaction.reaction_message = MessageField::some({
            let mut r = wa::message::ReactionMessage::default();
            r.key = MessageField::some(key("M1"));
            r.text = Some("👍".into());
            r
        });
        match classify(&reaction) {
            Content::Reaction { key, emoji } => {
                assert_eq!(key.id.as_deref(), Some("M1"));
                assert_eq!(emoji, "👍");
            }
            other => panic!("{other:?}"),
        }

        let mut revoke = wa::Message::default();
        revoke.protocol_message = MessageField::some({
            let mut p = wa::message::ProtocolMessage::default();
            p.key = MessageField::some(key("M2"));
            p.r#type = Some(wa::message::protocol_message::Type::REVOKE);
            p
        });
        assert!(
            matches!(classify(&revoke), Content::Revoke { key } if key.id.as_deref() == Some("M2"))
        );

        let mut edit = wa::Message::default();
        edit.protocol_message = MessageField::some({
            let mut p = wa::message::ProtocolMessage::default();
            p.key = MessageField::some(key("M3"));
            p.r#type = Some(wa::message::protocol_message::Type::MESSAGE_EDIT);
            p.edited_message = MessageField::some(wa::Message::text("fixed"));
            p
        });
        match classify(&edit) {
            Content::Edit { key, message } => {
                assert_eq!(key.id.as_deref(), Some("M3"));
                assert_eq!(text_of(message), "fixed");
            }
            other => panic!("{other:?}"),
        }

        // Phones send an edit inside an `editedMessage` wrapper.
        let mut wrapped = wa::Message::default();
        wrapped.edited_message = MessageField::some({
            let mut wrapper = wa::message::FutureProofMessage::default();
            wrapper.message = MessageField::some(edit.clone());
            wrapper
        });
        assert!(
            matches!(classify(&wrapped), Content::Edit { key, message } if key.id.as_deref() == Some("M3") && text_of(message) == "fixed")
        );

        let mut skdm = wa::Message::default();
        skdm.sender_key_distribution_message =
            MessageField::some(wa::message::SenderKeyDistributionMessage::default());
        assert!(matches!(classify(&skdm), Content::Nothing));
    }

    #[test]
    fn wrapped_and_unsupported() {
        let mut ephemeral = wa::Message::default();
        ephemeral.ephemeral_message = MessageField::some({
            let mut wrapper = wa::message::FutureProofMessage::default();
            wrapper.message = MessageField::some(wa::Message::text("soon gone"));
            wrapper
        });
        assert!(matches!(classify(&ephemeral), Content::Shown));
        assert_eq!(text_of(&ephemeral), "soon gone");

        let mut location = wa::Message::default();
        location.location_message = MessageField::some(wa::message::LocationMessage::default());
        assert!(matches!(classify(&location), Content::Shown));
        assert_eq!(unsupported(&location), Some("location"));
        assert_eq!(summary(&location), "Location");
    }
}
