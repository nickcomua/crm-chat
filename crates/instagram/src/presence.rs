//! "Active now", both ways, over one stream of the gateway (`stream`), as
//! Instagram's own public page code has it (`PresenceUnifiedClient`,
//! 2026-12-23); *unverified* here until a live run.
//!
//! The page opens the stream unless the account's activity status is off,
//! which it asks first, and says then whether the person is at it. Someone
//! not on Instagram's own list is named to the stream (`watch`), again every
//! few minutes. People are known by the id messages know them by.

use std::collections::HashSet;
use std::time::Duration;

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

/// Turns the account's activity status off (`disabled` 1) or on (0), as the
/// page's settings do; read off its public code, *unverified* live.
pub(crate) const SET_DISABLED: Operation = Operation {
    name: "PolarisActivityStatusSectionPresenceDisabledMutation",
    doc_id: "28103154812720938",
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

#[derive(Debug, Deserialize)]
struct SetData {
    #[serde(default)]
    xig_set_presence_disabled: Option<serde::de::IgnoredAny>,
}

/// What Instagram says of the account's own activity status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Setting {
    On,
    Off,
    /// The answer had no form known here.
    Unread,
}

fn setting(data: &serde_json::Value) -> Setting {
    let read = DisabledData::deserialize(data).ok();
    match read.and_then(|data| data.answer?.disabled) {
        Some(true) => Setting::Off,
        Some(false) => Setting::On,
        None => Setting::Unread,
    }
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

    /// Says that this account is not active before the stream is closed:
    /// a socket that is only dropped leaves it active for minutes. Answers
    /// whether the gateway took it within `patience`.
    pub async fn leave(&mut self, patience: Duration) -> Result<bool, Error> {
        self.say_active(false).await?;
        Ok(self.stream.taken(patience).await)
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
    /// Whether the account's activity status is on. The page takes no answer
    /// to mean that it is off.
    pub(crate) async fn activity_setting(&self) -> Result<Setting, Error> {
        let data: serde_json::Value = self.graphql(DISABLED, &json!({})).await?;
        let read = setting(&data);
        diag!("the activity status setting reads {read:?}");
        if read == Setting::Unread {
            let fields = data.as_object().into_iter().flatten().map(|(name, value)| {
                let within = value.as_object().map(|of| of.keys().collect::<Vec<_>>());
                format!("{name} {within:?}")
            });
            diag!("its answer has {:?}", fields.collect::<Vec<_>>());
        }
        Ok(read)
    }

    /// Turns the account's activity status on or off, for all its devices.
    pub(crate) async fn set_activity_setting(&self, on: bool) -> Result<(), Error> {
        // The page sends a number here, though it reads a truth value.
        let asked = json!({ "disabled": u8::from(!on) });
        let data: SetData = self.graphql(SET_DISABLED, &asked).await?;
        match data.xig_set_presence_disabled {
            Some(_) => Ok(()),
            None => Err(Error::Protocol(
                "Instagram kept the setting as it was".into(),
            )),
        }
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
    fn an_answer_of_another_form_is_not_taken_for_off() {
        let read = |disabled: serde_json::Value| {
            setting(&json!({"xdt_api__v1__get__presence__disabled": disabled}))
        };
        assert_eq!(read(json!({"disabled": false})), Setting::On);
        assert_eq!(read(json!({"disabled": true})), Setting::Off);
        assert_eq!(read(json!({"disabled": "no"})), Setting::Unread);
        assert_eq!(read(json!(null)), Setting::Unread);
        assert_eq!(setting(&json!({"other": 1})), Setting::Unread);
    }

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
