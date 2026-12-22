//! Commands of the page answered by the trait, in one place for every shell:
//! the desktop's dispatcher (`desktop/src/dispatch.rs`), its Telegram
//! commands and the website's client (`crates/telegram-web`) hand on what
//! they do not know themselves. A new capability's commands go here and in
//! `desktop/src/contract.rs`, and nowhere else.
//!
//! Arguments are the page's (camelCase, `id` first); the answer is JSON.

use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::{vocabulary as v, Error, Network, Result};

/// The commands [`answer`] knows, without the network's prefix.
pub const COMMANDS: &[&str] = &[
    "replace_media",
    "forward_how",
    "pinned_messages",
    "unpin_all",
    "pin_with_notice",
    "find_messages",
    "message_at",
    "poll_voters_page",
    "add_poll_option",
    "press_button",
    "bot_menu",
    "chat_keyboard",
    "start_bot",
    "read_by",
    "link_card",
    "mark_task",
    "add_task",
    "message_effects",
    "message_effect",
    "reaction_animation",
    "article",
    "whole_message",
];

struct Args<'a>(&'a Map<String, Value>);

impl Args<'_> {
    fn req<T: DeserializeOwned>(&self, key: &str) -> Result<T> {
        self.opt(key)?
            .ok_or_else(|| Error::new(format!("missing required key {key}")))
    }

    fn opt<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        match self.0.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(value) => serde_json::from_value(value.clone())
                .map(Some)
                .map_err(|error| Error::new(format!("invalid argument {key}: {error}"))),
        }
    }

    fn text(&self, key: &str) -> Result<String> {
        self.req(key)
    }
}

fn json<T: serde::Serialize>(value: T) -> Result<Value> {
    serde_json::to_value(value).map_err(|error| Error::new(error.to_string()))
}

fn has<'a, T: ?Sized>(capability: Option<&'a T>, name: &str) -> Result<&'a T> {
    capability.ok_or_else(|| Error::unsupported(name))
}

/// Calls the trait for `command`; `None` for one it does not know.
pub async fn answer(
    n: &dyn Network,
    command: &str,
    args: &Map<String, Value>,
) -> Option<Result<Value>> {
    if COMMANDS.contains(&command) {
        Some(call(n, command, &Args(args)).await)
    } else {
        None
    }
}

async fn call(n: &dyn Network, command: &str, a: &Args<'_>) -> Result<Value> {
    let id = a.text("id")?;
    let id = id.as_str();
    let chat = a.opt::<String>("chatId")?.unwrap_or_default();
    let chat = chat.as_str();
    let message = a.opt::<String>("messageId")?.unwrap_or_default();
    let message = message.as_str();
    match command {
        "replace_media" => json(
            has(n.edits(), v::EDIT)?
                .replace_media(id, chat, message, a.req("upload")?)
                .await?,
        ),
        "forward_how" => json(
            has(n.forwards(), v::FORWARD)?
                .forward_how(
                    id,
                    &a.text("fromChatId")?,
                    &a.req::<Vec<String>>("messageIds")?,
                    &a.text("toChatId")?,
                    &a.req("how")?,
                )
                .await?,
        ),
        "pinned_messages" => json(
            has(n.message_pins(), v::PIN_MESSAGES)?
                .pinned_messages(id, chat, a.opt::<String>("from")?.as_deref())
                .await?,
        ),
        "unpin_all" => json(
            has(n.message_pins(), v::PIN_MESSAGES)?
                .unpin_all(id, chat)
                .await?,
        ),
        "pin_with_notice" => json(
            has(n.message_pins(), v::PIN_MESSAGES)?
                .pin_with_notice(id, chat, message)
                .await?,
        ),
        "find_messages" => json(
            has(n.search(), v::SEARCH)?
                .find_messages(id, &a.req("query")?)
                .await?,
        ),
        "message_at" => json(
            has(n.jump(), v::JUMP)?
                .message_at(id, chat, a.req("date")?)
                .await?,
        ),
        "poll_voters_page" => json(
            has(n.polls(), v::POLLS)?
                .poll_voters_page(
                    id,
                    chat,
                    message,
                    a.req("optionId")?,
                    a.opt::<String>("from")?.as_deref(),
                )
                .await?,
        ),
        "add_poll_option" => json(
            has(n.polls(), v::POLLS)?
                .add_poll_option(id, chat, message, &a.text("text")?)
                .await?,
        ),
        "press_button" => json(
            has(n.bots(), v::BOTS)?
                .press_button(id, chat, message, &a.text("button")?)
                .await?,
        ),
        "bot_menu" => json(has(n.bots(), v::BOTS)?.bot_menu(id, chat).await?),
        "chat_keyboard" => json(has(n.bots(), v::BOTS)?.chat_keyboard(id, chat).await?),
        "start_bot" => json(
            has(n.bots(), v::BOTS)?
                .start_bot(id, chat, &a.opt::<String>("start")?.unwrap_or_default())
                .await?,
        ),
        "read_by" => json(
            has(n.readers(), v::READ_BY)?
                .read_by(id, chat, message)
                .await?,
        ),
        "link_card" => json(
            has(n.link_cards(), v::LINK_CARD)?
                .link_card(
                    id,
                    chat,
                    &a.text("text")?,
                    &a.opt("choice")?.unwrap_or_default(),
                )
                .await?,
        ),
        "mark_task" => json(
            has(n.checklists(), v::CHECKLISTS)?
                .mark_task(id, chat, message, a.req("task")?, a.req("done")?)
                .await?,
        ),
        "add_task" => json(
            has(n.checklists(), v::CHECKLISTS)?
                .add_task(id, chat, message, &a.text("text")?)
                .await?,
        ),
        "message_effects" => json(
            has(n.effects(), v::MESSAGE_EFFECTS)?
                .message_effects(id)
                .await?,
        ),
        "message_effect" => json(
            has(n.effects(), v::MESSAGE_EFFECTS)?
                .message_effect(id, &a.text("effect")?)
                .await?,
        ),
        "reaction_animation" => json(
            has(n.effects(), v::MESSAGE_EFFECTS)?
                .reaction_animation(id, &a.text("emoji")?)
                .await?,
        ),
        "article" => json(
            has(n.articles(), v::ARTICLES)?
                .article(id, &a.text("url")?)
                .await?,
        ),
        "whole_message" => json(
            has(n.articles(), v::ARTICLES)?
                .whole_message(id, chat, message)
                .await?,
        ),
        other => Err(Error::new(format!("{other} is not a command"))),
    }
}

#[cfg(test)]
mod tests {
    use super::{answer, COMMANDS};
    use crate::testing::{Bare, Everything};
    use serde_json::{json, Map, Value};

    fn args() -> Map<String, Value> {
        let all = json!({
            "id": "b", "chatId": "b:1", "messageId": "1", "fromChatId": "b:1", "toChatId": "b:2",
            "messageIds": ["1"], "how": {"hideSender": true}, "text": "t", "query": {"text": "x"},
            "date": 5, "optionId": 0, "button": "0.0", "task": 1, "done": true, "effect": "1",
            "emoji": "🎲", "url": "https://example.org",
            "upload": {"kind": "photo", "name": "a.jpg", "data": ""},
        });
        match all {
            Value::Object(map) => map,
            _ => unreachable!(),
        }
    }

    /// Every command reaches the trait with the page's arguments: a network
    /// without the capability says so, one with it answers its own way.
    #[tokio::test]
    async fn every_command_reaches_the_trait() {
        for command in COMMANDS {
            let bare = answer(&Bare::default(), command, &args()).await;
            let said = bare.expect("known").expect_err("not on it").to_string();
            assert!(said.starts_with("not on this network"), "{command}: {said}");
            let all = answer(&Everything::default(), command, &args()).await;
            if let Err(error) = all.expect("known") {
                assert!(
                    !error.text().contains("argument") && !error.text().contains("required key"),
                    "{command}: {error}"
                );
            }
        }
        let unknown = answer(&Bare::default(), "messages", &args()).await;
        assert!(unknown.is_none());
    }
}
