//! The page's commands for the capabilities of [`chat_view`](crate::chat_view),
//! once for every shell: the desktop's dispatcher and the website's client
//! hand over what they do not know themselves.
//!
//! A command here is a name of the contract (`desktop/src/contract.rs`)
//! with the page's camelCase arguments; it answers the trait's answer as
//! JSON, or `Error::unsupported` on a network without the capability.

use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::{vocabulary as v, Error, Network, Result};

/// The commands [`call`] answers.
pub const COMMANDS: &[&str] = &[
    "unseen",
    "see_all",
    "mentionable",
    "hashtags",
    "who_reacted",
    "quick_reaction",
    "set_quick_reaction",
    "stop_streaming",
    "video_qualities",
    "saved_gifs",
    "save_gif",
    "unsave_gif",
    "search_gifs",
    "send_gif",
    "mute_for",
    "notice_level",
    "set_notice_level",
    "emoji_packs",
    "status_text",
    "own_status",
    "set_own_status",
    "mentions_of_me",
    "drop_mention",
    "kept_messages",
    "keep_message",
    "person_note",
    "set_person_note",
    "group_events",
    "join_event",
    "start_thread",
];

struct Args<'a>(&'a Map<String, Value>);

impl Args<'_> {
    fn opt<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        match self.0.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(value) => serde_json::from_value(value.clone())
                .map(Some)
                .map_err(|error| Error::new(format!("invalid argument {key}: {error}"))),
        }
    }

    fn req<T: DeserializeOwned>(&self, key: &str) -> Result<T> {
        self.opt(key)?
            .ok_or_else(|| Error::new(format!("missing required key {key}")))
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

/// Answers one of [`COMMANDS`]; `None` for any other name.
pub async fn call<N: Network + ?Sized>(
    network: &N,
    command: &str,
    args: &Map<String, Value>,
) -> Option<Result<Value>> {
    if !COMMANDS.contains(&command) {
        return None;
    }
    Some(answer(network, command, &Args(args)).await)
}

async fn answer<N: Network + ?Sized>(n: &N, command: &str, a: &Args<'_>) -> Result<Value> {
    let id = &a.text("id")?;
    let chat = || a.text("chatId");
    let message = || a.text("messageId");
    match command {
        "unseen" => {
            let kind = a.req("kind")?;
            json(
                has(n.unseen_marks(), v::UNSEEN_MENTIONS)?
                    .unseen(id, &chat()?, kind)
                    .await?,
            )
        }
        "see_all" => {
            let kind = a.req("kind")?;
            json(
                has(n.unseen_marks(), v::UNSEEN_MENTIONS)?
                    .see_all(id, &chat()?, kind)
                    .await?,
            )
        }
        "mentionable" => json(
            has(n.name_people(), v::SUGGEST_MENTIONS)?
                .mentionable(id, &chat()?, &a.text("query")?)
                .await?,
        ),
        "hashtags" => json(
            has(n.known_hashtags(), v::HASHTAGS)?
                .hashtags(id, &a.text("prefix")?)
                .await?,
        ),
        "who_reacted" => json(
            has(n.reactors(), v::WHO_REACTED)?
                .who_reacted(
                    id,
                    &chat()?,
                    &message()?,
                    a.opt::<String>("emoji")?.as_deref(),
                    a.opt::<String>("from")?.as_deref(),
                )
                .await?,
        ),
        "quick_reaction" => json(
            has(n.quick_react(), v::QUICK_REACTION)?
                .quick_reaction(id)
                .await?,
        ),
        "set_quick_reaction" => json(
            has(n.quick_react(), v::QUICK_REACTION)?
                .set_quick_reaction(id, &a.text("emoji")?)
                .await?,
        ),
        "stop_streaming" => json(
            has(n.streaming(), v::STREAMING)?
                .stop_streaming(id, a.req("fileId")?)
                .await?,
        ),
        "video_qualities" => json(
            has(n.streaming(), v::STREAMING)?
                .video_qualities(id, &chat()?, &message()?)
                .await?,
        ),
        "saved_gifs" => json(has(n.gifs(), v::GIFS)?.saved_gifs(id).await?),
        "save_gif" => json(
            has(n.gifs(), v::GIFS)?
                .save_gif(id, &chat()?, &message()?)
                .await?,
        ),
        "unsave_gif" => json(
            has(n.gifs(), v::GIFS)?
                .unsave_gif(id, &a.req("gif")?)
                .await?,
        ),
        "search_gifs" => json(
            has(n.gifs(), v::GIFS)?
                .search_gifs(id, &a.text("query")?, a.opt::<String>("from")?.as_deref())
                .await?,
        ),
        "send_gif" => json(
            has(n.gifs(), v::GIFS)?
                .send_gif(
                    id,
                    &chat()?,
                    &a.req("gif")?,
                    a.opt::<String>("replyTo")?.as_deref(),
                    &a.opt("options")?.unwrap_or_default(),
                )
                .await?,
        ),
        "mute_for" => json(
            has(n.mute(), v::MUTE_FOR)?
                .mute_for(id, &chat()?, a.req("seconds")?)
                .await?,
        ),
        "notice_level" => json(
            has(n.mute(), v::NOTICE_LEVELS)?
                .notice_level(id, &chat()?)
                .await?,
        ),
        "set_notice_level" => json(
            has(n.mute(), v::NOTICE_LEVELS)?
                .set_notice_level(id, &chat()?, a.req("level")?)
                .await?,
        ),
        "emoji_packs" => json(
            has(n.custom_emojis(), v::EMOJI_PACKS)?
                .emoji_packs(id, &chat()?)
                .await?,
        ),
        "status_text" => json(
            has(n.online_status(), v::PRESENCE)?
                .status_text(id, &chat()?)
                .await?,
        ),
        "own_status" => json(
            has(n.online_status(), v::OWN_STATUS)?
                .own_status(id)
                .await?,
        ),
        "set_own_status" => json(
            has(n.online_status(), v::OWN_STATUS)?
                .set_own_status(id, &a.req("status")?)
                .await?,
        ),
        "mentions_of_me" => json(
            has(n.mentions_inbox(), v::MENTIONS_INBOX)?
                .mentions_of_me(id, a.opt::<String>("from")?.as_deref())
                .await?,
        ),
        "drop_mention" => json(
            has(n.mentions_inbox(), v::MENTIONS_INBOX)?
                .drop_mention(id, &message()?)
                .await?,
        ),
        "kept_messages" => json(
            has(n.kept(), v::KEEP_MESSAGES)?
                .kept_messages(id, a.opt::<String>("from")?.as_deref())
                .await?,
        ),
        "keep_message" => json(
            has(n.kept(), v::KEEP_MESSAGES)?
                .keep_message(id, &chat()?, &message()?, a.req("keep")?)
                .await?,
        ),
        "person_note" => json(
            has(n.person_notes(), v::PERSON_NOTES)?
                .person_note(id, &a.text("user")?)
                .await?,
        ),
        "set_person_note" => json(
            has(n.person_notes(), v::PERSON_NOTES)?
                .set_person_note(id, &a.text("user")?, &a.text("text")?)
                .await?,
        ),
        "group_events" => json(
            has(n.events(), v::GROUP_EVENTS)?
                .group_events(id, &chat()?)
                .await?,
        ),
        "join_event" => json(
            has(n.events(), v::GROUP_EVENTS)?
                .join_event(id, &chat()?, &a.text("event")?, a.req("come")?)
                .await?,
        ),
        "start_thread" => json(
            has(n.forums(), v::START_THREADS)?
                .start_thread(id, &chat()?, &a.req("thread")?)
                .await?,
        ),
        other => Err(Error::new(format!("{other} is not a command here"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Bare, Everything};

    /// Every argument any of the commands takes.
    fn full() -> Map<String, Value> {
        let args = serde_json::json!({
            "id": "a", "chatId": "a:1", "messageId": "1", "kind": "mention",
            "query": "", "prefix": "", "emoji": "👍", "fileId": 1,
            "seconds": 3600, "level": "mentions",
            "keep": true, "user": "b", "text": "", "event": "1", "come": true,
            "thread": {"name": "Lunch"},
            "status": {"kind": "away", "text": ""},
            "gif": {"id": "1", "fileId": 1, "mime": "video/mp4", "width": 1, "height": 1},
        });
        args.as_object().expect("an object").clone()
    }

    #[tokio::test]
    async fn every_command_reaches_its_capability() {
        for command in COMMANDS {
            let without = call(&Bare::default(), command, &full()).await;
            let error = without.expect("a command").expect_err("unsupported");
            assert!(
                error.to_string().contains("not on this network"),
                "{command}: {error}"
            );
            // `Everything` has them all, and answers its own error at most.
            if let Err(error) = call(&Everything::default(), command, &full())
                .await
                .expect("a command")
            {
                assert_eq!(error.to_string(), "not in this test network", "{command}");
            }
        }
        let none = call(&Everything::default(), "messages", &full()).await;
        assert!(none.is_none());
    }

    #[tokio::test]
    async fn a_missing_argument_is_named() {
        let mut args = full();
        args.remove("query");
        let answer = call(&Everything::default(), "mentionable", &args).await;
        let error = answer.expect("a command").expect_err("missing");
        assert!(error.to_string().contains("query"), "{error}");
    }
}
