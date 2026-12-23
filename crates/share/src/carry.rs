//! One message made into what another network takes: which kind its media
//! goes as, its caption in the other's marks, or words when nothing else
//! will do.

use std::path::{Path, PathBuf};

use crm_chat_core::{
    Contact, Media, MediaKind, Message, NewLocation, NewPoll, Poll, SendOptions, StickerFormat,
    StickerSpec, Upload, UploadThumbnail,
};
use crm_chat_network::markup::{read, write};
use crm_chat_network::{Error, Network, Result};

use crate::{aside, files, song, title};

/// Words some networks put in place of a message they cannot show.
const UNSHOWN: &str = "not supported here yet";

/// How long a text and a caption the network takes, in UTF-16 units.
fn longest(network: crm_chat_core::Network) -> (usize, usize) {
    use crm_chat_core::Network::*;
    match network {
        Telegram => (4096, 1024),
        Discord => (2000, 2000),
        Instagram => (1000, 1000),
        WhatsApp | Messenger | TikTok => (20_000, 1024),
        Signal => (2000, 2000),
        GoogleMessages => (1500, 1500),
        GoogleChat | Slack => (4000, 4000),
        LinkedIn => (8000, 8000),
        X => (10_000, 10_000),
    }
}

/// Why a message cannot go yet, if so. Nothing else holds one back: what was
/// sent to the person is theirs, protected, seen once or secret.
pub fn not_yet(message: &Message) -> Option<&'static str> {
    if message.sending.is_some() {
        return Some("This message is not sent yet.");
    }
    if message.scheduled.is_some() {
        return Some("This message is still scheduled.");
    }
    None
}

/// The message's words in the target's marks.
fn words(message: &Message, source: &dyn Network, target: &dyn Network) -> String {
    let text = match &message.media {
        // `text` is a label ("Photo") when there is no caption.
        Some(media) => media.caption.as_str(),
        None => message.text.as_str(),
    };
    if message.entities.is_empty() {
        let (plain, entities) = read(text, source.markup());
        write(&plain, &entities, target.markup())
    } else {
        write(text, &message.entities, target.markup())
    }
}

fn has_link(text: &str) -> bool {
    text.contains("https://") || text.contains("http://")
}

/// What a kind goes as, the best first.
fn chain(kind: MediaKind) -> &'static [MediaKind] {
    use MediaKind::*;
    match kind {
        Photo => &[Photo, Document],
        Video => &[Video, Document],
        Animation => &[Animation, Video, Document],
        VideoNote => &[VideoNote, Video, Document],
        Voice => &[Voice, Audio, Document],
        Audio => &[Audio, Document],
        Sticker => &[Sticker, Photo, Document],
        Document => &[Document],
    }
}

/// The kind a media goes as, or why it cannot go. Asked before anything is
/// downloaded.
fn kind_for(media: &Media, target: &dyn Network) -> Result<MediaKind> {
    let size = u64::try_from(media.size).unwrap_or(0);
    if let Some(kind) = chain(media.kind)
        .iter()
        .find(|kind| target.takes(**kind, &media.mime, size))
    {
        return Ok(*kind);
    }
    let network = title(target.network());
    Err(match target.upload_limit() {
        Some(most) if most > 0 && size > most => Error::new(format!(
            "This file is {}. {network} takes up to {}.",
            files::size(size),
            files::size(most)
        )),
        _ if target.sendable().is_empty() => Error::new(format!("{network} takes no files here.")),
        _ => Error::new(format!("{network} does not take this kind of file.")),
    })
}

/// A message ready to go, before its file is fetched.
pub enum Parcel {
    Text(String),
    /// Asked, or in words where the network or the chat takes no such poll.
    Poll(Box<NewPoll>, String),
    /// A place, and its words with a map link.
    Location(NewLocation, String),
    /// The contacts in one message, each on its own.
    Contacts(Vec<Contact>),
    Media {
        media: Box<Media>,
        kind: MediaKind,
        caption: String,
    },
}

pub fn pack(message: &Message, source: &dyn Network, target: &dyn Network) -> Result<Parcel> {
    let text = words(message, source, target);
    if let Some(poll) = &message.poll {
        return Ok(match target.polls() {
            Some(polls) => {
                let anonymous = target.network() == crm_chat_core::Network::Telegram;
                let mut new = new_poll(poll, polls.quizzes(), anonymous);
                if !polls.explains() {
                    new.explanation.clear();
                }
                Parcel::Poll(Box::new(new), poll_text(poll))
            }
            None => Parcel::Text(poll_text(poll)),
        });
    }
    if let Some(location) = &message.location {
        // A live location goes as the point it is at now.
        let place = NewLocation {
            latitude: location.latitude,
            longitude: location.longitude,
            accuracy: location.accuracy,
            title: location.title.clone(),
            address: location.address.clone(),
        };
        let words = place.as_text();
        return Ok(match target.locations() {
            Some(_) => Parcel::Location(place, words),
            None => Parcel::Text(words),
        });
    }
    if !message.contacts.is_empty() {
        // Who it is on the network it came from says nothing on another.
        let contacts = message.contacts.iter().map(|contact| Contact {
            user: String::new(),
            ..contact.clone()
        });
        return Ok(Parcel::Contacts(contacts.collect()));
    }
    if let Some(media) = &message.media {
        return match kind_for(media, target) {
            Ok(kind) => Ok(Parcel::Media {
                media: Box::new(media.clone()),
                kind,
                caption: text,
            }),
            // The post it shows is one tap away.
            Err(_) if has_link(&text) => Ok(Parcel::Text(text)),
            Err(error) => Err(error),
        };
    }
    if message.text.ends_with(UNSHOWN) {
        return Err(Error::new(
            "This kind of message cannot be sent to another network yet.",
        ));
    }
    // A shared post or reel without words: its link.
    if text.trim().is_empty() {
        let link = message
            .link_preview
            .as_ref()
            .map(|card| &card.url)
            .or_else(|| message.link_media.as_ref().map(|media| &media.url))
            .filter(|url| has_link(url));
        if let Some(url) = link {
            return Ok(Parcel::Text(url.clone()));
        }
        return Err(Error::new("There is nothing in this message to send."));
    }
    Ok(Parcel::Text(text))
}

/// A poll asked anew: its votes stay where they are, and a quiz whose answer
/// is not known, or where there are no quizzes, is an ordinary poll.
fn new_poll(poll: &Poll, quizzes: bool, anonymous: bool) -> NewPoll {
    let correct = poll
        .correct
        .first()
        .and_then(|right| poll.options.iter().position(|option| option.id == *right))
        .and_then(|at| i32::try_from(at).ok());
    let quiz = quizzes && poll.quiz && correct.is_some();
    NewPoll {
        question: poll.question.clone(),
        options: poll
            .options
            .iter()
            .map(|option| option.text.clone())
            .collect(),
        anonymous: anonymous && poll.anonymous,
        multiple: poll.multiple,
        quiz,
        correct: correct.filter(|_| quiz),
        explanation: if quiz {
            poll.explanation.clone()
        } else {
            String::new()
        },
        duration: 0,
        open: false,
        about: String::new(),
        photo: None,
        option_photos: Vec::new(),
    }
}

fn poll_text(poll: &Poll) -> String {
    let options = poll
        .options
        .iter()
        .map(|option| format!("\n• {}", option.text));
    format!("📊 {}{}", poll.question, options.collect::<String>())
}

/// Sends a text, in several messages when it is too long for one.
pub async fn send_text(
    target: &dyn Network,
    account: &str,
    chat: &str,
    text: &str,
) -> Result<Vec<Message>> {
    let mut sent = Vec::new();
    for piece in files::pieces(text, longest(target.network()).0) {
        sent.push(
            target
                .send_message(account, chat, &piece, None, &SendOptions::default())
                .await?,
        );
    }
    Ok(sent)
}

/// The media's file made into an upload to `target`, and the caption that
/// has to follow as a message of its own, "" for none.
pub async fn upload(
    source: &dyn Network,
    from: &str,
    target: &dyn Network,
    to: &str,
    media: &Media,
    kind: MediaKind,
    caption: String,
) -> Result<(Upload, String)> {
    let path = PathBuf::from(source.file_path(from, media.file_id).await?);
    if media.kind == MediaKind::Sticker {
        let bytes = aside(move || {
            std::fs::read(path).map_err(|_| Error::new("The file could not be read."))
        })
        .await?;
        return Ok((sticker(target, bytes, "").await?, String::new()));
    }
    // Not every network says a file's size beforehand.
    let measured = path.clone();
    let size = aside(move || {
        std::fs::metadata(measured)
            .map(|file| file.len())
            .map_err(|_| Error::new("The file could not be read."))
    })
    .await?;
    let kind = if i64::try_from(size) == Ok(media.size) {
        kind
    } else {
        let measured = Media {
            size: i64::try_from(size).unwrap_or(i64::MAX),
            ..media.clone()
        };
        kind_for(&measured, target)?
    };
    let song = if media.kind == MediaKind::Audio {
        let (path, name) = (path.clone(), media.name.clone());
        aside(move || Ok(song::of(&path, &name))).await?
    } else {
        song::Song::default()
    };
    let long = caption.encode_utf16().count() > longest(target.network()).1;
    let (caption, after) = if long || kind == MediaKind::VideoNote {
        (String::new(), caption)
    } else {
        (caption, String::new())
    };
    let upload = Upload {
        kind,
        name: files::name(media),
        data: String::new(),
        part: Some(target.upload_file(to, Path::new(&path)).await?),
        caption,
        width: media.width,
        height: media.height,
        duration: media.duration,
        self_destruct: None,
        waveform: if kind == MediaKind::Voice {
            files::waveform(&media.waveform)
        } else {
            String::new()
        },
        thumbnail: thumbnail(source, from, media, kind).await,
        title: song.title,
        performer: song.artist,
        reply_to: None,
        options: SendOptions::default(),
        spoiler: false,
    };
    Ok((upload, after))
}

/// A video's still, so it is no black box before it plays, or a song's cover. Its own small
/// picture, or the tiny one that came with the message.
async fn thumbnail(
    source: &dyn Network,
    from: &str,
    media: &Media,
    kind: MediaKind,
) -> Option<UploadThumbnail> {
    if !matches!(
        kind,
        MediaKind::Video | MediaKind::VideoNote | MediaKind::Animation | MediaKind::Audio
    ) {
        return None;
    }
    let small = match media.thumb_file_id {
        Some(file) => source.file(from, file).await.ok(),
        None => None,
    };
    let data = small.or_else(|| media.mini.clone())?;
    // JPEG in base64: nothing else is taken as a thumbnail.
    if !data.starts_with("/9j/") {
        return None;
    }
    let longer = media.width.max(media.height).max(1);
    let scale = |side: i32| (i64::from(side) * 320 / i64::from(longer.max(320))).max(1) as i32;
    Some(UploadThumbnail {
        data,
        width: scale(media.width),
        height: scale(media.height),
    })
}

/// A sticker's bytes as `target` takes them: its own kind of sticker, or a
/// picture.
pub async fn sticker(target: &dyn Network, bytes: Vec<u8>, emoji: &str) -> Result<Upload> {
    let own = target
        .sticker_spec()
        .filter(|_| target.sendable().contains(&MediaKind::Sticker));
    let spec = own.unwrap_or_else(|| target.sticker_picture());
    if target.sendable().is_empty() {
        return Err(Error::new(format!(
            "{} takes no stickers here.",
            title(target.network())
        )));
    }
    let ready = aside(move || converted(&bytes, &spec)).await?;
    let kind = match (own, ready.format) {
        (Some(_), _) => MediaKind::Sticker,
        (None, StickerFormat::Gif) => MediaKind::Animation,
        (None, _) => MediaKind::Photo,
    };
    Ok(Upload {
        kind,
        name: format!("sticker.{}", ready.format.extension()),
        data: files::encode(&ready.bytes),
        part: None,
        caption: if own.is_some() {
            emoji.to_owned()
        } else {
            String::new()
        },
        width: ready.width as i32,
        height: ready.height as i32,
        duration: ready.lasts.div_ceil(1000) as i32,
        self_destruct: None,
        waveform: String::new(),
        thumbnail: None,
        title: String::new(),
        performer: String::new(),
        reply_to: None,
        options: SendOptions::default(),
        spoiler: false,
    })
}

#[cfg(not(target_os = "emscripten"))]
fn converted(bytes: &[u8], spec: &StickerSpec) -> Result<crm_chat_stickers::Converted> {
    crm_chat_stickers::convert(bytes, spec).map_err(|error| Error::new(error.to_string()))
}

/// The browser build has no converter: what its one network takes goes as
/// it is.
#[cfg(target_os = "emscripten")]
fn converted(bytes: &[u8], spec: &StickerSpec) -> Result<crm_chat_stickers::Converted> {
    match crm_chat_stickers::format(bytes) {
        Some(format) if spec.takes.contains(&format) => Ok(crm_chat_stickers::Converted {
            bytes: bytes.to_vec(),
            format,
            width: spec.side,
            height: spec.side,
            lasts: 0,
        }),
        _ => Err(Error::new("This sticker cannot be sent from the browser.")),
    }
}
