//! The stand-in's groups: their people, admins and pins, the changes to
//! them, and the lines that tell of those.

use serde_json::{json, Value};

use super::{made_up_user, Instagram, Thread, World, ME, MY_INTEROP};

/// What a group has that a dialog has not.
#[derive(Clone, Default)]
pub struct Group {
    pub title: String,
    pub picture: Option<String>,
    /// The others in it, by user id.
    pub people: Vec<String>,
    /// By user id, this account's too.
    pub admins: Vec<String>,
}

/// The id messages know a made-up person by.
pub fn interop(pk: &str) -> String {
    if pk == ME {
        MY_INTEROP.to_owned()
    } else if let Some(chat) = pk.strip_prefix('5').filter(|chat| chat.len() == 4) {
        // The person of a made-up private chat, as its row has them.
        format!("7{chat}")
    } else {
        format!("8{pk}")
    }
}

pub fn user(pk: &str) -> Value {
    let mut user = made_up_user(pk, &World::nobody());
    user["interop_messaging_user_fbid"] = json!(interop(pk));
    user
}

/// The author of a message as it carries them.
pub fn sender(pk: &str) -> Value {
    json!({"id": interop(pk), "igid": pk, "user_dict": user(pk)})
}

/// What a sent message has beyond its text: that it was sent on, and whom
/// it names.
pub(super) fn sent_with(variables: &Value) -> Value {
    let named = variables["mentions"].as_array().into_iter().flatten();
    let named = named.map(|named| {
        json!({"offset": named["offset"], "length": named["length"],
            "profile_range_type": "PROFILE", "user_fbid": named["fbid"]})
    });
    json!({"igd_is_forwarded": !variables["forwarded_from_thread_id"].is_null(),
        "mentions": named.collect::<Vec<_>>()})
}

/// A message's fields for a photo.
pub fn photo(file: &str) -> Value {
    json!({"content_type": "IMAGES", "text_body": null, "content": {
        "__typename": "SlideMessageImageContent", "attachments": [{
            "attachment_fbid": file, "preview_width": 4, "preview_height": 3,
            "attachment_cdn_url": format!("https://cdn.example/{file}.jpg?sig=1")}]}})
}

/// A text in another language: English is left as it is, and one text has no
/// translation, by the error a real one came with.
pub(super) fn translated(variables: &Value) -> Value {
    let text = variables["content"].as_str().unwrap_or_default();
    match text {
        "hello" => json!({"error_code": 9, "translated_text": null}),
        "???" => json!({"error_code": 10, "translated_text": null}),
        text => json!({"error_code": null, "translated_text": format!(
            "{text} in {}", variables["target_dialect_code"].as_str().unwrap_or_default())}),
    }
}

/// GIFs for some words, one of them without a film; none for "nothing".
pub(super) fn gifs(variables: &Value) -> Value {
    let words = variables["search_query"].as_str().unwrap_or("?");
    let gif = |id: &str| {
        json!({"node": {"id": id, "alt_text": words, "animated_info": {"mp4": {
            "url": format!("https://cdn.example/g{id}.mp4"), "width": 320, "height": 180}}}})
    };
    let bare = json!({"node": {"id": "82", "alt_text": null, "animated_info": {"mp4": null}}});
    let found = match words {
        "nothing" => json!([]),
        "" => json!([{"node": {"stickers": {"edges": [gif("80")]}}}]),
        _ => json!([{"node": {"stickers": {"edges": [gif("81"), bare, gif("83")]}}}]),
    };
    json!({"sections": {"edges": found}})
}

/// The sticker panel: one section of stickers sent by id, with one that has
/// no picture, one of avatars, and one of nothing.
pub(super) fn tray() -> Value {
    let sticker = |id: &str, alt: &str| {
        json!({"node": {"id": id, "alt_text": alt, "animated_info": {"webp": {
            "url": format!("https://cdn.example/s{id}.webp?sig=1"),
            "width": 240, "height": 240}}}})
    };
    let bare = json!({"node": {"id": "73", "alt_text": null, "animated_info": null}});
    let own = crate::api::stickers::OWN_STICKERS;
    json!({"sections": {"edges": [
        {"node": {"id": "avatars", "title": "Avatars", "type": "AVATAR_STICKER",
            "stickers": {"edges": [sticker("90", "me")]}}},
        {"node": {"id": "hearts", "title": "Hearts", "type": own,
            "stickers": {"edges": [sticker("71", "a heart"), bare, sticker("72", "two hearts")]}}},
        {"node": {"id": "none", "title": "None", "type": own, "stickers": {"edges": []}}},
        {"node": null}]}})
}

impl Thread {
    /// What the group and the pins add to the thread's node.
    pub(super) fn enrich(&self, node: &mut Value) {
        let thread = &mut node["as_ig_direct_thread"];
        let pinned = self
            .pinned
            .iter()
            .map(|id| json!({"id": id, "message_id": id}));
        thread["pinned_messages"] = pinned.collect();
        if let Some(group) = &self.group {
            thread["is_group"] = json!(true);
            thread["thread_title"] = json!(group.title);
            thread["thread_image_url"] = json!(group.picture);
            thread["admin_user_ids"] = json!(group.admins);
            thread["users"] = group.people.iter().map(|pk| user(pk)).collect();
        }
    }
}

impl Instagram {
    /// Makes chat `chat` a group of this account, its admin, and `people`.
    pub fn group(&self, chat: &str, title: &str, people: &[&str]) {
        let mut world = self.world();
        let thread = world.thread(chat);
        thread.group = Some(Group {
            title: title.to_owned(),
            picture: None,
            people: people.iter().map(|pk| (*pk).to_owned()).collect(),
            admins: vec![ME.to_owned()],
        });
    }

    /// Somebody else made these the group's admins.
    pub fn admins_are(&self, chat: &str, admins: &[&str]) {
        let mut world = self.world();
        let group = world.thread(chat).group.as_mut().expect("a group");
        group.admins = admins.iter().map(|pk| (*pk).to_owned()).collect();
    }

    /// The group as it is now.
    pub fn group_now(&self, chat: &str) -> Group {
        self.world().thread(chat).group.clone().expect("a group")
    }

    /// Any change of `chat`, as the gateway sends it.
    pub fn tell(&self, kind: &str, chat: &str, mut change: Value) {
        change["__typename"] = json!(kind);
        change["thread_fbid"] = json!(chat);
        let change = Self::change(&mut self.world(), change);
        let _ = self.wake.send(Some(change));
    }

    /// A line of `chat` by `pk` telling `words`; it is among the messages.
    pub fn line(&self, chat: &str, pk: &str, words: &str) -> Value {
        self.message(
            chat,
            pk,
            json!({"content_type": "ADMIN_TEXT", "text_body": null, "content": {
                "__typename": "SlideMessageAdminText", "is_reaction_action_log": false,
                "text_fragments": [{"plaintext": words, "link_fragment": null}]}}),
        )
    }

    /// A message of `chat` by `pk` with these fields; it is not sent live.
    pub fn message(&self, chat: &str, pk: &str, more: Value) -> Value {
        let mut world = self.world();
        world.clock_ms += 1_000;
        let mut more = more;
        more["sender_fbid"] = json!(interop(pk));
        more["sender"] = sender(pk);
        let line = super::Line {
            id: format!("mid.made.{}", world.clock_ms),
            text: String::new(),
            at_ms: world.clock_ms,
            mine: pk == ME,
            more,
        };
        let thread = world.thread(chat);
        thread.lines.push(line.clone());
        thread.message(&line)
    }
}

impl World {
    /// Sends a file into a chat; the answer names the message.
    pub(super) fn send_file(&mut self, variables: &Value) -> Value {
        let text = |key: &str| variables[key].as_str().unwrap_or_default().to_owned();
        self.clock_ms += 1_000;
        let id = format!("mid.{}", text("offline_threading_id"));
        let mut more = photo(&text("attachment_fbid"));
        more["igd_is_forwarded"] = sent_with(variables)["igd_is_forwarded"].clone();
        let line = super::Line {
            id: id.clone(),
            text: String::new(),
            at_ms: self.clock_ms,
            mine: true,
            more,
        };
        self.thread(&text("thread_id")).lines.push(line);
        json!({"message_id": id, "timestamp_ms": self.clock_ms.to_string()})
    }

    /// Sends a sticker of the panel; the answer names the message.
    pub(super) fn send_sticker(&mut self, variables: &Value) -> Value {
        let sticker = variables["data"]["sticker_id"].as_str().unwrap_or_default();
        self.send_moving(
            variables,
            json!({"content_type": "STICKER", "text_body": null, "content": {
                "__typename": "SlideMessageStoreStickerContent", "alt_text": "a heart",
                "preview_url": format!("https://cdn.example/s{sticker}.webp?sig=2"),
                "preview_width": 240, "preview_height": 240}}),
        )
    }

    /// Sends a GIF of the panel's search.
    pub(super) fn send_gif(&mut self, variables: &Value) -> Value {
        let gif = variables["data"]["sticker_id"].as_str().unwrap_or_default();
        self.send_moving(
            variables,
            json!({"content_type": "ANIMATED_MEDIA", "text_body": null, "content": {
                "__typename": "SlideMessageAnimatedMediaContent", "animated_media": [{
                    "attachment_mp4_url": format!("https://cdn.example/g{gif}.mp4"),
                    "preview_width": 320, "preview_height": 180, "is_sticker": false}]}}),
        )
    }

    fn send_moving(&mut self, variables: &Value, more: Value) -> Value {
        let sent = &variables["send_data"];
        let text = |key: &str| sent[key].as_str().unwrap_or_default().to_owned();
        self.clock_ms += 1_000;
        let id = format!("mid.{}", text("offline_threading_id"));
        let line = super::Line {
            id: id.clone(),
            text: String::new(),
            at_ms: self.clock_ms,
            mine: true,
            more,
        };
        self.thread(&text("thread_id")).lines.push(line);
        // No time, as Instagram answers (live).
        json!({"message_id": id})
    }

    /// Does what a call of `api::chats` asks; false for any other call.
    pub(super) fn chat_call(&mut self, name: &str, variables: &Value) -> bool {
        use crate::api::chats as api;
        let text = |key: &str| variables[key].as_str().unwrap_or_default().to_owned();
        match name {
            n if n == api::PIN_MESSAGE.name => {
                let pins = &mut self.thread(&text("thread_fbid")).pinned;
                pins.retain(|pin| *pin != text("message_id"));
                pins.insert(0, text("message_id"));
                if variables["should_replace_oldest_pin"] == true {
                    pins.truncate(api::MOST_PINS);
                }
            }
            n if n == api::UNPIN_MESSAGE.name => {
                let pins = &mut self.thread(&text("thread_fbid")).pinned;
                pins.retain(|pin| *pin != text("message_id"));
            }
            _ => return self.group_call(name, variables),
        }
        true
    }

    /// Does what a call of `api::groups` asks; false for any other call.
    fn group_call(&mut self, name: &str, variables: &Value) -> bool {
        use crate::api::groups as api;
        let chat = variables["thread_fbid"].as_str().unwrap_or_default();
        let one = |value: &Value| value.as_str().unwrap_or_default().to_owned();
        let user = one(&variables["user_igids"][0]);
        let Some(thread) = self.threads.iter_mut().find(|thread| thread.id == chat) else {
            return false;
        };
        let Some(group) = &mut thread.group else {
            return false;
        };
        match name {
            n if n == api::ADD_PEOPLE.name => group.people.push(user),
            n if n == api::REMOVE_PERSON.name => {
                let gone = one(&variables["user_igid"]);
                group.people.retain(|person| *person != gone);
                group.admins.retain(|person| *person != gone);
            }
            n if n == api::ADD_ADMIN.name => group.admins.push(user),
            n if n == api::REMOVE_ADMIN.name => group.admins.retain(|person| *person != user),
            n if n == crate::api::RENAME_THREAD.name => {
                group.title = one(&variables["new_title"]);
            }
            _ => return false,
        }
        true
    }

    pub(super) fn nobody() -> std::collections::BTreeSet<String> {
        std::collections::BTreeSet::new()
    }

    pub(super) fn thread(&mut self, chat: &str) -> &mut Thread {
        let thread = self.threads.iter_mut().find(|thread| thread.id == chat);
        thread.expect("the chat")
    }
}
