//! Telegram's own search, through TDLib: chats by name (the account's, then
//! Telegram's server and public chats), messages across every chat, and
//! messages in one chat, also only one member's ("Messages from", the
//! search's "from:"; `searchChatMessages` with a `sender_id`), and the
//! members to pick one from (`searchChatMembers`). Also history pages
//! around a found message and after it, so the open chat can jump there
//! and scroll on.

use serde::Serialize;
use tdlib_rs::{enums, functions, types};

use super::{
    chat_row, chat_tdlib_id, enrich, message_from_td, public_error, ChatPreview, Client, Message,
    Sender, OLDER_PAGE,
};

/// Results per search, as Telegram's apps show at first.
const SEARCH_LIMIT: i32 = 50;
/// Members a "from:" search offers, as Telegram's apps list them.
const MEMBER_LIMIT: i32 = 50;
/// Messages on each side of a found one.
const AROUND: i32 = 20;

/// A chat a name search found: a row for the list, and whether it is only
/// Telegram's (a public chat the account has not joined).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FoundChat {
    #[serde(flatten)]
    pub row: ChatPreview,
    pub global: bool,
}

/// A message a search found, with its chat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundMessage {
    pub chat_id: String,
    pub message: Message,
}

impl Client {
    /// Chats whose name matches: the account's first, then Telegram's.
    pub async fn search_chats(&self, id: &str, query: &str) -> Result<Vec<FoundChat>, String> {
        let client_id = self.ready_client(id)?;
        let query = query.trim();
        if query.is_empty() {
            return Ok(Vec::new());
        }
        let me = self.me_id(client_id).await;
        let mut found: Vec<FoundChat> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let searches = [
            (
                functions::search_chats(query.to_owned(), None, SEARCH_LIMIT, client_id).await,
                false,
            ),
            (
                functions::search_chats_on_server(query.to_owned(), None, SEARCH_LIMIT, client_id)
                    .await,
                false,
            ),
            (
                functions::search_public_chats(query.to_owned(), None, client_id).await,
                true,
            ),
        ];
        for (result, global) in searches {
            let Ok(enums::Chats::Chats(chats)) = result else {
                continue;
            };
            for td_chat_id in chats.chat_ids {
                if !seen.insert(td_chat_id) {
                    continue;
                }
                if let Ok(enums::Chat::Chat(chat)) =
                    functions::get_chat(td_chat_id, client_id).await
                {
                    let row = chat_row(id, chat, me);
                    let global = global && row.order == "0";
                    found.push(FoundChat { row, global });
                }
            }
        }
        Ok(found)
    }

    /// Messages in every chat that contain `query`, newest first.
    pub async fn search_messages(
        &self,
        id: &str,
        query: &str,
    ) -> Result<Vec<FoundMessage>, String> {
        let client_id = self.ready_client(id)?;
        let query = query.trim();
        if query.is_empty() {
            return Ok(Vec::new());
        }
        let enums::FoundMessages::FoundMessages(found) = functions::search_messages(
            None,
            query.to_owned(),
            String::new(),
            SEARCH_LIMIT,
            None,
            None,
            0,
            0,
            client_id,
        )
        .await
        .map_err(public_error)?;
        let mut results = Vec::new();
        let mut names = enrich::Names::default();
        for message in found.messages {
            let td_chat_id = message.chat_id;
            let mut parsed = vec![message_from_td(message)];
            enrich::enrich_with(&mut parsed, td_chat_id, client_id, &mut names).await;
            results.extend(parsed.into_iter().map(|message| FoundMessage {
                chat_id: format!("{id}:{td_chat_id}"),
                message,
            }));
        }
        Ok(results)
    }

    /// Messages in one chat that contain `query`, newest first.
    pub async fn search_chat_messages(
        &self,
        id: &str,
        chat_id: &str,
        query: &str,
    ) -> Result<Vec<Message>, String> {
        self.search_chat_from(id, chat_id, query, None).await
    }

    /// Messages in one chat that contain `query`, newest first; with a
    /// `sender` (`user:<id>`, `chat:<id>`, or `me` for this account) only
    /// theirs, and with no words every one of theirs.
    pub async fn search_chat_from(
        &self,
        id: &str,
        chat_id: &str,
        query: &str,
        sender: Option<&str>,
    ) -> Result<Vec<Message>, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let query = query.trim();
        let sender = match sender.filter(|sender| !sender.is_empty()) {
            Some("me") => Some(sender_of(&format!("user:{}", self.me_id(client_id).await))?),
            Some(sender) => Some(sender_of(sender)?),
            None => None,
        };
        if query.is_empty() && sender.is_none() {
            return Ok(Vec::new());
        }
        functions::get_chat(td_chat_id, client_id)
            .await
            .map_err(public_error)?;
        let enums::FoundChatMessages::FoundChatMessages(found) = functions::search_chat_messages(
            td_chat_id,
            // In a forum topic or comment thread, only its messages.
            crate::threads::topic_of(chat_id),
            query.to_owned(),
            sender,
            0,
            0,
            SEARCH_LIMIT,
            None,
            client_id,
        )
        .await
        .map_err(public_error)?;
        let mut messages = found
            .messages
            .into_iter()
            .map(message_from_td)
            .collect::<Vec<_>>();
        enrich::enrich(&mut messages, td_chat_id, client_id).await;
        Ok(messages)
    }

    /// A group's members whose name or username matches `query` (the first
    /// ones for an empty query), to search one's messages. Members who left
    /// or were banned are left out; a channel lists only what Telegram
    /// shows its admins.
    pub async fn chat_members(
        &self,
        id: &str,
        chat_id: &str,
        query: &str,
    ) -> Result<Vec<Sender>, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        functions::get_chat(td_chat_id, client_id)
            .await
            .map_err(public_error)?;
        let enums::ChatMembers::ChatMembers(found) = functions::search_chat_members(
            td_chat_id,
            query.trim().to_owned(),
            MEMBER_LIMIT,
            None,
            client_id,
        )
        .await
        .map_err(public_error)?;
        let mut names = enrich::Names::default();
        let mut members = Vec::new();
        for member in found.members {
            if matches!(
                member.status,
                enums::ChatMemberStatus::Left | enums::ChatMemberStatus::Banned(_)
            ) {
                continue;
            }
            let reference = super::sender_ref(&member.member_id);
            let name = names.of(&reference, client_id).await;
            members.push(Sender {
                id: reference,
                name,
            });
        }
        Ok(members)
    }

    /// The history around a message, oldest first: some older, the message,
    /// some newer. For jumping to a found or replied message.
    pub async fn messages_around(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
    ) -> Result<Vec<Message>, String> {
        if let Some(thread) = crate::threads::Thread::of(chat_id) {
            return self.thread_around(id, chat_id, thread, message).await;
        }
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let from = message
            .parse::<i64>()
            .map_err(|_| "message id is not a Telegram id".to_owned())?;
        functions::get_chat(td_chat_id, client_id)
            .await
            .map_err(public_error)?;
        // Ask once for the message and those around it, then fill each side
        // TDLib answered short from its cache.
        let mut found = history(td_chat_id, from, -AROUND, 2 * AROUND + 1, client_id).await?;
        if !found.iter().any(|message| message.id == from.to_string()) {
            if let Ok(enums::Message::Message(message)) =
                functions::get_message(td_chat_id, from, client_id).await
            {
                found.push(message_from_td(message));
            }
        }
        let older = found.iter().filter(|m| id_of(m) < from).count();
        if older < usize::try_from(AROUND).unwrap_or(0) {
            found.extend(history(td_chat_id, from, 0, AROUND + 1, client_id).await?);
        }
        let page = sorted(found);
        let newest = page.last().map(id_of).unwrap_or(from) <= from;
        Ok(self
            .finish_page(id, td_chat_id, client_id, page, newest)
            .await)
    }

    /// Up to a page of messages newer than `after`, oldest first; empty once
    /// the chat's newest message is loaded.
    pub async fn messages_after(
        &self,
        id: &str,
        chat_id: &str,
        after: &str,
    ) -> Result<Vec<Message>, String> {
        if let Some(thread) = crate::threads::Thread::of(chat_id) {
            return self.thread_after(id, chat_id, thread, after).await;
        }
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let from = after
            .parse::<i64>()
            .map_err(|_| "message id is not a Telegram id".to_owned())?;
        let page_size = i32::try_from(OLDER_PAGE).unwrap_or(100) - 1;
        let found = history(td_chat_id, from, -page_size, page_size + 1, client_id).await?;
        let page = sorted(found.into_iter().filter(|m| id_of(m) > from).collect());
        let newest = page.len() < usize::try_from(page_size).unwrap_or(0);
        Ok(self
            .finish_page(id, td_chat_id, client_id, page, newest)
            .await)
    }
}

/// TDLib's sender for `user:<id>` or `chat:<id>`.
fn sender_of(reference: &str) -> Result<enums::MessageSender, String> {
    let bad = || "sender is not a user or chat id".to_owned();
    let (kind, number) = reference.split_once(':').ok_or_else(bad)?;
    let number = number.parse::<i64>().map_err(|_| bad())?;
    match kind {
        "user" if number > 0 => Ok(enums::MessageSender::User(types::MessageSenderUser {
            user_id: number,
        })),
        "chat" => Ok(enums::MessageSender::Chat(types::MessageSenderChat {
            chat_id: number,
        })),
        _ => Err(bad()),
    }
}

fn id_of(message: &Message) -> i64 {
    message.id.parse().unwrap_or(0)
}

/// Oldest first, each message once.
fn sorted(mut messages: Vec<Message>) -> Vec<Message> {
    messages.sort_by_key(id_of);
    messages.dedup_by(|a, b| a.id == b.id);
    messages
}

async fn history(
    chat_id: i64,
    from: i64,
    offset: i32,
    limit: i32,
    client_id: i32,
) -> Result<Vec<Message>, String> {
    let enums::Messages::Messages(page) =
        functions::get_chat_history(chat_id, from, offset, limit, false, client_id)
            .await
            .map_err(public_error)?;
    Ok(page
        .messages
        .into_iter()
        .flatten()
        .map(message_from_td)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::{sender_of, sorted};
    use crate::Message;
    use tdlib_rs::{enums, types};

    #[test]
    fn a_sender_filter_names_a_user_or_a_chat() {
        assert_eq!(
            sender_of("user:42"),
            Ok(enums::MessageSender::User(types::MessageSenderUser {
                user_id: 42
            }))
        );
        assert_eq!(
            sender_of("chat:-1001234"),
            Ok(enums::MessageSender::Chat(types::MessageSenderChat {
                chat_id: -1_001_234
            }))
        );
        assert!(sender_of("user:0").is_err());
        assert!(sender_of("user:abc").is_err());
        assert!(sender_of("42").is_err());
        assert!(sender_of("bot:42").is_err());
    }

    #[test]
    fn pages_are_oldest_first_without_repeats() {
        let message = |id: &str| Message {
            id: id.into(),
            ..Message::default()
        };
        let ids = sorted(vec![
            message("30"),
            message("10"),
            message("30"),
            message("20"),
        ])
        .into_iter()
        .map(|m| m.id)
        .collect::<Vec<_>>();
        assert_eq!(ids, ["10", "20", "30"]);
    }
}
