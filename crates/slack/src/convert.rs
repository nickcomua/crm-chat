//! Slack's conversations and messages as the account kit keeps them.

use crm_chat_account_kit::crowd::counted;
use crm_chat_account_kit::files::{extension_of, kind_of, mime_of};
use crm_chat_account_kit::model::{Chat, Media, Message, Reaction, Reply};
use crm_chat_account_kit::Hub;
use crm_chat_core::{Entity, MediaKind};
use crm_chat_network::Result;
use serde_json::{json, Value};

use crate::emoji;
use crate::text::{self, Names, Text};

impl Names for Hub {
    fn person(&self, id: &str) -> Option<String> {
        self.name_of(id)
    }

    fn channel(&self, id: &str) -> Option<String> {
        let chat = self.find_chat(id).ok().flatten()?;
        Some(chat.title).filter(|title| !title.is_empty())
    }
}

pub fn text_of<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_default()
}

/// Slack's `ts` ("1355517523.000005", a time and a message's id in one) in
/// milliseconds.
pub fn millis(ts: &str) -> i64 {
    let (seconds, rest) = ts.split_once('.').unwrap_or((ts, ""));
    let seconds: i64 = seconds.parse().unwrap_or(0);
    let digits: String = rest.chars().chain("000".chars()).take(3).collect();
    seconds * 1000 + digits.parse::<i64>().unwrap_or(0)
}

/// The id of a message's file number `part`: one message with several files
/// is several here, each under the first one's id.
pub fn part_id(ts: &str, part: usize) -> String {
    if part == 0 {
        ts.to_owned()
    } else {
        format!("{ts}/{}", part + 1)
    }
}

/// Slack's id of a message.
pub fn whole(id: &str) -> &str {
    id.split_once('/').map_or(id, |(ts, _)| ts)
}

/// The thread a kept message is in, or would begin.
pub fn thread_of(message: &Message) -> &str {
    message.extra["thread"]
        .as_str()
        .unwrap_or_else(|| whole(&message.id))
}

pub fn extra(thread: &str, ts: &str) -> Value {
    if thread.is_empty() || thread == ts {
        Value::Null
    } else {
        json!({ "thread": thread })
    }
}

/// A group message's name, from Slack's own for it
/// (`mpdm-ann--bob--me-1`): everyone's handle but this person's.
fn group_name(name: &str, me: &str) -> Option<String> {
    let handles = name.strip_prefix("mpdm-")?;
    let handles = handles.rsplit_once('-').map_or(handles, |(all, _)| all);
    let others: Vec<&str> = handles.split("--").filter(|one| *one != me).collect();
    (!others.is_empty()).then(|| others.join(", "))
}

/// Puts a conversation of Slack's in its chat. `handle` is this person's.
pub fn chat(
    row: &mut Chat,
    conversation: &Value,
    handle: &str,
    hub_name: Option<String>,
    new: bool,
) {
    let direct = conversation["is_im"] == true;
    let group = conversation["is_mpim"] == true;
    let name = text_of(conversation, "name");
    let title = if direct {
        hub_name
    } else if group {
        group_name(name, handle)
    } else {
        (!name.is_empty()).then(|| format!("#{name}"))
    };
    if let Some(title) = title {
        row.title = title;
    } else if row.title.is_empty() {
        row.title = if direct { "Direct message" } else { "Channel" }.to_owned();
    }
    row.group = !direct;
    row.left = conversation["is_archived"] == true;
    if new && !direct && !group {
        // Slack tells of a channel's messages only where they name the
        // person; it does not say what is muted. So channels begin quiet.
        row.muted = true;
    }
    if direct {
        row.extra = json!({ "with": text_of(conversation, "user") });
    }
}

/// Up to when the person has read, where Slack says it.
pub fn read(row: &mut Chat, conversation: &Value) {
    if let Some(ts) = conversation["last_read"].as_str() {
        row.read_in = row.read_in.max(millis(ts));
    }
}

/// Who wrote a message: a person, or an app by its bot's id.
pub fn author(message: &Value) -> &str {
    let user = text_of(message, "user");
    if user.is_empty() {
        text_of(message, "bot_id")
    } else {
        user
    }
}

/// The name a message gives its author: apps have no other.
pub fn author_name(message: &Value) -> &str {
    if !text_of(message, "user").is_empty() {
        return "";
    }
    let own = text_of(message, "username");
    if own.is_empty() {
        text_of(&message["bot_profile"], "name")
    } else {
        own
    }
}

/// Everyone a message names, its author first.
pub fn people(message: &Value) -> Vec<String> {
    fn walk(value: &Value, found: &mut Vec<String>) {
        match value {
            Value::Array(all) => all.iter().for_each(|one| walk(one, found)),
            Value::Object(all) => {
                if let Some(id) = all.get("user_id").and_then(Value::as_str) {
                    found.push(id.to_owned());
                }
                all.values().for_each(|one| walk(one, found));
            }
            _ => {}
        }
    }
    let mut found = vec![text_of(message, "user").to_owned()];
    walk(&message["blocks"], &mut found);
    for part in text_of(message, "text").split("<@").skip(1) {
        let id: String = part
            .chars()
            .take_while(char::is_ascii_alphanumeric)
            .collect();
        found.push(id);
    }
    found.retain(|id| !id.is_empty());
    found.dedup();
    found
}

/// Whether a message is something somebody said, and not a line such as
/// "Ann joined", or one whose words are gone.
pub fn said(message: &Value) -> bool {
    matches!(
        text_of(message, "subtype"),
        "" | "file_share" | "bot_message" | "me_message" | "thread_broadcast" | "huddle_thread"
    ) && !text_of(message, "ts").is_empty()
}

/// Files that are there and that this app can fetch.
fn files(message: &Value) -> Vec<&Value> {
    let all = message["files"].as_array().map_or(&[][..], Vec::as_slice);
    all.iter()
        .filter(|file| {
            !matches!(
                text_of(file, "mode"),
                "tombstone" | "hidden_by_limit" | "external"
            ) && !text_of(file, "url_private").is_empty()
        })
        .collect()
}

/// The words and marks of a message.
pub fn words(message: &Value, names: &dyn Names) -> (String, Vec<Entity>) {
    if text_of(message, "subtype") == "huddle_thread" {
        return ("Huddle".to_owned(), Vec::new());
    }
    let mut out = Text::default();
    let blocks = message["blocks"].as_array().map_or(&[][..], Vec::as_slice);
    text::blocks(&mut out, blocks, names);
    if out.text.trim().is_empty() {
        out = Text::default();
        text::mrkdwn(&mut out, text_of(message, "text"), names);
    }
    let cards = message["attachments"]
        .as_array()
        .map_or(&[][..], Vec::as_slice);
    for card in cards {
        // A link's preview, not something said.
        if !text_of(card, "from_url").is_empty() && card["is_share"] != true {
            continue;
        }
        out.line();
        for key in ["pretext", "title", "text"] {
            if !text_of(card, key).is_empty() {
                out.line();
                text::mrkdwn(&mut out, text_of(card, key), names);
            }
        }
        let inner = card["blocks"].as_array().map_or(&[][..], Vec::as_slice);
        text::blocks(&mut out, inner, names);
        if ["pretext", "title", "text", "blocks"]
            .iter()
            .all(|key| card[key].is_null())
        {
            text::mrkdwn(&mut out, text_of(card, "fallback"), names);
        }
    }
    let missing = message["files"].as_array().map_or(&[][..], Vec::as_slice);
    for file in missing {
        match text_of(file, "mode") {
            "tombstone" => {
                out.line();
                text::mrkdwn(&mut out, "_A file that was deleted_", names);
            }
            "hidden_by_limit" => {
                out.line();
                text::mrkdwn(&mut out, "_A file the workspace's plan hides_", names);
            }
            "external" => {
                out.line();
                let link = format!(
                    "<{}|{}>",
                    text_of(file, "url_private"),
                    text_of(file, "title")
                );
                text::mrkdwn(&mut out, &link, names);
            }
            _ => {}
        }
    }
    let (mut text, entities) = out.done();
    if text.is_empty() && files(message).is_empty() {
        text = "A message only Slack itself can show".to_owned();
    }
    (text, entities)
}

fn number(value: &Value) -> i32 {
    value
        .as_i64()
        .and_then(|value| i32::try_from(value).ok())
        .unwrap_or(0)
}

fn media(hub: &Hub, key: &str, file: &Value) -> Result<Media> {
    let mut mime = text_of(file, "mimetype").to_owned();
    let title = text_of(file, "name");
    if mime.is_empty() {
        mime = mime_of(title, MediaKind::Document).to_owned();
    }
    let name = if title.is_empty() {
        format!("file.{}", extension_of(&mime))
    } else {
        title.to_owned()
    };
    let voice = text_of(file, "subtype") == "slack_audio";
    let kind = if voice {
        MediaKind::Voice
    } else {
        kind_of(&mime)
    };
    let address = |url: &str| json!({ "url": url });
    let still = ["thumb_720", "thumb_480", "thumb_360", "thumb_video"]
        .iter()
        .map(|key| text_of(file, key))
        .find(|url| !url.is_empty());
    let thumb = match still {
        Some(url) => Some(hub.file(&format!("{key}/thumb"), "thumb.jpg", &address(url))?),
        None => None,
    };
    let samples = file["audio_wave_samples"]
        .as_array()
        .map_or(&[][..], Vec::as_slice);
    Ok(Media {
        kind,
        file: hub.file(key, &name, &address(text_of(file, "url_private")))?,
        thumb,
        mini: None,
        width: number(&file["original_w"]),
        height: number(&file["original_h"]),
        duration: number(&file["duration_ms"]) / 1000,
        name,
        mime,
        size: file["size"].as_i64().unwrap_or(0),
        // Slack gives 0 to 100.
        waveform: samples
            .iter()
            .map(|one| u8::try_from(one.as_u64().unwrap_or(0).min(100) * 31 / 100).unwrap_or(0))
            .collect(),
    })
}

/// Slack names a few of those who reacted, and counts all.
fn reactions(message: &Value, me: &str) -> Vec<Reaction> {
    let all = message["reactions"]
        .as_array()
        .map_or(&[][..], Vec::as_slice);
    all.iter()
        .flat_map(|given| {
            let users = given["users"].as_array().map_or(&[][..], Vec::as_slice);
            let named: Vec<&str> = users.iter().filter_map(Value::as_str).collect();
            let count = usize::try_from(given["count"].as_u64().unwrap_or(0)).unwrap_or(0);
            counted(&emoji::shown(text_of(given, "name")), &named, count, me)
        })
        .collect()
}

/// A message as the kit keeps it: one row, and one more for each file after
/// the first.
pub fn message(hub: &Hub, chat: &str, message: &Value) -> Result<Vec<Message>> {
    if !said(message) {
        return Ok(Vec::new());
    }
    let ts = text_of(message, "ts");
    let thread = text_of(message, "thread_ts");
    let sender = author(message);
    let (text, entities) = words(message, hub);
    let mut rows = vec![Message {
        id: ts.to_owned(),
        chat: chat.to_owned(),
        at: millis(ts),
        outgoing: sender == hub.me(),
        sender: sender.to_owned(),
        text,
        entities,
        reply: (!thread.is_empty() && thread != ts).then(|| Reply {
            id: thread.to_owned(),
            ..Reply::default()
        }),
        edited: message["edited"].is_object(),
        reactions: reactions(message, hub.me()),
        extra: extra(thread, ts),
        ..Message::default()
    }];
    for (index, file) in files(message).into_iter().enumerate() {
        let id = part_id(ts, index);
        let media = media(hub, &format!("{chat}/{id}"), file)?;
        if index > 0 {
            let first = &rows[0];
            rows.push(Message {
                id,
                chat: chat.to_owned(),
                // Below the first one.
                at: first.at + i64::try_from(index).unwrap_or(0),
                outgoing: first.outgoing,
                sender: first.sender.clone(),
                extra: extra(thread_of(first), ""),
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

    struct Nobody;

    impl Names for Nobody {
        fn person(&self, _: &str) -> Option<String> {
            None
        }
        fn channel(&self, _: &str) -> Option<String> {
            None
        }
    }

    #[test]
    fn a_ts_is_a_time() {
        assert_eq!(millis("1355517523.000005"), 1_355_517_523_000);
        assert_eq!(millis("1355517523.120500"), 1_355_517_523_120);
        assert_eq!(millis("1355517523"), 1_355_517_523_000);
        assert_eq!(millis(""), 0);
    }

    #[test]
    fn conversations_get_their_names() {
        let row = |conversation: Value, name: Option<&str>| {
            let mut row = Chat::new("C1");
            chat(&mut row, &conversation, "me", name.map(str::to_owned), true);
            row
        };
        let channel = row(json!({ "name": "garden", "is_channel": true }), None);
        assert_eq!(
            (channel.title.as_str(), channel.group, channel.muted),
            ("#garden", true, true)
        );
        let group = row(
            json!({ "name": "mpdm-ann-lee--me--bob-1", "is_mpim": true, "is_group": true }),
            None,
        );
        assert_eq!(
            (group.title.as_str(), group.group, group.muted),
            ("ann-lee, bob", true, false)
        );
        let direct = row(json!({ "is_im": true, "user": "U1" }), Some("Ann Lee"));
        assert_eq!(
            (direct.title.as_str(), direct.group, direct.muted),
            ("Ann Lee", false, false)
        );
    }

    #[test]
    fn an_apps_message_is_its_words() {
        let build = json!({
            "ts": "1.0", "subtype": "bot_message", "bot_id": "B1", "username": "CI",
            "text": "", "attachments": [
                { "title": "Build 7", "text": "*passed*", "fallback": "Build 7 passed" },
                { "from_url": "https://a.example", "title": "A page" },
            ],
        });
        assert!(said(&build));
        assert_eq!((author(&build), author_name(&build)), ("B1", "CI"));
        assert_eq!(words(&build, &Nobody).0, "Build 7\npassed");
        assert!(!said(&json!({ "ts": "1.0", "subtype": "channel_join" })));
        let empty = json!({ "ts": "1.0", "text": "", "blocks": [{ "type": "actions" }] });
        assert!(words(&empty, &Nobody).0.contains("only Slack itself"));
    }

    #[test]
    fn everyone_named_is_found() {
        let message = json!({
            "user": "U1", "text": "hi <@U2> and <@U3|bob>",
            "blocks": [{ "elements": [{ "elements": [{ "type": "user", "user_id": "U4" }] }] }],
        });
        assert_eq!(people(&message), ["U1", "U4", "U2", "U3"]);
    }
}
