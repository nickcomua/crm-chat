//! The commands of the newer capabilities, answered once for every shell:
//! the desktop's dispatcher (`desktop/src/dispatch.rs`) and the website's
//! worker (`crates/telegram-web`) both ask here, with the page's camelCase
//! arguments.

use base64::Engine as _;
use crm_chat_core::{PasswordChange, Proxy, StorageClear};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{Map, Value};

use crate::{vocabulary as v, Error, Network, Result};

/// The commands [`answer`] knows, without a network's prefix. The desktop's
/// `contract.rs` lists them too, as its `build.rs` cannot read this.
pub const COMMANDS: &[&str] = &[
    // Groups and channels (`groups.rs`).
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
    "hide_online",
    // The account's settings (`settings.rs`).
    "devices",
    "end_device",
    "end_other_devices",
    "set_idle_days",
    "own_details",
    "change_details",
    "privacy",
    "set_privacy",
    "blocked",
    "unblock",
    "storage",
    "clear_storage",
    "start_secret_chat",
    "end_secret_chat",
    "chat_key",
    "proxy_kinds",
    "proxies",
    "set_proxies",
    "test_proxy",
    "look_up_proxy",
    "proxy_link",
    "password_state",
    "set_password",
    "set_recovery_email",
    "confirm_recovery_email",
    "forgot_password",
    "recover_password",
    "set_login_email",
    "confirm_login_email",
    "passkeys",
    "remove_passkey",
    "chat_themes",
    "chat_theme",
    "set_chat_theme",
    // Voice messages as text (`speech.rs`).
    "transcribe",
    "speech_allowance",
];

/// The page's arguments.
pub struct Args<'a>(pub &'a Map<String, Value>);

impl Args<'_> {
    fn opt<T: DeserializeOwned>(&self, name: &str) -> Result<Option<T>> {
        match self.0.get(name) {
            None | Some(Value::Null) => Ok(None),
            // What was given stays out of the error: it may be a password.
            Some(value) => serde_json::from_value(value.clone())
                .map(Some)
                .map_err(|_| Error::new(format!("{name} is not what it should be"))),
        }
    }

    fn req<T: DeserializeOwned>(&self, name: &str) -> Result<T> {
        self.opt(name)?
            .ok_or_else(|| Error::new(format!("{name} is missing")))
    }

    fn text(&self, name: &str) -> Result<String> {
        self.req(name)
    }

    fn id(&self) -> Result<String> {
        self.text("id")
    }

    fn chat(&self) -> Result<String> {
        self.text("chatId")
    }
}

fn json<T: Serialize>(value: T) -> Result<Value> {
    serde_json::to_value(value).map_err(|error| Error::new(error.to_string()))
}

fn has<T>(capability: Option<T>, name: &str) -> Result<T> {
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
    let id = &a.id()?;
    let chat = || a.chat();
    let message = || a.text("messageId");
    let devices = || has(n.device_list(), v::DEVICES);
    let details = || has(n.own_profile(), v::OWN_DETAILS);
    let privacy = || has(n.privacy_rules(), v::PRIVACY);
    let blocked = || has(n.blocked_list(), v::BLOCKED_LIST);
    let storage = || has(n.storage_use(), v::STORAGE);
    let secret = || has(n.secret_chats(), v::SECRET_CHATS);
    let proxies = || has(n.through_proxies(), v::PROXY);
    let password = || has(n.account_password(), v::ACCOUNT_PASSWORD);
    let passkeys = || has(n.passkey_list(), v::PASSKEYS);
    let themes = || has(n.chat_looks(), v::CHAT_THEMES);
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
                .write_rule(&a.id()?, &a.chat()?)
                .await?,
        ),
        "set_role" => json(
            has(n.moderation(), v::MODERATION)?
                .set_role(&a.id()?, &a.chat()?, &a.text("user")?, a.req("role")?)
                .await?,
        ),
        "set_refused" => json(
            has(n.moderation(), v::MODERATION)?
                .set_refused(&a.id()?, &a.chat()?, &a.req::<Vec<_>>("refused")?)
                .await?,
        ),
        "set_slow_mode" => json(
            has(n.moderation(), v::MODERATION)?
                .set_slow_mode(&a.id()?, &a.chat()?, a.req("seconds")?)
                .await?,
        ),
        "devices" => json(devices()?.devices(&a.id()?).await?),
        "end_device" => json(devices()?.end_device(&a.id()?, &a.text("device")?).await?),
        "end_other_devices" => json(devices()?.end_other_devices(&a.id()?).await?),
        "set_idle_days" => json(devices()?.set_idle_days(&a.id()?, a.req("days")?).await?),
        "own_details" => json(details()?.own_details(&a.id()?).await?),
        "change_details" => json(
            details()?
                .change_details(&a.id()?, a.req("change")?)
                .await?,
        ),
        "privacy" => json(privacy()?.privacy(&a.id()?).await?),
        "set_privacy" => json(
            privacy()?
                .set_privacy(&a.id()?, a.req("key")?, a.req("rule")?)
                .await?,
        ),
        "blocked" => json(
            blocked()?
                .blocked(&a.id()?, a.opt::<String>("from")?.as_deref())
                .await?,
        ),
        "unblock" => json(blocked()?.unblock(&a.id()?, &a.text("user")?).await?),
        "storage" => json(storage()?.storage(&a.id()?).await?),
        "clear_storage" => json(
            storage()?
                .clear_storage(&a.id()?, &a.req::<StorageClear>("clear")?)
                .await?,
        ),
        "start_secret_chat" => json(
            secret()?
                .start_secret_chat(&a.id()?, &a.text("user")?)
                .await?,
        ),
        "end_secret_chat" => json(secret()?.end_secret_chat(&a.id()?, &a.chat()?).await?),
        "chat_key" => json(
            has(n.chat_keys(), v::CHAT_KEYS)?
                .chat_key(&a.id()?, &a.chat()?)
                .await?,
        ),
        "proxy_kinds" => json(proxies()?.proxy_kinds()),
        "proxies" => json(proxies()?.proxies().await?),
        "set_proxies" => json(proxies()?.set_proxies(a.req("list")?).await?),
        "test_proxy" => json(proxies()?.test_proxy(&a.req::<Proxy>("proxy")?).await?),
        "look_up_proxy" => json(proxies()?.look_up_proxy(&a.text("server")?).await?),
        "proxy_link" => json(proxies()?.proxy_link(&a.text("url")?)),
        "password_state" => json(password()?.password_state(&a.id()?).await?),
        "set_password" => json(
            password()?
                .set_password(&a.id()?, &a.req::<PasswordChange>("change")?)
                .await?,
        ),
        "set_recovery_email" => json(
            password()?
                .set_recovery_email(&a.id()?, &a.text("password")?, &a.text("email")?)
                .await?,
        ),
        "confirm_recovery_email" => json(
            password()?
                .confirm_recovery_email(&a.id()?, a.opt::<String>("code")?.as_deref())
                .await?,
        ),
        "forgot_password" => json(password()?.forgot_password(&a.id()?).await?),
        "recover_password" => json(
            password()?
                .recover_password(
                    &a.id()?,
                    &a.text("code")?,
                    &a.req::<PasswordChange>("change")?,
                )
                .await?,
        ),
        "set_login_email" => json(
            password()?
                .set_login_email(&a.id()?, &a.text("email")?)
                .await?,
        ),
        "confirm_login_email" => json(
            password()?
                .confirm_login_email(&a.id()?, &a.text("code")?)
                .await?,
        ),
        "passkeys" => json(passkeys()?.passkeys(&a.id()?).await?),
        "remove_passkey" => json(
            passkeys()?
                .remove_passkey(&a.id()?, &a.text("passkey")?)
                .await?,
        ),
        "chat_themes" => json(themes()?.chat_themes(&a.id()?).await?),
        "chat_theme" => json(themes()?.chat_theme(&a.id()?, &a.chat()?).await?),
        "set_chat_theme" => json(
            themes()?
                .set_chat_theme(&a.id()?, &a.chat()?, a.opt::<String>("theme")?.as_deref())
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
        "hide_online" => json(
            has(n.online_status(), v::HIDE_ONLINE)?
                .hide_online(&a.id()?, &a.chat()?, a.req("hidden")?)
                .await?,
        ),
        "transcribe" => json(
            has(n.speech(), v::SPEECH_TO_TEXT)?
                .transcribe(&a.id()?, &a.chat()?, &a.text("messageId")?)
                .await?,
        ),
        "speech_allowance" => json(
            has(n.speech(), v::SPEECH_TO_TEXT)?
                .speech_allowance(&a.id()?)
                .await?,
        ),
        _ => Err(Error::new(format!("no such network command: {command}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Bare, Everything};

    fn args(value: Value) -> Map<String, Value> {
        value.as_object().cloned().unwrap_or_default()
    }

    /// Every argument any of the commands takes.
    fn full() -> Map<String, Value> {
        args(serde_json::json!({
            "id": "a", "chatId": "a:1", "messageId": "1", "kind": "mention",
            "query": "", "user": "u", "role": {"_tag": "Member"}, "refused": [],
            "prefix": "", "emoji": "👍", "fileId": 1, "name": "",
            "offset": 0, "length": 1,
            "seconds": 0, "level": "mentions", "hidden": true,
            "keep": true, "text": "", "event": "1", "come": true,
            "thread": {"name": "Lunch"},
            "status": {"kind": "away", "text": ""},
            "gif": {"id": "1", "fileId": 1, "mime": "video/mp4", "width": 1, "height": 1},
            "device": "d", "days": 7,
            "change": {"_tag": "Username", "username": "x", "new": ""},
            "key": "photo", "rule": {"audience": "nobody"}, "clear": {},
            "list": {"proxies": []}, "url": "", "password": "", "email": "",
            "proxy": {"kind": "http", "server": "192.0.2.1", "port": 1},
            "code": "", "passkey": "p", "server": "proxy.example.org",
        }))
    }

    #[tokio::test]
    async fn every_command_is_answered() {
        let network = Everything::default();
        let given = full();
        for command in COMMANDS {
            let answer = answer(&network, command, &given).await.expect(command);
            if let Err(error) = answer {
                let text = error.to_string();
                assert!(!text.contains("missing"), "{command}: {text}");
                assert!(!text.contains("should be"), "{command}: {text}");
                assert!(!text.contains("no such"), "{command}: {text}");
            }
        }
        assert!(answer(&network, "messages", &given).await.is_none());
    }

    #[tokio::test]
    async fn a_network_without_them_says_so() {
        let given = full();
        for command in COMMANDS {
            let answer = answer(&Bare::default(), command, &given)
                .await
                .expect(command);
            let error = answer.expect_err(command).to_string();
            assert!(
                error.starts_with("not on this network"),
                "{command}: {error}"
            );
        }
    }

    #[tokio::test]
    async fn a_missing_argument_is_named() {
        let mut args = full();
        args.remove("query");
        let answer = answer(&Everything::default(), "mentionable", &args).await;
        let error = answer.expect("a command").expect_err("missing");
        assert!(error.to_string().contains("query"), "{error}");
    }

    #[tokio::test]
    async fn an_argument_that_is_wrong_is_not_repeated() {
        let given = args(serde_json::json!({"id": "a", "change": {"new": ["hidden"]}}));
        let answer = answer(&Everything::default(), "set_password", &given).await;
        let error = answer.expect("a command").expect_err("wrong").to_string();
        assert!(!error.contains("hidden"), "{error}");
    }
}
