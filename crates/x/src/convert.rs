//! X's conversations and messages as the account kit keeps them.

use crm_chat_account_kit::model::{Chat, Media, Message, Reaction, Reply};
use crm_chat_account_kit::Hub;
use crm_chat_core::{Entity, EntityKind, MediaKind};
use crm_chat_network::Result;
use serde_json::{json, Value};

pub fn text_of<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_default()
}

pub fn list_of<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value[key].as_array().map_or(&[], Vec::as_slice)
}

/// X writes its times as texts.
pub fn time_of(value: &Value, key: &str) -> i64 {
    match &value[key] {
        Value::String(time) => time.parse().unwrap_or(0),
        time => time.as_i64().unwrap_or(0),
    }
}

/// When the event with this id happened: X's ids begin with their time.
pub fn moment(id: &str) -> i64 {
    id.parse::<u64>()
        .ok()
        .and_then(|id| i64::try_from(id >> 22).ok())
        .filter(|time| *time > 0)
        .map_or(0, |time| time + 1_288_834_974_657)
}

/// Whether event `one` came after `other`.
pub fn after(one: &str, other: &str) -> bool {
    one.parse::<u64>().unwrap_or(0) > other.parse::<u64>().unwrap_or(0)
}

/// An id that sorts after every event until `at`.
pub fn id_at(at: i64) -> String {
    let since = u64::try_from(at - 1_288_834_974_657).unwrap_or(0);
    (since << 22).to_string()
}

/// Someone's bio, with the addresses its short links stand for.
pub fn bio(user: &Value) -> String {
    let mut bio = text_of(user, "description")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&");
    for link in list_of(&user["entities"]["description"], "urls") {
        let (short, whole) = (text_of(link, "url"), text_of(link, "expanded_url"));
        if !short.is_empty() && !whole.is_empty() {
            bio = bio.replace(short, whole);
        }
    }
    bio
}

pub fn name_of(user: &Value) -> &str {
    match text_of(user, "name") {
        "" => text_of(user, "screen_name"),
        name => name,
    }
}

/// The larger size of a person's picture.
pub fn picture(address: &str) -> String {
    address.replace("_normal.", "_400x400.")
}

/// Puts a conversation of X's in its chat. `name` is that of the other
/// person, `others` those of everyone else in a group.
pub fn chat(row: &mut Chat, conversation: &Value, me: &str, others: &[String]) {
    row.group = text_of(conversation, "type") == "GROUP_DM";
    let title = text_of(conversation, "name");
    if !title.is_empty() {
        title.clone_into(&mut row.title);
    } else if !others.is_empty() {
        row.title = others.join(", ");
    } else if row.title.is_empty() {
        row.title = "Someone on X".to_owned();
    }
    row.left = false;
    row.muted = conversation["muted"] == true || conversation["notifications_disabled"] == true;
    row.date = row.date.max(time_of(conversation, "sort_timestamp"));
    let read = moment(text_of(conversation, "last_read_event_id"));
    row.read_in = row.read_in.max(read);
    // Read by everyone else.
    let theirs = list_of(conversation, "participants")
        .iter()
        .filter(|one| text_of(one, "user_id") != me)
        .map(|one| moment(text_of(one, "last_read_event_id")))
        .max();
    row.read_out = row.read_out.max(theirs.unwrap_or(0));
    row.request = conversation["trusted"] == false;
    row.extra = json!({
        "asks": conversation["trusted"] == false,
        "closed": conversation["read_only"] == true,
    });
    let people: Vec<&str> = list_of(conversation, "participants")
        .iter()
        .map(|one| text_of(one, "user_id"))
        .filter(|id| !id.is_empty())
        .collect();
    if !people.is_empty() {
        row.extra["people"] = json!(people);
    }
}

/// The words of a message, with X's short links written out and the link to
/// its own file left out.
pub fn words(data: &Value) -> (String, Vec<Entity>) {
    let mut text = text_of(data, "text").to_owned();
    let attachment = &data["attachment"];
    for kind in ["photo", "video", "animated_gif", "media"] {
        let link = text_of(&attachment[kind], "url");
        if !link.is_empty() {
            text = text.replace(link, "").trim_end().to_owned();
        }
    }
    let mut links = Vec::new();
    for url in list_of(&data["entities"], "urls") {
        let (short, whole) = (text_of(url, "url"), text_of(url, "expanded_url"));
        if !short.is_empty() && !whole.is_empty() {
            text = text.replace(short, whole);
            links.push(whole.to_owned());
        }
    }
    let units = |text: &str| i32::try_from(text.encode_utf16().count()).unwrap_or(i32::MAX);
    let mut entities = Vec::new();
    let mut mark = |what: &str, kind: EntityKind| {
        let mut from = 0;
        while let Some(at) = text[from..].find(what).map(|at| at + from) {
            entities.push(Entity {
                offset: units(&text[..at]),
                length: units(what),
                kind: kind.clone(),
            });
            from = at + what.len();
        }
    };
    links.sort();
    links.dedup();
    for link in &links {
        mark(link, EntityKind::Url);
    }
    for mention in list_of(&data["entities"], "user_mentions") {
        let name = text_of(mention, "screen_name");
        if !name.is_empty() {
            let url = format!("https://x.com/{name}");
            mark(&format!("@{name}"), EntityKind::TextUrl { url });
        }
    }
    entities.sort_by_key(|mark| mark.offset);
    (text, entities)
}

fn number(value: &Value) -> i32 {
    value.as_i64().map_or(0, |value| {
        i32::try_from(value.clamp(0, i64::from(i32::MAX))).unwrap_or(0)
    })
}

fn media(hub: &Hub, id: &str, data: &Value) -> Result<Option<Media>> {
    let attachment = &data["attachment"];
    let kinds = [
        ("photo", MediaKind::Photo),
        ("video", MediaKind::Video),
        ("animated_gif", MediaKind::Animation),
        ("media", MediaKind::Photo),
    ];
    let Some((key, mut kind)) = kinds
        .into_iter()
        .find(|(key, _)| attachment[key].is_object())
    else {
        return Ok(None);
    };
    let file = &attachment[key];
    let still = text_of(file, "media_url_https");
    let film = &file["video_info"];
    let best = list_of(film, "variants")
        .iter()
        .filter(|variant| text_of(variant, "content_type") == "video/mp4")
        .max_by_key(|variant| variant["bitrate"].as_i64().unwrap_or(0));
    if key == "media" && best.is_some() {
        kind = MediaKind::Video;
    }
    if file["audio_only"] == true {
        kind = MediaKind::Voice;
    }
    let (url, name, mime) = match best {
        Some(best) => (text_of(best, "url"), "video.mp4", "video/mp4"),
        None => (still, "photo.jpg", "image/jpeg"),
    };
    if url.is_empty() {
        return Ok(None);
    }
    let thumb = if best.is_some() && !still.is_empty() && kind != MediaKind::Voice {
        let source = json!({ "url": still });
        Some(hub.file(&format!("{id}/thumb"), "thumb.jpg", &source)?)
    } else {
        None
    };
    let size = &file["original_info"];
    Ok(Some(Media {
        kind,
        file: hub.file(id, name, &json!({ "url": url }))?,
        thumb,
        mini: None,
        width: number(&size["width"]),
        height: number(&size["height"]),
        duration: number(&film["duration_millis"]) / 1000,
        name: name.to_owned(),
        mime: mime.to_owned(),
        size: 0,
        waveform: Vec::new(),
    }))
}

/// The emoji of a reaction. The oldest ones have names.
pub fn emoji(reaction: &Value) -> &str {
    match text_of(reaction, "emoji_reaction") {
        "" => match text_of(reaction, "reaction_key") {
            "funny" => "😂",
            "surprised" => "😲",
            "sad" => "😢",
            "like" => "❤️",
            "excited" => "🔥",
            "agree" => "👍",
            "disagree" => "👎",
            _ => "",
        },
        emoji => emoji,
    }
}

/// A `message` entry as the kit keeps it.
pub fn message(hub: &Hub, entry: &Value) -> Result<Option<Message>> {
    let data = &entry["message_data"];
    let id = text_of(entry, "id");
    if id.is_empty() || !data.is_object() {
        return Ok(None);
    }
    let sender = text_of(data, "sender_id");
    let (text, entities) = words(data);
    let answered = &data["reply_data"];
    let reply = (!text_of(answered, "id").is_empty()).then(|| Reply {
        id: text_of(answered, "id").to_owned(),
        sender: text_of(answered, "sender_id").to_owned(),
        text: text_of(answered, "text").to_owned(),
    });
    let reactions = list_of(entry, "message_reactions")
        .iter()
        .filter_map(|one| {
            let (who, emoji) = (text_of(one, "sender_id"), emoji(one));
            (!emoji.is_empty()).then(|| Reaction {
                who: who.to_owned(),
                emoji: emoji.to_owned(),
                mine: who == hub.me(),
            })
        });
    let media = media(hub, id, data)?;
    let empty = text.is_empty() && media.is_none();
    Ok(Some(Message {
        id: id.to_owned(),
        chat: text_of(entry, "conversation_id").to_owned(),
        at: match time_of(entry, "time") {
            0 => moment(id),
            time => time,
        },
        outgoing: sender == hub.me(),
        sender: sender.to_owned(),
        text: if empty {
            "A message only X itself can show".to_owned()
        } else {
            text
        },
        entities,
        media,
        reply,
        edited: data["edit_count"].as_i64().unwrap_or(0) > 0,
        reactions: reactions.collect(),
        ..Message::default()
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_hold_their_time() {
        let id = "1700000000000000000";
        let at = moment(id);
        assert_eq!(at, 1_694_146_559_129);
        assert!(!after(&id_at(at), id) && after(&id_at(at + 1), id));
        assert_eq!((moment(""), moment("e2e")), (0, 0));
    }

    #[test]
    fn short_links_are_written_out_and_the_files_own_is_left_out() {
        let (text, marks) = words(&json!({
            "text": "@bob 👋 see https://t.co/a https://t.co/b",
            "entities": {
                "urls": [
                    { "url": "https://t.co/a", "expanded_url": "https://example.org/page" },
                    { "url": "https://t.co/b", "expanded_url": "https://x.com/messages/media/1" },
                ],
                "user_mentions": [{ "screen_name": "bob" }],
            },
            "attachment": { "photo": { "url": "https://t.co/b" } },
        }));
        assert_eq!(text, "@bob 👋 see https://example.org/page");
        let marks: Vec<_> = marks
            .iter()
            .map(|mark| (mark.offset, mark.length))
            .collect();
        assert_eq!(marks, [(0, 4), (12, 24)]);
    }

    #[test]
    fn reactions_with_names_have_their_emoji() {
        assert_eq!(emoji(&json!({ "reaction_key": "agree" })), "👍");
        assert_eq!(
            emoji(&json!({ "reaction_key": "emoji", "emoji_reaction": "🎉" })),
            "🎉"
        );
    }
}
