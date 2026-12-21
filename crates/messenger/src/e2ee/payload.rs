//! Encrypted messages' payloads, as Messenger web nests them:
//!
//! ```text
//! MessageTransport { payload: SubProtocol(MessageApplication, v2), padding, dsm? }
//!   MessageApplication { metadata { frankingKey, quotedMessage? },
//!                        payload: subProtocol.consumerMessage = SubProtocol(ConsumerApplication, v1) }
//!     ConsumerApplication { messageText | imageMessage | reactionMessage | … }
//!       imageMessage.image = SubProtocol(ImageTransport { WAMediaTransport … }, v1)
//! ```
//!
//! The franking tag sent beside the ciphertexts is HMAC-SHA256 of the
//! MessageApplication bytes under its own franking key.

use crm_chat_core::{Contact, Degrees, LiveLocation, Location};
use hmac::{KeyInit, Mac};
use prost::Message as _;

use super::media::{EncryptedMedia, MediaType};
use super::proto::wa_common::{MessageKey, MessageText, SubProtocol};
use super::proto::wa_consumer_application as ca;
use super::proto::wa_media_transport as mt;
use super::proto::wa_msg_application as ma;
use super::proto::wa_msg_transport as tr;
use crate::types::{Media, MediaKind, MediaSource};
use crate::Error;

/// What an incoming encrypted message says.
#[derive(Debug, Clone, PartialEq)]
pub enum Content {
    Text(String),
    Media {
        media: Box<Media>,
        caption: String,
    },
    Location(Box<Location>),
    Contacts(Vec<Contact>),
    /// A reaction to `target`; `None` takes it back.
    Reaction {
        target: String,
        emoji: Option<String>,
    },
    /// The sender unsent `target`.
    Revoke {
        target: String,
    },
    Edit {
        target: String,
        text: String,
    },
    /// A payload this client does not show.
    Unsupported(String),
}

/// A decoded message application.
#[derive(Debug, Clone, PartialEq)]
pub struct Application {
    pub content: Content,
    /// The message this one answers, and its author (`<user>@msgr`).
    pub reply_to: Option<(String, Option<String>)>,
    pub forwarded: bool,
}

/// What the transport carried besides the application.
#[derive(Debug, Clone, PartialEq)]
pub struct Transport {
    /// The MessageApplication bytes.
    pub application: Option<Vec<u8>>,
    /// For a message this account sent from another device: the chat.
    pub dsm_destination: Option<String>,
    /// A group sender key distribution: (group id, message).
    pub sender_key: Option<(String, Vec<u8>)>,
}

/// Strips WhatsApp-style random padding (its last byte says how many bytes
/// to remove). Messenger's transports carry their padding inside instead.
pub fn unpad(mut plaintext: Vec<u8>) -> Result<Vec<u8>, Error> {
    let pad = *plaintext
        .last()
        .ok_or_else(|| Error::Protocol("empty plaintext".to_owned()))? as usize;
    if pad == 0 || pad > plaintext.len() {
        return Err(Error::Protocol("bad plaintext padding".to_owned()));
    }
    plaintext.truncate(plaintext.len() - pad);
    Ok(plaintext)
}

fn decode<M: prost::Message + Default>(bytes: &[u8], what: &str) -> Result<M, Error> {
    M::decode(bytes).map_err(|e| Error::Protocol(format!("{what}: {e}")))
}

/// Reads a decrypted MessageTransport.
pub fn parse_transport(bytes: &[u8]) -> Result<Transport, Error> {
    let transport: tr::MessageTransport = decode(bytes, "MessageTransport")?;
    let application = transport
        .payload
        .and_then(|p| p.application_payload)
        .and_then(|s| s.payload);
    let protocol = transport.protocol.unwrap_or_default();
    let dsm_destination = protocol
        .integral
        .and_then(|i| i.dsm)
        .and_then(|d| d.destination_jid);
    let sender_key = protocol
        .ancillary
        .and_then(|a| a.skdm)
        .and_then(|s| Some((s.group_id?, s.axolotl_sender_key_distribution_message?)));
    Ok(Transport {
        application,
        dsm_destination,
        sender_key,
    })
}

/// Reads a MessageApplication and the ConsumerApplication inside it.
pub fn parse_application(bytes: &[u8]) -> Result<Application, Error> {
    let application: ma::MessageApplication = decode(bytes, "MessageApplication")?;
    let metadata = application.metadata.unwrap_or_default();
    let reply_to = metadata
        .quoted_message
        .and_then(|q| Some((q.stanza_id?, q.participant)));
    let consumer = application
        .payload
        .and_then(|p| p.content)
        .and_then(|content| match content {
            ma::message_application_payload::Content::SubProtocol(sub) => sub.sub_protocol,
            _ => None,
        });
    let content = match consumer {
        Some(ma::message_application_sub_protocol_payload::SubProtocol::ConsumerMessage(sub)) => {
            consumer_content(&sub.payload.unwrap_or_default())?
        }
        Some(_) => Content::Unsupported("a non-consumer sub-protocol".to_owned()),
        None => Content::Unsupported("no payload".to_owned()),
    };
    Ok(Application {
        content,
        reply_to,
        forwarded: metadata.is_forwarded.unwrap_or(false),
    })
}

fn consumer_content(bytes: &[u8]) -> Result<Content, Error> {
    use ca::consumer_application_content::Content as C;
    let consumer: ca::ConsumerApplication = decode(bytes, "ConsumerApplication")?;
    let Some(payload) = consumer.payload.and_then(|p| p.payload) else {
        return Ok(Content::Unsupported("empty".to_owned()));
    };
    let content = match payload {
        ca::consumer_application_payload::Payload::Content(content) => content,
        ca::consumer_application_payload::Payload::ApplicationData(data) => {
            return Ok(match data.application_content {
                Some(ca::consumer_application_application_data::ApplicationContent::Revoke(r)) => {
                    match r.key.and_then(|k| k.id) {
                        Some(target) => Content::Revoke { target },
                        None => Content::Unsupported("revoke without a key".to_owned()),
                    }
                }
                _ => Content::Unsupported("application data".to_owned()),
            });
        }
        _ => return Ok(Content::Unsupported("signal".to_owned())),
    };
    let text = |t: Option<MessageText>| t.and_then(|t| t.text).unwrap_or_default();
    Ok(match content.content {
        Some(C::MessageText(t)) => Content::Text(t.text.unwrap_or_default()),
        Some(C::ExtendedTextMessage(t)) => {
            Content::Text(t.text.and_then(|t| t.text).unwrap_or_default())
        }
        Some(C::ImageMessage(m)) => {
            media_content(MediaKind::Photo, m.image, text(m.caption), None, |b| {
                let t: mt::ImageTransport = decode(b, "ImageTransport")?;
                let ancillary = t.ancillary.unwrap_or_default();
                Ok((
                    t.integral.and_then(|i| i.transport),
                    ancillary.width.unwrap_or(0) as i64,
                    ancillary.height.unwrap_or(0) as i64,
                    0,
                ))
            })?
        }
        Some(C::VideoMessage(m)) => {
            // A GIF is a video played as one (`gifPlayback`).
            let gif = m
                .video
                .as_ref()
                .and_then(|s| s.payload.as_deref())
                .and_then(|b| decode::<mt::VideoTransport>(b, "VideoTransport").ok())
                .and_then(|t| t.ancillary)
                .and_then(|a| a.gif_playback)
                .unwrap_or(false);
            let kind = if gif {
                MediaKind::Animation
            } else {
                MediaKind::Video
            };
            media_content(kind, m.video, text(m.caption), None, |b| {
                let t: mt::VideoTransport = decode(b, "VideoTransport")?;
                let ancillary = t.ancillary.unwrap_or_default();
                Ok((
                    t.integral.and_then(|i| i.transport),
                    ancillary.width.unwrap_or(0) as i64,
                    ancillary.height.unwrap_or(0) as i64,
                    ancillary.seconds.unwrap_or(0) as i64 * 1000,
                ))
            })?
        }
        Some(C::AudioMessage(m)) => media_content(
            if m.ptt.unwrap_or(false) {
                MediaKind::Voice
            } else {
                MediaKind::Audio
            },
            m.audio,
            String::new(),
            None,
            |b| {
                let t: mt::AudioTransport = decode(b, "AudioTransport")?;
                let ancillary = t.ancillary.unwrap_or_default();
                Ok((
                    t.integral.and_then(|i| i.transport),
                    0,
                    0,
                    ancillary.seconds.unwrap_or(0) as i64 * 1000,
                ))
            },
        )?,
        Some(C::DocumentMessage(m)) => media_content(
            MediaKind::Document,
            m.document,
            String::new(),
            m.file_name,
            |b| {
                let t: mt::DocumentTransport = decode(b, "DocumentTransport")?;
                Ok((t.integral.and_then(|i| i.transport), 0, 0, 0))
            },
        )?,
        Some(C::StickerMessage(m)) => {
            media_content(MediaKind::Sticker, m.sticker, String::new(), None, |b| {
                let t: mt::StickerTransport = decode(b, "StickerTransport")?;
                let ancillary = t.ancillary.unwrap_or_default();
                Ok((
                    t.integral.and_then(|i| i.transport),
                    ancillary.width.unwrap_or(0) as i64,
                    ancillary.height.unwrap_or(0) as i64,
                    0,
                ))
            })?
        }
        Some(C::ReactionMessage(r)) => match r.key.and_then(|k| k.id) {
            Some(target) => Content::Reaction {
                target,
                emoji: r.text.filter(|t| !t.is_empty()),
            },
            None => Content::Unsupported("reaction without a key".to_owned()),
        },
        Some(C::EditMessage(e)) => match e.key.and_then(|k| k.id) {
            Some(target) => Content::Edit {
                target,
                text: text(e.message),
            },
            None => Content::Unsupported("edit without a key".to_owned()),
        },
        Some(C::LocationMessage(m)) => place(m.location, m.address, None, String::new()),
        Some(C::LiveLocationMessage(m)) => {
            // Where it goes from here comes in messages of another kind,
            // which this client does not read.
            let live = LiveLocation::default();
            let mut content = place(m.location, None, Some(live), text(m.caption));
            if let Content::Location(location) = &mut content {
                location.accuracy = m
                    .accuracy_in_meters
                    .map_or(0, |metres| i32::try_from(metres).unwrap_or(i32::MAX));
            }
            content
        }
        Some(C::ContactMessage(m)) => Content::Contacts(vec![contact(m)?]),
        Some(C::ContactsArrayMessage(m)) => Content::Contacts(
            m.contacts
                .into_iter()
                .map(contact)
                .collect::<Result<_, _>>()?,
        ),
        Some(other) => Content::Unsupported(format!("{other:?}").chars().take(40).collect()),
        None => Content::Unsupported("no content".to_owned()),
    })
}

/// A shared place, when it says where it is.
fn place(
    point: Option<ca::ConsumerApplicationLocation>,
    address: Option<String>,
    live: Option<LiveLocation>,
    caption: String,
) -> Content {
    let point = point.unwrap_or_default();
    let (Some(latitude), Some(longitude)) = (point.degrees_latitude, point.degrees_longitude)
    else {
        return Content::Unsupported("a location without a point".to_owned());
    };
    Content::Location(Box::new(Location {
        latitude: Degrees(latitude),
        longitude: Degrees(longitude),
        title: point
            .name
            .filter(|name| !name.is_empty())
            .unwrap_or(caption),
        address: address.unwrap_or_default(),
        live,
        ..Location::default()
    }))
}

/// A shared contact: a name beside a vCard. A card kept as a file of its own
/// shows by its name alone.
fn contact(message: ca::ConsumerApplicationContactMessage) -> Result<Contact, Error> {
    let bytes = message.contact.and_then(|s| s.payload).unwrap_or_default();
    let transport: mt::ContactTransport = decode(&bytes, "ContactTransport")?;
    let name = transport
        .ancillary
        .and_then(|a| a.display_name)
        .unwrap_or_default();
    let card = match transport.integral.and_then(|i| i.contact) {
        Some(mt::contact_transport_integral::Contact::Vcard(card)) => card,
        _ => String::new(),
    };
    Ok(Contact::from_vcard(&name, &card))
}

/// Contacts as one line, for lists and replies.
pub fn line_of(contacts: &[Contact]) -> String {
    let lines: Vec<String> = contacts.iter().map(Contact::line).collect();
    lines.join(", ")
}

type TransportFields = (Option<mt::WaMediaTransport>, i64, i64, i64);

fn media_content(
    kind: MediaKind,
    sub: Option<SubProtocol>,
    caption: String,
    name: Option<String>,
    read: impl FnOnce(&[u8]) -> Result<TransportFields, Error>,
) -> Result<Content, Error> {
    let bytes = sub.and_then(|s| s.payload).unwrap_or_default();
    let (transport, width, height, duration_ms) = read(&bytes)?;
    let transport = transport.unwrap_or_default();
    let integral = transport.integral.unwrap_or_default();
    let ancillary = transport.ancillary.unwrap_or_default();
    let media_type = match kind {
        MediaKind::Photo => MediaType::Image,
        MediaKind::Video | MediaKind::Animation => MediaType::Video,
        MediaKind::Voice | MediaKind::Audio => MediaType::Audio,
        MediaKind::Sticker => MediaType::Sticker,
        MediaKind::Document => MediaType::Document,
    };
    Ok(Content::Media {
        media: Box::new(Media {
            kind,
            source: MediaSource::Encrypted(EncryptedMedia {
                direct_path: integral.direct_path.unwrap_or_default(),
                media_key: integral.media_key.unwrap_or_default(),
                file_sha256: integral.file_sha256.unwrap_or_default(),
                file_enc_sha256: integral.file_enc_sha256.unwrap_or_default(),
                media_type,
                object_id: ancillary.object_id.filter(|id| !id.is_empty()),
            }),
            mime: ancillary.mimetype.unwrap_or_default(),
            name: name.unwrap_or_default(),
            size: ancillary.file_length.unwrap_or(0) as i64,
            width,
            height,
            duration_ms,
            preview_url: None,
        }),
        caption,
    })
}

fn sub(payload: Vec<u8>, version: i32) -> SubProtocol {
    SubProtocol {
        payload: Some(payload),
        version: Some(version),
    }
}

/// What this client sends.
pub enum Outgoing<'a> {
    Text(&'a str),
    /// A reaction to `target` (by `target_from_me`, in the chat with
    /// `chat_jid`); `None` takes it back.
    Reaction {
        target: &'a str,
        target_from_me: bool,
        chat_jid: &'a str,
        emoji: Option<&'a str>,
    },
    Media(&'a UploadedMedia),
    /// New words for one of this account's messages (`target`, in the
    /// chat with `chat_jid`).
    Edit {
        target: &'a str,
        chat_jid: &'a str,
        text: &'a str,
    },
    /// Unsends one of this account's messages for everyone.
    Revoke {
        target: &'a str,
        chat_jid: &'a str,
    },
}

/// A file uploaded for an encrypted chat, ready to put in a message.
#[derive(Debug, Clone)]
pub struct UploadedMedia {
    pub kind: MediaKind,
    pub encrypted: EncryptedMedia,
    pub direct_path: String,
    pub object_id: Option<String>,
    pub size: u64,
    pub mime: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub seconds: u32,
    pub key_timestamp: i64,
    /// Sent with a photo or a video (Messenger's other files have none).
    pub caption: String,
}

fn wa_media_transport(media: &UploadedMedia) -> mt::WaMediaTransport {
    mt::WaMediaTransport {
        integral: Some(mt::WaMediaTransportIntegral {
            file_sha256: Some(media.encrypted.file_sha256.clone()),
            media_key: Some(media.encrypted.media_key.clone()),
            file_enc_sha256: Some(media.encrypted.file_enc_sha256.clone()),
            direct_path: Some(media.direct_path.clone()),
            media_key_timestamp: Some(media.key_timestamp),
        }),
        ancillary: Some(mt::WaMediaTransportAncillary {
            file_length: Some(media.size),
            mimetype: Some(media.mime.clone()),
            thumbnail: None,
            object_id: media.object_id.clone(),
        }),
    }
}

/// The ConsumerApplication bytes of an outgoing message.
pub fn consumer_bytes(outgoing: &Outgoing<'_>) -> Vec<u8> {
    use ca::consumer_application_content::Content as C;
    use ca::consumer_application_payload::Payload;
    // One of this account's own messages, as an edit or a revoke names it.
    let own = |target: &str, chat_jid: &str| MessageKey {
        remote_jid: Some(chat_jid.to_owned()),
        from_me: Some(true),
        id: Some(target.to_owned()),
        participant: None,
    };
    let content = match outgoing {
        // An unsend is application data, not content.
        Outgoing::Revoke { target, chat_jid } => {
            let revoke = ca::ConsumerApplicationRevokeMessage {
                key: Some(own(target, chat_jid)),
            };
            let data = ca::ConsumerApplicationApplicationData {
                application_content: Some(
                    ca::consumer_application_application_data::ApplicationContent::Revoke(revoke),
                ),
            };
            return ca::ConsumerApplication {
                payload: Some(ca::ConsumerApplicationPayload {
                    payload: Some(Payload::ApplicationData(data)),
                }),
                metadata: None,
            }
            .encode_to_vec();
        }
        Outgoing::Edit {
            target,
            chat_jid,
            text,
        } => C::EditMessage(ca::ConsumerApplicationEditMessage {
            key: Some(own(target, chat_jid)),
            message: Some(MessageText {
                text: Some((*text).to_owned()),
                ..MessageText::default()
            }),
            timestamp_ms: Some(crate::meta::cookies::unix_now() * 1000),
        }),
        Outgoing::Text(text) => C::MessageText(MessageText {
            text: Some((*text).to_owned()),
            ..MessageText::default()
        }),
        Outgoing::Reaction {
            target,
            target_from_me,
            chat_jid,
            emoji,
        } => C::ReactionMessage(ca::ConsumerApplicationReactionMessage {
            key: Some(MessageKey {
                remote_jid: Some((*chat_jid).to_owned()),
                from_me: Some(*target_from_me),
                id: Some((*target).to_owned()),
                participant: None,
            }),
            text: Some(emoji.unwrap_or_default().to_owned()),
            sender_timestamp_ms: Some(crate::meta::cookies::unix_now() * 1000),
            ..Default::default()
        }),
        Outgoing::Media(media) => {
            let transport = Some(wa_media_transport(media));
            match media.kind {
                MediaKind::Photo => C::ImageMessage(ca::ConsumerApplicationImageMessage {
                    image: Some(sub(
                        mt::ImageTransport {
                            integral: Some(mt::ImageTransportIntegral { transport }),
                            ancillary: Some(mt::ImageTransportAncillary {
                                height: Some(media.height),
                                width: Some(media.width),
                                ..Default::default()
                            }),
                        }
                        .encode_to_vec(),
                        1,
                    )),
                    caption: Some(MessageText {
                        text: Some(media.caption.clone()).filter(|c| !c.is_empty()),
                        ..Default::default()
                    }),
                }),
                MediaKind::Video | MediaKind::Animation => {
                    C::VideoMessage(ca::ConsumerApplicationVideoMessage {
                        video: Some(sub(
                            mt::VideoTransport {
                                integral: Some(mt::VideoTransportIntegral { transport }),
                                ancillary: Some(mt::VideoTransportAncillary {
                                    seconds: Some(media.seconds),
                                    gif_playback: Some(media.kind == MediaKind::Animation),
                                    height: Some(media.height),
                                    width: Some(media.width),
                                    ..Default::default()
                                }),
                            }
                            .encode_to_vec(),
                            1,
                        )),
                        caption: Some(MessageText {
                            text: Some(media.caption.clone()).filter(|c| !c.is_empty()),
                            ..Default::default()
                        }),
                    })
                }
                MediaKind::Voice | MediaKind::Audio => {
                    C::AudioMessage(ca::ConsumerApplicationAudioMessage {
                        audio: Some(sub(
                            mt::AudioTransport {
                                integral: Some(mt::AudioTransportIntegral {
                                    transport,
                                    audio_format: None,
                                }),
                                ancillary: Some(mt::AudioTransportAncillary {
                                    seconds: Some(media.seconds),
                                    ..Default::default()
                                }),
                            }
                            .encode_to_vec(),
                            1,
                        )),
                        ptt: Some(media.kind == MediaKind::Voice),
                    })
                }
                MediaKind::Document | MediaKind::Sticker => {
                    C::DocumentMessage(ca::ConsumerApplicationDocumentMessage {
                        document: Some(sub(
                            mt::DocumentTransport {
                                integral: Some(mt::DocumentTransportIntegral { transport }),
                                ancillary: Some(mt::DocumentTransportAncillary::default()),
                            }
                            .encode_to_vec(),
                            1,
                        )),
                        file_name: Some(media.name.clone()),
                    })
                }
            }
        }
    };
    ca::ConsumerApplication {
        payload: Some(ca::ConsumerApplicationPayload {
            payload: Some(ca::consumer_application_payload::Payload::Content(
                ca::ConsumerApplicationContent {
                    content: Some(content),
                },
            )),
        }),
        metadata: None,
    }
    .encode_to_vec()
}

/// The MessageApplication bytes and their franking tag.
pub fn application_bytes(consumer: Vec<u8>, reply_to: Option<(&str, &str)>) -> (Vec<u8>, [u8; 32]) {
    let franking_key: [u8; 32] = rand::random();
    let application = ma::MessageApplication {
        payload: Some(ma::MessageApplicationPayload {
            content: Some(ma::message_application_payload::Content::SubProtocol(
                ma::MessageApplicationSubProtocolPayload {
                    sub_protocol: Some(
                        ma::message_application_sub_protocol_payload::SubProtocol::ConsumerMessage(
                            sub(consumer, 1),
                        ),
                    ),
                    future_proof: None,
                },
            )),
        }),
        metadata: Some(ma::MessageApplicationMetadata {
            forwarding_score: Some(0),
            is_forwarded: Some(false),
            franking_key: Some(franking_key.to_vec()),
            franking_version: Some(0),
            quoted_message: reply_to.map(|(id, participant)| {
                ma::MessageApplicationMetadataQuotedMessage {
                    stanza_id: Some(id.to_owned()),
                    participant: Some(participant.to_owned()),
                    ..Default::default()
                }
            }),
            ..Default::default()
        }),
    };
    let bytes = application.encode_to_vec();
    let mut mac = hmac::Hmac::<sha2::Sha256>::new_from_slice(&franking_key)
        .expect("HMAC takes any key length");
    mac.update(&bytes);
    let tag: [u8; 32] = mac.finalize().into_bytes().into();
    (bytes, tag)
}

/// The padded MessageTransport plaintext for one device. `dsm` names the
/// chat when the device is one of this account's own.
pub fn transport_bytes(application: &[u8], dsm: Option<&str>) -> Vec<u8> {
    let pad = (rand::random::<u8>() % 16) + 1;
    let transport = tr::MessageTransport {
        payload: Some(tr::MessageTransportPayload {
            application_payload: Some(sub(application.to_vec(), 2)),
            future_proof: None,
        }),
        protocol: Some(tr::MessageTransportProtocol {
            integral: Some(tr::MessageTransportProtocolIntegral {
                padding: Some(vec![pad; pad as usize]),
                dsm: dsm.map(
                    |jid| tr::MessageTransportProtocolIntegralDeviceSentMessage {
                        destination_jid: Some(jid.to_owned()),
                        phash: None,
                    },
                ),
            }),
            ancillary: Some(tr::MessageTransportProtocolAncillary::default()),
        }),
    };
    transport.encode_to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(text: &str) -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
            .collect()
    }

    /// A MessageApplication and franking tag the web client sent.
    #[test]
    fn franks_like_the_web_client() {
        let application = hex("0a1d221b12190a150a130a110a0f0a0d7765622063617074757265203210011228280030004220f5916d48e786a06c7fd0a6482e266212beab190e8efb3cca6a948aa8889486d04800");
        let parsed = parse_application(&application).unwrap();
        assert_eq!(parsed.content, Content::Text("web capture 2".into()));
        let key = hex("f5916d48e786a06c7fd0a6482e266212beab190e8efb3cca6a948aa8889486d0");
        let mut mac = hmac::Hmac::<sha2::Sha256>::new_from_slice(&key).unwrap();
        mac.update(&application);
        let tag: [u8; 32] = mac.finalize().into_bytes().into();
        assert_eq!(
            tag.to_vec(),
            hex("b83248d4effff869119bceddf5da5ec58c3f3c197d786ff15140543a81114144")
        );
    }

    #[test]
    fn a_gif_and_a_caption_round_trip() {
        let media = UploadedMedia {
            kind: MediaKind::Animation,
            encrypted: crate::e2ee::media::EncryptedMedia {
                direct_path: "/v/x".into(),
                media_key: vec![1; 32],
                file_sha256: vec![2; 32],
                file_enc_sha256: vec![3; 32],
                media_type: MediaType::Video,
                object_id: None,
            },
            direct_path: "/v/x".into(),
            object_id: None,
            size: 10,
            mime: "video/mp4".into(),
            name: "gif.mp4".into(),
            width: 2,
            height: 2,
            seconds: 1,
            key_timestamp: 0,
            caption: "a caption".into(),
        };
        let (application, _) = application_bytes(consumer_bytes(&Outgoing::Media(&media)), None);
        let app = parse_application(&application).unwrap();
        let Content::Media { media, caption } = app.content else {
            panic!("not media: {:?}", app.content);
        };
        assert_eq!(
            (media.kind, caption.as_str()),
            (MediaKind::Animation, "a caption")
        );
    }

    #[test]
    fn round_trips_a_reply() {
        let consumer = consumer_bytes(&Outgoing::Text("hi"));
        let (application, _) = application_bytes(consumer, Some(("123", "9@msgr")));
        let transport = transport_bytes(&application, Some("9@msgr"));
        let parsed = parse_transport(&transport).unwrap();
        assert_eq!(parsed.dsm_destination.as_deref(), Some("9@msgr"));
        let app = parse_application(&parsed.application.unwrap()).unwrap();
        assert_eq!(app.content, Content::Text("hi".into()));
        assert_eq!(app.reply_to, Some(("123".into(), Some("9@msgr".into()))));
    }

    #[test]
    fn an_edit_and_an_unsend_name_this_accounts_message() {
        let edit = consumer_bytes(&Outgoing::Edit {
            target: "7538663366584199488",
            chat_jid: "100000000000001@msgr",
            text: "better words",
        });
        assert_eq!(
            consumer_content(&edit).unwrap(),
            Content::Edit {
                target: "7538663366584199488".into(),
                text: "better words".into()
            }
        );
        let revoke = consumer_bytes(&Outgoing::Revoke {
            target: "7538663366584199488",
            chat_jid: "100000000000001@msgr",
        });
        assert_eq!(
            consumer_content(&revoke).unwrap(),
            Content::Revoke {
                target: "7538663366584199488".into()
            }
        );
        // The key says the message is this account's, in that chat.
        let consumer: ca::ConsumerApplication = decode(&revoke, "ConsumerApplication").unwrap();
        let Some(ca::consumer_application_payload::Payload::ApplicationData(data)) =
            consumer.payload.and_then(|p| p.payload)
        else {
            panic!("not application data");
        };
        let Some(ca::consumer_application_application_data::ApplicationContent::Revoke(r)) =
            data.application_content
        else {
            panic!("not a revoke");
        };
        let key = r.key.unwrap();
        assert_eq!(key.from_me, Some(true));
        assert_eq!(key.remote_jid.as_deref(), Some("100000000000001@msgr"));
    }

    #[test]
    fn reads_a_reaction_the_web_client_sent() {
        // ConsumerApplication of a ❤ on message 7538663366584199488.
        let consumer = hex("0a400a3e82013b0a2d0a14313030303030303030303030303031406d73677210001a13373533383636333336363538343139393438381203e29da4209ecfc3d7a734");
        assert_eq!(
            consumer_content(&consumer).unwrap(),
            Content::Reaction {
                target: "7538663366584199488".into(),
                emoji: Some("❤".into())
            }
        );
    }

    fn content_of(content: ca::consumer_application_content::Content) -> Content {
        let bytes = ca::ConsumerApplication {
            payload: Some(ca::ConsumerApplicationPayload {
                payload: Some(ca::consumer_application_payload::Payload::Content(
                    ca::ConsumerApplicationContent {
                        content: Some(content),
                    },
                )),
            }),
            metadata: None,
        }
        .encode_to_vec();
        consumer_content(&bytes).unwrap()
    }

    #[test]
    fn reads_a_place_and_a_live_location() {
        use ca::consumer_application_content::Content as C;
        let point = ca::ConsumerApplicationLocation {
            degrees_latitude: Some(48.5),
            degrees_longitude: Some(-3.25),
            name: Some("Harbour".into()),
        };
        let place = content_of(C::LocationMessage(ca::ConsumerApplicationLocationMessage {
            location: Some(point.clone()),
            address: Some("1 Quay".into()),
        }));
        let Content::Location(place) = place else {
            panic!("not a location: {place:?}");
        };
        assert_eq!(
            (place.latitude, place.longitude),
            (Degrees(48.5), Degrees(-3.25))
        );
        assert_eq!((&*place.title, &*place.address), ("Harbour", "1 Quay"));
        assert_eq!(place.live, None);

        let live = content_of(C::LiveLocationMessage(
            ca::ConsumerApplicationLiveLocationMessage {
                location: Some(point),
                accuracy_in_meters: Some(12),
                ..Default::default()
            },
        ));
        let Content::Location(live) = live else {
            panic!("not a location: {live:?}");
        };
        assert_eq!((live.accuracy, live.live.is_some()), (12, true));

        let nowhere = content_of(C::LocationMessage(Default::default()));
        assert!(matches!(nowhere, Content::Unsupported(_)));
    }

    #[test]
    fn reads_shared_contacts() {
        use ca::consumer_application_content::Content as C;
        let card = |name: &str, number: &str| ca::ConsumerApplicationContactMessage {
            contact: Some(sub(
                mt::ContactTransport {
                    integral: Some(mt::ContactTransportIntegral {
                        contact: Some(mt::contact_transport_integral::Contact::Vcard(format!(
                            "BEGIN:VCARD\nVERSION:3.0\nFN:{name}\nTEL:{number}\nEND:VCARD"
                        ))),
                    }),
                    ancillary: Some(mt::ContactTransportAncillary {
                        display_name: Some(name.to_owned()),
                    }),
                }
                .encode_to_vec(),
                1,
            )),
        };
        let both = content_of(C::ContactsArrayMessage(
            ca::ConsumerApplicationContactsArrayMessage {
                display_name: None,
                contacts: vec![card("Ada", "+1 555 0101"), card("Bo", "+1 555 0102")],
            },
        ));
        let Content::Contacts(contacts) = both else {
            panic!("not contacts: {both:?}");
        };
        assert_eq!(contacts.len(), 2);
        assert_eq!(contacts[1].name, "Bo");
        assert_eq!(contacts[1].phones, ["+1 555 0102"]);
    }

    #[test]
    fn unpads() {
        assert_eq!(unpad(vec![1, 2, 3, 2, 2]).unwrap(), vec![1, 2, 3]);
        assert!(unpad(vec![1, 9]).is_err());
    }
}
