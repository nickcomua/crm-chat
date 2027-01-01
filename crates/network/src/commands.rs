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
    "read_privately",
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
    "person_named",
    "person_note",
    "set_person_note",
    "group_events",
    "join_event",
    "make_event",
    "community_of",
    "make_community",
    "put_in_community",
    "take_out_of_community",
    "make_community_group",
    "join_community_group",
    "end_community",
    "quick_replies",
    "save_quick_reply",
    "delete_quick_reply",
    "start_thread",
    "hide_online",
    // Stories of one's own (`people.rs`).
    "story_audience",
    "post_story",
    "delete_story",
    "story_viewers",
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
    "report_spam",
    "top_people",
    "spam_chats",
    "not_spam",
    "push_state",
    "new_chat_timer",
    "set_new_chat_timer",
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
    // Sending and reading messages (`capabilities.rs`, `extras.rs`).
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
    "run_command",
    "read_by",
    "set_starred",
    "starred",
    "link_card",
    "mark_task",
    "add_task",
    "message_effects",
    "message_effect",
    "reaction_animation",
    "article",
    "whole_message",
    // Voice messages as text (`speech.rs`).
    "transcribe",
    "speech_allowance",
    "create_chat",
    "add_member",
    "invite_member",
    "create_topic",
    "group_rules",
    "members",
    "own_role",
    "set_title",
    "edit_rule",
    "set_description",
    "set_public_name",
    "invite_links",
    "make_link",
    "change_link",
    "end_link",
    "join_asks",
    "answer_ask",
    "set_tag",
    "admin_log",
    "clear_rule",
    "clear_history",
    "folder_rules",
    "save_folder",
    "delete_folder",
    "order_folders",
    "folder_link",
    "common_groups",
    "similar_channels",
    "order_pinned",
    "topic_icons",
    "edit_topic",
    "set_topic_closed",
    "set_topic_pinned",
    "set_topic_muted",
    "new_forum",
    "forum_rule",
    "new_topic",
    "delete_topic",
    "topic_groups",
    "new_topic_group",
    "rename_topic_group",
    "delete_topic_group",
    "count_online",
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

    fn message(&self) -> Result<String> {
        self.text("messageId")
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
    let devices = || has(n.device_list(), v::DEVICES);
    let details = || has(n.own_profile(), v::OWN_DETAILS);
    let privacy = || has(n.privacy_rules(), v::PRIVACY);
    let blocked = || has(n.blocked_list(), v::BLOCKED_LIST);
    let spam = || has(n.spam_reports(), v::REPORT_SPAM);
    let timers = || {
        let auto = n.auto_delete().filter(|auto| auto.new_chats());
        has(auto, v::NEW_CHAT_TIMER)
    };
    let storage = || has(n.storage_use(), v::STORAGE);
    let secret = || has(n.secret_chats(), v::SECRET_CHATS);
    let proxies = || has(n.through_proxies(), v::PROXY);
    let password = || has(n.account_password(), v::ACCOUNT_PASSWORD);
    let passkeys = || has(n.passkey_list(), v::PASSKEYS);
    let themes = || has(n.chat_looks(), v::CHAT_THEMES);
    match command {
        "own_name_in" => json(
            has(n.own_names(), v::OWN_NAMES)?
                .own_name_in(&a.id()?, &a.chat()?)
                .await?,
        ),
        "set_own_name_in" => json(
            has(n.own_names(), v::OWN_NAMES)?
                .set_own_name_in(&a.id()?, &a.chat()?, &a.text("name")?)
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
        "top_people" => {
            let top = has(n.top_people_of(), v::TOP_PEOPLE)?;
            json(top.top_people(&a.id()?).await?)
        }
        "report_spam" => json(spam()?.report_spam(&a.id()?, &a.text("chatId")?).await?),
        "spam_chats" => json(spam()?.spam_chats(&a.id()?).await?),
        "not_spam" => json(spam()?.not_spam(&a.id()?, &a.text("chatId")?).await?),
        "push_state" if !n.pushes() => Err(Error::unsupported(v::PUSH)),
        "push_state" => json(n.push_state(&a.id()?).await?),
        "new_chat_timer" => json(timers()?.new_chat_timer(&a.id()?).await?),
        "set_new_chat_timer" => json(
            timers()?
                .set_new_chat_timer(&a.id()?, a.req("seconds")?)
                .await?,
        ),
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
        "replace_media" => json(
            has(n.edits(), v::EDIT)?
                .replace_media(&a.id()?, &a.chat()?, &a.message()?, a.req("upload")?)
                .await?,
        ),
        "forward_how" => json(
            has(n.forwards(), v::FORWARD)?
                .forward_how(
                    &a.id()?,
                    &a.text("fromChatId")?,
                    &a.req::<Vec<String>>("messageIds")?,
                    &a.text("toChatId")?,
                    &a.req("how")?,
                )
                .await?,
        ),
        "pinned_messages" => json(
            has(n.message_pins(), v::PIN_MESSAGES)?
                .pinned_messages(&a.id()?, &a.chat()?, a.opt::<String>("from")?.as_deref())
                .await?,
        ),
        "unpin_all" => json(
            has(n.message_pins(), v::PIN_MESSAGES)?
                .unpin_all(&a.id()?, &a.chat()?)
                .await?,
        ),
        "pin_with_notice" => json(
            has(n.message_pins(), v::PIN_MESSAGES)?
                .pin_with_notice(&a.id()?, &a.chat()?, &a.message()?)
                .await?,
        ),
        "find_messages" => json(
            has(n.search(), v::SEARCH)?
                .find_messages(&a.id()?, &a.req("query")?)
                .await?,
        ),
        "message_at" => json(
            has(n.jump(), v::JUMP)?
                .message_at(&a.id()?, &a.chat()?, a.req("date")?)
                .await?,
        ),
        "poll_voters_page" => json(
            has(n.polls(), v::POLLS)?
                .poll_voters_page(
                    &a.id()?,
                    &a.chat()?,
                    &a.message()?,
                    a.req("optionId")?,
                    a.opt::<String>("from")?.as_deref(),
                )
                .await?,
        ),
        "add_poll_option" => json(
            has(n.polls(), v::POLLS)?
                .add_poll_option(&a.id()?, &a.chat()?, &a.message()?, &a.text("text")?)
                .await?,
        ),
        "press_button" => json(
            has(n.bots(), v::BOTS)?
                .press_button(&a.id()?, &a.chat()?, &a.message()?, &a.text("button")?)
                .await?,
        ),
        "bot_menu" => json(
            has(n.bots(), v::BOTS)?
                .bot_menu(&a.id()?, &a.chat()?)
                .await?,
        ),
        "chat_keyboard" => json(
            has(n.bots(), v::BOTS)?
                .chat_keyboard(&a.id()?, &a.chat()?)
                .await?,
        ),
        "start_bot" => json(
            has(n.bots(), v::BOTS)?
                .start_bot(
                    &a.id()?,
                    &a.chat()?,
                    &a.opt::<String>("start")?.unwrap_or_default(),
                )
                .await?,
        ),
        "run_command" => json(
            has(n.bots(), v::RUN_COMMANDS)?
                .run_command(&a.id()?, &a.chat()?, &a.text("text")?)
                .await?,
        ),
        "read_by" => json(
            has(n.readers(), v::READ_BY)?
                .read_by(&a.id()?, &a.chat()?, &a.message()?)
                .await?,
        ),
        "set_starred" => json(
            has(n.stars(), v::STAR_MESSAGES)?
                .set_starred(&a.id()?, &a.chat()?, &a.message()?, a.req("starred")?)
                .await?,
        ),
        "starred" => json(has(n.stars(), v::STAR_MESSAGES)?.starred(&a.id()?).await?),
        "link_card" => json(
            has(n.link_cards(), v::LINK_CARD)?
                .link_card(
                    &a.id()?,
                    &a.chat()?,
                    &a.text("text")?,
                    &a.opt("choice")?.unwrap_or_default(),
                )
                .await?,
        ),
        "mark_task" => json(
            has(n.checklists(), v::CHECKLISTS)?
                .mark_task(
                    &a.id()?,
                    &a.chat()?,
                    &a.message()?,
                    a.req("task")?,
                    a.req("done")?,
                )
                .await?,
        ),
        "add_task" => json(
            has(n.checklists(), v::CHECKLISTS)?
                .add_task(&a.id()?, &a.chat()?, &a.message()?, &a.text("text")?)
                .await?,
        ),
        "message_effects" => json(
            has(n.effects(), v::MESSAGE_EFFECTS)?
                .message_effects(&a.id()?)
                .await?,
        ),
        "message_effect" => json(
            has(n.effects(), v::MESSAGE_EFFECTS)?
                .message_effect(&a.id()?, &a.text("effect")?)
                .await?,
        ),
        "reaction_animation" => json(
            has(n.effects(), v::MESSAGE_EFFECTS)?
                .reaction_animation(&a.id()?, &a.text("emoji")?)
                .await?,
        ),
        "article" => json(
            has(n.articles(), v::ARTICLES)?
                .article(&a.id()?, &a.text("url")?)
                .await?,
        ),
        "whole_message" => json(
            has(n.articles(), v::ARTICLES)?
                .whole_message(&a.id()?, &a.chat()?, &a.message()?)
                .await?,
        ),
        "unseen" => json(
            has(n.unseen_marks(), v::UNSEEN_MENTIONS)?
                .unseen(&a.id()?, &a.chat()?, a.req("kind")?)
                .await?,
        ),
        "see_all" => json(
            has(n.unseen_marks(), v::UNSEEN_MENTIONS)?
                .see_all(&a.id()?, &a.chat()?, a.req("kind")?)
                .await?,
        ),
        "read_privately" => json(
            has(n.private_reading(), v::PRIVATE_READING)?
                .read_privately(&a.id()?, &a.chat()?, &a.req::<Vec<String>>("messageIds")?)
                .await?,
        ),
        "mentionable" => json(
            has(n.name_people(), v::SUGGEST_MENTIONS)?
                .mentionable(&a.id()?, &a.chat()?, &a.text("query")?)
                .await?,
        ),
        "hashtags" => json(
            has(n.known_hashtags(), v::HASHTAGS)?
                .hashtags(&a.id()?, &a.text("prefix")?)
                .await?,
        ),
        "who_reacted" => json(
            has(n.reactors(), v::WHO_REACTED)?
                .who_reacted(
                    &a.id()?,
                    &a.chat()?,
                    &a.text("messageId")?,
                    a.opt::<String>("emoji")?.as_deref(),
                    a.opt::<String>("from")?.as_deref(),
                )
                .await?,
        ),
        "quick_reaction" => json(
            has(n.quick_react(), v::QUICK_REACTION)?
                .quick_reaction(&a.id()?)
                .await?,
        ),
        "set_quick_reaction" => json(
            has(n.quick_react(), v::QUICK_REACTION)?
                .set_quick_reaction(&a.id()?, &a.text("emoji")?)
                .await?,
        ),
        // For a page that plays by itself what comes (the website's media
        // worker). The apps' own servers ask the trait.
        "file_piece" => {
            let piece = has(n.streaming(), v::STREAMING)?
                .file_piece(
                    &a.id()?,
                    a.req("fileId")?,
                    a.req("offset")?,
                    a.req("length")?,
                )
                .await?;
            let data = base64::engine::general_purpose::STANDARD.encode(&piece.bytes);
            Ok(serde_json::json!({ "data": data, "total": piece.total }))
        }
        "stop_streaming" => json(
            has(n.streaming(), v::STREAMING)?
                .stop_streaming(&a.id()?, a.req("fileId")?)
                .await?,
        ),
        "video_qualities" => json(
            has(n.streaming(), v::STREAMING)?
                .video_qualities(&a.id()?, &a.chat()?, &a.text("messageId")?)
                .await?,
        ),
        "saved_gifs" => json(has(n.gifs(), v::GIFS)?.saved_gifs(&a.id()?).await?),
        "save_gif" => json(
            has(n.gifs(), v::GIFS)?
                .save_gif(&a.id()?, &a.chat()?, &a.text("messageId")?)
                .await?,
        ),
        "unsave_gif" => json(
            has(n.gifs(), v::GIFS)?
                .unsave_gif(&a.id()?, &a.req("gif")?)
                .await?,
        ),
        "search_gifs" => json(
            has(n.gifs(), v::GIFS)?
                .search_gifs(
                    &a.id()?,
                    &a.text("query")?,
                    a.opt::<String>("from")?.as_deref(),
                )
                .await?,
        ),
        "send_gif" => json(
            has(n.gifs(), v::GIFS)?
                .send_gif(
                    &a.id()?,
                    &a.chat()?,
                    &a.req("gif")?,
                    a.opt::<String>("replyTo")?.as_deref(),
                    &a.opt("options")?.unwrap_or_default(),
                )
                .await?,
        ),
        "mute_for" => json(
            has(n.mute(), v::MUTE_FOR)?
                .mute_for(&a.id()?, &a.chat()?, a.req("seconds")?)
                .await?,
        ),
        "notice_level" => json(
            has(n.mute(), v::NOTICE_LEVELS)?
                .notice_level(&a.id()?, &a.chat()?)
                .await?,
        ),
        "set_notice_level" => json(
            has(n.mute(), v::NOTICE_LEVELS)?
                .set_notice_level(&a.id()?, &a.chat()?, a.req("level")?)
                .await?,
        ),
        "emoji_packs" => json(
            has(n.custom_emojis(), v::EMOJI_PACKS)?
                .emoji_packs(&a.id()?, &a.chat()?)
                .await?,
        ),
        "status_text" => json(
            has(n.online_status(), v::PRESENCE)?
                .status_text(&a.id()?, &a.chat()?)
                .await?,
        ),
        "own_status" => json(
            // Or a line only (`ownNote`), which has no kind.
            has(n.online_status(), v::OWN_STATUS)?
                .own_status(&a.id()?)
                .await?,
        ),
        "set_own_status" => json(
            has(n.online_status(), v::OWN_STATUS)?
                .set_own_status(&a.id()?, &a.req("status")?)
                .await?,
        ),
        "mentions_of_me" => json(
            has(n.mentions_inbox(), v::MENTIONS_INBOX)?
                .mentions_of_me(&a.id()?, a.opt::<String>("from")?.as_deref())
                .await?,
        ),
        "drop_mention" => json(
            has(n.mentions_inbox(), v::MENTIONS_INBOX)?
                .drop_mention(&a.id()?, &a.message()?)
                .await?,
        ),
        "kept_messages" => json(
            has(n.kept(), v::KEEP_MESSAGES)?
                .kept_messages(&a.id()?, a.opt::<String>("from")?.as_deref())
                .await?,
        ),
        "keep_message" => json(
            has(n.kept(), v::KEEP_MESSAGES)?
                .keep_message(&a.id()?, &a.chat()?, &a.message()?, a.req("keep")?)
                .await?,
        ),
        // Whoever a name is: a message's sender, a reader, a member. Their
        // id comes as a `Sender::id` or a `Person::user`, whichever the page
        // has.
        "person_named" => {
            let people = has(n.people(), v::PEOPLE)?;
            let who = a.text("user")?;
            let user = who.strip_prefix("user:").unwrap_or(&who);
            json(people.person(&a.id()?, user).await?)
        }
        "person_note" => json(
            has(n.person_notes(), v::PERSON_NOTES)?
                .person_note(&a.id()?, &a.text("user")?)
                .await?,
        ),
        "set_person_note" => json(
            has(n.person_notes(), v::PERSON_NOTES)?
                .set_person_note(&a.id()?, &a.text("user")?, &a.text("text")?)
                .await?,
        ),
        "group_events" => json(
            has(n.events(), v::GROUP_EVENTS)?
                .group_events(&a.id()?, &a.chat()?)
                .await?,
        ),
        "join_event" => json(
            has(n.events(), v::GROUP_EVENTS)?
                .join_event(&a.id()?, &a.chat()?, &a.text("event")?, a.req("come")?)
                .await?,
        ),
        "make_event" => json(
            has(n.events(), v::MAKE_EVENTS)?
                .make_event(&a.id()?, &a.chat()?, &a.req("plan")?)
                .await?,
        ),
        "community_of" => json(
            has(n.communities(), v::COMMUNITIES)?
                .community_of(&a.id()?, &a.chat()?)
                .await?,
        ),
        "make_community" => json(
            has(n.communities(), v::COMMUNITIES)?
                .make_community(
                    &a.id()?,
                    &a.chat()?,
                    &a.text("title")?,
                    &a.opt::<String>("description")?.unwrap_or_default(),
                )
                .await?,
        ),
        "put_in_community" => json(
            has(n.communities(), v::COMMUNITIES)?
                .put_in_community(&a.id()?, &a.chat()?, &a.text("community")?)
                .await?,
        ),
        "take_out_of_community" => json(
            has(n.communities(), v::COMMUNITIES)?
                .take_out_of_community(&a.id()?, &a.chat()?)
                .await?,
        ),
        "make_community_group" => json(
            has(n.communities(), v::COMMUNITIES)?
                .make_community_group(&a.id()?, &a.chat()?, &a.text("title")?)
                .await?,
        ),
        "join_community_group" => json(
            has(n.communities(), v::COMMUNITIES)?
                .join_community_group(&a.id()?, &a.chat()?, &a.text("group")?)
                .await?,
        ),
        "end_community" => json(
            has(n.communities(), v::COMMUNITIES)?
                .end_community(&a.id()?, &a.chat()?)
                .await?,
        ),
        "quick_replies" => json(
            has(n.keeps_replies(), v::QUICK_REPLIES)?
                .quick_replies(&a.id()?)
                .await?,
        ),
        "save_quick_reply" => json(
            has(n.keeps_replies(), v::QUICK_REPLIES)?
                .save_quick_reply(&a.id()?, &a.req("quickReply")?)
                .await?,
        ),
        "delete_quick_reply" => json(
            has(n.keeps_replies(), v::QUICK_REPLIES)?
                .delete_quick_reply(&a.id()?, &a.text("replyId")?)
                .await?,
        ),
        "start_thread" => json(
            has(n.forums(), v::START_THREADS)?
                .start_thread(&a.id()?, &a.chat()?, &a.req("thread")?)
                .await?,
        ),
        "hide_online" => json(
            has(n.online_status(), v::HIDE_ONLINE)?
                .hide_online(&a.id()?, &a.chat()?, a.req("hidden")?)
                .await?,
        ),
        "transcribe" => json(
            has(n.speech(), v::SPEECH_TO_TEXT)?
                .transcribe(&a.id()?, &a.chat()?, &a.message()?)
                .await?,
        ),
        "speech_allowance" => json(
            has(n.speech(), v::SPEECH_TO_TEXT)?
                .speech_allowance(&a.id()?)
                .await?,
        ),
        "create_chat" => json(
            has(n.joining(), v::JOIN)?
                .create_chat(
                    &a.id()?,
                    &a.text("title")?,
                    &a.opt::<String>("description")?.unwrap_or_default(),
                    a.opt("channel")?.unwrap_or(false),
                )
                .await?,
        ),
        "add_member" => {
            match n.joining() {
                Some(joining) => {
                    joining
                        .add_member(&a.id()?, &a.chat()?, &a.text("userId")?)
                        .await?
                }
                None => {
                    has(n.group_admin(), v::GROUP_ADMIN)?
                        .add_to_group(&a.id()?, &a.chat()?, &a.text("userId")?)
                        .await?
                }
            }
            json(())
        }
        "invite_member" => json(
            has(n.joining(), v::INVITE_MEMBERS)?
                .invite_member(&a.id()?, &a.chat()?, &a.text("userId")?)
                .await?,
        ),
        "create_topic" => json(
            has(n.forums(), v::FORUMS)?
                .create_topic(&a.id()?, &a.chat()?, &a.text("name")?)
                .await?,
        ),
        "group_rules" => json(
            has(n.moderation(), v::MODERATION)?
                .group_rules(&a.id()?, &a.chat()?)
                .await?,
        ),
        "members" => json(
            has(n.members_of(), v::MEMBERS)?
                .members(
                    &a.id()?,
                    &a.chat()?,
                    a.opt("filter")?.unwrap_or_default(),
                    &a.opt::<String>("query")?.unwrap_or_default(),
                    a.opt::<String>("next")?.as_deref(),
                )
                .await?,
        ),
        "own_role" => json(
            has(n.members_of(), v::MEMBERS)?
                .own_role(&a.id()?, &a.chat()?)
                .await?,
        ),
        "set_title" => json(
            has(n.edit_chat(), v::EDIT_CHAT)?
                .set_title(&a.id()?, &a.chat()?, &a.text("title")?)
                .await?,
        ),
        "edit_rule" => json(
            has(n.edit_chat(), v::EDIT_CHAT)?
                .edit_rule(&a.id()?, &a.chat()?)
                .await?,
        ),
        "set_description" => json(
            has(n.profiles(), v::PROFILE)?
                .set_description(&a.id()?, &a.chat()?, &a.text("text")?)
                .await?,
        ),
        "set_public_name" => json(
            has(n.joining(), v::JOIN)?
                .set_public_name(&a.id()?, &a.chat()?, &a.text("name")?)
                .await?,
        ),
        "invite_links" => json(
            has(n.invites(), v::INVITE_LINKS)?
                .invite_links(&a.id()?, &a.chat()?)
                .await?,
        ),
        "make_link" => json(
            has(n.invites(), v::INVITE_LINKS)?
                .make_link(&a.id()?, &a.chat()?, &a.req("rules")?)
                .await?,
        ),
        "change_link" => json(
            has(n.invites(), v::INVITE_LINKS)?
                .change_link(&a.id()?, &a.chat()?, &a.text("link")?, &a.req("rules")?)
                .await?,
        ),
        "end_link" => json(
            has(n.invites(), v::INVITE_LINKS)?
                .end_link(&a.id()?, &a.chat()?, &a.text("link")?)
                .await?,
        ),
        "join_asks" => json(
            has(n.invites(), v::INVITE_LINKS)?
                .join_asks(&a.id()?, &a.chat()?)
                .await?,
        ),
        "answer_ask" => json(
            has(n.invites(), v::INVITE_LINKS)?
                .answer_ask(&a.id()?, &a.chat()?, &a.text("user")?, a.req("accept")?)
                .await?,
        ),
        "set_tag" => json(
            has(n.moderation(), v::MODERATION)?
                .set_tag(&a.id()?, &a.chat()?, &a.text("user")?, &a.text("tag")?)
                .await?,
        ),
        "admin_log" => json(
            has(n.moderation(), v::MODERATION)?
                .admin_log(&a.id()?, &a.chat()?, a.opt::<String>("next")?.as_deref())
                .await?,
        ),
        "clear_rule" => json(
            has(n.clears_history(), v::CLEAR_HISTORY)?
                .clear_rule(&a.id()?, &a.chat()?)
                .await?,
        ),
        "clear_history" => json(
            has(n.clears_history(), v::CLEAR_HISTORY)?
                .clear_history(
                    &a.id()?,
                    &a.chat()?,
                    a.req("from")?,
                    a.req("to")?,
                    a.req("everyone")?,
                )
                .await?,
        ),
        "folder_rules" => json(
            has(n.edit_folders(), v::EDIT_FOLDERS)?
                .folder_rules(&a.id()?, a.req("folder")?)
                .await?,
        ),
        "save_folder" => json(
            has(n.edit_folders(), v::EDIT_FOLDERS)?
                .save_folder(&a.id()?, a.opt("folder")?, &a.req("rules")?)
                .await?,
        ),
        "delete_folder" => json(
            has(n.edit_folders(), v::EDIT_FOLDERS)?
                .delete_folder(&a.id()?, a.req("folder")?)
                .await?,
        ),
        "order_folders" => json(
            has(n.edit_folders(), v::EDIT_FOLDERS)?
                .order_folders(&a.id()?, &a.req::<Vec<_>>("folders")?)
                .await?,
        ),
        "folder_link" => json(
            has(n.edit_folders(), v::SHARE_FOLDERS)?
                .folder_link(&a.id()?, a.req("folder")?)
                .await?,
        ),
        "common_groups" => json(
            has(n.related(), v::RELATED)?
                .common_groups(&a.id()?, &a.chat()?, a.opt::<String>("next")?.as_deref())
                .await?,
        ),
        "similar_channels" => json(
            has(n.related(), v::RELATED)?
                .similar_channels(&a.id()?, &a.chat()?)
                .await?,
        ),
        "order_pinned" => json(
            has(n.pin_chats(), v::PIN_CHATS)?
                .order_pinned(&a.id()?, &a.req::<Vec<_>>("chatIds")?, a.req("archived")?)
                .await?,
        ),
        "topic_icons" => json(has(n.forums(), v::FORUMS)?.topic_icons(&a.id()?).await?),
        "edit_topic" => json(
            has(n.forums(), v::FORUMS)?
                .edit_topic(
                    &a.id()?,
                    &a.chat()?,
                    a.req("topicId")?,
                    &a.text("name")?,
                    a.opt::<String>("icon")?.as_deref(),
                )
                .await?,
        ),
        "set_topic_closed" => json(
            has(n.forums(), v::FORUMS)?
                .set_topic_closed(&a.id()?, &a.chat()?, a.req("topicId")?, a.req("closed")?)
                .await?,
        ),
        "set_topic_pinned" => json(
            has(n.forums(), v::FORUMS)?
                .set_topic_pinned(&a.id()?, &a.chat()?, a.req("topicId")?, a.req("pinned")?)
                .await?,
        ),
        "set_topic_muted" => json(
            has(n.forums(), v::FORUMS)?
                .set_topic_muted(&a.id()?, &a.chat()?, a.req("topicId")?, a.req("muted")?)
                .await?,
        ),
        "new_forum" => json(
            has(n.run_forums(), v::RUN_FORUMS)?
                .new_forum(&a.id()?, &a.text("title")?, a.opt("photo")?)
                .await?,
        ),
        "forum_rule" => json(
            has(n.run_forums(), v::RUN_FORUMS)?
                .forum_rule(&a.id()?, &a.chat()?)
                .await?,
        ),
        "new_topic" => json(
            has(n.run_forums(), v::RUN_FORUMS)?
                .new_topic(&a.id()?, &a.chat()?, &a.req("topic")?)
                .await?,
        ),
        "delete_topic" => json(
            has(n.run_forums(), v::RUN_FORUMS)?
                .delete_topic(&a.id()?, &a.chat()?, a.req("topicId")?)
                .await?,
        ),
        "topic_groups" => json(
            has(n.run_forums(), v::RUN_FORUMS)?
                .topic_groups(&a.id()?, &a.chat()?)
                .await?,
        ),
        "new_topic_group" => json(
            has(n.run_forums(), v::RUN_FORUMS)?
                .new_topic_group(&a.id()?, &a.chat()?, &a.text("name")?)
                .await?,
        ),
        "rename_topic_group" => json(
            has(n.run_forums(), v::RUN_FORUMS)?
                .rename_topic_group(&a.id()?, &a.chat()?, &a.text("group")?, &a.text("name")?)
                .await?,
        ),
        "delete_topic_group" => json(
            has(n.run_forums(), v::RUN_FORUMS)?
                .delete_topic_group(&a.id()?, &a.chat()?, &a.text("group")?)
                .await?,
        ),
        "count_online" => json(
            has(n.profiles(), v::PROFILE)?
                .count_online(&a.id()?, &a.chat()?, a.req("on")?)
                .await?,
        ),
        "story_audience" => json(
            has(n.own_stories(), v::POST_STORIES)?
                .story_audience(&a.id()?)
                .await?,
        ),
        "post_story" => json(
            has(n.own_stories(), v::POST_STORIES)?
                .post_story(&a.id()?, a.req("new")?)
                .await?,
        ),
        "delete_story" => json(
            has(n.own_stories(), v::POST_STORIES)?
                .delete_story(&a.id()?, &a.text("story")?)
                .await?,
        ),
        "story_viewers" => json(
            has(n.own_stories(), v::POST_STORIES)?
                .story_viewers(&a.id()?, &a.text("story")?)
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

    #[tokio::test]
    async fn every_command_is_answered() {
        let network = Everything::default();
        let mut given = args(
            // One a line: branches that each add some do not clash.
            serde_json::from_str(
                r#"{
            "id": "a",
            "chatId": "a:b",
            "messageId": "1",
            "role": {"_tag": "Member"},
            "refused": [],
            "seconds": 0,
            "level": "mentions",
            "keep": true,
            "event": "1",
            "come": true,
            "on": true,
            "thread": {"name": "Lunch"},
            "status": {"kind": "away", "text": ""},
            "device": "d",
            "days": 7,
            "user": "u",
            "change": {"_tag": "Username", "username": "x", "new": ""},
            "key": "photo",
            "rule": {"audience": "nobody"},
            "clear": {},
            "list": {"proxies": []},
            "url": "",
            "password": "",
            "email": "",
            "proxy": {"kind": "http", "server": "192.0.2.1", "port": 1},
            "server": "proxy.example.org",
            "code": "",
            "passkey": "p",
            "hidden": true,
            "title": "t",
            "name": "n",
            "text": "t",
            "link": "",
            "tag": "",
            "userId": "u",
            "rules": {},
            "accept": true,
            "to": 0,
            "everyone": false,
            "folder": 1,
            "folders": [1],
            "chatIds": ["a:b"],
            "archived": false,
            "topicId": 1,
            "topic": {"name": "Plans", "kind": "posts"},
            "closed": true,
            "pinned": true,
            "starred": true,
            "muted": true,
            "fromChatId": "a:b",
            "toChatId": "a:c",
            "messageIds": ["1"],
            "how": {"hideSender": true},
            "date": 5,
            "optionId": 0,
            "button": "0.0",
            "task": 1,
            "done": true,
            "effect": "1",
            "emoji": "🎲",
            "upload": {"kind": "photo", "name": "a.jpg", "data": ""},
            "kind": "mention",
            "story": "1",
            "plan": {"title": "Lunch", "start": 1900000000},
            "community": "a:1",
            "quickReply": {"id": "", "shortcut": "hours", "text": "9 to 5"},
            "replyId": "1",
            "group": "a:2",
            "new": {"text": "Hello", "audience": "contacts"},
            "prefix": "",
            "fileId": 1,
            "offset": 0,
            "length": 1,
            "gif": {"id": "1", "fileId": 1, "mime": "video/mp4", "width": 1, "height": 1}
        }"#,
            )
            .expect("arguments"),
        );
        for command in COMMANDS {
            // A day to one command, a page's mark to the other.
            if *command == "clear_history" {
                given.insert("from".into(), 0.into());
            } else {
                given.remove("from");
            }
            // What is searched for in full, or a few letters.
            let query = if *command == "find_messages" {
                serde_json::json!({ "text": "x" })
            } else {
                "x".into()
            };
            given.insert("query".into(), query);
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
        let given = args(serde_json::json!({"id": "a"}));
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
        let given = args(serde_json::json!({"id": "a", "chatId": "a:b"}));
        let answer = answer(&Everything::default(), "mentionable", &given).await;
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
