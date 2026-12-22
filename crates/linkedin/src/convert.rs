//! LinkedIn's conversations and messages as the account kit keeps them.

use crm_chat_account_kit::crowd::counted;
use crm_chat_account_kit::files::{extension_of, kind_of, mime_of};
use crm_chat_account_kit::model::{Chat, Media, Message, Reaction, Reply};
use crm_chat_account_kit::Hub;
use crm_chat_core::{Entity, EntityKind, MediaKind};
use crm_chat_network::Result;
use serde_json::{json, Value};

use crate::urn;

pub fn text_of<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_default()
}

pub fn list_of<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value[key].as_array().map_or(&[], Vec::as_slice)
}

pub fn time_of(value: &Value, key: &str) -> i64 {
    value[key].as_i64().unwrap_or(0)
}

fn number(value: &Value) -> i32 {
    value
        .as_f64()
        .map_or(0, |value| value.clamp(0.0, f64::from(i32::MAX)) as i32)
}

// People.

/// Who a participant is, by their id here.
pub fn person(participant: &Value) -> String {
    urn::person(text_of(participant, "entityUrn"))
}

/// The name a participant goes by; "" when LinkedIn left it out.
pub fn name_of(participant: &Value) -> String {
    let kinds = &participant["participantType"];
    let member = &kinds["member"];
    let name = format!(
        "{} {}",
        text_of(&member["firstName"], "text"),
        text_of(&member["lastName"], "text")
    );
    let name = name.trim();
    if !name.is_empty() {
        return name.to_owned();
    }
    ["organization", "custom", "agent"]
        .iter()
        .map(|kind| text_of(&kinds[kind]["name"], "text"))
        .find(|name| !name.is_empty())
        .unwrap_or_default()
        .to_owned()
}

/// The address of the largest size of a picture.
fn largest(image: &Value) -> Option<(String, &Value)> {
    let sizes = list_of(image, "artifacts").iter();
    let best = sizes.max_by_key(|size| size["height"].as_i64().unwrap_or(0))?;
    let segment = text_of(best, "fileIdentifyingUrlPathSegment");
    let url = format!("{}{segment}", text_of(image, "rootUrl"));
    (!url.is_empty()).then_some((url, best))
}

/// The address of a participant's picture.
pub fn picture(participant: &Value) -> Option<String> {
    let kinds = &participant["participantType"];
    [
        &kinds["member"]["profilePicture"],
        &kinds["organization"]["logo"],
        &kinds["custom"]["image"],
        &kinds["agent"]["profilePicture"],
    ]
    .into_iter()
    .find_map(|image| Some(largest(image)?.0))
}

// Chats.

/// Puts a conversation of LinkedIn's in its chat. `others` are the names of
/// the other people in it.
pub fn chat(row: &mut Chat, conversation: &Value, others: &[(String, String)]) {
    let title = text_of(conversation, "title");
    row.group = conversation["groupChat"] == true || others.len() > 1;
    let names: Vec<&str> = others
        .iter()
        .map(|(_, name)| name.as_str())
        .filter(|name| !name.is_empty())
        .collect();
    if !title.is_empty() {
        title.clone_into(&mut row.title);
    } else if !names.is_empty() {
        row.title = names.join(", ");
    } else if row.title.is_empty() {
        row.title = "LinkedIn conversation".to_owned();
    }
    row.left = false;
    if let Some(status) = conversation["notificationStatus"].as_str() {
        row.muted = status == "MUTE";
    }
    row.date = row.date.max(time_of(conversation, "lastActivityAt"));
    row.read_in = row.read_in.max(time_of(conversation, "lastReadAt"));
    if conversation["read"] == true {
        row.read_in = row.read_in.max(row.date);
        row.unread = 0;
    }
    let state = text_of(conversation, "state");
    let closed = list_of(conversation, "disabledFeatures")
        .iter()
        .any(|one| one["disabledFeature"] == "REPLY");
    row.request = state == "PENDING";
    row.extra = json!({ "state": state, "closed": closed });
}

// Messages.

fn units(text: &str) -> i32 {
    i32::try_from(text.encode_utf16().count()).unwrap_or(i32::MAX)
}

/// A text's marks. LinkedIn counts in UTF-16 units, as its web client does.
fn marks(text: &Value) -> Vec<Entity> {
    let length = units(text_of(text, "text"));
    let mark = |attribute: &Value| {
        let kinds = [
            &attribute["attributeKind"],
            &attribute["attributeKindUnion"],
        ];
        let has = |kind: &str| kinds.iter().find(|all| all[kind].is_object());
        let kind = if has("bold").is_some() {
            EntityKind::Bold
        } else if has("italic").is_some() {
            EntityKind::Italic
        } else if has("underline").is_some() {
            EntityKind::Underline
        } else if let Some(link) = has("hyperlink") {
            EntityKind::TextUrl {
                url: text_of(&link["hyperlink"], "url").to_owned(),
            }
        } else if let Some(who) = has("entity") {
            EntityKind::MentionName {
                user_id: text_of(&who["entity"], "urn").to_owned(),
            }
        } else {
            return None;
        };
        let (offset, own) = (number(&attribute["start"]), number(&attribute["length"]));
        (own > 0 && offset.saturating_add(own) <= length).then_some(Entity {
            offset,
            length: own,
            kind,
        })
    };
    list_of(text, "attributes")
        .iter()
        .filter_map(mark)
        .collect()
}

/// The words of a message, with those that stand for what this app cannot
/// show.
pub fn words(message: &Value) -> (String, Vec<Entity>) {
    let mut text = String::new();
    let mut entities = Vec::new();
    let mut add = |piece: &str, marks: Vec<Entity>| {
        if piece.is_empty() {
            return;
        }
        if !text.is_empty() {
            text.push_str("\n\n");
        }
        let start = units(&text);
        text.push_str(piece);
        entities.extend(marks.into_iter().map(|mark| Entity {
            offset: mark.offset + start,
            ..mark
        }));
    };
    let subject = text_of(message, "subject");
    let bold = Entity {
        offset: 0,
        length: units(subject),
        kind: EntityKind::Bold,
    };
    add(subject, vec![bold]);
    let body = &message["body"];
    add(text_of(body, "text"), marks(body));
    for part in list_of(message, "renderContent") {
        let away = &part["awayMessage"]["text"];
        if text_of(away, "text") != text_of(body, "text") {
            add(text_of(away, "text"), marks(away));
        }
        let forwarded = &part["forwardedMessageContent"];
        if forwarded.is_object() {
            let from = name_of(&forwarded["originalSender"]);
            let from = if from.is_empty() { "someone" } else { &from };
            add(&format!("Forwarded from {from}:"), Vec::new());
            let body = &forwarded["forwardedBody"];
            add(text_of(body, "text"), marks(body));
        }
        let post = text_of(&part["hostUrnData"], "hostUrn");
        if post.starts_with("urn:li:") {
            let link = format!("https://www.linkedin.com/feed/update/{post}");
            let kind = EntityKind::Url;
            let length = units(&link);
            add(
                &link,
                vec![Entity {
                    offset: 0,
                    length,
                    kind,
                }],
            );
        }
        match text_of(&part["callMessageContent"], "callStatus") {
            "" => {}
            "MISSED" => add("Missed call", Vec::new()),
            _ => add("Call", Vec::new()),
        }
        if part["videoMeeting"].is_object() {
            add("Video meeting: join it on LinkedIn", Vec::new());
        }
        if part["unavailableContent"].is_object() {
            let why = text_of(&part["unavailableContent"]["unavailableReason"], "text");
            let gone = "This content is not available";
            add(if why.is_empty() { gone } else { why }, Vec::new());
        }
    }
    if text.is_empty() && files(message).is_empty() {
        let said = text_of(message, "renderContentFallbackText");
        let unknown = "A message only LinkedIn itself can show";
        text = if said.is_empty() { unknown } else { said }.to_owned();
    }
    (text, entities)
}

/// A file of a message, as LinkedIn gives it.
struct Given {
    kind: MediaKind,
    url: String,
    name: String,
    mime: String,
    size: i64,
    width: i32,
    height: i32,
    seconds: i32,
    still: Option<String>,
}

fn given(part: &Value) -> Option<Given> {
    let mut given = Given {
        kind: MediaKind::Photo,
        url: String::new(),
        name: String::new(),
        mime: String::new(),
        size: 0,
        width: 0,
        height: 0,
        seconds: 0,
        still: None,
    };
    if part["file"].is_object() {
        let file = &part["file"];
        text_of(file, "url").clone_into(&mut given.url);
        text_of(file, "name").clone_into(&mut given.name);
        text_of(file, "mediaType").clone_into(&mut given.mime);
        given.size = file["byteSize"].as_i64().unwrap_or(0);
        given.kind = if given.mime.is_empty() {
            MediaKind::Document
        } else {
            kind_of(&given.mime)
        };
    } else if let Some((url, size)) = largest(&part["vectorImage"]) {
        given.url = url;
        "image/jpeg".clone_into(&mut given.mime);
        given.width = number(&size["width"]);
        given.height = number(&size["height"]);
    } else if part["audio"].is_object() {
        given.kind = MediaKind::Voice;
        text_of(&part["audio"], "url").clone_into(&mut given.url);
        "audio/mp4".clone_into(&mut given.mime);
        given.seconds = number(&part["audio"]["duration"]) / 1000;
    } else if part["video"].is_object() {
        let video = &part["video"];
        let streams = list_of(video, "progressiveStreams").iter();
        let best = streams.max_by_key(|stream| stream["height"].as_i64().unwrap_or(0))?;
        given.kind = MediaKind::Video;
        text_of(&best["streamingLocations"][0], "url").clone_into(&mut given.url);
        text_of(best, "mediaType").clone_into(&mut given.mime);
        given.size = best["size"].as_i64().unwrap_or(0);
        given.width = number(&best["width"]);
        given.height = number(&best["height"]);
        given.seconds = number(&video["duration"]) / 1000;
        given.still = largest(&video["thumbnail"]).map(|(url, _)| url);
    } else if part["externalMedia"].is_object() {
        let media = &part["externalMedia"]["media"];
        text_of(media, "url").clone_into(&mut given.url);
        given.kind = MediaKind::Animation;
        "image/gif".clone_into(&mut given.mime);
        given.width = number(&media["originalWidth"]);
        given.height = number(&media["originalHeight"]);
    }
    if given.name.is_empty() {
        let mime = if given.mime.is_empty() {
            mime_of("", given.kind)
        } else {
            &given.mime
        };
        given.name = format!("file.{}", extension_of(mime));
    }
    (!given.url.is_empty()).then_some(given)
}

fn files(message: &Value) -> Vec<Given> {
    let parts = list_of(message, "renderContent").iter();
    parts.filter_map(given).collect()
}

/// The address of file `number` of a message, or of its still.
pub fn address(message: &Value, number: usize, still: bool) -> Option<String> {
    let given = files(message).into_iter().nth(number)?;
    if still {
        given.still
    } else {
        Some(given.url)
    }
}

/// The id of a message's file number `part`: one message with several files
/// is several here, each under the first one's id.
pub fn part_id(id: &str, part: usize) -> String {
    if part == 0 {
        id.to_owned()
    } else {
        format!("{id}#{}", part + 1)
    }
}

/// LinkedIn's id of a message.
pub fn whole(id: &str) -> &str {
    id.split_once('#').map_or(id, |(id, _)| id)
}

/// Whether a message is something somebody said, and not a line such as
/// "Ann named the group", or taken back.
pub fn said(message: &Value) -> bool {
    !matches!(
        text_of(message, "messageBodyRenderFormat"),
        "RECALLED" | "SYSTEM"
    ) && !text_of(message, "entityUrn").is_empty()
}

fn reply(message: &Value) -> Option<Reply> {
    let original = list_of(message, "renderContent")
        .iter()
        .map(|part| &part["repliedMessageContent"]["originalMessage"])
        .find(|original| !text_of(original, "entityUrn").is_empty())?;
    Some(Reply {
        id: urn::id(text_of(original, "entityUrn")).to_owned(),
        sender: person(&original["sender"]),
        text: words(original).0,
    })
}

/// LinkedIn counts reactions, and names nobody but this person.
fn reactions(message: &Value, me: &str) -> Vec<Reaction> {
    let given = list_of(message, "reactionSummaries").iter();
    given
        .flat_map(|given| {
            let count = usize::try_from(given["count"].as_u64().unwrap_or(0)).unwrap_or(0);
            let mine = given["viewerReacted"] == true;
            let named = if mine { vec![me] } else { Vec::new() };
            counted(text_of(given, "emoji"), &named, count, me)
        })
        .collect()
}

/// A message as the kit keeps it: one row, and one more for each file after
/// the first.
pub fn message(hub: &Hub, chat: &str, message: &Value) -> Result<Vec<Message>> {
    if !said(message) {
        return Ok(Vec::new());
    }
    let id = urn::id(text_of(message, "entityUrn"));
    let sender = person(&message["sender"]);
    let at = time_of(message, "deliveredAt");
    let (text, entities) = words(message);
    let mut rows = vec![Message {
        id: id.to_owned(),
        chat: chat.to_owned(),
        at,
        outgoing: sender == hub.me(),
        sender,
        text,
        entities,
        reply: reply(message),
        edited: text_of(message, "messageBodyRenderFormat") == "EDITED",
        reactions: reactions(message, hub.me()),
        ..Message::default()
    }];
    for (index, given) in files(message).into_iter().enumerate() {
        // Addresses run out: with these, the message is asked for again.
        let source = |url: &str, still: bool| json!({ "url": url, "chat": chat, "at": at, "id": id, "part": index, "still": still });
        let key = format!("{chat}/{}", part_id(id, index));
        let thumb = match &given.still {
            Some(url) => {
                Some(hub.file(&format!("{key}/thumb"), "thumb.jpg", &source(url, true))?)
            }
            None => None,
        };
        let media = Media {
            kind: given.kind,
            file: hub.file(&key, &given.name, &source(&given.url, false))?,
            thumb,
            mini: None,
            width: given.width,
            height: given.height,
            duration: given.seconds,
            name: given.name,
            mime: given.mime,
            size: given.size,
            waveform: Vec::new(),
        };
        if index > 0 {
            let first = &rows[0];
            rows.push(Message {
                id: part_id(id, index),
                chat: chat.to_owned(),
                // Below the first one.
                at: at + i64::try_from(index).unwrap_or(0),
                outgoing: first.outgoing,
                sender: first.sender.clone(),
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

    fn member(id: &str, first: &str, last: &str) -> Value {
        json!({
            "entityUrn": urn::participant(id),
            "participantType": { "member": {
                "firstName": { "text": first }, "lastName": { "text": last },
            }},
        })
    }

    #[test]
    fn people_and_companies_have_names() {
        let ann = member("ann", "Ann", "Lee");
        assert_eq!(
            (person(&ann).as_str(), name_of(&ann).as_str()),
            ("ann", "Ann Lee")
        );
        let shop = json!({
            "entityUrn": "urn:li:msg_messagingParticipant:urn:li:fsd_company:5",
            "participantType": { "organization": {
                "name": { "text": "The Shop" },
                "logo": { "rootUrl": "https://m.example/", "artifacts": [
                    { "height": 100, "fileIdentifyingUrlPathSegment": "small" },
                    { "height": 400, "fileIdentifyingUrlPathSegment": "large" },
                ]},
            }},
        });
        assert_eq!(
            (person(&shop).as_str(), name_of(&shop).as_str()),
            ("company-5", "The Shop")
        );
        assert_eq!(picture(&shop).as_deref(), Some("https://m.example/large"));
        assert_eq!(picture(&ann), None);
    }

    #[test]
    fn chats_say_who_is_in_them() {
        let mut row = Chat::new("2-a");
        let others = [("ann".to_owned(), "Ann Lee".to_owned())];
        let given = json!({
            "lastActivityAt": 50, "lastReadAt": 40, "read": false,
            "notificationStatus": "MUTE", "state": "PENDING",
            "disabledFeatures": [{ "disabledFeature": "REPLY" }],
        });
        chat(&mut row, &given, &others);
        assert_eq!(
            (row.title.as_str(), row.group, row.muted),
            ("Ann Lee", false, true)
        );
        assert_eq!((row.date, row.read_in), (50, 40));
        assert_eq!(row.extra, json!({ "state": "PENDING", "closed": true }));
        chat(&mut row, &json!({ "read": true }), &others);
        assert_eq!(
            (row.read_in, row.muted),
            (50, true),
            "what is not said stays"
        );
    }

    #[test]
    fn texts_keep_their_marks() {
        let message = json!({
            "subject": "Hé", "body": { "text": "hi 👋 Bob", "attributes": [
                { "start": 6, "length": 3, "attributeKind": { "entity": { "urn": "x" } } },
                { "start": 0, "length": 99, "attributeKind": { "bold": {} } },
            ]},
            "renderContent": [{ "hostUrnData": { "hostUrn": "urn:li:activity:7" } }],
        });
        let (text, marks) = words(&message);
        assert_eq!(
            text,
            "Hé\n\nhi 👋 Bob\n\nhttps://www.linkedin.com/feed/update/urn:li:activity:7"
        );
        let of: Vec<_> = marks
            .iter()
            .map(|mark| (mark.offset, mark.length))
            .collect();
        assert_eq!(of, [(0, 2), (10, 3), (15, 54)]);
        let named = EntityKind::MentionName {
            user_id: "x".to_owned(),
        };
        assert_eq!(marks[1].kind, named);
    }

    #[test]
    fn what_cannot_be_shown_is_said() {
        let said = |message: Value| words(&message).0;
        assert_eq!(
            said(json!({ "renderContentFallbackText": "A card" })),
            "A card"
        );
        assert!(said(json!({})).contains("only LinkedIn itself"));
        assert_eq!(
            said(
                json!({ "renderContent": [{ "callMessageContent": { "callStatus": "MISSED" } }] })
            ),
            "Missed call"
        );
        assert_eq!(
            said(json!({ "renderContent": [{ "file": { "url": "https://x", "name": "a.pdf" } }] })),
            "",
            "a file needs no words"
        );
    }
}
