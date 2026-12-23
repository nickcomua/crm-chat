//! Threads and forum posts: starting one, and the posts of a forum channel,
//! of which Discord tells only those this account is in.

use http::Method;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::client::Client;
use crate::error::Error;
use crate::model::{ClientStateCache, Topic, TopicKind};
use crate::proto::gateway::WireGuildChannel;
use crate::server::right;

/// Posts a page of a forum channel has, as Discord's page asks.
const POSTS: usize = 25;
/// Minutes without a message until a thread leaves the list: three days,
/// Discord's own choice.
const ARCHIVE_AFTER: u32 = 4320;
const NAME_LENGTH: usize = 100;

/// Where a page of posts starts: the open ones come first, then the
/// archived.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Start {
    archived: bool,
    offset: usize,
}

impl Start {
    fn read(from: Option<&str>) -> Self {
        let (archived, offset) = match from {
            Some(from) => match from.strip_prefix('a') {
                Some(offset) => (true, offset),
                None => (false, from),
            },
            None => (false, "0"),
        };
        Self {
            archived,
            offset: offset.parse().unwrap_or(0),
        }
    }

    /// The page after this one, of which `count` came.
    fn next(self, count: usize, more: bool) -> Option<String> {
        match (self.archived, more && count > 0) {
            (false, true) => Some((self.offset + count).to_string()),
            (false, false) => Some("a0".to_owned()),
            (true, true) => Some(format!("a{}", self.offset + count)),
            (true, false) => None,
        }
    }
}

impl ClientStateCache {
    pub(crate) fn topic(&self, server: &str, channel: &str) -> Option<&Topic> {
        let server = self.forums.get(server)?;
        server.topics.iter().find(|topic| topic.id == channel)
    }

    /// Keeps threads that were looked up: they can be opened, and are not
    /// in the server's list.
    fn find_threads(&mut self, server: &str, threads: &[WireGuildChannel]) -> Vec<Topic> {
        for thread in threads {
            if self.topic(server, &thread.id).is_some() {
                continue;
            }
            let thread = WireGuildChannel {
                guild_id: Some(server.to_owned()),
                ..thread.clone()
            };
            self.upsert_guild_topic(&thread);
            let found = self.forums.get_mut(server);
            let found = found.and_then(|server| server.topics.last_mut());
            if let Some(found) = found.filter(|found| found.id == thread.id) {
                found.listed = false;
            }
        }
        let known = threads.iter().filter_map(|one| self.topic(server, &one.id));
        known.cloned().collect()
    }
}

/// The threads of an answer that this client can read.
fn read(threads: Vec<Value>) -> Vec<WireGuildChannel> {
    let threads = threads.into_iter().map(serde_json::from_value);
    threads.filter_map(Result::ok).collect()
}

impl Client {
    /// Whether a channel holds posts and no messages of its own.
    pub(crate) async fn holds_posts(&self, server: &str, channel: &str) -> bool {
        let state = self.state().read().await;
        let topic = state.topic(server, channel);
        topic.is_some_and(|topic| topic.kind == TopicKind::Posts)
    }

    /// A page of a forum channel's posts, those written in last first.
    pub(crate) async fn posts(
        &self,
        server: &str,
        channel: &str,
        from: Option<&str>,
    ) -> crate::Result<(Vec<Topic>, Option<String>)> {
        #[derive(Deserialize)]
        struct Posts {
            #[serde(default)]
            threads: Vec<Value>,
            #[serde(default)]
            has_more: bool,
        }
        let channel = crate::snowflake::parse_id(channel)?;
        let from = Start::read(from);
        let Start { archived, offset } = from;
        let page: Posts = self
            .rest()
            .request_json(
                Method::GET,
                &format!("GET /channels/{channel}/threads/search"),
                &format!(
                    "/channels/{channel}/threads/search?archived={archived}\
                     &sort_by=last_message_time&sort_order=desc&limit={POSTS}\
                     &tag_setting=match_some&offset={offset}"
                ),
                Option::<&()>::None,
                true,
            )
            .await?;
        let next = from.next(page.threads.len(), page.has_more);
        let threads = read(page.threads);
        let mut state = self.state().write().await;
        Ok((state.find_threads(server, &threads), next))
    }

    /// Starts a thread in a channel, from a message or on its own, or a
    /// post in a forum channel; `text` is its first message.
    pub(crate) async fn start_thread(
        &self,
        server: &str,
        channel: &str,
        message: Option<&str>,
        name: &str,
        text: &str,
    ) -> crate::Result<Topic> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > NAME_LENGTH {
            return Err(Error::InvalidInput(format!(
                "Give it a name of at most {NAME_LENGTH} characters"
            )));
        }
        let (kind, may) = {
            let state = self.state().read().await;
            let me = state.account.as_ref().map_or("", |own| own.id.as_str());
            let kind = state.topic(server, channel).map(|topic| topic.kind);
            let needed = match kind {
                Some(TopicKind::Posts) => right::SEND_MESSAGES,
                _ => right::CREATE_PUBLIC_THREADS,
            };
            let server = state.servers.get(server);
            let may = server.is_none_or(|one| one.rights(me, channel) & needed != 0);
            (kind, may)
        };
        if !may {
            return Err(Error::InvalidInput(
                "You may not start one here: the server does not let you".to_owned(),
            ));
        }
        let id = crate::snowflake::parse_id(channel)?;
        let posts = match kind {
            Some(TopicKind::Posts) => true,
            Some(TopicKind::Text | TopicKind::Announcement) => false,
            _ => {
                return Err(Error::InvalidInput(
                    "Threads start in a text channel or a forum".to_owned(),
                ))
            }
        };
        let (path, body) = if posts {
            if text.trim().is_empty() {
                return Err(Error::InvalidInput("Write the post's text".to_owned()));
            }
            (
                format!("/channels/{id}/threads?use_nested_fields=true"),
                json!({
                    "name": name,
                    "auto_archive_duration": ARCHIVE_AFTER,
                    "applied_tags": [],
                    "message": { "content": text, "sticker_ids": [] },
                }),
            )
        } else {
            const ANNOUNCEMENT: u8 = 10;
            const PUBLIC: u8 = 11;
            let kind = match kind {
                Some(TopicKind::Announcement) => ANNOUNCEMENT,
                _ => PUBLIC,
            };
            let path = match message {
                Some(message) => {
                    let message = crate::snowflake::parse_id(message)?;
                    format!("/channels/{id}/messages/{message}/threads")
                }
                None => format!("/channels/{id}/threads"),
            };
            let body = json!({
                "name": name,
                "type": kind,
                "auto_archive_duration": ARCHIVE_AFTER,
            });
            (path, body)
        };
        let started: WireGuildChannel = self
            .rest()
            .request_json(
                Method::POST,
                &format!("POST /channels/{id}/threads"),
                &path,
                Some(&body),
                true,
            )
            .await?;
        let started = WireGuildChannel {
            guild_id: Some(server.to_owned()),
            ..started
        };
        let topic = {
            let mut state = self.state().write().await;
            state.upsert_guild_topic(&started);
            state.topic(server, &started.id).cloned()
        };
        if !posts && !text.trim().is_empty() {
            let target = format!("{server}~t{}", started.id);
            self.send_text(&target, text).await?;
        }
        topic.ok_or_else(|| Error::Protocol("Discord did not say what it started".to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::{read, ClientStateCache, Start};
    use crate::model::TopicKind;
    use serde_json::json;

    #[test]
    fn open_posts_come_before_the_archived() {
        let first = Start::read(None);
        assert_eq!(first.next(25, true).as_deref(), Some("25"));
        let open = Start::read(Some("25"));
        assert_eq!(open.next(3, false).as_deref(), Some("a0"));
        let archived = Start::read(Some("a0"));
        assert!(archived.archived);
        assert_eq!(archived.next(25, true).as_deref(), Some("a25"));
        assert_eq!(Start::read(Some("a25")).next(2, false), None);
        // An answer that says there is more and has none ends it.
        assert_eq!(Start::read(Some("a25")).next(0, true), None);
    }

    #[test]
    fn posts_looked_up_open_and_are_not_in_the_list() {
        let ready = serde_json::from_value(json!({
            "session_id": "s",
            "user": {"id": "5", "username": "me", "discriminator": "0"},
            "guilds": [{
                "id": "1", "properties": {"id": "1", "name": "Den"},
                "channels": [
                    {"id": "10", "type": 0, "name": "general"},
                    {"id": "11", "type": 15, "name": "ideas"}
                ]
            }]
        }));
        let mut state = ClientStateCache::default();
        state.apply_ready(&ready.expect("a READY"));
        assert_eq!(
            state.topic("1", "11").expect("a forum").kind,
            TopicKind::Posts
        );
        let found = read(vec![
            json!({"id": "20", "type": 11, "name": "Lunch", "parent_id": "11"}),
            json!({"broken": true}),
        ]);
        let found = state.find_threads("1", &found);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].category.as_deref(), Some("ideas"));
        let listed = state.forum_topics("1");
        let names: Vec<_> = listed.iter().map(|topic| topic.name.as_str()).collect();
        assert!(!names.contains(&"Lunch"), "{names:?}");
        let route = state.resolve_route("20", None);
        assert_eq!(route, ("1".to_owned(), Some("20".to_owned())));
    }
}
