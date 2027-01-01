//! Telegram's own search, through TDLib: chats by name (the account's, then
//! Telegram's server and public chats), messages across every chat, and
//! messages in one chat, also only one member's ("Messages from", the
//! search's "from:"; `searchChatMessages` with a `sender_id`), and the
//! members to pick one from (`searchChatMembers`). Also history pages
//! around a found message and after it, so the open chat can jump there
//! and scroll on.

use tdlib_rs::{enums, functions, types};

pub use crm_chat_core::{FoundChat, FoundMessage};
use crm_chat_core::{FoundPage, SearchQuery};

use super::{
    chat_tdlib_id, enrich, message_from_td, public_error, Client, Message, Sender, OLDER_PAGE,
};
use crate::rights::row;

/// Results per search, as Telegram's apps show at first.
const SEARCH_LIMIT: i32 = 50;
/// Members a "from:" search offers, as Telegram's apps list them.
const MEMBER_LIMIT: i32 = 50;
/// Messages on each side of a found one.
const AROUND: i32 = 20;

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
                    let row = row(&self.shared, client_id, id, chat, me);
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

/// A page of the search with filters.
const FOUND_PAGE: i32 = 50;
/// A day, in seconds.
const HOUR: i32 = 3_600;

/// How many messages are looked at on either side of a day's start.
const NEAR: i32 = 40;

/// Whether a query for public posts is one word with its `#` or `$`, which
/// Telegram finds by the tag itself.
fn is_tag(text: &str) -> bool {
    text.strip_prefix(['#', '$'])
        .is_some_and(|word| !word.is_empty() && !word.contains([' ', '#', '$']))
}

/// What an account without Premium is told where words are looked for.
const WORDS_NEED_PREMIUM: &str =
    "Telegram searches public posts by words for Premium accounts only. Search for a #hashtag.";

/// Why no more public posts are found.
fn posts_refusal(limits: Option<&types::PublicPostSearchLimits>) -> String {
    let hours = limits.map_or(0, |limits| (limits.next_free_query_in + 3_599) / 3_600);
    let when = match hours {
        ..=0 => "later".to_owned(),
        1 => "in an hour".to_owned(),
        hours => format!("in {hours} hours"),
    };
    format!("Today's free searches of public posts are used up. Search again {when}, or for a #hashtag.")
}

impl Client {
    /// Messages by words, kind, sender and date, a page at a time: of one
    /// chat, of all, or of public channels.
    pub async fn find_messages(&self, id: &str, query: &SearchQuery) -> Result<FoundPage, String> {
        let client_id = self.ready_client(id)?;
        let text = query.text.trim().to_owned();
        let filter = query.kind.map(crate::profile::shared_filter);
        let offset = query.from.clone().unwrap_or_default();
        let mut page = FoundPage::default();
        let (found, next) = if query.public {
            if text.is_empty() {
                return Ok(page);
            }
            if is_tag(&text) {
                let enums::FoundMessages::FoundMessages(found) =
                    functions::search_public_messages_by_tag(text, offset, FOUND_PAGE, client_id)
                        .await
                        .map_err(public_error)?;
                (found.messages, found.next_offset)
            } else {
                // 0 Stars: a search that costs is never bought here.
                let answer =
                    functions::search_public_posts(text, offset, FOUND_PAGE, 0, client_id).await;
                let enums::FoundPublicPosts::FoundPublicPosts(found) = match answer {
                    Ok(found) => found,
                    Err(error) if error.message == "PREMIUM_ACCOUNT_REQUIRED" => {
                        page.refusal = WORDS_NEED_PREMIUM.into();
                        return Ok(page);
                    }
                    Err(error) => return Err(public_error(error)),
                };
                if found.are_limits_exceeded {
                    page.refusal = posts_refusal(found.search_limits.as_ref());
                }
                (found.messages, found.next_offset)
            }
        } else if query.chat_id.is_empty() {
            if text.is_empty() && filter.is_none() {
                return Ok(page);
            }
            let enums::FoundMessages::FoundMessages(found) = functions::search_messages(
                None,
                text,
                offset,
                FOUND_PAGE,
                filter,
                None,
                query.after,
                query.before,
                client_id,
            )
            .await
            .map_err(public_error)?;
            (found.messages, found.next_offset)
        } else {
            self.find_in_chat(id, client_id, query, text, filter)
                .await?
        };
        page.next = (!next.is_empty()).then_some(next);
        let me = self.me_id(client_id).await;
        let mut names = enrich::Names::default();
        let mut chats = std::collections::HashSet::new();
        for message in found {
            if (query.after > 0 && message.date < query.after)
                || (query.before > 0 && message.date > query.before)
            {
                continue;
            }
            let td_chat_id = message.chat_id;
            let mut parsed = vec![message_from_td(message)];
            enrich::enrich_with(&mut parsed, td_chat_id, client_id, &mut names).await;
            page.messages
                .extend(parsed.into_iter().map(|message| FoundMessage {
                    chat_id: format!("{id}:{td_chat_id}"),
                    message,
                }));
            if query.chat_id.is_empty() && chats.insert(td_chat_id) {
                if let Ok(enums::Chat::Chat(chat)) =
                    functions::get_chat(td_chat_id, client_id).await
                {
                    let row = row(&self.shared, client_id, id, chat, me);
                    if row.order == "0" {
                        page.chats.push(row);
                    }
                }
            }
        }
        Ok(page)
    }

    /// [`find_messages`](Self::find_messages) in one chat or its topic.
    /// Telegram takes no dates here: the search starts from the last
    /// message before `before`, and stops at the first older than `after`.
    async fn find_in_chat(
        &self,
        id: &str,
        client_id: i32,
        query: &SearchQuery,
        text: String,
        filter: Option<enums::SearchMessagesFilter>,
    ) -> Result<(Vec<types::Message>, String), String> {
        let td_chat_id = chat_tdlib_id(id, &query.chat_id)?;
        let sender = match query.sender.as_deref().filter(|sender| !sender.is_empty()) {
            Some("me") => Some(sender_of(&format!("user:{}", self.me_id(client_id).await))?),
            Some(sender) => Some(sender_of(sender)?),
            None => None,
        };
        let nothing = || (Vec::new(), String::new());
        if text.is_empty()
            && sender.is_none()
            && filter.is_none()
            && query.after == 0
            && query.before == 0
        {
            return Ok(nothing());
        }
        functions::get_chat(td_chat_id, client_id)
            .await
            .map_err(public_error)?;
        // The first page of a search up to a day has that day's last
        // message in it too.
        let (from, offset) = match &query.from {
            Some(from) => (crate::actions::message_id(from)?, 0),
            None if query.before > 0 => {
                match functions::get_chat_message_by_date(td_chat_id, query.before, client_id).await
                {
                    Ok(enums::Message::Message(last)) => (last.id, -1),
                    Err(error) if error.code == 404 => return Ok(nothing()),
                    Err(error) => return Err(public_error(error)),
                }
            }
            None => (0, 0),
        };
        let enums::FoundChatMessages::FoundChatMessages(found) = functions::search_chat_messages(
            td_chat_id,
            crate::threads::topic_of(&query.chat_id),
            text,
            sender,
            from,
            offset,
            FOUND_PAGE,
            filter,
            client_id,
        )
        .await
        .map_err(public_error)?;
        let past = found
            .messages
            .last()
            .is_some_and(|oldest| query.after > 0 && oldest.date < query.after);
        let next = if found.next_from_message_id == 0 || past {
            String::new()
        } else {
            found.next_from_message_id.to_string()
        };
        Ok((found.messages, next))
    }

    /// The first message at or after `date`, else the last before it.
    pub async fn message_at(
        &self,
        id: &str,
        chat_id: &str,
        date: i32,
    ) -> Result<Option<String>, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        functions::get_chat(td_chat_id, client_id)
            .await
            .map_err(public_error)?;
        let last_until = |date: i32| async move {
            match functions::get_chat_message_by_date(td_chat_id, date, client_id).await {
                Ok(enums::Message::Message(message)) => Ok(Some(message)),
                Err(error) if error.code == 404 => Ok(None),
                Err(error) => Err(public_error(error)),
            }
        };
        let topic = crate::threads::topic_of(chat_id);
        let near = |from: i64, offset: i32, limit: i32| {
            let topic = topic.clone();
            async move {
                if topic.is_none() {
                    return history(td_chat_id, from, offset, limit, client_id).await;
                }
                let enums::FoundChatMessages::FoundChatMessages(found) =
                    functions::search_chat_messages(
                        td_chat_id,
                        topic,
                        String::new(),
                        None,
                        from,
                        offset,
                        limit,
                        None,
                        client_id,
                    )
                    .await
                    .map_err(public_error)?;
                Ok(found.messages.into_iter().map(message_from_td).collect())
            }
        };
        let of_day = |messages: &[Message]| messages.iter().any(|message| message.date >= date);
        // Most often the one right after the day before's last.
        let before = last_until(date.saturating_sub(1)).await?;
        if let Some(before) = &before {
            let after = sorted(near(before.id, -NEAR, NEAR + 1).await?);
            if of_day(&after) {
                return Ok(first_at(&after, date));
            }
        }
        // TDLib may answer with less than there is, the first message alone
        // too: that nothing is of the day is known by the date only.
        let dated = |until: i32| async move {
            Ok::<_, String>(last_until(until).await?.map(|found| (found.date, found)))
        };
        let Some(first) = first_since(date, crate::places::now(), dated).await? else {
            return Ok(before.map(|message| message.id.to_string()));
        };
        // Those of the same second, or of the topic.
        let mut around = near(first.id, -NEAR, 2 * NEAR).await?;
        if topic.is_none() {
            around.push(message_from_td(first));
        }
        Ok(first_at(&sorted(around), date))
    }
}

/// The first at or after `date`, by asking for the last until some moment:
/// first ever later, until there is one, then ever closer to `date`.
async fn first_since<T, F>(
    date: i32,
    now: i32,
    last_until: impl Fn(i32) -> F,
) -> Result<Option<T>, String>
where
    F: std::future::Future<Output = Result<Option<(i32, T)>, String>>,
{
    let mut step = HOUR;
    let (mut at, mut first) = loop {
        let until = date.saturating_add(step);
        match last_until(until).await? {
            Some((at, found)) if at >= date => break (at, found),
            _ if until >= now => return Ok(None),
            _ => step = step.saturating_mul(4),
        }
    };
    // Nothing of `date` or later is sent before `low`.
    let mut low = date;
    while low < at {
        let middle = low + (at - low) / 2;
        match last_until(middle).await? {
            Some((earlier, found)) if earlier >= date => (at, first) = (earlier, found),
            _ => low = middle + 1,
        }
    }
    Ok(Some(first))
}

/// Of messages oldest first, the first at or after `date`, else the last.
fn first_at(messages: &[Message], date: i32) -> Option<String> {
    messages
        .iter()
        .find(|message| message.date >= date)
        .or(messages.last())
        .map(|message| message.id.clone())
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
    use super::{first_at, first_since, is_tag, posts_refusal, sender_of, sorted};
    use crate::Message;
    use tdlib_rs::{enums, types};

    #[test]
    fn a_day_starts_at_its_first_message() {
        let at = |id: &str, date: i32| Message {
            id: id.into(),
            date,
            ..Message::default()
        };
        let page = [at("1", 10), at("2", 20), at("3", 30)];
        assert_eq!(first_at(&page, 20).as_deref(), Some("2"));
        assert_eq!(first_at(&page, 21).as_deref(), Some("3"));
        assert_eq!(first_at(&page, 99).as_deref(), Some("3"));
        assert_eq!(first_at(&[], 1), None);
    }

    #[tokio::test]
    async fn a_day_is_found_by_its_date_alone() {
        const DAY: i32 = 86_400;
        let sent = [5, DAY - 1, DAY + 70, DAY + 71, 2 * DAY, 9 * DAY];
        let asked = std::cell::Cell::new(0);
        let last_until = |until: i32| {
            asked.set(asked.get() + 1);
            let last = sent.iter().rev().find(|at| **at <= until);
            let last = last.map(|at| (*at, *at));
            async move { Ok(last) }
        };
        let now = 10 * DAY;
        let first = |date| first_since(date, now, last_until);
        assert_eq!(first(0).await, Ok(Some(5)));
        assert_eq!(first(DAY).await, Ok(Some(DAY + 70)));
        assert_eq!(first(2 * DAY).await, Ok(Some(2 * DAY)));
        assert_eq!(first(3 * DAY).await, Ok(Some(9 * DAY)));
        assert!(asked.get() < 80, "{}", asked.get());
        assert_eq!(first(9 * DAY + 1).await, Ok(None));
    }

    #[test]
    fn a_tag_is_one_word_and_used_up_searches_say_when() {
        assert!(is_tag("#news") && is_tag("$TON"));
        assert!(!is_tag("#") && !is_tag("news") && !is_tag("#a b") && !is_tag("#a#b"));
        let limits = types::PublicPostSearchLimits {
            next_free_query_in: 7_000,
            ..types::PublicPostSearchLimits::default()
        };
        assert!(posts_refusal(Some(&limits)).contains("in 2 hours"));
        assert!(posts_refusal(None).contains("later"));
    }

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
