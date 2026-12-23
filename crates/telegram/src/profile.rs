//! A chat's profile, as Telegram's apps show it beside the chat: who or what
//! it is (username, phone, bio or description, members), and what was
//! shared in it by kind (media, files, links, music, voice, GIFs). Saved
//! Messages also lists the chats its messages were saved from (Telegram's
//! Saved Messages topics), and each of those filters it.

use tdlib_rs::{enums, functions, types};

pub use crm_chat_core::{ChatProfile, SavedTopic, SharedCount, SharedKind, SharedPage};

use super::{chat_tdlib_id, enrich, message_from_td, public_error, rich, Client, Message};

/// Messages per page of a shared media tab.
const SHARED_PAGE: i32 = 60;
/// Saved Messages topics asked for at once.
const TOPICS_PAGE: i32 = 100;

/// The TDLib search filter of a shared media tab.
pub(crate) fn shared_filter(kind: SharedKind) -> enums::SearchMessagesFilter {
    match kind {
        SharedKind::Media => enums::SearchMessagesFilter::PhotoAndVideo,
        SharedKind::Files => enums::SearchMessagesFilter::Document,
        SharedKind::Links => enums::SearchMessagesFilter::Url,
        SharedKind::Music => enums::SearchMessagesFilter::Audio,
        SharedKind::Voice => enums::SearchMessagesFilter::VoiceAndVideoNote,
        SharedKind::Gifs => enums::SearchMessagesFilter::Animation,
    }
}

/// A Saved Messages topic as this client keeps it, from TDLib's updates.
pub(crate) type Topics = std::collections::HashMap<i64, types::SavedMessagesTopic>;

/// The topic a Saved Messages message filter names, as TDLib takes it.
fn topic_of(topic: Option<&str>) -> Result<Option<enums::MessageTopic>, String> {
    topic
        .map(|topic| {
            topic
                .parse::<i64>()
                .map(|saved_messages_topic_id| {
                    enums::MessageTopic::SavedMessages(types::MessageTopicSavedMessages {
                        saved_messages_topic_id,
                    })
                })
                .map_err(|_| "bad topic".to_owned())
        })
        .transpose()
}

impl Client {
    /// Gives the account the public username others mention it by
    /// (`setUsername`); answers the mention, `@name`.
    pub async fn set_username(&self, id: &str, name: &str) -> Result<String, String> {
        let client_id = self.ready_client(id)?;
        functions::set_username(name.to_owned(), client_id)
            .await
            .map_err(public_error)?;
        Ok(format!("@{name}"))
    }

    /// A page of one tab of a chat's shared media, newest first; `from` is
    /// the `next` of the page before; `topic` filters Saved Messages. The
    /// Media and Music tabs also list messages whose link's media this
    /// client downloaded (`linked.rs`), in their place by date.
    pub async fn shared_media(
        &self,
        id: &str,
        chat_id: &str,
        kind: SharedKind,
        from: Option<&str>,
        topic: Option<&str>,
    ) -> Result<SharedPage, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let from = from.and_then(|from| from.parse::<i64>().ok()).unwrap_or(0);
        functions::get_chat(td_chat_id, client_id)
            .await
            .map_err(public_error)?;
        let enums::FoundChatMessages::FoundChatMessages(found) = functions::search_chat_messages(
            td_chat_id,
            topic_of(topic)?,
            String::new(),
            None,
            from,
            0,
            SHARED_PAGE,
            Some(shared_filter(kind)),
            client_id,
        )
        .await
        .map_err(public_error)?;
        let mut messages: Vec<Message> = found.messages.into_iter().map(message_from_td).collect();
        let next = (found.next_from_message_id != 0).then_some(found.next_from_message_id);
        if topic.is_none() {
            self.add_linked(id, td_chat_id, kind, from, next, &mut messages, client_id)
                .await;
        }
        enrich::enrich(&mut messages, td_chat_id, client_id).await;
        Ok(SharedPage {
            messages,
            next: next.map(|next| next.to_string()),
        })
    }

    /// Adds a page's messages with downloaded link media (`linked::in_page`)
    /// and keeps the page newest first.
    #[allow(clippy::too_many_arguments)]
    async fn add_linked(
        &self,
        id: &str,
        td_chat_id: i64,
        kind: SharedKind,
        from: i64,
        next: Option<i64>,
        messages: &mut Vec<Message>,
        client_id: i32,
    ) {
        let saved = crate::linked::all(&self.root.join(id), td_chat_id).await;
        let wanted = crate::linked::in_page(&saved, kind, from, next);
        if wanted.is_empty() {
            return;
        }
        for message_id in wanted {
            if messages
                .iter()
                .any(|message| message.id == message_id.to_string())
            {
                continue;
            }
            // A deleted message's download is not listed.
            if let Ok(enums::Message::Message(message)) =
                functions::get_message(td_chat_id, message_id, client_id).await
            {
                messages.push(message_from_td(message));
            }
        }
        crate::linked::attach(messages, &saved);
        messages.sort_by_key(|message| std::cmp::Reverse(message.id.parse::<i64>().unwrap_or(0)));
    }

    /// How many messages each tab of a chat's shared media has, as
    /// Telegram counts them; `topic` filters Saved Messages.
    pub async fn shared_counts(
        &self,
        id: &str,
        chat_id: &str,
        topic: Option<&str>,
    ) -> Result<Vec<SharedCount>, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let topic = topic_of(topic)?;
        let mut counts = Vec::new();
        for kind in SharedKind::ALL {
            let count = functions::get_chat_message_count(
                td_chat_id,
                topic.clone(),
                shared_filter(kind),
                false,
                client_id,
            )
            .await;
            // A kind Telegram did not count (a flood wait, no network) stays
            // unknown, so its tab still shows; 0 would hide it.
            if let Ok(enums::Count::Count(count)) = count {
                counts.push(SharedCount {
                    kind,
                    count: count.count,
                });
            }
        }
        // The Media and Music tabs also count downloaded link media's items.
        if topic.is_none() {
            let saved = crate::linked::all(&self.root.join(id), td_chat_id).await;
            for count in &mut counts {
                let items: usize = saved
                    .iter()
                    .map(|(_, link)| crate::linked::items_in(link, count.kind))
                    .sum();
                count.count = count
                    .count
                    .saturating_add(i32::try_from(items).unwrap_or(i32::MAX));
            }
        }
        Ok(counts)
    }

    /// The chats Saved Messages has messages from, in Telegram's order
    /// (pinned first).
    pub async fn saved_topics(&self, id: &str) -> Result<Vec<SavedTopic>, String> {
        let client_id = self.ready_client(id)?;
        // TDLib sends the topics as updates (`live.rs` keeps them); it
        // answers 404 once it has sent them all.
        let _ = functions::load_saved_messages_topics(TOPICS_PAGE, client_id).await;
        let known: Vec<types::SavedMessagesTopic> = self
            .shared
            .saved_topics
            .lock()
            .expect("saved topics")
            .get(&client_id)
            .map(|topics| topics.values().cloned().collect())
            .unwrap_or_default();
        let mut topics = Vec::new();
        for topic in known {
            if topic.order == 0 {
                continue;
            }
            let (title, kind, photo) = match &topic.r#type {
                enums::SavedMessagesTopicType::MyNotes => ("My notes".to_owned(), "notes", None),
                enums::SavedMessagesTopicType::AuthorHidden => {
                    ("Author hidden".to_owned(), "hidden", None)
                }
                enums::SavedMessagesTopicType::SavedFromChat(from) => {
                    match functions::get_chat(from.chat_id, client_id).await {
                        Ok(enums::Chat::Chat(chat)) => {
                            (chat.title, "chat", chat.photo.map(|photo| photo.small.id))
                        }
                        Err(_) => ("Deleted account".to_owned(), "chat", None),
                    }
                }
            };
            let (text, date) = topic.last_message.map_or((String::new(), 0), |last| {
                (rich::preview_text(last.content), last.date)
            });
            topics.push(SavedTopic {
                id: topic.id.to_string(),
                title,
                kind: kind.to_owned(),
                photo,
                text,
                date,
                pinned: topic.is_pinned,
                order: topic.order.to_string(),
            });
        }
        topics.sort_by(|a, b| {
            b.order
                .parse::<i64>()
                .unwrap_or(0)
                .cmp(&a.order.parse::<i64>().unwrap_or(0))
        });
        Ok(topics)
    }

    /// A page of the messages saved from one chat (a Saved Messages
    /// topic), newest first; `from` is the `next` of the page before.
    pub async fn saved_topic_messages(
        &self,
        id: &str,
        topic: &str,
        from: Option<&str>,
    ) -> Result<SharedPage, String> {
        let client_id = self.ready_client(id)?;
        let topic_id = topic.parse::<i64>().map_err(|_| "bad topic".to_owned())?;
        let mut from_message_id = from.and_then(|from| from.parse::<i64>().ok()).unwrap_or(0);
        // Like getChatHistory, this includes `from_message_id` itself and may
        // answer with fewer messages than asked (what it has cached): page on
        // until a full page or nothing new, skipping messages already seen.
        let limit = usize::try_from(SHARED_PAGE).unwrap_or(1);
        let mut seen: std::collections::HashSet<String> =
            from.map(str::to_owned).into_iter().collect();
        let mut messages: Vec<Message> = Vec::new();
        let mut ended = false;
        while messages.len() < limit {
            let remaining = i32::try_from(limit - messages.len()).unwrap_or(1);
            let enums::Messages::Messages(page) = functions::get_saved_messages_topic_history(
                topic_id,
                from_message_id,
                0,
                remaining,
                client_id,
            )
            .await
            .map_err(public_error)?;
            let count = messages.len();
            for message in page.messages.into_iter().flatten().map(message_from_td) {
                if seen.insert(message.id.clone()) {
                    messages.push(message);
                }
            }
            let oldest = messages
                .last()
                .and_then(|oldest| oldest.id.parse::<i64>().ok());
            match oldest {
                Some(oldest) if messages.len() > count => from_message_id = oldest,
                _ => {
                    ended = true;
                    break;
                }
            }
        }
        let next = if ended {
            None
        } else {
            messages.last().map(|oldest| oldest.id.clone())
        };
        if let Some(saved) = self.saved_chat(client_id).await {
            enrich::enrich(&mut messages, saved, client_id).await;
        }
        Ok(SharedPage { next, messages })
    }

    /// The account's Saved Messages chat.
    async fn saved_chat(&self, client_id: i32) -> Option<i64> {
        let enums::User::User(me) = functions::get_me(client_id).await.ok()?;
        Some(me.id)
    }

    /// Who or what a chat is: username, phone, bio or description, members.
    pub async fn chat_profile(&self, id: &str, chat_id: &str) -> Result<ChatProfile, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let enums::Chat::Chat(chat) = functions::get_chat(td_chat_id, client_id)
            .await
            .map_err(public_error)?;
        let mut profile = ChatProfile {
            badge: self.shared.told.badge(&chat.r#type, td_chat_id),
            online: self.shared.told.online(client_id, td_chat_id),
            ..ChatProfile::default()
        };
        match chat.r#type {
            enums::ChatType::Private(private) => {
                if let Ok(enums::User::User(user)) =
                    functions::get_user(private.user_id, client_id).await
                {
                    profile.phone = user.phone_number;
                    profile.username = user
                        .usernames
                        .and_then(|names| names.active_usernames.into_iter().next())
                        .unwrap_or_default();
                }
                if let Ok(enums::UserFullInfo::UserFullInfo(full)) =
                    functions::get_user_full_info(private.user_id, client_id).await
                {
                    profile.bio = full.bio.map(|bio| bio.text).unwrap_or_default();
                    profile.birthday = full.birthdate.as_ref().and_then(crate::rooms::birthday_of);
                    profile.note = full.note.map(|note| note.text).unwrap_or_default();
                    profile.common = full.group_in_common_count;
                }
            }
            enums::ChatType::BasicGroup(group) => {
                if let Ok(enums::BasicGroupFullInfo::BasicGroupFullInfo(full)) =
                    functions::get_basic_group_full_info(group.basic_group_id, client_id).await
                {
                    profile.bio = full.description;
                    profile.members = full.members.len() as i32;
                }
            }
            enums::ChatType::Supergroup(group) => {
                if let Ok(enums::Supergroup::Supergroup(supergroup)) =
                    functions::get_supergroup(group.supergroup_id, client_id).await
                {
                    profile.username = supergroup
                        .usernames
                        .and_then(|names| names.active_usernames.into_iter().next())
                        .unwrap_or_default();
                    profile.members = supergroup.member_count;
                }
                if let Ok(enums::SupergroupFullInfo::SupergroupFullInfo(full)) =
                    functions::get_supergroup_full_info(group.supergroup_id, client_id).await
                {
                    profile.bio = full.description;
                    if full.member_count > 0 {
                        profile.members = full.member_count;
                    }
                }
            }
            enums::ChatType::Secret(secret) => {
                if let Ok(enums::User::User(user)) =
                    functions::get_user(secret.user_id, client_id).await
                {
                    profile.phone = user.phone_number;
                }
            }
        }
        Ok(profile)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_ask_telegram_for_their_kind() {
        assert_eq!(
            serde_json::to_value(SharedKind::ALL).expect("json"),
            serde_json::json!(["media", "files", "links", "music", "voice", "gifs"])
        );
        assert!(matches!(
            shared_filter(SharedKind::Voice),
            enums::SearchMessagesFilter::VoiceAndVideoNote
        ));
        assert!(matches!(
            topic_of(Some("42")),
            Ok(Some(enums::MessageTopic::SavedMessages(
                types::MessageTopicSavedMessages {
                    saved_messages_topic_id: 42
                }
            )))
        ));
        assert!(topic_of(Some("x")).is_err());
        assert!(matches!(topic_of(None), Ok(None)));
    }
}
