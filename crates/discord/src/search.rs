//! Discord's own search, as its web client asks it: one channel's messages,
//! or those of every DM and group DM at once. Discord answers 25 at a time,
//! the newest first, and matches whole words in any of their forms rather
//! than letters.

use std::time::Duration;

use crm_chat_chrome_net::wreq::Method;
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use serde_json::{json, Value};
use twilight_model::channel::Message as WireMessage;

use crate::model::{message_from_wire, Message};
use crate::rest::RestClient;
use crate::{snowflake, Client, Error, Result};

/// The most Discord answers at once.
const AT_ONCE: usize = 25;
/// How many answers one search asks for.
const PAGES: usize = 2;
/// The longest text Discord searches for.
const LONGEST: usize = 1_024;
/// "The index is not ready": the chat was not searched lately. Discord says
/// how long it takes.
const NOT_READY: u64 = 110_000;
/// How often that is waited for, and how long at most each time.
const TRIES: usize = 4;
const WAITS: Duration = Duration::from_secs(5);
/// Messages on each side of one the chat is opened at.
const AROUND: u8 = 50;

/// The messages of an answer: each found one in a list of its own (older
/// answers put its neighbours beside it, and mark it `hit`). What cannot be
/// read is told in the log by its field names alone.
fn found(answer: &Value) -> Vec<WireMessage> {
    let Some(groups) = answer["messages"].as_array() else {
        eprintln!(
            "discord: a search's answer has no messages, only {}",
            fields(answer)
        );
        return Vec::new();
    };
    groups
        .iter()
        .filter_map(|group| {
            let hit = group.as_array().and_then(|group| {
                let hit = group.iter().find(|message| message["hit"] == true);
                hit.or(group.first())
            });
            let read = hit.and_then(|hit| serde_json::from_value(hit.clone()).ok());
            if read.is_none() {
                let fields = fields(hit.unwrap_or(group));
                eprintln!("discord: a found message cannot be read, it has {fields}");
            }
            read
        })
        .collect()
}

/// The names of an answer's fields, without what is in them.
fn fields(value: &Value) -> String {
    match value {
        Value::Object(fields) => {
            let mut names: Vec<&str> = fields.keys().map(String::as_str).collect();
            names.sort_unstable();
            format!("[{}]", names.join(", "))
        }
        Value::Array(items) => format!("a list of {}", items.len()),
        Value::Null => "nothing".to_owned(),
        _ => "a plain value".to_owned(),
    }
}

impl RestClient {
    /// Asks a search until Discord has its index ready.
    async fn searched(
        &self,
        method: Method,
        route: &str,
        path: &str,
        body: Option<&Value>,
    ) -> Result<Value> {
        for _ in 0..TRIES {
            let answer: Value = self
                .request_json(method.clone(), route, path, body, true)
                .await?;
            if answer["code"].as_u64() != Some(NOT_READY) {
                return Ok(answer);
            }
            let wait = answer["retry_after"].as_f64().unwrap_or(1.0).max(0.5);
            tokio::time::sleep(Duration::from_secs_f64(wait).min(WAITS)).await;
        }
        Err(Error::Protocol(
            "Discord is getting this search ready. Try again in a minute.".to_owned(),
        ))
    }

    /// A chat's messages holding `text`, from `author` when given; a
    /// `target` of a server alone is all its channels.
    pub(crate) async fn search_chat(
        &self,
        target: &str,
        server: bool,
        text: &str,
        author: Option<&str>,
        offset: usize,
    ) -> Result<Vec<WireMessage>> {
        let (forum, channel) = snowflake::parse_target_id(target)?;
        let (path, only) = match forum {
            Some(forum) => (format!("/guilds/{forum}"), format!("&channel_id={channel}")),
            None if server => (format!("/guilds/{channel}"), String::new()),
            None => (format!("/channels/{channel}"), String::new()),
        };
        let mut query = format!("?limit={AT_ONCE}&sort_by=timestamp&sort_order=desc{only}");
        if !text.is_empty() {
            let text = utf8_percent_encode(text, NON_ALPHANUMERIC);
            query.push_str(&format!("&content={text}"));
        }
        if let Some(author) = author {
            query.push_str(&format!("&author_id={}", snowflake::parse_id(author)?));
        }
        if offset > 0 {
            query.push_str(&format!("&offset={offset}"));
        }
        let route = format!("GET {path}/messages/search");
        let path = format!("{path}/messages/search{query}");
        let answer = self.searched(Method::GET, &route, &path, None).await?;
        Ok(found(&answer))
    }

    /// The messages of every DM and group DM holding `text`.
    pub(crate) async fn search_private(&self, text: &str) -> Result<Vec<WireMessage>> {
        let path = "/users/@me/messages/search/tabs";
        let body = json!({
            "tabs": { "messages": {
                "content": text, "limit": AT_ONCE,
                "sort_by": "timestamp", "sort_order": "desc",
            } },
            "track_exact_total_hits": false,
        });
        let route = format!("POST {path}");
        let answer = self.searched(Method::POST, &route, path, Some(&body));
        let answer = answer.await?;
        let messages = &answer["tabs"]["messages"];
        if messages.is_null() {
            let (all, tabs) = (fields(&answer), fields(&answer["tabs"]));
            eprintln!("discord: a search's answer is {all}, its tabs {tabs}");
        }
        Ok(found(messages))
    }

    /// A chat's messages about `message`, it included.
    pub(crate) async fn messages_about(
        &self,
        target: &str,
        message: &str,
    ) -> Result<Vec<WireMessage>> {
        let (_, channel) = snowflake::parse_target_id(target)?;
        let message = snowflake::parse_id(message)?;
        self.request_json(
            Method::GET,
            &format!("GET /channels/{channel}/messages"),
            &format!("/channels/{channel}/messages?limit={AROUND}&around={message}"),
            Option::<&()>::None,
            true,
        )
        .await
    }
}

/// `text` as Discord takes it.
fn asked(text: &str) -> &str {
    let text = text.trim();
    text.char_indices()
        .nth(LONGEST)
        .map_or(text, |(end, _)| &text[..end])
}

impl Client {
    async fn read(&self, target: Option<&str>, wire: &[WireMessage]) -> Result<Vec<Message>> {
        let forum = match target {
            Some(target) => self.resolve_forum_id(target).await?,
            None => None,
        };
        let me = self.self_user_id().await;
        Ok(wire
            .iter()
            .map(|message| message_from_wire(message, &me, forum.as_deref()))
            .collect())
    }

    /// A chat's messages holding `text`, newest first; from one person when
    /// given (a user id). `server`: `target` is a server, for all its
    /// channels.
    pub async fn search(
        &self,
        target: &str,
        server: bool,
        text: &str,
        author: Option<&str>,
    ) -> Result<Vec<Message>> {
        let mut wire = Vec::new();
        for page in 0..PAGES {
            let offset = page * AT_ONCE;
            let more = self
                .rest()
                .search_chat(target, server, asked(text), author, offset);
            let more = more.await?;
            let last = more.len() < AT_ONCE;
            wire.extend(more);
            if last {
                break;
            }
        }
        let target = (!server).then_some(target);
        self.read(target, &wire).await
    }

    /// The messages of every DM and group DM holding `text`, newest first.
    pub async fn search_everywhere(&self, text: &str) -> Result<Vec<Message>> {
        let wire = self.rest().search_private(asked(text)).await?;
        self.read(None, &wire).await
    }

    /// The messages about `message`, it included, newest first.
    pub async fn around(&self, target: &str, message: &str) -> Result<Vec<Message>> {
        let wire = self.rest().messages_about(target, message).await?;
        self.read(Some(target), &wire).await
    }

    /// The messages after `message`, newest first.
    pub async fn after(&self, target: &str, message: &str) -> Result<Vec<Message>> {
        let wire = self.rest().messages(target, None, Some(message), AROUND);
        let wire = wire.await?;
        self.read(Some(target), &wire).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_found_message_is_the_one_marked() {
        let message = |id: &str, hit: bool| {
            json!({ "id": id, "channel_id": "5", "content": "a", "type": 0, "hit": hit,
                "timestamp": "2026-12-22T10:00:00.000000+00:00", "edited_timestamp": null,
                "author": { "id": "1", "username": "tester", "discriminator": "0",
                    "global_name": null, "avatar": null },
                "attachments": [], "embeds": [], "mentions": [], "mention_roles": [],
                "mention_everyone": false, "tts": false, "pinned": false })
        };
        let answer = json!({ "total_results": 2, "messages": [
            [message("1", false), message("2", true)], [message("3", true)], []
        ] });
        let ids: Vec<u64> = found(&answer).iter().map(|m| m.id.get()).collect();
        assert_eq!(ids, [2, 3]);
        assert!(found(&json!({})).is_empty());
        assert!(found(&json!({ "messages": [[{ "id": "1" }], [], 7] })).is_empty());
        assert_eq!(fields(&json!({ "b": "secret", "a": 1 })), "[a, b]");
        let long = "я".repeat(2_000);
        assert_eq!(asked(&long).chars().count(), LONGEST);
    }
}
