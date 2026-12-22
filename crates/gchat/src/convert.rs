//! Google Chat's chats and messages as the account kit keeps them.

use crm_chat_account_kit::files::{extension_of, kind_of, mime_of};
use crm_chat_account_kit::model::{Chat, Media, Message, Reaction, Reply};
use crm_chat_account_kit::Hub;
use crm_chat_core::{Entity, EntityKind, MediaKind};
use crm_chat_network::Result;
use serde_json::{json, Value};

use crate::wire::{self, GroupId};

/// `WorldItem::shape` of a space whose messages are in threads.
const THREADED: i64 = 5;
/// `Notify`: "never" for a space, "muted" for any chat.
const MUTED: i64 = 1;
const ROOM_NEVER: i64 = 3;
/// `Annotation::show` of a card that is only the link's preview.
const NOT_SHOWN: i64 = 3;

/// The person a direct chat is with.
pub fn others<'a>(item: &'a wire::WorldItem, me: &str) -> Vec<&'a str> {
    let dm = item.dm.iter().flat_map(|dm| &dm.members);
    let named = item.names.iter().flat_map(|names| &names.users);
    let mut found: Vec<&str> = Vec::new();
    for user in dm.chain(named) {
        if !user.id.is_empty() && user.id != me && !found.contains(&user.id.as_str()) {
            found.push(&user.id);
        }
    }
    found
}

/// Whether a chat of the list belongs in ours.
pub fn listed(item: &wire::WorldItem) -> bool {
    let reading = item.reading.clone().unwrap_or_default();
    !reading.blocked && reading.membership == wire::JOINED
}

/// Puts an entry of Google's chat list in its chat.
pub fn chat(row: &mut Chat, item: &wire::WorldItem, others: &[&str], names: &[String]) {
    let direct = item.group.as_ref().is_some_and(|group| group.dm.is_some());
    let group_name = item.names.as_ref().map(|names| names.name.as_str());
    let title = [item.name.as_str(), group_name.unwrap_or_default()]
        .into_iter()
        .find(|name| !name.is_empty())
        .map_or_else(|| names.join(", "), str::to_owned);
    if !title.is_empty() {
        row.title = title;
    } else if row.title.is_empty() {
        row.title = if direct { "Direct message" } else { "Space" }.to_owned();
    }
    row.group = !direct || others.len() > 1;
    row.left = false;
    row.date = row.date.max(item.sorted / 1000);
    let reading = item.reading.clone().unwrap_or_default();
    row.pinned = reading.starred;
    row.muted = reading
        .notify
        .is_some_and(|notify| notify.state == MUTED || !direct && notify.room == ROOM_NEVER);
    row.read_in = row.read_in.max(reading.read / 1000);
    row.unread = i32::try_from(reading.unread).unwrap_or_default();
    // Hidden until something new comes.
    row.archived = reading.hidden > 0 && reading.hidden >= item.sorted;
    if !row.extra.is_object() {
        row.extra = json!({});
    }
    row.extra["threaded"] = json!(item.shape == THREADED);
    row.extra["with"] = json!(others);
}

pub fn threaded(chat: &Chat) -> bool {
    chat.extra["threaded"] == true
}

/// The id of a message's file number `part`: a message with several files is
/// several messages here, each under the first one's id.
pub fn part_id(id: &str, part: usize) -> String {
    if part == 0 {
        id.to_owned()
    } else {
        format!("{id}/{}", part + 1)
    }
}

/// Google's id of a message.
pub fn whole(id: &str) -> &str {
    id.split_once('/').map_or(id, |(id, _)| id)
}

/// The topic a kept message is in.
pub fn topic_of(message: &Message) -> &str {
    let topic = message.extra["topic"].as_str();
    topic.unwrap_or_else(|| whole(&message.id))
}

/// When a kept message was sent, in Google's microseconds.
pub fn micros_of(message: &Message) -> i64 {
    let micros = message.extra["at"].as_i64();
    micros.unwrap_or(message.at * 1000 + 999)
}

pub fn extra(topic: &str, micros: i64) -> Value {
    json!({ "topic": topic, "at": micros })
}

/// The annotation that puts a kept file in a message again.
pub fn attached(source: &Value) -> Option<wire::Annotation> {
    let text = |key: &str| source[key].as_str().map(str::to_owned);
    let bytes = |key: &str| serde_json::from_value::<Vec<u8>>(source[key].clone()).ok();
    let upload = wire::Upload {
        token: text("token").filter(|token| !token.is_empty())?,
        backend: None,
        name: text("name").unwrap_or_default(),
        mime: text("mime").unwrap_or_default(),
        size: bytes("size"),
        video: bytes("video"),
        scan: None,
    };
    Some(annotation(upload))
}

pub fn annotation(upload: wire::Upload) -> wire::Annotation {
    wire::Annotation {
        kind: wire::UPLOAD,
        upload: Some(upload),
        show: 1,
        ..Default::default()
    }
}

/// Width and height, where Google gives them.
fn size_of(upload: &wire::Upload) -> (i32, i32) {
    let read = |bytes: &Vec<u8>| <wire::Size as prost::Message>::decode(&bytes[..]).ok();
    let size = upload.size.as_ref().and_then(read).unwrap_or_default();
    let side = |value: i64| i32::try_from(value).unwrap_or_default();
    (side(size.width), side(size.height))
}

fn media(hub: &Hub, id: &str, upload: &wire::Upload) -> Result<Media> {
    let kind = match kind_of(&upload.mime) {
        MediaKind::Photo if upload.mime == "image/gif" => MediaKind::Animation,
        kind => kind,
    };
    let mime = if upload.mime.is_empty() {
        mime_of(&upload.name, kind).to_owned()
    } else {
        upload.mime.clone()
    };
    let name = if upload.name.is_empty() {
        format!("file.{}", extension_of(&mime))
    } else {
        upload.name.clone()
    };
    let source = json!({
        "token": upload.token,
        "name": name,
        "mime": mime,
        "size": upload.size,
        "video": upload.video,
    });
    let (width, height) = size_of(upload);
    Ok(Media {
        kind,
        file: hub.file(id, &name, &source)?,
        thumb: None,
        mini: None,
        width,
        height,
        duration: 0,
        name,
        mime,
        size: 0,
        waveform: Vec::new(),
    })
}

/// The run of `text` from `start`, both in UTF-16 units.
fn run(text: &str, start: i64, length: i64) -> String {
    let (start, length) = (
        usize::try_from(start).unwrap_or(0),
        usize::try_from(length).unwrap_or(0),
    );
    let units: Vec<u16> = text.encode_utf16().skip(start).take(length).collect();
    String::from_utf16_lossy(&units)
}

/// The marks on a message's text.
pub fn entities(message: &wire::Message) -> Vec<Entity> {
    let mut found: Vec<Entity> = message
        .annotations
        .iter()
        .filter_map(|mark| {
            let (start, length) = (mark.start.unwrap_or(0), mark.length?);
            let kind = if let Some(format) = &mark.format {
                match format.kind {
                    1 => EntityKind::Bold,
                    2 => EntityKind::Italic,
                    3 => EntityKind::Strike,
                    4 | 5 => EntityKind::Code,
                    7 => EntityKind::Pre,
                    8 => EntityKind::Underline,
                    _ => return None,
                }
            } else if let Some(mention) = &mark.mention {
                let who = mention.who.as_ref().map(|who| who.id.clone());
                EntityKind::MentionName {
                    user_id: who.unwrap_or_default(),
                }
            } else {
                let link = mark.link.as_ref()?.link.as_ref()?;
                if link.url.is_empty() || run(&message.text, start, length) == link.url {
                    EntityKind::Url
                } else {
                    EntityKind::TextUrl {
                        url: link.url.clone(),
                    }
                }
            };
            Some(Entity {
                offset: i32::try_from(start).ok()?,
                length: i32::try_from(length).ok().filter(|length| *length > 0)?,
                kind,
            })
        })
        .collect();
    found.sort_by_key(|entity| (entity.offset, -entity.length));
    found
}

/// The text, with what this app has no other place for.
pub fn text_of(message: &wire::Message) -> String {
    let mut text = message.text.clone();
    for mark in &message.annotations {
        let Some(drive) = mark.drive.as_ref().filter(|drive| !drive.id.is_empty()) else {
            continue;
        };
        if mark.show != NOT_SHOWN && !text.contains(&drive.id) {
            if !text.is_empty() {
                text.push('\n');
            }
            let link = format!("https://drive.google.com/open?id={}", drive.id);
            text.push_str(format!("{} {link}", drive.title).trim());
        }
    }
    let files = message.annotations.iter().any(|mark| mark.upload.is_some());
    if text.is_empty() && !files {
        text = "A message only Google Chat itself can show".to_owned();
    }
    text
}

/// Google counts reactions and says only whether one is this account's; the
/// others get stand-ins, which a person's change then takes the place of.
fn reactions(message: &wire::Message, me: &str) -> Vec<Reaction> {
    let mut found = Vec::new();
    for given in &message.reactions {
        let emoji = given.emoji.clone().unwrap_or_default().unicode;
        if emoji.is_empty() {
            continue;
        }
        if given.mine {
            found.push(Reaction {
                who: me.to_owned(),
                emoji: emoji.clone(),
                mine: true,
            });
        }
        for number in i64::from(given.mine)..given.count.min(1000) {
            found.push(Reaction {
                who: format!("?{number}"),
                emoji: emoji.clone(),
                mine: false,
            });
        }
    }
    found
}

/// One person's reaction given or taken back. Unlike elsewhere, a person may
/// give several.
pub fn react(list: &mut Vec<Reaction>, who: &str, me: &str, emoji: &str, add: bool) {
    let theirs = |row: &Reaction| row.who == who && row.emoji == emoji;
    let place = list.iter().position(theirs);
    match (add, place) {
        (true, None) => list.push(Reaction {
            who: who.to_owned(),
            emoji: emoji.to_owned(),
            mine: who == me,
        }),
        (false, Some(at)) => drop(list.remove(at)),
        (false, None) => {
            let unnamed = |row: &Reaction| row.emoji == emoji && row.who.starts_with('?');
            if let Some(at) = list.iter().position(unnamed) {
                list.remove(at);
            }
        }
        (true, Some(_)) => {}
    }
}

/// Which chat, topic and id a message has.
pub fn place(id: &wire::MessageId) -> Option<(String, String, String)> {
    let topic = id.topic()?;
    let chat = topic.group.as_ref().and_then(GroupId::name)?;
    let whole = !id.id.is_empty() && !topic.id.is_empty();
    whole.then(|| (chat, topic.id.clone(), id.id.clone()))
}

/// A message as the kit keeps it: one row, and one more for each file after
/// the first. None for a deleted one or a line such as "Ann joined".
pub fn message(hub: &Hub, message: &wire::Message) -> Result<Vec<Message>> {
    let Some((chat, topic, id)) = message.id.as_ref().and_then(place) else {
        return Ok(Vec::new());
    };
    if message.deleted > 0 || message.kind == wire::NOTICE {
        return Ok(Vec::new());
    }
    let creator = message.creator.clone().unwrap_or_default();
    let sender = creator.id.unwrap_or_default().id;
    let quoted = message.quoted.as_ref().and_then(|quoted| {
        Some(Reply {
            id: quoted.id.as_ref()?.id.clone(),
            sender: quoted.sender.clone().unwrap_or_default().id,
            text: quoted.text.clone(),
        })
    });
    // An answer in a thread names the message the thread began with.
    let in_thread = (topic != id).then(|| Reply {
        id: topic.clone(),
        ..Reply::default()
    });
    let mut rows = vec![Message {
        id: id.clone(),
        chat,
        at: message.at / 1000,
        outgoing: sender == hub.me(),
        sender,
        text: text_of(message),
        entities: entities(message),
        reply: quoted.or(in_thread),
        edited: message.edited > 0,
        reactions: reactions(message, hub.me()),
        extra: extra(&topic, message.at),
        ..Message::default()
    }];
    let files = message
        .annotations
        .iter()
        .filter_map(|mark| mark.upload.as_ref());
    for (index, upload) in files.enumerate() {
        let row_id = part_id(&id, index);
        let media = media(hub, &row_id, upload)?;
        if index > 0 {
            let first = &rows[0];
            rows.push(Message {
                id: row_id,
                chat: first.chat.clone(),
                // Below the first one.
                at: first.at + i64::try_from(index).unwrap_or_default(),
                outgoing: first.outgoing,
                sender: first.sender.clone(),
                extra: first.extra.clone(),
                ..Message::default()
            });
        }
        rows[index].media = Some(media);
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(start: i64, length: i64) -> wire::Annotation {
        wire::Annotation {
            start: Some(start),
            length: Some(length),
            ..Default::default()
        }
    }

    #[test]
    fn marks_become_entities() {
        let link = |url: &str| {
            Some(wire::LinkCard {
                link: Some(wire::Link { url: url.into() }),
                ..Default::default()
            })
        };
        let message = wire::Message {
            text: "🦊 bold https://a.example here".into(),
            annotations: vec![
                wire::Annotation {
                    link: link("https://b.example"),
                    ..mark(26, 4)
                },
                wire::Annotation {
                    link: link("https://a.example"),
                    ..mark(8, 17)
                },
                wire::Annotation {
                    format: Some(wire::Format { kind: 1 }),
                    ..mark(3, 4)
                },
                // A colour, which this app does not show.
                wire::Annotation {
                    format: Some(wire::Format { kind: 9 }),
                    ..mark(3, 4)
                },
            ],
            ..Default::default()
        };
        let found: Vec<_> = entities(&message)
            .into_iter()
            .map(|entity| (entity.offset, entity.length, entity.kind))
            .collect();
        assert_eq!(
            found,
            [
                (3, 4, EntityKind::Bold),
                (8, 17, EntityKind::Url),
                (
                    26,
                    4,
                    EntityKind::TextUrl {
                        url: "https://b.example".into()
                    }
                ),
            ]
        );
    }

    #[test]
    fn a_drive_file_is_its_link() {
        let mut message = wire::Message {
            text: "look".into(),
            annotations: vec![wire::Annotation {
                drive: Some(wire::Drive {
                    id: "D1".into(),
                    title: "Plan".into(),
                }),
                ..Default::default()
            }],
            ..Default::default()
        };
        assert_eq!(
            text_of(&message),
            "look\nPlan https://drive.google.com/open?id=D1"
        );
        message.text = "https://docs.google.com/document/d/D1/edit".into();
        assert_eq!(text_of(&message), message.text);
        assert!(text_of(&wire::Message::default()).contains("Google Chat itself"));
    }

    #[test]
    fn counted_reactions_give_way_to_named_ones() {
        let message = wire::Message {
            reactions: vec![wire::Reaction {
                emoji: Some(wire::Emoji {
                    unicode: "👍".into(),
                }),
                count: 3,
                mine: true,
            }],
            ..Default::default()
        };
        let mut list = reactions(&message, "me");
        assert_eq!(list.len(), 3);
        assert_eq!(list.iter().filter(|row| row.mine).count(), 1);
        react(&mut list, "7", "me", "👍", false);
        assert_eq!(list.len(), 2);
        react(&mut list, "me", "me", "🎉", true);
        react(&mut list, "me", "me", "🎉", true);
        assert_eq!(list.len(), 3);
        react(&mut list, "me", "me", "👍", false);
        assert!(list.iter().all(|row| !row.mine || row.emoji == "🎉"));
    }
}
