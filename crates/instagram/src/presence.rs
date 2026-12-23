//! "Active now", both ways, over one stream of the gateway (`stream`), as
//! Instagram's own public page code has it (`PresenceUnifiedClient`,
//! 2026-12-23); *unverified* here until a live run.
//!
//! The page opens the stream unless the account's activity status is off,
//! which it asks first, and says then whether the person is at it. Someone
//! not on Instagram's own list is named to the stream (`watch`), again every
//! few minutes. People are known by the id messages know them by.

use std::collections::HashSet;

use serde::Deserialize;
use serde_json::json;

use crate::meta::graphql::Operation;
use crate::stream::{Came, Stream};
use crate::{Client, Error};

/// Asks whether the account shows no activity status, and sees none.
pub(crate) const DISABLED: Operation = Operation {
    name: "IGPresenceUnifiedSetupQuery",
    doc_id: "28134060952867396",
};

/// The page's own numbers: Instagram among Meta's apps, the lists it wants
/// sent, JSON as the way to write them, and what its browser can do.
const INSTAGRAM: u8 = 3;
const BUDDY_LIST: u8 = 1;
const JSON: u8 = 2;
const CAPABILITIES: &str = "268435466";
const ACTIVE: u8 = 1;
const IDLE: u8 = 2;

#[derive(Debug, Deserialize)]
struct DisabledData {
    #[serde(default, rename = "xdt_api__v1__get__presence__disabled")]
    answer: Option<Disabled>,
}

#[derive(Debug, Deserialize)]
struct Disabled {
    #[serde(default)]
    disabled: Option<bool>,
}

/// Whether someone is active, or when they last were (Unix seconds).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    pub user: String,
    pub active: bool,
    pub last: Option<i64>,
}

/// What the stream told.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Told {
    /// Everybody Instagram's list has, not only who changed.
    pub all: bool,
    pub seen: Vec<Seen>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Publish {
    #[serde(default)]
    publish_type: i64,
    #[serde(default)]
    presence_updates: Vec<Update>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Update {
    user_id: Loose,
    #[serde(default)]
    presence_status: i64,
    #[serde(default)]
    last_active_time_seconds: Option<Loose>,
}

/// A number the gateway writes as one or as text.
#[derive(Deserialize)]
#[serde(untagged)]
enum Loose {
    Text(String),
    Number(i64),
}

impl Loose {
    fn text(self) -> String {
        match self {
            Loose::Text(text) => text,
            Loose::Number(number) => number.to_string(),
        }
    }
}

fn read(json: &[u8]) -> Option<Told> {
    let publish: Publish = serde_json::from_slice(json).ok()?;
    let seen = publish.presence_updates.into_iter().map(|update| Seen {
        user: update.user_id.text(),
        active: update.presence_status == 2,
        last: update
            .last_active_time_seconds
            .and_then(|last| last.text().parse().ok())
            .filter(|last| *last > 0),
    });
    Some(Told {
        all: publish.publish_type == 1,
        seen: seen.collect(),
    })
}

/// The stream, once it is open.
pub(crate) struct Presences {
    stream: Stream,
    /// It was opened as one that says whether this account is active.
    tells: bool,
}

impl Presences {
    /// Whether this account is active can be said over it. One opened
    /// without says nothing about this account.
    pub fn tells(&self) -> bool {
        self.tells
    }

    pub fn started(&self) -> bool {
        self.stream.started
    }

    pub async fn say_active(&mut self, active: bool) -> Result<(), Error> {
        let change = json!({"payload": {"presenceReportingAmendment": {"reportingArguments": {
            "availability": if active { ACTIVE } else { IDLE },
            "foregrounded": active,
            "mutationId": uuid::Uuid::new_v4().to_string(),
            "capabilities": CAPABILITIES,
        }}}});
        self.stream.amend(&change).await
    }

    pub async fn watch(&mut self, people: &HashSet<String>) -> Result<(), Error> {
        let mut people: Vec<&String> = people.iter().collect();
        people.sort();
        let change = json!({"payload": {"additionalContacts": {"additionalContacts": people}}});
        self.stream.amend(&change).await
    }

    /// Nothing is lost when this is given up.
    pub async fn receive(&mut self) -> Result<Came, Error> {
        self.stream.receive().await
    }

    /// `None` when the stream is over.
    pub async fn take(&mut self, came: Came) -> Result<Option<Vec<Told>>, Error> {
        let told = self.stream.take(came).await?;
        Ok(told.map(|told| told.iter().filter_map(|json| read(json)).collect()))
    }
}

impl Client {
    /// Whether the account's activity status is off, as the page takes no
    /// answer to mean.
    pub(crate) async fn activity_is_off(&self) -> Result<bool, Error> {
        let data: DisabledData = self.graphql(DISABLED, &json!({})).await?;
        let disabled = data.answer.and_then(|answer| answer.disabled);
        if disabled.is_none() {
            diag!("Instagram did not say whether the activity status is off");
        }
        Ok(disabled.unwrap_or(true))
    }

    /// Opens the stream; with `tells`, as one that says whether this
    /// account is active, which it is not until it says so.
    pub(crate) async fn presences(&self, tells: bool) -> Result<Presences, Error> {
        self.stopped()?;
        let who = self.who()?;
        let mut body = json!({
            "appFamily": INSTAGRAM,
            "pollingMode": BUDDY_LIST,
            "appId": who.app_id,
            "publishEncoding": JSON,
        });
        if tells {
            body["presenceReportingRequest"] = json!({
                "capabilities": CAPABILITIES,
                "mutationId": uuid::Uuid::new_v4().to_string(),
                "availability": IDLE,
            });
        }
        let headers = [("XRSS-method", "PresenceUnifiedJSON")];
        let stream = Stream::open(self.http(), self.gateway(), &who, &headers, &body).await;
        Ok(Presences {
            stream: self.heard(stream)?,
            tells,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_publish_says_who_is_active() {
        let seen = |user: &str, active, last| Seen {
            user: user.into(),
            active,
            last,
        };
        let told = read(
            br#"{"publishType":1,"presenceUpdates":[
                {"userId":"17000000000000002","presenceStatus":2,"lastActiveTimeSeconds":"1797000000"},
                {"userId":17000000000000003,"presenceStatus":0,"lastActiveTimeSeconds":1797000060},
                {"userId":"17000000000000004","presenceStatus":0,"lastActiveTimeSeconds":"0"}]}"#,
        );
        let expected = Told {
            all: true,
            seen: vec![
                seen("17000000000000002", true, Some(1_797_000_000)),
                seen("17000000000000003", false, Some(1_797_000_060)),
                seen("17000000000000004", false, None),
            ],
        };
        assert_eq!(told, Some(expected));
        let changed = read(br#"{"publishType":2,"presenceUpdates":[]}"#);
        assert_eq!(changed, Some(Told::default()));
        assert_eq!(read(b"not JSON"), None);
    }
}
