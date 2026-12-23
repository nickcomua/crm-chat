//! The commands of the newer capabilities, answered once for every shell:
//! the desktop's dispatcher (`desktop/src/dispatch.rs`) and the website's
//! worker (`crates/telegram-web`) both ask here, with the page's camelCase
//! arguments.

use base64::Engine as _;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{Map, Value};

use crate::{vocabulary as v, Error, Network, Result};

/// The commands [`answer`] knows, without a network's prefix. The desktop's
/// `contract.rs` lists them too, as its `build.rs` cannot read this.
pub const COMMANDS: &[&str] = &[
    "own_name_in",
    "set_own_name_in",
    "write_rule",
    "set_role",
    "set_refused",
    "set_slow_mode",
    // The chat view.
    "unseen",
    "see_all",
    "mentionable",
    "hashtags",
    "who_reacted",
    "quick_reaction",
    "set_quick_reaction",
    "file_piece",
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
    "transcribe",
    "speech_allowance",
];

/// The page's arguments.
pub struct Args<'a>(pub &'a Map<String, Value>);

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

fn json<T: Serialize>(value: T) -> Result<Value> {
    serde_json::to_value(value).map_err(|error| Error::new(error.to_string()))
}

fn has<'a, T: ?Sized>(capability: Option<&'a T>, name: &str) -> Result<&'a T> {
    capability.ok_or_else(|| Error::unsupported(name))
}

/// Calls the trait for `command`; `None` when it is none of [`COMMANDS`].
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
    let id = &a.text("id")?;
    let chat = || a.text("chatId");
    let message = || a.text("messageId");
    match command {
        "own_name_in" => json(
            has(n.own_names(), v::OWN_NAMES)?
                .own_name_in(id, &chat()?)
                .await?,
        ),
        "set_own_name_in" => json(
            has(n.own_names(), v::OWN_NAMES)?
                .set_own_name_in(id, &chat()?, &a.text("name")?)
                .await?,
        ),
        "write_rule" => json(
            has(n.write_rules(), v::WRITE_RULES)?
                .write_rule(id, &chat()?)
                .await?,
        ),
        "set_role" => json(
            has(n.moderation(), v::MODERATION)?
                .set_role(id, &chat()?, &a.text("user")?, a.req("role")?)
                .await?,
        ),
        "set_refused" => json(
            has(n.moderation(), v::MODERATION)?
                .set_refused(id, &chat()?, &a.req::<Vec<_>>("refused")?)
                .await?,
        ),
        "set_slow_mode" => json(
            has(n.moderation(), v::MODERATION)?
                .set_slow_mode(id, &chat()?, a.req("seconds")?)
                .await?,
        ),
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
        // For a page that plays by itself what comes (the website's media
        // worker). The apps' own servers ask the trait.
        "file_piece" => {
            let piece = has(n.streaming(), v::STREAMING)?
                .file_piece(id, a.req("fileId")?, a.req("offset")?, a.req("length")?)
                .await?;
            let data = base64::engine::general_purpose::STANDARD.encode(&piece.bytes);
            Ok(serde_json::json!({ "data": data, "total": piece.total }))
        }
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
        "transcribe" => json(
            has(n.speech(), v::SPEECH_TO_TEXT)?
                .transcribe(id, &chat()?, &a.text("messageId")?)
                .await?,
        ),
        "speech_allowance" => json(
            has(n.speech(), v::SPEECH_TO_TEXT)?
                .speech_allowance(id)
                .await?,
        ),
        _ => Err(Error::new(format!("no such network command: {command}"))),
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
            "query": "", "user": "u", "role": {"_tag": "Member"}, "refused": [],
            "prefix": "", "emoji": "👍", "fileId": 1,
            "seconds": 3600, "level": "mentions",
            "keep": true, "text": "", "event": "1", "come": true,
            "thread": {"name": "Lunch"},
            "status": {"kind": "away", "text": ""},
            "gif": {"id": "1", "fileId": 1, "mime": "video/mp4", "width": 1, "height": 1},
        });
        args.as_object().expect("an object").clone()
    }

    #[tokio::test]
    async fn every_command_reaches_its_capability() {
        for command in COMMANDS {
            let without = answer(&Bare::default(), command, &full()).await;
            let error = without.expect("a command").expect_err("unsupported");
            assert!(
                error.to_string().contains("not on this network"),
                "{command}: {error}"
            );
            // `Everything` has them all, and answers its own error at most.
            if let Err(error) = answer(&Everything::default(), command, &full())
                .await
                .expect("a command")
            {
                assert_eq!(error.to_string(), "not in this test network", "{command}");
            }
        }
        let none = answer(&Everything::default(), "messages", &full()).await;
        assert!(none.is_none());
    }

    #[tokio::test]
    async fn a_missing_argument_is_named() {
        let mut args = full();
        args.remove("query");
        let answer = answer(&Everything::default(), "mentionable", &args).await;
        let error = answer.expect("a command").expect_err("missing");
        assert!(error.to_string().contains("query"), "{error}");
    }
}
