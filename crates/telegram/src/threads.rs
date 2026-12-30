//! Forum topics and the comments under channel posts.
//!
//! The page opens a forum topic, and a channel post's comments, as a chat of
//! its own: the chat's id with the thread after a `~`.
//! `<account>:<forum>~t<topic>` is a topic of a forum supergroup (TDLib's
//! `forum_topic_id`); `<account>:<group>~c<message>` is the thread of
//! replies to one message: a channel post's comments, in the channel's
//! discussion group, under that group's copy of the post. Every command
//! takes such an id: `chat_tdlib_id` reads the chat in it, and history,
//! sending, drafts, typing, search and read marks go to the thread
//! (`topic_of`, `source_of`). The page's `~topics` (a forum's topic list)
//! names no thread.

use std::collections::HashSet;

use tdlib_rs::{enums, functions, types};

pub use crm_chat_core::{CommentThread, ForumTopic, TopicInfo, TopicPage, TopicState};

use super::{
    chat_tdlib_id, draft_text, enrich, history, message_from_td, public_error, Client, Message,
    Sender, HISTORY_LIMIT, OLDER_PAGE, SERVER_ID_STEP,
};

/// Between a chat's id and its thread.
const SEPARATOR: char = '~';
/// Topics asked for at once: getForumTopics' most.
pub(crate) const TOPICS_PAGE: i32 = 100;
/// Messages on each side of one jumped to, as `search.rs` asks.
const AROUND: i32 = 20;
/// "Go to first message" in a topic pages back at most this many times.
const FIRST_PAGES: usize = 1_000;

/// A thread a chat id names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Thread {
    /// A forum topic, by its `forum_topic_id`.
    Topic(i32),
    /// The replies to one message (a channel post's comments), by the id of
    /// that message in the discussion group: the thread's first message.
    Comments(i64),
}

impl Thread {
    /// The thread in a chat id, if it names one.
    pub(crate) fn of(chat_id: &str) -> Option<Self> {
        let (_, suffix) = chat_id.split_once(SEPARATOR)?;
        if let Some(topic) = suffix.strip_prefix('t') {
            return topic.parse().ok().map(Self::Topic);
        }
        suffix
            .strip_prefix('c')
            .and_then(|message| message.parse().ok())
            .map(Self::Comments)
    }

    /// What follows the chat id's `~`.
    pub(crate) fn suffix(self) -> String {
        match self {
            Self::Topic(topic) => format!("t{topic}"),
            Self::Comments(message) => format!("c{message}"),
        }
    }

    /// sendMessage's, setChatDraftMessage's and sendChatAction's `topic_id`.
    pub(crate) fn topic(self) -> enums::MessageTopic {
        match self {
            Self::Topic(forum_topic_id) => {
                enums::MessageTopic::Forum(types::MessageTopicForum { forum_topic_id })
            }
            Self::Comments(message_thread_id) => {
                enums::MessageTopic::Thread(types::MessageTopicThread { message_thread_id })
            }
        }
    }

    /// Where viewMessages is told the messages were read.
    pub(crate) fn source(self) -> enums::MessageSource {
        match self {
            Self::Topic(_) => enums::MessageSource::ForumTopicHistory,
            Self::Comments(_) => enums::MessageSource::MessageThreadHistory,
        }
    }

    /// The message the thread hangs from: a topic's first, the service
    /// message that created it (a topic's id is that message's server id),
    /// or the discussion group's copy of the post.
    pub(crate) fn root(self) -> i64 {
        match self {
            Self::Topic(topic) => i64::from(topic) * SERVER_ID_STEP,
            Self::Comments(message) => message,
        }
    }
}

/// A chat id without its thread.
pub(crate) fn base(chat_id: &str) -> &str {
    chat_id.split(SEPARATOR).next().unwrap_or(chat_id)
}

/// The topic a chat id sends to, for TDLib's `topic_id`; None for a chat.
pub(crate) fn topic_of(chat_id: &str) -> Option<enums::MessageTopic> {
    Thread::of(chat_id).map(Thread::topic)
}

/// Where messages of a chat id are read, for viewMessages; None for a chat
/// (TDLib then goes by whether the chat is open).
pub(crate) fn source_of(chat_id: &str) -> Option<enums::MessageSource> {
    Thread::of(chat_id).map(Thread::source)
}

/// The thread a message is in, as its chat id's suffix (`t5`, `c1048576`),
/// so the page can show a new message in its open topic or comments.
pub(crate) fn thread_name(topic: Option<&enums::MessageTopic>) -> Option<String> {
    match topic? {
        enums::MessageTopic::Forum(forum) => Some(Thread::Topic(forum.forum_topic_id).suffix()),
        enums::MessageTopic::Thread(thread) => {
            Some(Thread::Comments(thread.message_thread_id).suffix())
        }
        _ => None,
    }
}

/// TDLib's `forumTopicInfo` as the page shows a topic.
pub(crate) fn topic_info_of(info: &types::ForumTopicInfo) -> TopicInfo {
    TopicInfo {
        id: info.forum_topic_id,
        name: info.name.clone(),
        color: info.icon.color,
        emoji: if info.icon.custom_emoji_id == 0 {
            String::new()
        } else {
            info.icon.custom_emoji_id.to_string()
        },
        general: info.is_general,
        closed: info.is_closed,
        hidden: info.is_hidden,
        posts: false,
        voice: false,
        group: String::new(),
    }
}

/// What `updateForumTopic` says of a topic, as the page keeps it.
pub(crate) fn topic_state_of(update: &types::UpdateForumTopic) -> TopicState {
    TopicState {
        pinned: update.is_pinned,
        read_inbox: update.last_read_inbox_message_id.to_string(),
        mentions: update.unread_mention_count.max(0),
        muted: update.notification_settings.mute_for > 0,
        follows_mute: update.notification_settings.use_default_mute_for,
        uncounted: false,
        unread: None,
        unread_at_least: false,
    }
}

/// getForumTopics' offsets, as the page carries them: `date:message:topic`.
pub(crate) fn cursor(page: &types::ForumTopics) -> Option<String> {
    let none = page.next_offset_date == 0
        && page.next_offset_message_id == 0
        && page.next_offset_forum_topic_id == 0;
    (!none && !page.topics.is_empty()).then(|| {
        format!(
            "{}:{}:{}",
            page.next_offset_date, page.next_offset_message_id, page.next_offset_forum_topic_id
        )
    })
}

pub(crate) fn parse_cursor(next: &str) -> Result<(i32, i64, i32), String> {
    let mut parts = next.split(':');
    let mut part = || parts.next().ok_or_else(|| "bad topic cursor".to_owned());
    let date = part()?.parse().map_err(|_| "bad topic cursor".to_owned())?;
    let message = part()?.parse().map_err(|_| "bad topic cursor".to_owned())?;
    let topic = part()?.parse().map_err(|_| "bad topic cursor".to_owned())?;
    Ok((date, message, topic))
}

fn message_id(message: &str) -> Result<i64, String> {
    message
        .parse::<i64>()
        .map_err(|_| "message id is not a Telegram id".to_owned())
}

fn id_of(message: &Message) -> i64 {
    message.id.parse().unwrap_or(0)
}

/// The newest server id at or below `id`: a message still being sent has a
/// temporary id, and history from it returns nothing.
fn server_id_at_or_below(id: i64) -> i64 {
    id - id.rem_euclid(SERVER_ID_STEP)
}

/// Oldest first, each message once.
fn sorted(mut messages: Vec<Message>) -> Vec<Message> {
    messages.sort_by_key(id_of);
    messages.dedup_by(|a, b| a.id == b.id);
    messages
}

/// Whether the page shows a message: service messages (a topic's creation)
/// have no text and no media.
fn shown(message: &Message) -> bool {
    !message.text.is_empty() || message.media.is_some()
}

/// A reply to the thread's own first message is just a message in the
/// thread: Telegram's apps quote no reply then.
fn without_root_reply(mut message: Message, thread: Thread) -> Message {
    let root = thread.root().to_string();
    if message
        .reply
        .as_ref()
        .is_some_and(|reply| reply.chat_id.is_empty() && reply.message_id == root)
    {
        message.reply = None;
    }
    message
}

/// The discussion group's copy of a channel post shows on top of its
/// comments as the channel's post, as in Telegram: from the channel, not
/// "Forwarded from" it.
fn as_post(mut message: Message) -> Message {
    if let Some(forward) = message.forward.take() {
        if forward.source.is_empty() {
            message.forward = Some(forward);
        } else {
            message.sender = Some(Sender {
                id: forward.source,
                name: String::new(),
            });
        }
    }
    message
}

/// A page of a thread's history, newest first, as TDLib answers.
async fn history(
    chat: i64,
    thread: Thread,
    from: i64,
    offset: i32,
    limit: i32,
    client_id: i32,
) -> Result<Vec<Message>, String> {
    let page = match thread {
        Thread::Topic(topic) => {
            functions::get_forum_topic_history(chat, topic, from, offset, limit, client_id).await
        }
        Thread::Comments(root) => {
            functions::get_message_thread_history(chat, root, from, offset, limit, client_id).await
        }
    };
    let enums::Messages::Messages(page) = page.map_err(public_error)?;
    Ok(page
        .messages
        .into_iter()
        .flatten()
        .map(message_from_td)
        .collect())
}

/// The messages a comment thread starts from (an album's every part),
/// newest first, as the channel's post.
async fn roots(chat: i64, root: i64, client_id: i32) -> Vec<Message> {
    let messages = match functions::get_message_thread(chat, root, client_id).await {
        Ok(enums::MessageThreadInfo::MessageThreadInfo(info)) => info.messages,
        Err(_) => match functions::get_message(chat, root, client_id).await {
            Ok(enums::Message::Message(message)) => vec![message],
            Err(_) => Vec::new(),
        },
    };
    let mut messages = messages
        .into_iter()
        .map(message_from_td)
        .map(as_post)
        .collect::<Vec<_>>();
    messages.sort_by_key(|message| std::cmp::Reverse(id_of(message)));
    messages
}

/// TDLib takes a topic's unread count from the server's topic list and
/// does not add new messages to it: a topic whose newest message came in
/// after it was last read can still say 0 (the forum's row says 1). Then
/// the topic's history after the read mark is counted, up to a page. The
/// mark is the topic's or the forum's, the later: reading the forum's
/// history reads its topics too, and TDLib's topic mark can lag it.
pub(crate) async fn topic_unread(topic: &types::ForumTopic, chat: i64, client_id: i32) -> i32 {
    let chat_read = match functions::get_chat(chat, client_id).await {
        Ok(enums::Chat::Chat(chat)) => chat.last_read_inbox_message_id,
        Err(_) => 0,
    };
    let read = topic.last_read_inbox_message_id.max(chat_read);
    let newer_incoming = topic
        .last_message
        .as_ref()
        .is_some_and(|last| !last.is_outgoing && last.id > read);
    if topic.unread_count > 0 || !newer_incoming {
        return topic.unread_count.max(0);
    }
    let page = functions::get_forum_topic_history(
        chat,
        topic.info.forum_topic_id,
        0,
        0,
        UNREAD_PAGE,
        client_id,
    )
    .await;
    let counted = match page {
        Ok(enums::Messages::Messages(page)) => page
            .messages
            .into_iter()
            .flatten()
            .filter(|message| !message.is_outgoing && message.id > read)
            .count(),
        Err(_) => 0,
    };
    i32::try_from(counted).unwrap_or(i32::MAX).max(1)
}

/// The account's own newest message in a forum topic, to be read along with
/// `ids`. Once it wrote there TDLib takes all before as read and tells
/// Telegram nothing of them being read, so the topic would stay unread on
/// Telegram, and in the list that comes from there, for good.
pub(crate) async fn answered(
    chat_id: &str,
    td_chat_id: i64,
    ids: &[i64],
    client_id: i32,
) -> Option<i64> {
    let Some(Thread::Topic(topic)) = Thread::of(chat_id) else {
        return None;
    };
    let enums::ForumTopic::ForumTopic(topic) =
        functions::get_forum_topic(td_chat_id, topic, client_id)
            .await
            .ok()?;
    let last = topic.last_message?;
    (last.is_outgoing && ids.iter().all(|id| *id < last.id)).then_some(last.id)
}

/// The most messages [`topic_unread`] counts.
const UNREAD_PAGE: i32 = 100;

fn topic_from_td(topic: types::ForumTopic) -> ForumTopic {
    let thread = Thread::Topic(topic.info.forum_topic_id);
    ForumTopic {
        info: topic_info_of(&topic.info),
        pinned: topic.is_pinned,
        unread: topic.unread_count.max(0),
        unread_at_least: false,
        mentions: topic.unread_mention_count.max(0),
        order: topic.order.to_string(),
        last: topic
            .last_message
            .map(message_from_td)
            .map(|message| without_root_reply(message, thread)),
        read_inbox: topic.last_read_inbox_message_id.to_string(),
        read_outbox: topic.last_read_outbox_message_id.to_string(),
        draft: topic.draft_message.map(draft_text).unwrap_or_default(),
        muted: topic.notification_settings.mute_for > 0,
        follows_mute: topic.notification_settings.use_default_mute_for,
        uncounted: false,
    }
}

impl Client {
    /// A forum's topics as its topic list shows them, Telegram's order: a
    /// page from `next` (the page before's), or the first.
    pub async fn forum_topics(
        &self,
        id: &str,
        chat_id: &str,
        next: Option<&str>,
    ) -> Result<TopicPage, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let (date, message, topic) = next.map(parse_cursor).transpose()?.unwrap_or((0, 0, 0));
        functions::get_chat(td_chat_id, client_id)
            .await
            .map_err(public_error)?;
        let enums::ForumTopics::ForumTopics(page) = functions::get_forum_topics(
            td_chat_id,
            String::new(),
            0,
            false,
            false,
            date,
            message,
            topic,
            TOPICS_PAGE,
            client_id,
        )
        .await
        .map_err(public_error)?;
        let all = next.is_none() && cursor(&page).is_none();
        let next = cursor(&page);
        let mut counted = Vec::with_capacity(page.topics.len());
        for topic in page.topics {
            let unread = topic_unread(&topic, td_chat_id, client_id).await;
            counted.push((topic, unread));
        }
        crate::forums::listed(&self.shared, client_id, td_chat_id, &counted, all);
        let mut topics = counted
            .into_iter()
            .map(|(topic, unread)| self.counted_topic(client_id, td_chat_id, topic, unread))
            .collect::<Vec<_>>();
        self.enrich_topics(td_chat_id, client_id, &mut topics).await;
        Ok(TopicPage {
            topics,
            total: page.total_count,
            next,
        })
    }

    /// One topic of a forum, fresh: after it changed (a new message, read
    /// elsewhere, renamed).
    pub async fn forum_topic(
        &self,
        id: &str,
        chat_id: &str,
        topic_id: i32,
    ) -> Result<ForumTopic, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let enums::ForumTopic::ForumTopic(topic) =
            functions::get_forum_topic(td_chat_id, topic_id, client_id)
                .await
                .map_err(public_error)?;
        let unread = topic_unread(&topic, td_chat_id, client_id).await;
        let counted = [(topic, unread)];
        crate::forums::listed(&self.shared, client_id, td_chat_id, &counted, false);
        let [(topic, unread)] = counted;
        let mut topics = vec![self.counted_topic(client_id, td_chat_id, topic, unread)];
        self.enrich_topics(td_chat_id, client_id, &mut topics).await;
        topics.pop().ok_or_else(|| "REQUEST_FAILED".to_owned())
    }

    /// A topic with what is unread of it, as the row of its forum counts it.
    fn counted_topic(
        &self,
        client_id: i32,
        td_chat_id: i64,
        topic: types::ForumTopic,
        unread: i32,
    ) -> ForumTopic {
        let id = topic.info.forum_topic_id;
        let counted = self.shared.forums.topic(client_id, td_chat_id, id);
        ForumTopic {
            unread: counted.unwrap_or(unread),
            ..topic_from_td(topic)
        }
    }

    /// Names on the topics' newest messages.
    async fn enrich_topics(&self, td_chat_id: i64, client_id: i32, topics: &mut [ForumTopic]) {
        let mut names = enrich::Names::default();
        for topic in topics {
            if let Some(last) = topic.last.as_mut() {
                enrich::enrich_with(
                    std::slice::from_mut(last),
                    td_chat_id,
                    client_id,
                    &mut names,
                )
                .await;
            }
        }
    }

    /// A channel post's comments: where they are (the discussion group's
    /// thread under its copy of the post) and how many.
    pub async fn comment_thread(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
    ) -> Result<CommentThread, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let td_message_id = message_id(message)?;
        functions::get_chat(td_chat_id, client_id)
            .await
            .map_err(public_error)?;
        let enums::MessageThreadInfo::MessageThreadInfo(info) =
            functions::get_message_thread(td_chat_id, td_message_id, client_id)
                .await
                .map_err(public_error)?;
        let title = match functions::get_chat(info.chat_id, client_id).await {
            Ok(enums::Chat::Chat(chat)) => chat.title,
            Err(_) => String::new(),
        };
        // TDLib gets a supergroup's new messages for an account not in it
        // only while the chat is open: new comments then come live too.
        let _ = functions::open_chat(info.chat_id, client_id).await;
        Ok(CommentThread {
            chat_id: format!(
                "{id}:{}{SEPARATOR}{}",
                info.chat_id,
                Thread::Comments(info.message_thread_id).suffix()
            ),
            title,
            count: info.reply_info.map_or(0, |reply| reply.reply_count),
            unread: info.unread_message_count.max(0),
        })
    }

    /// A page of a thread's history, oldest first, as `messages` pages a
    /// chat's: the newest, or older than `before`. A comment thread starts
    /// with the post.
    pub(crate) async fn thread_messages(
        &self,
        id: &str,
        chat_id: &str,
        thread: Thread,
        before: Option<&str>,
    ) -> Result<Vec<Message>, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let before_id = before.map(message_id).transpose()?;
        // Nothing in a comment thread is older than the post.
        if let (Thread::Comments(root), Some(before)) = (thread, before_id) {
            if before <= root {
                return Ok(Vec::new());
            }
        }
        functions::get_chat(td_chat_id, client_id)
            .await
            .map_err(public_error)?;
        let limit = if before.is_none() {
            HISTORY_LIMIT
        } else {
            OLDER_PAGE
        };
        let mut from = before_id.unwrap_or(0);
        // TDLib includes `from` itself and may answer short (what it has
        // cached): page back until `limit` or a page with nothing new.
        let mut seen: HashSet<String> = before.map(str::to_owned).into_iter().collect();
        let mut parsed: Vec<Message> = Vec::new();
        let mut started = false;
        while parsed.len() < limit {
            let remaining = i32::try_from(limit - parsed.len()).unwrap_or(1);
            let count = parsed.len();
            for message in history(td_chat_id, thread, from, 0, remaining, client_id).await? {
                if seen.insert(message.id.clone()) {
                    parsed.push(message);
                }
            }
            if parsed.len() == count {
                started = true;
                break;
            }
            let Some(oldest) = parsed.last().map(id_of) else {
                break;
            };
            from = server_id_at_or_below(oldest);
        }
        if let (true, Thread::Comments(root)) = (started, thread) {
            for message in roots(td_chat_id, root, client_id).await {
                if seen.insert(message.id.clone()) {
                    parsed.push(message);
                }
            }
        }
        parsed.reverse();
        Ok(self
            .finish_thread(id, td_chat_id, client_id, thread, parsed, before.is_none())
            .await)
    }

    /// A thread's history around a message, oldest first, for a jump.
    pub(crate) async fn thread_around(
        &self,
        id: &str,
        chat_id: &str,
        thread: Thread,
        message: &str,
    ) -> Result<Vec<Message>, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let from = message_id(message)?;
        functions::get_chat(td_chat_id, client_id)
            .await
            .map_err(public_error)?;
        let mut found =
            history(td_chat_id, thread, from, -AROUND, 2 * AROUND + 1, client_id).await?;
        let mut start = from <= thread.root();
        if !start && !found.iter().any(|message| id_of(message) == from) {
            if let Ok(enums::Message::Message(message)) =
                functions::get_message(td_chat_id, from, client_id).await
            {
                found.push(message_from_td(message));
            }
        }
        let older = found.iter().filter(|message| id_of(message) < from).count();
        if !start && older < usize::try_from(AROUND).unwrap_or(0) {
            let more = history(td_chat_id, thread, from, 0, AROUND + 1, client_id).await?;
            start = !more.iter().any(|message| id_of(message) < from);
            found.extend(more);
        }
        if let (true, Thread::Comments(root)) = (start, thread) {
            found.extend(roots(td_chat_id, root, client_id).await);
        }
        let page = sorted(found);
        let newest = page.last().map_or(from, id_of) <= from;
        Ok(self
            .finish_thread(id, td_chat_id, client_id, thread, page, newest)
            .await)
    }

    /// Up to a page of a thread's messages newer than `after`, oldest
    /// first; empty once the thread's newest is loaded.
    pub(crate) async fn thread_after(
        &self,
        id: &str,
        chat_id: &str,
        thread: Thread,
        after: &str,
    ) -> Result<Vec<Message>, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let from = message_id(after)?;
        let page_size = i32::try_from(OLDER_PAGE).unwrap_or(100) - 1;
        let found = history(
            td_chat_id,
            thread,
            from,
            -page_size,
            page_size + 1,
            client_id,
        )
        .await?;
        let page = sorted(found.into_iter().filter(|m| id_of(m) > from).collect());
        let newest = page.len() < usize::try_from(page_size).unwrap_or(0);
        Ok(self
            .finish_thread(id, td_chat_id, client_id, thread, page, newest)
            .await)
    }

    /// "Go to first message" in a thread: a comment thread's post, or a
    /// topic's oldest message with something to show, paging the topic
    /// back to its start.
    pub(crate) async fn thread_first(
        &self,
        id: &str,
        chat_id: &str,
        thread: Thread,
    ) -> Result<Option<String>, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        if let Thread::Comments(root) = thread {
            return Ok(Some(root.to_string()));
        }
        functions::get_chat(td_chat_id, client_id)
            .await
            .map_err(public_error)?;
        let page_size = i32::try_from(OLDER_PAGE).unwrap_or(100);
        let mut from = 0;
        let mut first = None;
        let mut seen = HashSet::new();
        for _ in 0..FIRST_PAGES {
            let page = history(td_chat_id, thread, from, 0, page_size, client_id).await?;
            let mut moved = false;
            for message in page {
                if seen.insert(message.id.clone()) {
                    moved = true;
                    if shown(&message) {
                        first = Some(message.id.clone());
                    }
                    from = server_id_at_or_below(id_of(&message));
                }
            }
            if !moved {
                break;
            }
        }
        Ok(first)
    }

    /// The last steps of a thread's page, as `finish_page` for a chat's:
    /// no quote of the thread's first message, names and quotes, incoming
    /// messages remembered, and the kept copies of this thread's edits and
    /// deletes put in.
    async fn finish_thread(
        &self,
        id: &str,
        td_chat_id: i64,
        client_id: i32,
        thread: Thread,
        page: Vec<Message>,
        newest: bool,
    ) -> Vec<Message> {
        let mut page = page
            .into_iter()
            .map(|message| without_root_reply(message, thread))
            .collect::<Vec<_>>();
        enrich::enrich(&mut page, td_chat_id, client_id).await;
        {
            let mut seen = self.shared.history.lock().expect("history");
            for message in &page {
                seen.remember(client_id, td_chat_id, message);
            }
        }
        let ids = page
            .iter()
            .map(|message| message.id.clone())
            .collect::<HashSet<_>>();
        let suffix = thread.suffix();
        history::merge(&self.root.join(id), td_chat_id, page, newest)
            .await
            .into_iter()
            // A kept copy of a message deleted from another thread of the
            // chat is not this thread's.
            .filter(|message| {
                ids.contains(&message.id) || message.thread.as_deref() == Some(&suffix)
            })
            .collect()
    }
}

/// What the integration helper sets up once for the `topics` and
/// `comments` steps (`integration/desktop/src/threads.rs`): a forum with a
/// topic, a channel's discussion group, and members.
impl Client {
    /// Creates a forum supergroup owned by the account.
    pub async fn create_forum(&self, id: &str, title: &str) -> Result<String, String> {
        let client_id = self.ready_client(id)?;
        // A plain supergroup, then topics on: asked for a forum straight
        // away, Telegram made the test accounts a broadcast channel.
        let enums::Chat::Chat(chat) = functions::create_new_supergroup_chat(
            title.to_owned(),
            false,
            false,
            String::new(),
            None,
            0,
            false,
            client_id,
        )
        .await
        .map_err(public_error)?;
        let chat_id = format!("{id}:{}", chat.id);
        self.make_forum(id, &chat_id).await?;
        Ok(chat_id)
    }

    /// Turns topics on in a supergroup the account owns (a test fixture:
    /// Telegram may make a new supergroup without them).
    pub async fn make_forum(&self, id: &str, chat_id: &str) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let enums::Chat::Chat(chat) = functions::get_chat(chat_tdlib_id(id, chat_id)?, client_id)
            .await
            .map_err(public_error)?;
        let enums::ChatType::Supergroup(supergroup) = chat.r#type else {
            return Err("not a supergroup".into());
        };
        if supergroup.is_channel {
            return Err("a channel, not a group: it takes no topics".into());
        }
        functions::toggle_supergroup_is_forum(
            supergroup.supergroup_id,
            true,
            false,
            false,
            client_id,
        )
        .await
        .map_err(|error| format!("{} ({})", public_error(error.clone()), error.message))
    }

    /// Creates a topic in a forum, in Telegram's blue.
    pub async fn create_topic(
        &self,
        id: &str,
        chat_id: &str,
        name: &str,
    ) -> Result<TopicInfo, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let enums::ForumTopicInfo::ForumTopicInfo(info) = functions::create_forum_topic(
            td_chat_id,
            name.to_owned(),
            false,
            types::ForumTopicIcon {
                color: 0x6F_B9_F0,
                custom_emoji_id: 0,
            },
            client_id,
        )
        .await
        .map_err(|error| format!("{} ({})", public_error(error.clone()), error.message))?;
        Ok(topic_info_of(&info))
    }

    /// A channel's discussion group (its chat id), if it has one.
    pub async fn discussion_group(
        &self,
        id: &str,
        chat_id: &str,
    ) -> Result<Option<String>, String> {
        let client_id = self.ready_client(id)?;
        let supergroup = self.supergroup_of(id, chat_id, client_id).await?;
        let enums::SupergroupFullInfo::SupergroupFullInfo(full) =
            functions::get_supergroup_full_info(supergroup, client_id)
                .await
                .map_err(public_error)?;
        Ok((full.linked_chat_id != 0).then(|| format!("{id}:{}", full.linked_chat_id)))
    }

    /// Makes a supergroup the channel's discussion group, its history
    /// visible to new members first, as Telegram requires.
    pub async fn set_discussion_group(
        &self,
        id: &str,
        channel_id: &str,
        group_id: &str,
    ) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let group = self.supergroup_of(id, group_id, client_id).await?;
        let _ = functions::toggle_supergroup_is_all_history_available(group, true, client_id).await;
        functions::set_chat_discussion_group(
            chat_tdlib_id(id, channel_id)?,
            chat_tdlib_id(id, group_id)?,
            client_id,
        )
        .await
        .map_err(public_error)
    }

    /// Adds a user to a group or channel the account may invite to.
    pub async fn add_member(&self, id: &str, chat_id: &str, user_id: i64) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let enums::FailedToAddMembers::FailedToAddMembers(failed) =
            functions::add_chat_member(chat_tdlib_id(id, chat_id)?, user_id, 0, client_id)
                .await
                .map_err(public_error)?;
        if failed.failed_to_add_members.is_empty() {
            Ok(())
        } else {
            Err("USER_PRIVACY_RESTRICTED".into())
        }
    }

    async fn supergroup_of(&self, id: &str, chat_id: &str, client_id: i32) -> Result<i64, String> {
        let enums::Chat::Chat(chat) = functions::get_chat(chat_tdlib_id(id, chat_id)?, client_id)
            .await
            .map_err(public_error)?;
        match chat.r#type {
            enums::ChatType::Supergroup(supergroup) => Ok(supergroup.supergroup_id),
            _ => Err("not a supergroup or channel".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chat_id_names_its_thread() {
        assert_eq!(Thread::of("a:-100"), None);
        assert_eq!(Thread::of("a:-100~topics"), None);
        assert_eq!(Thread::of("a:-100~t5"), Some(Thread::Topic(5)));
        assert_eq!(
            Thread::of("a:-100~c3145728"),
            Some(Thread::Comments(3_145_728))
        );
        assert_eq!(Thread::of("a:-100~tx"), None);
        assert_eq!(base("a:-100~t5"), "a:-100");
        assert_eq!(base("a:-100"), "a:-100");
        assert_eq!(crate::chat_tdlib_id("a", "a:-100~c3145728"), Ok(-100));
        assert_eq!(crate::chat_tdlib_id("a", "a:-100~topics"), Ok(-100));
    }

    #[test]
    fn a_thread_addresses_tdlib_by_its_kind() {
        assert!(matches!(
            topic_of("a:-1~t7"),
            Some(enums::MessageTopic::Forum(types::MessageTopicForum {
                forum_topic_id: 7
            }))
        ));
        assert!(matches!(
            topic_of("a:-1~c1048576"),
            Some(enums::MessageTopic::Thread(types::MessageTopicThread {
                message_thread_id: 1_048_576
            }))
        ));
        assert!(topic_of("a:-1").is_none());
        assert!(matches!(
            source_of("a:-1~t7"),
            Some(enums::MessageSource::ForumTopicHistory)
        ));
        assert!(matches!(
            source_of("a:-1~c9"),
            Some(enums::MessageSource::MessageThreadHistory)
        ));
        assert_eq!(Thread::Topic(3).root(), 3 * SERVER_ID_STEP);
        let forum = enums::MessageTopic::Forum(types::MessageTopicForum { forum_topic_id: 3 });
        assert_eq!(thread_name(Some(&forum)).as_deref(), Some("t3"));
        let replies = enums::MessageTopic::Thread(types::MessageTopicThread {
            message_thread_id: 2_097_152,
        });
        assert_eq!(thread_name(Some(&replies)).as_deref(), Some("c2097152"));
        assert_eq!(thread_name(None), None);
    }

    #[test]
    fn topic_pages_carry_their_cursor() {
        let page: types::ForumTopics = serde_json::from_value(serde_json::json!({
            "@type": "forumTopics", "total_count": 3, "topics": [],
            "next_offset_date": 0, "next_offset_message_id": 0, "next_offset_forum_topic_id": 0
        }))
        .expect("TDLib topics");
        assert_eq!(cursor(&page), None);
        assert_eq!(
            parse_cursor("1700000000:3145728:4"),
            Ok((1_700_000_000, 3_145_728, 4))
        );
        assert!(parse_cursor("1:2").is_err());
    }

    #[test]
    fn a_topic_row_reads_tdlibs_topic() {
        let topic: types::ForumTopic = serde_json::from_value(serde_json::json!({
            "@type": "forumTopic",
            "info": {"@type": "forumTopicInfo", "chat_id": -100, "forum_topic_id": 4,
                "name": "Plans", "icon": {"@type": "forumTopicIcon", "color": 7_322_096,
                    "custom_emoji_id": "5312536423851630001"},
                "creation_date": 1, "creator_id": {"@type": "messageSenderUser", "user_id": 1},
                "is_general": false, "is_outgoing": false, "is_closed": true,
                "is_hidden": false, "is_name_implicit": false},
            "order": "9000000000000000001", "is_pinned": true, "unread_count": 3,
            "last_read_inbox_message_id": 0, "last_read_outbox_message_id": 5_242_880,
            "unread_mention_count": 1, "unread_reaction_count": 0, "unread_poll_vote_count": 0,
            "notification_settings": {"@type": "chatNotificationSettings",
                "use_default_mute_for": true, "mute_for": 0,
                "use_default_sound": true, "sound_id": "0",
                "use_default_show_preview": true, "show_preview": true,
                "use_default_mute_stories": true, "mute_stories": false,
                "use_default_story_sound": true, "story_sound_id": "0",
                "use_default_show_story_poster": true, "show_story_poster": true,
                "use_default_disable_pinned_message_notifications": true,
                "disable_pinned_message_notifications": false,
                "use_default_disable_mention_notifications": true,
                "disable_mention_notifications": false}
        }))
        .expect("TDLib topic");
        let row = topic_from_td(topic);
        assert_eq!(
            serde_json::to_value(&row).unwrap(),
            serde_json::json!({
                "id": 4, "name": "Plans", "color": 7_322_096, "emoji": "5312536423851630001",
                "closed": true, "pinned": true, "unread": 3, "mentions": 1,
                "order": "9000000000000000001", "readInbox": "0",
                "readOutbox": "5242880", "muted": false, "followsMute": true
            })
        );
    }

    fn reply_to(id: &str) -> Message {
        Message {
            id: "9437184".into(),
            text: "hi".into(),
            reply: Some(crate::Reply {
                message_id: id.into(),
                chat_id: String::new(),
                sender: String::new(),
                sender_id: String::new(),
                text: String::new(),
                label: false,
                quoted: false,
            }),
            ..Message::default()
        }
    }

    #[test]
    fn a_reply_to_the_threads_first_message_quotes_nothing() {
        let thread = Thread::Comments(3_145_728);
        assert!(without_root_reply(reply_to("3145728"), thread)
            .reply
            .is_none());
        assert!(without_root_reply(reply_to("4194304"), thread)
            .reply
            .is_some());
        let topic = Thread::Topic(3);
        assert!(without_root_reply(reply_to("3145728"), topic)
            .reply
            .is_none());
    }

    #[test]
    fn the_post_on_top_of_its_comments_is_the_channels() {
        let copy = Message {
            id: "3145728".into(),
            text: "news".into(),
            forward: Some(crate::Forward {
                from: String::new(),
                source: "chat:-1001".into(),
                origin: crate::ForwardOrigin::Channel,
                chat_id: "-1001".into(),
                message_id: "1048576".into(),
                saved_chat_id: String::new(),
                saved_message_id: String::new(),
            }),
            ..Message::default()
        };
        let post = as_post(copy);
        assert!(post.forward.is_none());
        assert_eq!(
            post.sender.map(|sender| sender.id).as_deref(),
            Some("chat:-1001")
        );
    }

    #[test]
    fn a_channel_post_carries_its_comments_and_a_topic_message_its_thread() {
        let message = |channel_post: bool, topic: serde_json::Value| -> types::Message {
            serde_json::from_value(serde_json::json!({
                "@type": "message", "id": 3_145_728, "chat_id": -100,
                "sender_id": {"@type": "messageSenderChat", "chat_id": -100},
                "is_outgoing": false, "is_pinned": false, "is_from_offline": false,
                "can_be_saved": true, "has_timestamped_media": false,
                "is_channel_post": channel_post, "is_paid_star_suggested_post": false,
                "is_paid_gram_suggested_post": false, "contains_unread_mention": false,
                "contains_unread_poll_votes": false, "date": 1_700_000_000, "edit_date": 0,
                "interaction_info": {"@type": "messageInteractionInfo", "view_count": 9,
                    "forward_count": 0, "reply_info": {"@type": "messageReplyInfo",
                        "reply_count": 4, "recent_replier_ids": [],
                        "last_read_inbox_message_id": 0, "last_read_outbox_message_id": 0,
                        "last_message_id": 7_340_032}},
                "unread_reactions": [], "topic_id": topic,
                "self_destruct_in": 0.0, "auto_delete_in": 0.0, "via_bot_user_id": 0,
                "sender_business_bot_user_id": 0, "sender_boost_count": 0,
                "sender_tag": "", "paid_message_star_count": 0, "author_signature": "",
                "media_album_id": "0", "effect_id": "0", "summary_language_code": "",
                "content": {"@type": "messageText",
                    "text": {"@type": "formattedText", "text": "news", "entities": []}},
                "ephemeral_message_id": 0, "chat_instance": "0"
            }))
            .expect("TDLib message")
        };
        let post = crate::message_from_td(message(true, serde_json::Value::Null));
        assert_eq!(post.comments, Some(4));
        assert_eq!(post.thread, None);
        // In a discussion group the thread's own count is not comments.
        let in_group = crate::message_from_td(message(
            false,
            serde_json::json!({"@type": "messageTopicThread", "message_thread_id": 2_097_152}),
        ));
        assert_eq!(in_group.comments, None);
        assert_eq!(in_group.thread.as_deref(), Some("c2097152"));
        let in_topic = crate::message_from_td(message(
            false,
            serde_json::json!({"@type": "messageTopicForum", "forum_topic_id": 3}),
        ));
        assert_eq!(in_topic.thread.as_deref(), Some("t3"));
    }

    #[test]
    fn a_topic_change_reaches_the_page() {
        let event = crate::LiveEvent::Topic {
            chat_id: "a:-100".into(),
            topic_id: 3,
            info: Some(TopicInfo {
                id: 3,
                name: "Plans".into(),
                color: 1,
                emoji: String::new(),
                general: false,
                closed: false,
                hidden: false,
                posts: false,
                voice: false,
                group: String::new(),
            }),
            state: None,
        };
        assert_eq!(
            serde_json::to_value(&event).unwrap(),
            serde_json::json!({"_tag": "Topic", "chatId": "a:-100", "topicId": 3,
                "info": {"id": 3, "name": "Plans", "color": 1}})
        );
        let read = crate::LiveEvent::Topic {
            chat_id: "a:-100".into(),
            topic_id: 3,
            info: None,
            state: Some(TopicState {
                pinned: false,
                read_inbox: "5242880".into(),
                mentions: 0,
                muted: true,
                follows_mute: false,
                uncounted: false,
                unread: None,
                unread_at_least: false,
            }),
        };
        assert_eq!(
            serde_json::to_value(&read).unwrap(),
            serde_json::json!({"_tag": "Topic", "chatId": "a:-100", "topicId": 3,
                "state": {"pinned": false, "readInbox": "5242880", "mentions": 0, "muted": true}})
        );
    }

    #[test]
    fn history_pages_from_a_server_id() {
        assert_eq!(
            server_id_at_or_below(3 * SERVER_ID_STEP),
            3 * SERVER_ID_STEP
        );
        assert_eq!(
            server_id_at_or_below(3 * SERVER_ID_STEP + 5),
            3 * SERVER_ID_STEP
        );
        let shown_text = Message {
            text: "a".into(),
            ..Message::default()
        };
        assert!(shown(&shown_text));
        assert!(!shown(&Message::default()));
    }
}
