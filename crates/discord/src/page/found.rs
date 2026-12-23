//! What an account finds again outside its chats: the messages that mention
//! it, those it kept, its notes on people, its servers' events; and the
//! posts of a forum.

use crm_chat_core::{
    ForumTopic, NewEvent, NewThread, NotedMessage, NotedPage, PlannedEvent, TopicPage,
};
use crm_chat_network::{Error, GroupEvents, KeptMessages, MentionsInbox, PersonNotes, Result};

use super::{base_id, convert_message, convert_topic, AccountRuntime, Accounts};
use crate::inbox::Found;

fn said(error: crate::Error) -> Error {
    Error::new(error.to_string())
}

/// A person as the page names them: `user:<id>`, or the id.
fn user_id(user: &str) -> &str {
    user.strip_prefix("user:").unwrap_or(user)
}

impl AccountRuntime {
    /// Messages out of their chats, as the page shows them.
    async fn noted(&self, found: Vec<Found>, next: Option<String>) -> Result<NotedPage> {
        let state = self.client()?.state().read().await;
        let mut inner = self.inner.lock().expect("discord account lock");
        let messages = found.into_iter().filter_map(|one| {
            let chats = [&state.dialogs_and_groups, &state.forums];
            let chat = chats.iter().find_map(|chats| chats.get(&one.chat));
            let chat_title = chat.map(|chat| chat.title.clone()).unwrap_or_default();
            let (chat_id, title, thread) = match &one.topic {
                Some(topic) => {
                    let name = {
                        let names = inner.names.read().expect("names lock");
                        names.channels.get(topic).cloned().unwrap_or_default()
                    };
                    let tag = format!("t{}", inner.topic_num(topic));
                    let title = [name, chat_title];
                    let title = title.iter().filter(|name| !name.is_empty());
                    let title: Vec<_> = title.map(String::as_str).collect();
                    (
                        format!("{}:{}~{tag}", self.id, one.chat),
                        title.join(" · "),
                        Some(tag),
                    )
                }
                None => (format!("{}:{}", self.id, one.chat), chat_title, None),
            };
            let message = convert_message(&one.message, thread, &mut inner);
            Some(NotedMessage {
                chat_id,
                title,
                // Of one with several files, the part with its text.
                message: message.into_iter().next()?,
            })
        });
        Ok(NotedPage {
            messages: messages.collect(),
            next,
        })
    }

    /// A page of the posts of the forum channel `chat_id` names.
    pub(super) async fn posts(
        &self,
        chat_id: &str,
        next: Option<&str>,
    ) -> std::result::Result<TopicPage, String> {
        let target = self.resolve_target(chat_id)?;
        let Some((server, channel)) = target.forum_topic else {
            return Err("Only a server has posts".to_owned());
        };
        let client = self.client()?;
        if !client.holds_posts(&server, &channel).await {
            return Ok(TopicPage {
                topics: Vec::new(),
                next: None,
                total: 0,
            });
        }
        let (posts, next) = client
            .posts(&server, &channel, next)
            .await
            .map_err(|error| error.to_string())?;
        let mut inner = self.inner.lock().expect("discord account lock");
        let topics: Vec<_> = posts
            .iter()
            .map(|post| convert_topic(post, &mut inner))
            .collect();
        Ok(TopicPage {
            total: i32::try_from(topics.len()).unwrap_or(i32::MAX),
            topics,
            next,
        })
    }
}

impl Accounts {
    pub(crate) async fn thread_started(
        &self,
        id: &str,
        chat_id: &str,
        thread: &NewThread,
    ) -> Result<ForumTopic> {
        let rt = self.active(id).await?;
        let Some((server, channel)) = rt.resolve_target(chat_id)?.forum_topic else {
            return Err(Error::new("Discord has threads in servers only"));
        };
        let text = rt.spelled(&thread.text);
        let message = thread.message.as_deref().map(base_id);
        let started = rt
            .client()?
            .start_thread(&server, &channel, message, &thread.name, &text)
            .await
            .map_err(said)?;
        let mut inner = rt.inner.lock().expect("discord account lock");
        Ok(convert_topic(&started, &mut inner))
    }

    /// The server a chat is, or is in.
    async fn server_of(&self, id: &str, chat_id: &str) -> Result<Option<String>> {
        let rt = self.active(id).await?;
        let target = rt.resolve_target(chat_id)?;
        let state = rt.client()?.state().read().await;
        let server = target.raw_chat_id;
        Ok(state.forums.contains_key(&server).then_some(server))
    }
}

#[crm_chat_network::async_trait]
impl MentionsInbox for Accounts {
    async fn mentions_of_me(&self, id: &str, from: Option<&str>) -> Result<NotedPage> {
        let rt = self.active(id).await?;
        let (found, next) = rt.client()?.mentions(from).await.map_err(said)?;
        rt.noted(found, next).await
    }

    async fn drop_mention(&self, id: &str, message_id: &str) -> Result<()> {
        let rt = self.active(id).await?;
        let dropped = rt.client()?.drop_mention(base_id(message_id)).await;
        dropped.map_err(said)
    }
}

#[crm_chat_network::async_trait]
impl KeptMessages for Accounts {
    async fn kept_messages(&self, id: &str, from: Option<&str>) -> Result<NotedPage> {
        let rt = self.active(id).await?;
        let (found, next) = rt.client()?.kept(from).await.map_err(said)?;
        rt.noted(found, next).await
    }

    async fn keep_message(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
        keep: bool,
    ) -> Result<()> {
        let rt = self.active(id).await?;
        let target = rt.resolve_target(chat_id)?.discord_target;
        let kept = rt.client()?.keep(&target, base_id(message_id), keep).await;
        kept.map_err(said)
    }
}

#[crm_chat_network::async_trait]
impl PersonNotes for Accounts {
    async fn person_note(&self, id: &str, user: &str) -> Result<String> {
        let rt = self.active(id).await?;
        let client = rt.connected().await?;
        client.note(user_id(user)).await.map_err(said)
    }

    async fn set_person_note(&self, id: &str, user: &str, text: &str) -> Result<()> {
        let rt = self.active(id).await?;
        let client = rt.connected().await?;
        let set = client.set_note(user_id(user), text.trim()).await;
        set.map_err(said)
    }
}

#[crm_chat_network::async_trait]
impl GroupEvents for Accounts {
    async fn group_events(&self, id: &str, chat_id: &str) -> Result<Vec<PlannedEvent>> {
        let Some(server) = self.server_of(id, chat_id).await? else {
            // A group DM plans nothing.
            return Ok(Vec::new());
        };
        let rt = self.active(id).await?;
        let (events, mine) = rt.client()?.planned(&server).await.map_err(said)?;
        let inner = rt.inner.lock().expect("discord account lock");
        let names = inner.names.read().expect("names lock");
        let time = |time: i64| i32::try_from(time).unwrap_or(i32::MAX);
        Ok(events
            .into_iter()
            .map(|event| {
                let channel = event
                    .channel
                    .and_then(|id| names.channels.get(&id).cloned());
                PlannedEvent {
                    mine: mine.contains(&event.id),
                    id: event.id,
                    title: event.title,
                    description: event.description,
                    place: channel.unwrap_or(event.place),
                    start: time(event.start),
                    end: event.end.map(time),
                    on: event.on,
                    coming: i32::try_from(event.coming).unwrap_or(i32::MAX),
                }
            })
            .collect())
    }

    async fn join_event(&self, id: &str, chat_id: &str, event: &str, come: bool) -> Result<()> {
        let server = self.server_of(id, chat_id).await?;
        let server = server.ok_or_else(|| Error::new("There is no such event"))?;
        let rt = self.active(id).await?;
        let said_so = rt.client()?.come(&server, event, come).await;
        said_so.map_err(said)
    }

    fn makes_events(&self) -> bool {
        true
    }

    async fn make_event(&self, id: &str, chat_id: &str, event: &NewEvent) -> Result<()> {
        let server = self.server_of(id, chat_id).await?;
        let server = server.ok_or_else(|| Error::new("A group DM plans no events"))?;
        let rt = self.active(id).await?;
        rt.client()?.plan(&server, event).await.map_err(said)
    }
}
