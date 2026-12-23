//! Photos and videos sent as more than one plain picture: several as an
//! album, to be seen once, or round.
//!
//! An album is a message of its own that says how many pictures come
//! (`albumMessage`, never shown), and each picture then names it. A picture
//! to be seen once says so and travels in a wrapper; WhatsApp's servers keep
//! those from linked devices, this app included: only the phone shows one
//! that was received ([`on_phone_only`]).

use std::path::Path;

use crm_chat_core as core;
use whatsapp_rust::proto_helpers::MessageExt;
use whatsapp_rust::wacore::proto_helpers::wrap_as_album_child;
use whatsapp_rust::waproto::codec;
use whatsapp_rust::waproto::protobuf::MessageField;
use whatsapp_rust::waproto::whatsapp as wa;

use crate::page::{base64_decode, local, part_path, Accounts};
use crate::store::Db;
use crate::{ids, parse_chat, timers, wa_error, Error, WhatsApp};

/// Set in the store once the albums' own messages, which earlier versions
/// showed as a line, are taken out.
const NO_HEADS: &str = "album_heads_gone";

/// How a photo or video goes out.
#[derive(Debug, Clone, Default)]
pub struct Showing<'a> {
    pub caption: &'a str,
    pub reply_to: Option<&'a str>,
    /// To be seen once.
    pub once: bool,
    /// The album it belongs to ([`WhatsApp::album`]).
    pub album: Option<&'a wa::MessageKey>,
    /// A video's still, as JPEG: without it the other side sees an empty
    /// box until the video is there.
    pub still: Option<Vec<u8>>,
    /// A video's size and length; 0 where not known.
    pub width: u32,
    pub height: u32,
    pub seconds: u32,
}

/// What a moving picture is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moving {
    Video,
    /// Plays by itself, over and over, without sound.
    Gif,
    /// A round video message; it has no caption.
    Round,
}

impl Showing<'_> {
    /// `message`, a photo or video, as it is to be seen.
    pub(crate) fn dress(&self, mut message: wa::Message) -> wa::Message {
        if self.once {
            if let Some(image) = message.image_message.as_option_mut() {
                image.view_once = Some(true);
            }
            if let Some(video) = message.video_message.as_option_mut() {
                video.view_once = Some(true);
            }
            let mut wrapped = wa::Message::default();
            wrapped.view_once_message_v2 = MessageField::some({
                let mut wrapper = wa::message::FutureProofMessage::default();
                wrapper.message = MessageField::some(message);
                wrapper
            });
            message = wrapped;
        }
        match self.album {
            Some(album) => wrap_as_album_child(message, album.clone()),
            None => message,
        }
    }
}

/// The message inside the wrappers [`Showing::dress`] puts around one: what
/// carries its caption, its quote and its timer.
pub(crate) fn inner_mut(message: &mut wa::Message) -> &mut wa::Message {
    let wrapped = |wrapper: &MessageField<wa::message::FutureProofMessage>| {
        wrapper
            .as_option()
            .is_some_and(|wrapper| wrapper.message.is_set())
    };
    if wrapped(&message.associated_child_message) {
        let wrapper = message.associated_child_message.get_or_insert_default();
        return inner_mut(wrapper.message.get_or_insert_default());
    }
    if wrapped(&message.view_once_message_v2) {
        let wrapper = message.view_once_message_v2.get_or_insert_default();
        return inner_mut(wrapper.message.get_or_insert_default());
    }
    if wrapped(&message.ephemeral_message) {
        let wrapper = message.ephemeral_message.get_or_insert_default();
        return inner_mut(wrapper.message.get_or_insert_default());
    }
    message
}

/// Stands for a message to be seen once that WhatsApp gave to the phone
/// alone: the wrapper without anything in it.
pub(crate) fn on_phone_only() -> wa::Message {
    let mut message = wa::Message::default();
    message.view_once_message_v2 = MessageField::some(wa::message::FutureProofMessage::default());
    message
}

/// Takes out the albums' own messages earlier versions kept, once.
pub(crate) fn drop_heads(db: &Db<'_>) -> rusqlite::Result<()> {
    if db.meta(NO_HEADS)?.is_some() {
        return Ok(());
    }
    let mut heads = Vec::new();
    db.each_message(|row| {
        let head = codec::message_decode(&row.body)
            .is_ok_and(|body| body.get_base_message().album_message.is_set());
        if head {
            heads.push((row.chat, row.id));
        }
        Ok(())
    })?;
    for (chat, id) in heads {
        db.remove_messages(&chat, &[id])?;
    }
    db.set_meta(NO_HEADS, "1")
}

impl WhatsApp {
    /// Begins an album of so many photos and videos in a chat. The answer is
    /// what each of them names ([`Showing::album`]).
    pub async fn album(
        &self,
        chat_id: &str,
        photos: u32,
        videos: u32,
    ) -> Result<wa::MessageKey, Error> {
        self.inner.may_write(chat_id)?;
        let client = self.ready_client().await?;
        let jid = parse_chat(chat_id)?;
        let kind = ids::chat_kind(&jid, &self.inner.own().jids())
            .ok_or_else(|| Error::NoChat(chat_id.to_owned()))?;
        let mut album = wa::message::AlbumMessage::default();
        album.expected_image_count = Some(photos);
        album.expected_video_count = Some(videos);
        let mut message = wa::Message::default();
        message.album_message = MessageField::some(album);
        let seconds = self.inner.timer_of(&client, chat_id, kind).await?;
        let message = timers::put(message, seconds)?;
        let id = client.generate_message_id();
        let options = whatsapp_rust::SendOptions::default().with_message_id(id.clone());
        client
            .send(whatsapp_rust::SendRequest::new(&jid, message).with_options(options))
            .await
            .map_err(wa_error)?;
        self.taken(&client, id.as_str()).await?;
        let mut key = wa::MessageKey::default();
        key.remote_jid = Some(jid.to_string());
        key.from_me = Some(true);
        key.id = Some(id.as_str().to_owned());
        Ok(key)
    }
}

/// What a file is by its first bytes, for an album: a photo (`false`) or a
/// video (`true`) WhatsApp takes as such.
fn is_video(kind: core::MediaKind, head: &[u8]) -> Option<bool> {
    match kind {
        core::MediaKind::Photo => matches!(
            imagesize::image_type(head),
            Ok(imagesize::ImageType::Jpeg | imagesize::ImageType::Png)
        )
        .then_some(false),
        core::MediaKind::Video => crate::is_mp4(head).then_some(true),
        _ => None,
    }
}

/// As much of a file as tells what it is.
const HEAD: usize = 64;

async fn head_of(path: &Path) -> std::io::Result<Vec<u8>> {
    use tokio::io::AsyncReadExt;
    let mut head = Vec::with_capacity(HEAD);
    let file = tokio::fs::File::open(path).await?;
    file.take(HEAD as u64).read_to_end(&mut head).await?;
    Ok(head)
}

impl Accounts {
    /// Sends photos and videos as one album, each with its own caption. With
    /// a file among them that WhatsApp takes only as a document, or a single
    /// one, there is no album: they go one after another.
    pub async fn send_album(
        &self,
        id: &str,
        chat_id: &str,
        uploads: Vec<core::Upload>,
    ) -> Result<Vec<core::Message>, String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        let mut kinds = Vec::new();
        for upload in &uploads {
            let head = match &upload.part {
                Some(part) => head_of(&part_path(&self.dir(id), part)?)
                    .await
                    .map_err(|error| error.to_string())?,
                None => {
                    let mut data = base64_decode(&upload.data).ok_or("FILE_INVALID")?;
                    data.truncate(HEAD);
                    data
                }
            };
            kinds.extend(is_video(upload.kind, &head).filter(|_| upload.self_destruct.is_none()));
        }
        let videos = kinds.iter().filter(|video| **video).count();
        let count = |many: usize| u32::try_from(many).unwrap_or(u32::MAX);
        let album = if kinds.len() == uploads.len() && kinds.len() > 1 {
            let photos = count(kinds.len() - videos);
            let album = live.whatsapp.album(chat, photos, count(videos)).await;
            Some(album.map_err(|error| error.to_string())?)
        } else {
            None
        };
        let mut sent = Vec::new();
        for upload in uploads {
            sent.push(
                self.send_upload(id, chat_id, upload, album.as_ref())
                    .await?,
            );
        }
        Ok(sent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::{self, Content};
    use crate::model::ChatKind;
    use crate::store::{MessageRow, Store};

    const CHAT: &str = "15552223333@s.whatsapp.net";

    fn photo(caption: &str) -> wa::Message {
        let mut image = wa::message::ImageMessage::default();
        image.caption = Some(caption.into());
        let mut message = wa::Message::default();
        message.image_message = MessageField::some(image);
        message
    }

    #[test]
    fn a_picture_names_its_album_and_keeps_its_caption_and_timer() {
        let mut album = wa::MessageKey::default();
        album.id = Some("HEAD".into());
        let showing = Showing {
            album: Some(&album),
            ..Showing::default()
        };
        let sent = timers::put(showing.dress(photo("both")), 86_400).unwrap();
        assert_eq!(content::album(&sent).as_deref(), Some("HEAD"));
        assert_eq!(content::text_of(&sent), "both");
        assert_eq!(
            sent.get_base_message().get_ephemeral_expiration(),
            Some(86_400)
        );
        assert!(!sent.is_view_once());
    }

    #[test]
    fn seen_once_is_said_and_carries_the_timer() {
        let showing = Showing {
            once: true,
            ..Showing::default()
        };
        let sent = timers::put(showing.dress(photo("")), 86_400).unwrap();
        assert!(sent.is_view_once());
        assert!(content::media_of(&sent).unwrap().view_once);
        assert_eq!(
            sent.get_base_message().get_ephemeral_expiration(),
            Some(86_400)
        );
    }

    #[test]
    fn an_albums_own_message_is_nothing_to_show() {
        let mut head = wa::Message::default();
        head.album_message = MessageField::some(wa::message::AlbumMessage::default());
        assert!(matches!(content::classify(&head), Content::Nothing));
        let row = |id: &str, body: &wa::Message| MessageRow {
            chat: CHAT.into(),
            id: id.into(),
            sender: String::new(),
            from_me: false,
            ts: 1,
            receipt: crate::model::Receipt::None,
            edited_text: None,
            deleted: false,
            server_id: None,
            body: codec::message_to_vec(body),
        };
        Store::memory()
            .write(|db| {
                db.ensure_chat(CHAT, ChatKind::Dialog)?;
                db.insert_message(&row("head", &head))?;
                db.insert_message(&row("photo", &photo("")))?;
                drop_heads(db)?;
                let left = db.page(CHAT, None, 9)?;
                assert_eq!(left.len(), 1);
                assert_eq!(left[0].id, "photo");
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn what_only_the_phone_shows_says_so() {
        let message = on_phone_only();
        assert!(matches!(content::classify(&message), Content::Shown));
        assert_eq!(content::unsupported(&message), Some("viewOnce"));
        assert_eq!(content::summary(&message), "View-once message");
    }

    #[test]
    fn an_album_takes_what_whatsapp_shows() {
        let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
        let mp4 = b"\0\0\0\x20ftypisom";
        assert_eq!(is_video(core::MediaKind::Photo, png), Some(false));
        assert_eq!(is_video(core::MediaKind::Video, mp4), Some(true));
        assert_eq!(is_video(core::MediaKind::Video, png), None);
        assert_eq!(is_video(core::MediaKind::Photo, b"RIFF"), None);
        assert_eq!(is_video(core::MediaKind::Document, png), None);
    }
}
