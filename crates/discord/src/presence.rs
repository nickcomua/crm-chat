//! Who is there, and what they say they do; and this account's own status.
//!
//! Discord tells it of friends and of those the account shares a DM with,
//! unasked: nobody is asked for. When someone went is known only when it
//! happened while this client was looking.
//!
//! The account's own status is in its settings (`settings.rs`, kind 1,
//! field 11: `StatusSettings`), and the Gateway is told too, as the site
//! does.

use crm_chat_core::{OwnStatus, Presence, StatusKind};
use serde_json::{json, Value};

use crate::client::Client;
use crate::model::ClientStateCache;
use crate::proto::gateway::IdentifyPresence;
use crate::session::now_unix_secs;
use crate::settings::{field, put, unread, with, Held};

const KIND: u8 = 1;
const STATUS: u64 = 11;

/// What Discord said last of someone.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct There {
    pub here: bool,
    /// When they went, in Unix seconds, if this client saw it.
    pub left: Option<i32>,
    /// Their own words, or what they play or hear.
    pub text: String,
}

fn line(activities: &Value) -> String {
    let all = activities.as_array().map_or(&[][..], Vec::as_slice);
    let own = all.iter().find(|one| one["type"] == 4);
    let words = |value: &Value| value.as_str().unwrap_or_default().trim().to_owned();
    if let Some(own) = own {
        // A server's emoji has only a name here: ordinary ones are shown.
        let emoji = &own["emoji"];
        let emoji = if emoji["id"].is_null() {
            words(&emoji["name"])
        } else {
            String::new()
        };
        let text = format!("{emoji} {}", words(&own["state"]));
        if !text.trim().is_empty() {
            return text.trim().to_owned();
        }
    }
    let Some(first) = all.iter().find(|one| one["type"] != 4) else {
        return String::new();
    };
    let name = words(&first["name"]);
    match first["type"].as_u64() {
        Some(1) => format!("Streaming {name}"),
        Some(2) => format!("Listening to {name}"),
        Some(3) => format!("Watching {name}"),
        Some(5) => format!("Competing in {name}"),
        _ => format!("Playing {name}"),
    }
}

impl ClientStateCache {
    /// Takes in one presence; answers whose it is when it changed whether
    /// they are there.
    pub fn hear_presence(&mut self, presence: &Value) -> Option<String> {
        let user = presence["user"]["id"]
            .as_str()
            .or_else(|| presence["user_id"].as_str())?
            .to_owned();
        // Someone's new name or picture comes this way too; most say the id
        // alone.
        if presence["user"]["username"].is_string() {
            self.learn_user(&presence["user"]);
        }
        let here = !matches!(presence["status"].as_str(), None | Some("offline"));
        let known = self.there.entry(user.clone()).or_default();
        let changed = known.here != here;
        if changed {
            known.left = (!here).then(|| i32::try_from(now_unix_secs()).unwrap_or(0));
        }
        known.here = here;
        known.text = if here {
            line(&presence["activities"])
        } else {
            String::new()
        };
        changed.then_some(user)
    }

    /// Takes in those the connection starts with.
    pub fn hear_presences(&mut self, supplement: &Value) {
        let merged = &supplement["merged_presences"];
        let friends = merged["friends"].as_array().into_iter().flatten();
        let servers = merged["guilds"].as_array().into_iter().flatten();
        let members = servers.filter_map(Value::as_array).flatten();
        for presence in friends.chain(members) {
            self.hear_presence(presence);
        }
    }

    /// The other side of a DM.
    fn other(&self, chat: &str) -> Option<&There> {
        let chat = self.dialogs_and_groups.get(chat)?;
        if chat.kind != crate::model::ChatKind::Dialog {
            return None;
        }
        self.there.get(chat.recipient_ids.first()?)
    }

    pub fn presence_in(&self, chat: &str) -> Presence {
        match self.other(chat) {
            Some(There { here: true, .. }) => Presence::Online,
            Some(There {
                left: Some(left), ..
            }) => Presence::Offline { was_online: *left },
            _ => Presence::Hidden,
        }
    }

    pub fn text_in(&self, chat: &str) -> String {
        self.other(chat)
            .map_or(String::new(), |there| there.text.clone())
    }

    /// The DMs with someone.
    pub fn dms_with(&self, user: &str) -> Vec<String> {
        self.dialogs_and_groups
            .values()
            .filter(|chat| {
                chat.kind == crate::model::ChatKind::Dialog
                    && chat.recipient_ids.first().is_some_and(|one| one == user)
            })
            .map(|chat| chat.id.clone())
            .collect()
    }
}

fn name_of(kind: StatusKind) -> &'static str {
    match kind {
        StatusKind::Online => "online",
        StatusKind::Away => "idle",
        StatusKind::Busy => "dnd",
        StatusKind::Hidden => "invisible",
    }
}

fn text_in(bytes: &[u8], number: u64) -> Option<String> {
    String::from_utf8(field(bytes, number)?.to_vec()).ok()
}

fn read(settings: &[u8]) -> Option<OwnStatus> {
    let status = field(settings, STATUS)?;
    let kind = text_in(field(status, 1)?, 1)?;
    Some(OwnStatus {
        kind: match kind.as_str() {
            "idle" => StatusKind::Away,
            "dnd" => StatusKind::Busy,
            "invisible" | "offline" => StatusKind::Hidden,
            _ => StatusKind::Online,
        },
        text: text_in(field(status, 2)?, 1)?,
    })
}

/// The settings to send for a new status; its end, set in Discord's own
/// app, is dropped with it.
fn changed(settings: &[u8], new: &OwnStatus) -> Option<Vec<u8>> {
    let mut kind = Vec::new();
    put(&mut kind, 1, &Held::Bytes(name_of(new.kind).as_bytes()));
    let mut words = Vec::new();
    put(&mut words, 1, &Held::Bytes(new.text.as_bytes()));
    let status = field(settings, STATUS)?;
    let status = with(status, 1, Some(&Held::Bytes(&kind)))?;
    let words = (!new.text.is_empty()).then_some(Held::Bytes(&words));
    let status = with(&status, 2, words.as_ref())?;
    // `status_expires_at_ms`.
    let status = with(&status, 4, None)?;
    let mut out = Vec::new();
    put(&mut out, STATUS, &Held::Bytes(&status));
    Some(out)
}

fn told(new: &OwnStatus) -> IdentifyPresence {
    IdentifyPresence {
        status: name_of(new.kind).to_owned(),
        since: 0,
        activities: if new.text.is_empty() {
            Vec::new()
        } else {
            vec![json!({"name": "Custom Status", "type": 4, "state": new.text})]
        },
        afk: false,
    }
}

impl Client {
    pub async fn own_status(&self) -> crate::Result<OwnStatus> {
        read(&self.rest().settings(KIND).await?).ok_or_else(unread)
    }

    pub async fn set_own_status(&self, new: &OwnStatus) -> crate::Result<()> {
        let kept = self.rest().settings(KIND).await?;
        let settings = changed(&kept, new).ok_or_else(unread)?;
        self.rest().change_settings(KIND, &settings).await?;
        self.tell_presence(told(new))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_is_there_and_what_they_do() {
        let mut cache = ClientStateCache::default();
        cache.hear_presences(&json!({"merged_presences": {
            "friends": [{"user_id": "7", "status": "idle", "activities": [
                {"type": 0, "name": "Chess"},
                {"type": 4, "name": "Custom Status", "state": "at the sea", "emoji": {"name": "🌊"}}
            ]}],
            "guilds": [[{"user": {"id": "8"}, "status": "online", "activities": [{"type": 2, "name": "Radio"}]}]]
        }}));
        assert!(cache.there["7"].here);
        assert_eq!(cache.there["7"].text, "🌊 at the sea");
        assert_eq!(cache.there["8"].text, "Listening to Radio");
        // Going is news, a change of game is not.
        let gone = json!({"user": {"id": "7"}, "status": "offline", "activities": []});
        assert_eq!(cache.hear_presence(&gone).as_deref(), Some("7"));
        assert_eq!(cache.hear_presence(&gone), None);
        assert!(cache.there["7"].left.is_some());
        let mut ann = json!({"user": {"id": "7", "username": "ann", "discriminator": "0",
            "global_name": "Ann", "avatar": "0123456789abcdef0123456789abcdef"}, "status": "offline"});
        assert_eq!(cache.hear_presence(&ann), None);
        let picture = |cache: &ClientStateCache| cache.users["7"].avatar_url.clone();
        let first = picture(&cache).expect("a picture");
        assert!(first.contains("/7/0123456789abcdef"), "{first}");
        // One that leaves the picture out does not take it away.
        ann["user"]
            .as_object_mut()
            .expect("a user")
            .remove("avatar");
        cache.hear_presence(&ann);
        assert_eq!(picture(&cache), Some(first));
        ann["user"]["avatar"] = Value::Null;
        cache.hear_presence(&ann);
        assert_eq!(picture(&cache), None);
        assert_eq!(cache.there["7"].text, "");
    }

    #[test]
    fn an_own_status_is_changed_and_the_rest_stays() {
        let mut status = Vec::new();
        put(&mut status, 3, &Held::Bytes(b"game"));
        put(&mut status, 4, &Held::Fixed(&[1; 8]));
        let mut settings = Vec::new();
        put(&mut settings, 8, &Held::Bytes(b"privacy"));
        put(&mut settings, STATUS, &Held::Bytes(&status));
        assert_eq!(read(&settings), Some(OwnStatus::default()));
        let away = OwnStatus {
            kind: StatusKind::Away,
            text: "at the sea".into(),
        };
        let sent = changed(&settings, &away).expect("changed");
        assert_eq!(read(&sent), Some(away));
        // Only the status is sent, with what else it had, and no end.
        assert_eq!(field(&sent, 8), Some(&b""[..]));
        let status = field(&sent, STATUS).expect("a status");
        assert_eq!(field(status, 3), Some(&b"game"[..]));
        assert!(!crate::settings::fields(status)
            .expect("fields")
            .iter()
            .any(|(number, _)| *number == 4));
        let quiet = OwnStatus {
            kind: StatusKind::Hidden,
            text: String::new(),
        };
        let sent = changed(&sent, &quiet).expect("changed");
        assert_eq!(read(&sent), Some(quiet));
    }
}
