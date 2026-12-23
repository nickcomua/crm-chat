//! What an account finds again outside its chats: the messages that mention
//! it, those it kept ("Bookmarks"), its notes on people, and the events of
//! its servers. Each is asked for as Discord's page asks when it is opened.

use crm_chat_core::NewEvent;
use http::Method;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::client::Client;
use crate::error::Error;
use crate::model::{message_from_wire, Message};
use crate::rest::WireMessage;
use crate::server::right;

/// A page of the mentions: this many or more, and there is another.
const MENTIONS: usize = 25;
/// What Discord takes in a note.
const NOTE_LENGTH: usize = 256;

/// A message, and where it is: its DM, or its server and channel.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub chat: String,
    pub topic: Option<String>,
    pub message: Message,
}

/// An event of a server that is on or to come.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Planned {
    pub id: String,
    pub title: String,
    pub description: String,
    /// Where it was written to be, or the channel's id.
    pub place: String,
    pub channel: Option<String>,
    pub start: i64,
    pub end: Option<i64>,
    pub on: bool,
    pub coming: u32,
}

/// The time of `2026-12-22T18:00:00.000000+00:00`.
fn seconds(time: &Value) -> Option<i64> {
    let time = twilight_model::util::Timestamp::parse(time.as_str()?).ok()?;
    Some(time.as_secs())
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

/// The events of an answer, soonest first: not those over or called off.
fn planned(answer: &[Value]) -> Vec<Planned> {
    const SCHEDULED: u64 = 1;
    const ACTIVE: u64 = 2;
    let mut events: Vec<Planned> = answer
        .iter()
        .filter_map(|event| {
            let status = event["status"].as_u64()?;
            if !matches!(status, SCHEDULED | ACTIVE) {
                return None;
            }
            Some(Planned {
                id: event["id"].as_str()?.to_owned(),
                title: text(&event["name"]),
                description: text(&event["description"]),
                place: text(&event["entity_metadata"]["location"]),
                channel: event["channel_id"].as_str().map(str::to_owned),
                start: seconds(&event["scheduled_start_time"])?,
                end: seconds(&event["scheduled_end_time"]),
                on: status == ACTIVE,
                coming: event["user_count"]
                    .as_u64()
                    .and_then(|count| count.try_into().ok())
                    .unwrap_or(0),
            })
        })
        .collect();
    events.sort_by_key(|event| event.start);
    events
}

/// The events this account said it comes to: not those it turned down
/// (`response` 0).
fn coming(answer: &[Value]) -> Vec<String> {
    answer
        .iter()
        .filter(|one| one["response"].as_u64() != Some(0))
        .map(|one| text(&one["guild_scheduled_event_id"]))
        .collect()
}

impl Client {
    async fn found(&self, answer: Vec<Value>) -> Vec<Found> {
        let me = self.self_user_id().await;
        let state = self.state().read().await;
        // One this client cannot read is left out, not the whole page.
        let messages = answer
            .into_iter()
            .filter_map(|message| serde_json::from_value::<WireMessage>(message).ok());
        messages
            .map(|message| {
                let server = message.guild_id.map(|server| server.to_string());
                let channel = message.channel_id.to_string();
                let (chat, topic) = state.resolve_route(&channel, server.as_deref());
                let server = topic.as_ref().map(|_| chat.as_str());
                Found {
                    message: message_from_wire(&message, &me, server),
                    chat,
                    topic,
                }
            })
            .collect()
    }

    /// What mentions this account, its roles or everyone, newest first, and
    /// where the next page starts.
    pub async fn mentions(
        &self,
        before: Option<&str>,
    ) -> crate::Result<(Vec<Found>, Option<String>)> {
        let before = match before {
            Some(id) => format!("before={}&", crate::snowflake::parse_id(id)?),
            None => String::new(),
        };
        let answer: Vec<Value> = self
            .rest()
            .request_json(
                Method::GET,
                "GET /users/@me/mentions",
                &format!("/users/@me/mentions?{before}limit={MENTIONS}&roles=true&everyone=true"),
                Option::<&()>::None,
                true,
            )
            .await?;
        let next = (answer.len() >= MENTIONS)
            .then(|| answer.last()?["id"].as_str().map(str::to_owned))
            .flatten();
        Ok((self.found(answer).await, next))
    }

    pub async fn drop_mention(&self, message_id: &str) -> crate::Result<()> {
        let id = crate::snowflake::parse_id(message_id)?;
        self.rest()
            .request_empty(
                Method::DELETE,
                "DELETE /users/@me/mentions",
                &format!("/users/@me/mentions/{id}"),
                Option::<&()>::None,
                true,
            )
            .await
    }

    /// The messages kept, last kept first, and where the next page starts.
    pub async fn kept(&self, before: Option<&str>) -> crate::Result<(Vec<Found>, Option<String>)> {
        #[derive(Deserialize)]
        struct Kept {
            results: Vec<Value>,
            #[serde(default)]
            has_more: bool,
        }
        let before = before.map_or(String::new(), |time| {
            format!("before={}&", crate::rest::utf8_encoded(time))
        });
        let kept: Kept = self
            .rest()
            .request_json(
                Method::GET,
                "GET /users/@me/saved-messages/bookmarks",
                &format!("/users/@me/saved-messages/bookmarks?{before}limit=25"),
                Option::<&()>::None,
                true,
            )
            .await?;
        let last = kept.results.last();
        let last = last.and_then(|one| one["save_data"]["saved_at"].as_str());
        let next = last.filter(|_| kept.has_more).map(str::to_owned);
        // Those since deleted come without their message.
        let messages = kept
            .results
            .into_iter()
            .map(|mut one| one["message"].take());
        let messages = messages.filter(|message| !message.is_null()).collect();
        Ok((self.found(messages).await, next))
    }

    pub async fn keep(&self, target_id: &str, message_id: &str, keep: bool) -> crate::Result<()> {
        let (_, channel) = crate::snowflake::parse_target_id(target_id)?;
        let id = crate::snowflake::parse_id(message_id)?;
        let method = if keep { Method::PUT } else { Method::DELETE };
        // A time makes it a reminder; crm-chat has its own.
        let body = json!({ "due_at": null });
        self.rest()
            .request_empty(
                method.clone(),
                &format!("{method} /users/@me/saved-messages"),
                &format!("/users/@me/saved-messages/{channel}/{id}"),
                keep.then_some(&body),
                true,
            )
            .await
    }

    /// The note on someone; "" for none.
    pub async fn note(&self, user_id: &str) -> crate::Result<String> {
        let user = crate::snowflake::parse_id(user_id)?;
        let answer: crate::Result<Value> = self
            .rest()
            .request_json(
                Method::GET,
                "GET /users/@me/notes",
                &format!("/users/@me/notes/{user}"),
                Option::<&()>::None,
                true,
            )
            .await;
        match answer {
            Ok(note) => Ok(text(&note["note"])),
            Err(Error::Api { status: 404, .. }) => Ok(String::new()),
            Err(error) => Err(error),
        }
    }

    pub async fn set_note(&self, user_id: &str, note: &str) -> crate::Result<()> {
        let user = crate::snowflake::parse_id(user_id)?;
        if note.chars().count() > NOTE_LENGTH {
            return Err(Error::InvalidInput(format!(
                "Discord takes {NOTE_LENGTH} characters in a note"
            )));
        }
        self.rest()
            .request_empty(
                Method::PUT,
                "PUT /users/@me/notes",
                &format!("/users/@me/notes/{user}"),
                Some(&json!({ "note": note })),
                true,
            )
            .await
    }

    /// A server's events, soonest first, and the ids of those this account
    /// comes to.
    pub async fn planned(&self, server: &str) -> crate::Result<(Vec<Planned>, Vec<String>)> {
        let server = crate::snowflake::parse_id(server)?;
        let events: Vec<Value> = self
            .rest()
            .request_json(
                Method::GET,
                &format!("GET /guilds/{server}/scheduled-events"),
                &format!("/guilds/{server}/scheduled-events?with_user_count=true"),
                Option::<&()>::None,
                true,
            )
            .await?;
        let events = planned(&events);
        if events.is_empty() {
            return Ok((events, Vec::new()));
        }
        let mine: Vec<Value> = self
            .rest()
            .request_json(
                Method::GET,
                "GET /users/@me/scheduled-events",
                &format!("/users/@me/scheduled-events?guild_ids={server}"),
                Option::<&()>::None,
                true,
            )
            .await?;
        Ok((events, coming(&mine)))
    }

    /// Plans something at a place outside Discord, for the whole server to
    /// see.
    pub async fn plan(&self, server: &str, event: &NewEvent) -> crate::Result<()> {
        let may = {
            let state = self.state().read().await;
            let me = state.account.as_ref().map_or("", |own| own.id.as_str());
            let known = state.servers.get(server);
            known.is_some_and(|known| {
                known.rights(me, "") & (right::CREATE_EVENTS | right::MANAGE_EVENTS) != 0
            })
        };
        if !may {
            return Err(crate::Error::Told(
                "This account may not plan events here".into(),
            ));
        }
        let guild = crate::snowflake::parse_id(server)?;
        let body = plan_of(event)?;
        let path = format!("/guilds/{guild}/scheduled-events");
        self.rest()
            .request_empty(
                Method::POST,
                &format!("POST {path}"),
                &path,
                Some(&body),
                true,
            )
            .await
    }

    pub async fn come(&self, server: &str, event: &str, come: bool) -> crate::Result<()> {
        let server = crate::snowflake::parse_id(server)?;
        let event = crate::snowflake::parse_id(event)?;
        let method = if come { Method::PUT } else { Method::DELETE };
        let interested = json!({ "response": 1 });
        self.rest()
            .request_empty(
                method.clone(),
                &format!("{method} /guilds/{server}/scheduled-events/users/@me"),
                &format!("/guilds/{server}/scheduled-events/{event}/users/@me"),
                come.then_some(&interested),
                true,
            )
            .await
    }
}

/// An event as Discord takes one that is in none of its channels: it has to
/// say where, and when it ends (an hour later, where the person did not).
fn plan_of(event: &NewEvent) -> crate::Result<Value> {
    let place = event.place.trim();
    if place.is_empty() {
        return Err(crate::Error::Told(
            "Discord wants to know where the event is".into(),
        ));
    }
    let time = |at: i64| {
        time::OffsetDateTime::from_unix_timestamp(at)
            .ok()
            .and_then(|at| {
                at.format(&time::format_description::well_known::Rfc3339)
                    .ok()
            })
            .ok_or_else(|| crate::Error::Protocol("a time out of range".into()))
    };
    let start = i64::from(event.start);
    let end = event.end.map_or(start + 3600, i64::from);
    Ok(json!({
        "name": event.title.trim(),
        "description": event.description.trim(),
        // Outside Discord, for the server's members only.
        "entity_type": 3,
        "privacy_level": 2,
        "entity_metadata": { "location": place },
        "scheduled_start_time": time(start)?,
        "scheduled_end_time": time(end)?,
    }))
}

#[cfg(test)]
mod tests {
    use super::{coming, plan_of, planned, NewEvent};
    use serde_json::json;

    #[test]
    fn an_event_says_where_and_until_when() {
        let mut event = NewEvent {
            title: " Lunch ".into(),
            start: 0,
            ..NewEvent::default()
        };
        assert!(plan_of(&event).is_err());
        event.place = "The park".into();
        let plan = plan_of(&event).expect("a plan");
        assert_eq!(plan["name"], "Lunch");
        assert_eq!(plan["entity_metadata"]["location"], "The park");
        assert_eq!(plan["scheduled_start_time"], "1970-01-01T00:00:00Z");
        assert_eq!(plan["scheduled_end_time"], "1970-01-01T01:00:00Z");
        event.end = Some(60);
        let plan = plan_of(&event).expect("a plan");
        assert_eq!(plan["scheduled_end_time"], "1970-01-01T00:01:00Z");
    }

    #[test]
    fn events_over_or_called_off_are_not_listed() {
        let event = |id: &str, status: u64, hour: u8| {
            json!({
                "id": id, "name": "Lunch", "status": status, "description": null,
                "scheduled_start_time": format!("2026-12-22T{hour}:00:00.000000+00:00"),
                "scheduled_end_time": null, "channel_id": null,
                "entity_metadata": {"location": "The park"}, "user_count": 3
            })
        };
        let events = planned(&[
            event("1", 1, 18),
            event("2", 2, 12),
            event("3", 3, 10),
            event("4", 4, 11),
        ]);
        let ids: Vec<_> = events.iter().map(|one| one.id.as_str()).collect();
        assert_eq!(ids, ["2", "1"]);
        assert!(events[0].on && !events[1].on);
        assert_eq!(events[1].start - events[0].start, 6 * 3600);
        assert_eq!(
            (events[0].place.as_str(), events[0].coming),
            ("The park", 3)
        );
    }

    #[test]
    fn an_event_turned_down_is_not_one_to_come_to() {
        let mine = coming(&[
            json!({"guild_scheduled_event_id": "1", "response": 1}),
            json!({"guild_scheduled_event_id": "2", "response": 0}),
            json!({"guild_scheduled_event_id": "3"}),
        ]);
        assert_eq!(mine, ["1", "3"]);
    }
}
