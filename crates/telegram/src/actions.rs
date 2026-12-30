//! What a person does to a message or a chat besides sending: edit, forward,
//! react, translate, and pin, archive, mute or read a chat. Also the account's
//! online status, which ghost mode keeps quiet (the page decides; typing
//! status is `typing.rs`).

use tdlib_rs::enums::{self, ChatList};
use tdlib_rs::{functions, types};

use crm_chat_core::{ForwardHow, SendOptions, SharedPage, Upload};
pub use crm_chat_core::{MessageActions, Translation};

use super::{chat_tdlib_id, enrich, message_from_td, public_error, Client, Message};

/// How long a mute waits for Telegram to have it.
const TAKEN_IN: std::time::Duration = std::time::Duration::from_secs(3);

/// Reactions offered at most, as one row in Telegram's menu.
const REACTION_ROW: usize = 8;

/// Telegram's forward of messages, in order, as TDLib queued them. One that
/// Telegram does not let be sent again without its sender is left out; none
/// at all is an error.
pub(crate) async fn forward(
    from: i64,
    ids: Vec<i64>,
    to: i64,
    how: &ForwardHow,
    client_id: i32,
) -> Result<Vec<Message>, String> {
    // Captions go only with the sender (`remove_caption` needs `send_copy`).
    let copy = how.hide_sender || how.hide_caption;
    let options = crate::schedule::send_options(&SendOptions {
        silent: how.silent,
        ..SendOptions::default()
    });
    let enums::Messages::Messages(sent) = functions::forward_messages(
        to,
        None,
        from,
        ids,
        options,
        copy,
        how.hide_caption,
        client_id,
    )
    .await
    .map_err(public_error)?;
    let asked = sent.messages.len();
    let sent: Vec<Message> = sent
        .messages
        .into_iter()
        .flatten()
        .map(message_from_td)
        .collect();
    if sent.is_empty() && asked > 0 {
        return Err("Telegram does not let this message be sent on".into());
    }
    Ok(sent)
}

pub(crate) fn message_id(message_id: &str) -> Result<i64, String> {
    message_id
        .parse::<i64>()
        .map_err(|_| "message id is not a Telegram id".to_owned())
}

/// Pinned messages asked for at once.
const PINS_PAGE: i32 = 50;

fn plain(text: &str) -> types::FormattedText {
    types::FormattedText {
        text: text.to_owned(),
        entities: Vec::new(),
    }
}

/// A reaction as Telegram spells it: its reactions carry no emoji
/// presentation selector (U+FE0F), so "❤️" is "❤".
pub(crate) fn reaction_emoji(emoji: &str) -> String {
    emoji.chars().filter(|c| *c != '\u{fe0f}').collect()
}

/// The emoji of available reactions, without paid and custom ones.
fn emoji_of(reactions: &[types::AvailableReaction]) -> impl Iterator<Item = String> + '_ {
    reactions
        .iter()
        .filter(|reaction| !reaction.needs_premium)
        .filter_map(|reaction| match &reaction.r#type {
            enums::ReactionType::Emoji(emoji) => Some(emoji.emoji.clone()),
            _ => None,
        })
}

/// The emoji Telegram offers for a message or a story, each once, those
/// people choose most first.
pub(crate) fn offered(available: &types::AvailableReactions) -> Vec<String> {
    let mut emoji = Vec::new();
    for each in emoji_of(&available.top_reactions)
        .chain(emoji_of(&available.recent_reactions))
        .chain(emoji_of(&available.popular_reactions))
    {
        if !emoji.contains(&each) {
            emoji.push(each);
        }
    }
    emoji
}

/// Telegram's muted "forever" is any time past a year.
pub(crate) const FOREVER: i32 = 366 * 24 * 60 * 60;

/// How long a mute for a time is told to Telegram: at least a second, as 0
/// unmutes, and short of what it takes for good.
fn mute_seconds(seconds: u32) -> i32 {
    i32::try_from(seconds).map_or(FOREVER - 1, |seconds| seconds.clamp(1, FOREVER - 1))
}

impl Client {
    /// Replaces the text of this account's message (or a media caption).
    pub async fn edit_message(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        text: &str,
    ) -> Result<Message, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let td_message_id = message_id(message)?;
        let text = text.trim();
        if text.is_empty() {
            return Err("message is empty".into());
        }
        let enums::Message::Message(current) =
            functions::get_message(td_chat_id, td_message_id, client_id)
                .await
                .map_err(public_error)?;
        // Its formatting comes back as markdown; its custom emoji, which
        // markdown has no mark for, from the message as it was.
        let mut new_text = crate::rich::typed(text, client_id).await;
        if let Some(original) = crate::rich::formatted(&current.content) {
            crate::rich::keep_custom_emoji(&mut new_text, original);
        }
        let edited = if matches!(current.content, enums::MessageContent::MessageText(_)) {
            let content = enums::InputMessageContent::InputMessageText(types::InputMessageText {
                text: new_text,
                link_preview_options: None,
                clear_draft: false,
            });
            functions::edit_message_text(td_chat_id, td_message_id, content, client_id).await
        } else {
            functions::edit_message_caption(
                td_chat_id,
                td_message_id,
                Some(new_text),
                false,
                client_id,
            )
            .await
        };
        let enums::Message::Message(edited) = edited.map_err(public_error)?;
        let mut edited = vec![message_from_td(edited)];
        enrich::enrich(&mut edited, td_chat_id, client_id).await;
        edited.pop().ok_or_else(|| "REQUEST_FAILED".to_owned())
    }

    /// Forwards messages to another chat of the same account, as Telegram
    /// does (with "Forwarded from"). A message with downloaded link media
    /// goes as copies of its files instead (`linked::send_copies`), in its
    /// place among the others. Returns them as TDLib queued them.
    pub async fn forward_messages(
        &self,
        id: &str,
        from_chat_id: &str,
        message_ids: &[String],
        to_chat_id: &str,
    ) -> Result<Vec<Message>, String> {
        self.forward_how(
            id,
            from_chat_id,
            message_ids,
            to_chat_id,
            &ForwardHow::default(),
        )
        .await
    }

    /// The same as `how` says: without whose they were, without the words
    /// under pictures and files, without sound.
    pub async fn forward_how(
        &self,
        id: &str,
        from_chat_id: &str,
        message_ids: &[String],
        to_chat_id: &str,
        how: &ForwardHow,
    ) -> Result<Vec<Message>, String> {
        let client_id = self.ready_client(id)?;
        let from = chat_tdlib_id(id, from_chat_id)?;
        let to = chat_tdlib_id(id, to_chat_id)?;
        let mut ids = message_ids
            .iter()
            .map(|message| message_id(message))
            .collect::<Result<Vec<_>, _>>()?;
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        ids.sort_unstable();
        // forwardMessages needs both chats in TDLib's memory.
        for chat in [from, to] {
            functions::get_chat(chat, client_id)
                .await
                .map_err(public_error)?;
        }
        let account_dir = self.root.join(id);
        let mut sent = Vec::new();
        let mut plain = Vec::new();
        for message in ids {
            let linked = crate::linked::read(&account_dir, from, message)
                .await
                .filter(|link| !link.media.is_empty());
            let Some(link) = linked else {
                plain.push(message);
                continue;
            };
            if !plain.is_empty() {
                sent.extend(forward(from, std::mem::take(&mut plain), to, how, client_id).await?);
            }
            sent.extend(
                crate::linked::send_copies(&account_dir, from, message, &link, to, how, client_id)
                    .await?,
            );
        }
        if !plain.is_empty() {
            sent.extend(forward(from, plain, to, how, client_id).await?);
        }
        enrich::enrich(&mut sent, to, client_id).await;
        Ok(sent)
    }

    /// Whether Telegram forwards a message itself: not out of a protected or
    /// secret chat, nor what destroys itself.
    pub async fn forwards_itself(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
    ) -> Result<bool, String> {
        let client_id = self.ready_client(id)?;
        let enums::MessageProperties::MessageProperties(properties) =
            functions::get_message_properties(
                chat_tdlib_id(id, chat_id)?,
                message_id(message)?,
                client_id,
            )
            .await
            .map_err(public_error)?;
        Ok(properties.can_be_forwarded)
    }

    /// Adds or removes this account's emoji reaction on a message.
    pub async fn react(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        emoji: &str,
        add: bool,
    ) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let td_message_id = message_id(message)?;
        let reaction = enums::ReactionType::Emoji(types::ReactionTypeEmoji {
            emoji: reaction_emoji(emoji),
        });
        let result = if add {
            functions::add_message_reaction(
                td_chat_id,
                td_message_id,
                reaction,
                false,
                true,
                client_id,
            )
            .await
        } else {
            functions::remove_message_reaction(td_chat_id, td_message_id, reaction, client_id).await
        };
        result.map_err(public_error)
    }

    /// What the account may do to a message, for its context menu.
    pub async fn message_actions(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
    ) -> Result<MessageActions, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let td_message_id = message_id(message)?;
        let enums::MessageProperties::MessageProperties(properties) =
            functions::get_message_properties(td_chat_id, td_message_id, client_id)
                .await
                .map_err(public_error)?;
        let reactions = match functions::get_message_available_reactions(
            td_chat_id,
            td_message_id,
            i32::try_from(REACTION_ROW).unwrap_or(8),
            client_id,
        )
        .await
        {
            Ok(enums::AvailableReactions::AvailableReactions(available)) => offered(&available),
            Err(_) => Vec::new(),
        };
        let translatable = match functions::get_chat(td_chat_id, client_id).await {
            Ok(enums::Chat::Chat(chat)) => chat.is_translatable,
            Err(_) => false,
        };
        Ok(MessageActions {
            can_edit: properties.can_be_edited,
            can_delete_for_all: properties.can_be_deleted_for_all_users,
            can_delete_for_self: properties.can_be_deleted_only_for_self,
            can_reply: properties.can_be_replied,
            can_translate: translatable || properties.can_be_copied,
            can_pin: properties.can_be_pinned,
            goes_with: Vec::new(),
            reactions,
            can_replace: properties.can_edit_media,
            only_listed_reactions: false,
            can_see_readers: properties.can_get_viewers || properties.can_get_read_date,
        })
    }

    /// A message's text in `language` (an ISO 639-1 code), as Telegram
    /// translates it.
    pub async fn translate(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        language: &str,
    ) -> Result<Translation, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let td_message_id = message_id(message)?;
        let language = language.chars().take(10).collect::<String>();
        let translated = match functions::translate_message_text(
            td_chat_id,
            td_message_id,
            language.clone(),
            String::new(),
            client_id,
        )
        .await
        {
            Ok(enums::FormattedText::FormattedText(text)) => text,
            // Some messages (a chat Telegram does not translate) still
            // translate as plain text.
            Err(_) => {
                let enums::Message::Message(original) =
                    functions::get_message(td_chat_id, td_message_id, client_id)
                        .await
                        .map_err(public_error)?;
                let text = super::content_text(original.content);
                let enums::FormattedText::FormattedText(text) =
                    functions::translate_text(plain(&text), language, String::new(), client_id)
                        .await
                        .map_err(public_error)?;
                text
            }
        };
        Ok(Translation {
            text: translated.text,
        })
    }

    /// Whether the account shows as online, as an app in the foreground
    /// does. TDLib starts offline.
    pub async fn set_online(&self, id: &str, online: bool) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        functions::set_option(
            "online".to_owned(),
            Some(enums::OptionValue::Boolean(types::OptionValueBoolean {
                value: online,
            })),
            client_id,
        )
        .await
        .map_err(public_error)
    }

    /// Puts the person of a private chat on the account's own list of who
    /// never sees its last seen and online status (Telegram's Privacy and
    /// Security), or takes them off it; what else the list says stays.
    /// Telegram then hides theirs from this account too. Answers whether the
    /// list changed.
    pub async fn hide_online(&self, id: &str, chat_id: &str, hidden: bool) -> Result<bool, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let enums::Chat::Chat(chat) = functions::get_chat(td_chat_id, client_id)
            .await
            .map_err(public_error)?;
        let user_id = match chat.r#type {
            enums::ChatType::Private(with) => with.user_id,
            enums::ChatType::Secret(with) => with.user_id,
            _ => return Err("This is no chat with one person".into()),
        };
        let status = enums::UserPrivacySetting::ShowStatus;
        let enums::UserPrivacySettingRules::UserPrivacySettingRules(kept) =
            functions::get_user_privacy_setting_rules(status.clone(), client_id)
                .await
                .map_err(public_error)?;
        let Some(rules) = hidden_from(kept.rules, user_id, hidden) else {
            return Ok(false);
        };
        functions::set_user_privacy_setting_rules(
            status,
            types::UserPrivacySettingRules { rules },
            client_id,
        )
        .await
        .map_err(public_error)?;
        Ok(true)
    }

    /// Tells TDLib the device's network may have changed: it reopens every
    /// connection at once. A phone's connection can die without a word (the
    /// network changed, the carrier dropped it while idle, Android froze the
    /// app in the background), and TDLib only notices when a read times
    /// out: within seconds while the account is online, but after over two
    /// minutes while it is offline (TDLib's start, and ghost mode). Uploads
    /// go over their own connections, so a voice message waits for that
    /// even when texts go out at once.
    pub async fn network_changed(&self, id: &str) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        self.goes_by_proxy(client_id).await?;
        crate::diag!("network changed: client {client_id} reconnects");
        functions::set_network_type(None, client_id)
            .await
            .map_err(public_error)
    }

    /// Takes the account's network away for a few seconds, as a lost
    /// network does, and gives it back (`networkTypeNone`, then
    /// `networkTypeOther`): TDLib reports waiting for the network, holds
    /// what is sent meanwhile, and connects again by itself. TDLib owns its
    /// sockets, so this is how a test drops them (the network half's
    /// `drop_connections`). Only the latest cut gives the network back: an
    /// earlier cut's return must not end a later loss early.
    #[cfg(all(feature = "testing", not(target_os = "emscripten")))]
    #[allow(clippy::disallowed_methods)]
    pub async fn drop_connections(&self, id: &str) -> Result<(), String> {
        use std::collections::HashMap;
        use std::sync::{Mutex, PoisonError};
        static CUTS: Mutex<Option<HashMap<i32, u64>>> = Mutex::new(None);
        let latest = |client_id: i32, next: bool| {
            let mut cuts = CUTS.lock().unwrap_or_else(PoisonError::into_inner);
            let count = cuts
                .get_or_insert_with(HashMap::new)
                .entry(client_id)
                .or_default();
            *count += u64::from(next);
            *count
        };
        let client_id = self.ready_client(id)?;
        let cut = latest(client_id, true);
        functions::set_network_type(Some(enums::NetworkType::None), client_id)
            .await
            .map_err(public_error)?;
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(8)).await;
            if latest(client_id, false) == cut {
                let _ =
                    functions::set_network_type(Some(enums::NetworkType::Other), client_id).await;
            }
        });
        Ok(())
    }

    /// The chat's pinned message, the newest one when several are; None
    /// when nothing is pinned.
    pub async fn pinned_message(&self, id: &str, chat_id: &str) -> Result<Option<Message>, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        // A forum topic or comment thread shows no bar: the chat's pinned
        // message may be in another.
        if crate::threads::Thread::of(chat_id).is_some() {
            return Ok(None);
        }
        functions::get_chat(td_chat_id, client_id)
            .await
            .map_err(public_error)?;
        match functions::get_chat_pinned_message(td_chat_id, client_id).await {
            Ok(enums::Message::Message(message)) => {
                let mut found = vec![message_from_td(message)];
                enrich::enrich(&mut found, td_chat_id, client_id).await;
                Ok(found.pop())
            }
            Err(error) if error.code == 404 => Ok(None),
            Err(error) => Err(public_error(error)),
        }
    }

    /// Pins a message in its chat for everyone (without a notification), or
    /// unpins it.
    pub async fn set_message_pinned(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        pinned: bool,
    ) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let td_message_id = message_id(message)?;
        if pinned {
            functions::pin_chat_message(td_chat_id, td_message_id, true, false, client_id).await
        } else {
            functions::unpin_chat_message(td_chat_id, td_message_id, client_id).await
        }
        .map_err(public_error)
    }

    /// Pins a message and tells the members with a notification.
    pub async fn pin_with_notice(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
    ) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        functions::pin_chat_message(td_chat_id, message_id(message)?, false, false, client_id)
            .await
            .map_err(public_error)
    }

    /// A page of the pinned messages of a chat, or of its topic, newest
    /// first.
    pub async fn pinned_messages(
        &self,
        id: &str,
        chat_id: &str,
        from: Option<&str>,
    ) -> Result<SharedPage, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let from = from.map(message_id).transpose()?.unwrap_or(0);
        functions::get_chat(td_chat_id, client_id)
            .await
            .map_err(public_error)?;
        let enums::FoundChatMessages::FoundChatMessages(found) = functions::search_chat_messages(
            td_chat_id,
            crate::threads::topic_of(chat_id),
            String::new(),
            None,
            from,
            0,
            PINS_PAGE,
            Some(enums::SearchMessagesFilter::Pinned),
            client_id,
        )
        .await
        .map_err(public_error)?;
        let mut messages: Vec<Message> = found.messages.into_iter().map(message_from_td).collect();
        enrich::enrich(&mut messages, td_chat_id, client_id).await;
        Ok(SharedPage {
            messages,
            next: (found.next_from_message_id != 0).then(|| found.next_from_message_id.to_string()),
        })
    }

    /// Takes every pin off a chat, or off its topic.
    pub async fn unpin_all(&self, id: &str, chat_id: &str) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        match crate::threads::Thread::of(chat_id) {
            Some(crate::threads::Thread::Topic(topic)) => {
                functions::unpin_all_forum_topic_messages(td_chat_id, topic, client_id).await
            }
            Some(_) => return Err("Comments have no pinned messages of their own".into()),
            None => functions::unpin_all_chat_messages(td_chat_id, client_id).await,
        }
        .map_err(public_error)
    }

    /// Puts another picture or file in a sent message.
    pub async fn replace_media(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        upload: Upload,
    ) -> Result<Message, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let td_message_id = message_id(message)?;
        let part = upload.part.clone();
        let mut staged = match crate::media::stage(upload, &self.root.join(id)).await {
            Ok(staged) => staged,
            Err(error) => {
                self.drop_parts(id, part.as_slice()).await;
                return Err(error);
            }
        };
        // A sent message cannot become one that disappears.
        staged.self_destruct = None;
        let content = crate::media::content(&staged, client_id).await;
        let edited =
            functions::edit_message_media(td_chat_id, td_message_id, content, client_id).await;
        // TDLib answers once Telegram has the new file.
        crate::outbox::forget(staged.dir).await;
        let enums::Message::Message(edited) = edited.map_err(public_error)?;
        let mut edited = vec![message_from_td(edited)];
        enrich::enrich(&mut edited, td_chat_id, client_id).await;
        edited.pop().ok_or_else(|| "REQUEST_FAILED".to_owned())
    }

    /// Pins or unpins a chat in the list it is in (the main list or the
    /// Archive).
    pub async fn set_pinned(
        &self,
        id: &str,
        chat_id: &str,
        pinned: bool,
        archived: bool,
    ) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let list = if archived {
            ChatList::Archive
        } else {
            ChatList::Main
        };
        functions::toggle_chat_is_pinned(list, td_chat_id, pinned, client_id)
            .await
            .map_err(public_error)
    }

    /// Moves a chat to the Archive, or back to the main list.
    pub async fn set_archived(
        &self,
        id: &str,
        chat_id: &str,
        archived: bool,
    ) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let list = if archived {
            ChatList::Archive
        } else {
            ChatList::Main
        };
        functions::add_chat_to_list(td_chat_id, list, client_id)
            .await
            .map_err(public_error)
    }

    /// Turns a chat's notifications off for good, or back on.
    pub async fn set_muted(&self, id: &str, chat_id: &str, muted: bool) -> Result<(), String> {
        self.mute_by(id, chat_id, if muted { FOREVER } else { 0 })
            .await
    }

    /// Turns a chat's notifications off for so many seconds; Telegram turns
    /// them back on by itself.
    pub async fn mute_for(&self, id: &str, chat_id: &str, seconds: u32) -> Result<(), String> {
        self.mute_by(id, chat_id, mute_seconds(seconds)).await
    }

    async fn mute_by(&self, id: &str, chat_id: &str, seconds: i32) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let one_at_a_time = std::sync::Arc::clone(
            self.shared
                .muting
                .lock()
                .expect("muting")
                .entry((client_id, td_chat_id))
                .or_default(),
        );
        let _turn = one_at_a_time.lock().await;
        let enums::Chat::Chat(chat) = functions::get_chat(td_chat_id, client_id)
            .await
            .map_err(public_error)?;
        let settings = types::ChatNotificationSettings {
            use_default_mute_for: false,
            mute_for: seconds,
            ..chat.notification_settings
        };
        functions::set_chat_notification_settings(td_chat_id, settings, client_id)
            .await
            .map_err(public_error)?;
        // TDLib answers before Telegram has it, and sends a next change
        // without waiting for this one: Telegram may take the two in the
        // other order, and a chat unmuted here stays muted there. Something
        // small asked after it comes back once Telegram is past it. Without
        // a network nobody waits long: TDLib sends it later.
        let asked = functions::get_account_ttl(client_id);
        let _ = crate::rt::timeout(TAKEN_IN, asked).await;
        Ok(())
    }

    /// Marks a whole chat read (`read`), or marks it unread as Telegram's
    /// "Mark as unread" does.
    pub async fn set_chat_read(&self, id: &str, chat_id: &str, read: bool) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        // The mark first: reading clears TDLib's own mark, after which TDLib
        // takes the toggle as done and Telegram (A's other devices) keeps it.
        functions::toggle_chat_is_marked_as_unread(td_chat_id, !read, client_id)
            .await
            .map_err(public_error)?;
        if read {
            let enums::Chat::Chat(chat) = functions::get_chat(td_chat_id, client_id)
                .await
                .map_err(public_error)?;
            let forum = chat.view_as_topics;
            if let Some(last) = chat.last_message {
                let viewed =
                    functions::view_messages(td_chat_id, vec![last.id], None, true, client_id);
                let telling = async {
                    viewed.await.map_err(public_error)?;
                    if forum {
                        self.read_topics(client_id, td_chat_id).await?;
                    }
                    Ok(())
                };
                self.telling(id, chat_id, client_id, telling).await?;
            }
        }
        Ok(())
    }
}

/// The privacy rules with `user_id` among the people refused, or no longer;
/// `None` when they are so already.
fn hidden_from(
    mut rules: Vec<enums::UserPrivacySettingRule>,
    user_id: i64,
    hidden: bool,
) -> Option<Vec<enums::UserPrivacySettingRule>> {
    use enums::UserPrivacySettingRule::RestrictUsers;
    let refused = rules
        .iter()
        .any(|rule| matches!(rule, RestrictUsers(of) if of.user_ids.contains(&user_id)));
    if refused == hidden {
        return None;
    }
    if !hidden {
        for rule in &mut rules {
            if let RestrictUsers(of) = rule {
                of.user_ids.retain(|id| *id != user_id);
            }
        }
        rules.retain(|rule| !matches!(rule, RestrictUsers(of) if of.user_ids.is_empty()));
        return Some(rules);
    }
    // The first rule that fits someone counts.
    let user_ids = rules
        .iter()
        .find_map(|rule| match rule {
            RestrictUsers(of) => Some(of.user_ids.clone()),
            _ => None,
        })
        .unwrap_or_default();
    rules.retain(|rule| !matches!(rule, RestrictUsers(of) if of.user_ids == user_ids));
    let user_ids = user_ids.into_iter().chain([user_id]).collect();
    let refused = RestrictUsers(types::UserPrivacySettingRuleRestrictUsers { user_ids });
    rules.insert(0, refused);
    Some(rules)
}

#[cfg(test)]
mod tests {
    use super::{emoji_of, mute_seconds, reaction_emoji, MessageActions, FOREVER};
    use tdlib_rs::{enums, types};

    #[test]
    fn a_mute_for_a_time_neither_unmutes_nor_lasts_for_good() {
        assert_eq!(mute_seconds(3600), 3600);
        assert_eq!(mute_seconds(0), 1);
        assert_eq!(mute_seconds(366 * 24 * 60 * 60), FOREVER - 1);
        assert_eq!(mute_seconds(u32::MAX), FOREVER - 1);
    }

    #[test]
    fn reactions_drop_the_presentation_selector() {
        assert_eq!(reaction_emoji("\u{2764}\u{fe0f}"), "\u{2764}");
        assert_eq!(reaction_emoji("👍"), "👍");
    }

    #[test]
    fn offered_reactions_are_free_emoji() {
        let reaction = |emoji: &str, needs_premium: bool| types::AvailableReaction {
            r#type: enums::ReactionType::Emoji(types::ReactionTypeEmoji {
                emoji: emoji.into(),
            }),
            needs_premium,
        };
        let paid = types::AvailableReaction {
            r#type: enums::ReactionType::Paid,
            needs_premium: false,
        };
        let offered = [reaction("👍", false), reaction("🦄", true), paid];
        assert_eq!(emoji_of(&offered).collect::<Vec<_>>(), ["👍"]);
    }

    #[test]
    fn actions_serialize_for_the_page() {
        let actions = MessageActions {
            can_edit: true,
            can_delete_for_all: false,
            can_delete_for_self: true,
            can_reply: true,
            can_translate: false,
            can_pin: true,
            goes_with: Vec::new(),
            reactions: vec!["👍".into()],
            can_replace: false,
            only_listed_reactions: false,
            can_see_readers: false,
        };
        assert_eq!(
            serde_json::to_value(&actions).unwrap(),
            serde_json::json!({"canEdit": true, "canDeleteForAll": false,
                "canDeleteForSelf": true, "canReply": true,
                "canTranslate": false, "canPin": true,
                "reactions": ["👍"]})
        );
    }

    #[test]
    fn a_person_goes_on_the_list_and_off_it_and_the_rest_stays() {
        use tdlib_rs::enums::UserPrivacySettingRule::{AllowContacts, RestrictUsers};
        let refused = |ids: &[i64]| {
            RestrictUsers(tdlib_rs::types::UserPrivacySettingRuleRestrictUsers {
                user_ids: ids.to_vec(),
            })
        };
        let contacts = vec![AllowContacts];
        let one = super::hidden_from(contacts.clone(), 7, true).expect("changed");
        assert_eq!(one, [refused(&[7]), AllowContacts]);
        assert_eq!(super::hidden_from(one.clone(), 7, true), None);
        let two = super::hidden_from(one, 8, true).expect("changed");
        assert_eq!(two, [refused(&[7, 8]), AllowContacts]);
        let eight = super::hidden_from(two, 7, false).expect("changed");
        assert_eq!(eight, [refused(&[8]), AllowContacts]);
        assert_eq!(super::hidden_from(eight, 8, false), Some(contacts.clone()));
        assert_eq!(super::hidden_from(contacts, 8, false), None);
    }
}
