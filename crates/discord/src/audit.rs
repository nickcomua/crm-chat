//! What a server's admins did lately (its audit log), in words. Discord
//! keeps it for 45 days, and shows it to who may read it.

use http::Method;
use serde_json::Value;

use crate::client::Client;
use crate::error::{Error, Result};
use crate::server::right;
use crate::snowflake::{parse_id, timestamp_secs_str};

const PAGE: usize = 50;

/// One thing done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deed {
    pub id: String,
    pub date: i64,
    /// Who did it, by id; "" for Discord itself.
    pub who: String,
    pub name: String,
    /// After the name: "banned Bob".
    pub text: String,
}

/// What the entries name by id.
struct Known<'a> {
    answer: &'a Value,
    /// A channel's or role's name, of those this client knows.
    name: &'a dyn Fn(&str) -> Option<String>,
}

fn id_of(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

impl Known<'_> {
    fn among(&self, list: &str, id: &str, names: &[&str]) -> Option<String> {
        let one = self.answer[list]
            .as_array()?
            .iter()
            .find(|one| one["id"] == id)?;
        let mut names = names.iter().filter_map(|name| one[name].as_str());
        names.find(|name| !name.is_empty()).map(str::to_owned)
    }

    fn person(&self, id: &str) -> String {
        self.among("users", id, &["global_name", "username"])
            .unwrap_or_else(|| "someone".to_owned())
    }

    /// A role or an emoji: by what is known now, else by what the entry
    /// says it was called.
    fn thing(&self, entry: &Value) -> String {
        let id = id_of(&entry["target_id"]);
        (self.name)(id)
            .or_else(|| changed(entry, "name").map(str::to_owned))
            .map(|name| format!(" “{name}”"))
            .unwrap_or_default()
    }

    fn channel(&self, id: &str, entry: &Value) -> String {
        (self.name)(id)
            .or_else(|| self.among("threads", id, &["name"]))
            .or_else(|| {
                let own = entry["target_id"] == id;
                own.then(|| changed(entry, "name").map(str::to_owned))?
            })
            .map(|name| format!("#{name}"))
            .unwrap_or_else(|| "a channel".to_owned())
    }

    /// What was done, after the name of who did it.
    fn words(&self, entry: &Value) -> String {
        let target = id_of(&entry["target_id"]);
        let options = &entry["options"];
        let person = || self.person(target);
        let channel = || self.channel(target, entry);
        let place = || self.channel(id_of(&options["channel_id"]), entry);
        let thing = || self.thing(entry);
        let count = |one: &str, many: &str| match id_of(&options["count"]) {
            "" | "1" => format!("a {one}"),
            count => format!("{count} {many}"),
        };
        match entry["action_type"].as_u64().unwrap_or(0) {
            1 => "changed the server's settings".to_owned(),
            10 => format!("made {}", channel()),
            11 => match (
                changes(entry, "name"),
                changes(entry, "rate_limit_per_user"),
            ) {
                (Some((Some(old), Some(new))), _) => {
                    format!("renamed #{} to #{}", id_of(old), id_of(new))
                }
                (_, Some((_, new))) => match new.and_then(Value::as_u64).unwrap_or(0) {
                    0 => format!("turned slow mode off in {}", channel()),
                    seconds => format!("set slow mode of {seconds} seconds in {}", channel()),
                },
                _ => format!("changed {}", channel()),
            },
            12 => format!("deleted {}", channel()),
            13..=15 => format!("changed who may do what in {}", channel()),
            20 => format!("removed {}", person()),
            21 => match id_of(&options["members_removed"]) {
                "" => "removed those who had been away".to_owned(),
                count => format!("removed {count} who had been away"),
            },
            22 => format!("banned {}", person()),
            23 => format!("lifted the ban on {}", person()),
            24 => {
                if let Some((_, until)) = changes(entry, "communication_disabled_until") {
                    match until.filter(|until| !until.is_null()) {
                        Some(_) => format!("silenced {} for a time", person()),
                        None => format!("let {} write again", person()),
                    }
                } else if entry["user_id"] == entry["target_id"] {
                    "changed their name here".to_owned()
                } else if changes(entry, "nick").is_some() {
                    format!("changed the name of {} here", person())
                } else {
                    format!("changed {}", person())
                }
            }
            25 => {
                let roles = |key: &str| {
                    let list = changes(entry, key).and_then(|(_, new)| new?.as_array());
                    let names = list?.iter().filter_map(|role| role["name"].as_str());
                    let names: Vec<_> = names.map(|name| format!("“{name}”")).collect();
                    (!names.is_empty()).then(|| names.join(", "))
                };
                match (roles("$add"), roles("$remove")) {
                    (Some(given), None) => format!("gave {} the role {given}", person()),
                    (None, Some(taken)) => format!("took the role {taken} from {}", person()),
                    (Some(given), Some(taken)) => {
                        format!("gave {} the role {given} for {taken}", person())
                    }
                    (None, None) => format!("changed the roles of {}", person()),
                }
            }
            26 => format!("moved {} to {}", count("person", "people"), place()),
            27 => format!("ended the call for {}", count("person", "people")),
            28 => format!("added the bot {}", person()),
            30 => format!("made the role{}", thing()),
            31 => format!("changed the role{}", thing()),
            32 => format!("deleted the role{}", thing()),
            40 => "made an invite".to_owned(),
            41 => "changed an invite".to_owned(),
            42 => "ended an invite".to_owned(),
            50 => format!("made the webhook{}", thing()),
            51 => format!("changed the webhook{}", thing()),
            52 => format!("deleted the webhook{}", thing()),
            60 => format!("added the emoji{}", thing()),
            61 => format!("renamed the emoji{}", thing()),
            62 => format!("deleted the emoji{}", thing()),
            72 => format!(
                "deleted {} of {} in {}",
                count("message", "messages"),
                person(),
                place()
            ),
            73 => format!("deleted {} in {}", count("message", "messages"), channel()),
            74 => format!("pinned a message of {} in {}", person(), place()),
            75 => format!("unpinned a message of {} in {}", person(), place()),
            80 => "added an integration".to_owned(),
            81 => "changed an integration".to_owned(),
            82 => "removed an integration".to_owned(),
            83 => "opened a stage".to_owned(),
            84 => "changed a stage".to_owned(),
            85 => "closed a stage".to_owned(),
            90 => format!("added the sticker{}", thing()),
            91 => format!("changed the sticker{}", thing()),
            92 => format!("deleted the sticker{}", thing()),
            100 => format!("planned the event{}", thing()),
            101 | 200..=202 => format!("changed the event{}", self.event(entry)),
            102 => format!("called off the event{}", thing()),
            110 => format!("started the thread {}", channel()),
            111 => format!("changed the thread {}", channel()),
            112 => format!("deleted the thread {}", channel()),
            121 => "changed who may use a bot's commands".to_owned(),
            130 => format!("added the sound{}", thing()),
            131 => format!("changed the sound{}", thing()),
            132 => format!("deleted the sound{}", thing()),
            140 => format!("made the AutoMod rule{}", thing()),
            141 => format!("changed the AutoMod rule{}", thing()),
            142 => format!("deleted the AutoMod rule{}", thing()),
            143 => format!("(AutoMod) had a message held back in {}", place()),
            144 => format!("(AutoMod) had a message reported in {}", place()),
            145 => "was silenced by AutoMod for a time".to_owned(),
            146 => "was put aside by AutoMod".to_owned(),
            163..=167 => "changed what newcomers are asked".to_owned(),
            171 | 172 | 190 | 191 => "changed the server's guide".to_owned(),
            192 | 193 => format!("changed the status of {}", channel()),
            210 => "changed what newcomers have to accept".to_owned(),
            211 => "changed the server's profile".to_owned(),
            _ => "changed something this app has no words for".to_owned(),
        }
    }

    fn event(&self, entry: &Value) -> String {
        self.among(
            "guild_scheduled_events",
            id_of(&entry["target_id"]),
            &["name"],
        )
        .map(|name| format!(" “{name}”"))
        .unwrap_or_default()
    }

    fn deed(&self, entry: &Value) -> Option<Deed> {
        let id = entry["id"].as_str()?.to_owned();
        let who = id_of(&entry["user_id"]).to_owned();
        let reason = entry["reason"].as_str().filter(|why| !why.is_empty());
        let mut text = self.words(entry);
        if let Some(reason) = reason {
            text = format!("{text}: “{reason}”");
        }
        Some(Deed {
            date: timestamp_secs_str(&id)?,
            name: if who.is_empty() {
                "Discord".to_owned()
            } else {
                self.person(&who)
            },
            id,
            who,
            text,
        })
    }
}

/// What a key of the changed thing was, and is; `None`: it did not change.
fn changes<'a>(entry: &'a Value, key: &str) -> Option<(Option<&'a Value>, Option<&'a Value>)> {
    let changes = entry["changes"].as_array()?;
    let change = changes.iter().find(|change| change["key"] == key)?;
    Some((change.get("old_value"), change.get("new_value")))
}

/// A key's newest words, or those it had.
fn changed<'a>(entry: &'a Value, key: &str) -> Option<&'a str> {
    let (old, new) = changes(entry, key)?;
    new.or(old)?.as_str()
}

impl Client {
    /// A page of what the admins did, newest first, and where the next
    /// starts.
    pub async fn deeds(
        &self,
        server: &str,
        before: Option<&str>,
    ) -> Result<(Vec<Deed>, Option<String>)> {
        let guild = parse_id(server)?;
        let may = {
            let state = self.state().read().await;
            let me = state.account.as_ref().map_or("", |own| own.id.as_str());
            let known = state.servers.get(server);
            known.is_some_and(|known| known.rights(me, "") & right::VIEW_AUDIT_LOG != 0)
        };
        if !may {
            return Err(Error::Told(
                "This account may not see what the admins did here".into(),
            ));
        }
        let before = match before {
            Some(id) => format!("&before={}", parse_id(id)?),
            None => String::new(),
        };
        let route = format!("/guilds/{guild}/audit-logs");
        let answer: Value = self
            .rest()
            .request_json(
                Method::GET,
                &format!("GET {route}"),
                &format!("{route}?limit={PAGE}{before}"),
                None::<&()>,
                true,
            )
            .await?;
        let state = self.state().read().await;
        let names = state.names.read().expect("names lock");
        let name = |id: &str| {
            let of = |names: &std::collections::HashMap<String, String>| names.get(id).cloned();
            of(&names.channels).or_else(|| of(&names.roles))
        };
        let entries = answer["audit_log_entries"].as_array();
        let entries = entries.map_or(&[][..], Vec::as_slice);
        let known = Known {
            answer: &answer,
            name: &name,
        };
        let next = entries
            .last()
            .filter(|_| entries.len() >= PAGE)
            .and_then(|last| last["id"].as_str().map(str::to_owned));
        let deeds = entries.iter().filter_map(|entry| known.deed(entry));
        Ok((deeds.collect(), next))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn told(entry: &Value) -> Deed {
        let answer = json!({
            "users": [
                {"id": "5", "username": "ann", "global_name": "Ann"},
                {"id": "6", "username": "bob", "global_name": null}
            ],
            "threads": [{"id": "31", "name": "plans"}]
        });
        let name = |id: &str| (id == "10").then(|| "general".to_owned());
        let known = Known {
            answer: &answer,
            name: &name,
        };
        known.deed(entry).expect("a deed")
    }

    fn words(entry: &Value) -> String {
        told(entry).text
    }

    #[test]
    fn a_deed_names_who_and_whom() {
        let mut entry = json!({"id": "175928847299117063", "user_id": "5", "target_id": "6",
            "action_type": 22, "reason": "spam"});
        let deed = told(&entry);
        assert_eq!((deed.name.as_str(), deed.who.as_str()), ("Ann", "5"));
        assert_eq!(deed.text, "banned bob: “spam”");
        assert_eq!(deed.date, 1_462_015_105);
        entry["user_id"] = Value::Null;
        assert_eq!(told(&entry).name, "Discord");
        entry["action_type"] = json!(9999);
        entry["reason"] = Value::Null;
        assert_eq!(words(&entry), "changed something this app has no words for");
    }

    #[test]
    fn what_changed_is_read_from_the_changes() {
        let change = |kind: u64, target: &str, key: &str, old: Value, new: Value| {
            let mut change = json!({"key": key});
            for (side, value) in [("old_value", old), ("new_value", new)] {
                if !value.is_null() {
                    change[side] = value;
                }
            }
            words(&json!({"id": "1", "user_id": "5", "target_id": target,
                "action_type": kind, "changes": [change]}))
        };
        let none = Value::Null;
        assert_eq!(
            change(11, "10", "name", json!("a"), json!("b")),
            "renamed #a to #b"
        );
        assert_eq!(
            change(11, "10", "rate_limit_per_user", json!(0), json!(30)),
            "set slow mode of 30 seconds in #general"
        );
        assert_eq!(
            change(11, "10", "rate_limit_per_user", json!(30), json!(0)),
            "turned slow mode off in #general"
        );
        assert_eq!(
            change(12, "99", "name", json!("old"), none.clone()),
            "deleted #old"
        );
        let until = "communication_disabled_until";
        assert_eq!(
            change(24, "6", until, none.clone(), json!("2026-12-23T00:00:00Z")),
            "silenced bob for a time"
        );
        assert_eq!(
            change(24, "6", until, json!("2026-12-23T00:00:00Z"), none.clone()),
            "let bob write again"
        );
        assert_eq!(
            change(25, "6", "$add", none, json!([{"id": "2", "name": "Mods"}])),
            "gave bob the role “Mods”"
        );
    }

    #[test]
    fn a_deleted_message_says_whose_and_where() {
        let entry = json!({"id": "1", "user_id": "5", "target_id": "6", "action_type": 72,
            "options": {"channel_id": "10", "count": "3"}});
        assert_eq!(words(&entry), "deleted 3 messages of bob in #general");
        let thread = json!({"id": "1", "user_id": "5", "target_id": "31", "action_type": 111});
        assert_eq!(words(&thread), "changed the thread #plans");
    }
}
