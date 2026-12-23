//! Who is in a server, for those who look after it. Discord answers a search
//! among all of them only to who may manage the server, as its own page
//! "Members" asks; who is banned, to who may ban. To anyone else this app
//! names the people it has seen there: reading through a server's members
//! any other way is what scrapers do.

use crm_chat_core::{AdminRight, MemberFilter, MemberRight, Role};
use http::Method;
use serde_json::{json, Value};
use twilight_model::user::User as WireUser;

use crate::client::Client;
use crate::error::{Error, Result};
use crate::model::{sender_from_wire, Sender};
use crate::proto::gateway::seconds_of;
use crate::server::{right, Server};
use crate::snowflake::parse_id;

/// How many people a page holds.
const PAGE: usize = 50;
/// How many bans Discord's search among them tells.
const FOUND_BANS: usize = 10;
/// How many roles one question may name.
const ROLES: usize = 10;

/// The rights that make someone more than a plain member.
const LOOKS_AFTER: u64 = right::ADMINISTRATOR
    | right::KICK_MEMBERS
    | right::BAN_MEMBERS
    | right::MODERATE_MEMBERS
    | right::MANAGE_CHANNELS
    | right::MANAGE_SERVER
    | right::MANAGE_ROLES
    | right::MANAGE_MESSAGES
    | right::MANAGE_THREADS
    | right::VIEW_AUDIT_LOG;

/// Someone in a server, or banned from it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerMember {
    pub who: Sender,
    pub role: Role,
    /// Their highest role's name, "" without one.
    pub title: String,
}

/// A page of them, how many there are in all, and where the next starts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ServerMembers {
    pub people: Vec<ServerMember>,
    pub total: usize,
    pub next: Option<String>,
}

/// What such rights are among the app's own words for an admin's; none for a
/// plain member. Adding people, and making others admins, is not among them:
/// people come by an invite, and roles are given in Discord itself.
pub fn role_of(rights: u64) -> Role {
    if rights & LOOKS_AFTER == 0 {
        return Role::Member;
    }
    let all = rights & right::ADMINISTRATOR != 0;
    let has = |bits: u64| all || rights & bits != 0;
    let mut admin = Vec::new();
    for (bits, right) in [
        (right::MANAGE_SERVER, AdminRight::ChangeInfo),
        (right::MANAGE_MESSAGES, AdminRight::DeleteMessages),
        (
            right::KICK_MEMBERS | right::BAN_MEMBERS | right::MODERATE_MEMBERS,
            AdminRight::Ban,
        ),
        (right::PIN_MESSAGES, AdminRight::Pin),
        (
            right::MANAGE_CHANNELS | right::MANAGE_ROLES,
            AdminRight::Topics,
        ),
    ] {
        if has(bits) {
            admin.push(right);
        }
    }
    Role::Admin { rights: admin }
}

impl Server {
    /// A member as Discord sends one, at `now` (Unix seconds).
    fn member(&self, member: &Value, now: i64) -> Option<ServerMember> {
        let user = serde_json::from_value::<WireUser>(member["user"].clone()).ok()?;
        let mut who = sender_from_wire(&user);
        if let Some(nick) = member["nick"].as_str().filter(|nick| !nick.is_empty()) {
            nick.clone_into(&mut who.name);
        }
        let ids = member["roles"].as_array().map_or(&[][..], Vec::as_slice);
        let roles = || ids.iter().filter_map(|id| self.roles.get(id.as_str()?));
        let silenced = member["communication_disabled_until"]
            .as_str()
            .and_then(seconds_of)
            .filter(|until| *until > now);
        let role = if self.owner == who.id {
            Role::Owner
        } else if let Some(until) = silenced {
            Role::Restricted {
                refused: MemberRight::SENDING.to_vec(),
                until,
            }
        } else {
            role_of(roles().fold(0, |all, role| all | role.rights))
        };
        let highest = roles().max_by_key(|role| role.position);
        Some(ServerMember {
            who,
            role,
            title: highest.map(|role| role.name.clone()).unwrap_or_default(),
        })
    }

    /// The question for those `filter` and `query` pick.
    fn question(&self, filter: MemberFilter, query: &str, after: Option<&str>, now: i64) -> Value {
        let mut and = json!({});
        let mut or = json!({});
        if !query.is_empty() {
            // At most a hundred characters.
            let query: String = query.chars().take(100).collect();
            or["usernames"] = json!({ "or_query": [query] });
        }
        match filter {
            MemberFilter::Admins => {
                let mut looks_after: Vec<_> = self
                    .roles
                    .iter()
                    .filter(|(id, role)| **id != self.id && role.rights & LOOKS_AFTER != 0)
                    .collect();
                looks_after.sort_by_key(|(id, role)| (-role.position, (*id).clone()));
                let ids: Vec<_> = looks_after.iter().take(ROLES).map(|(id, _)| id).collect();
                // Any of these is enough, so a name asked for stands alone:
                // the answer is sifted.
                if query.is_empty() {
                    or["user_id"] = json!({ "or_query": [self.owner] });
                    if !ids.is_empty() {
                        or["role_ids"] = json!({ "or_query": ids });
                    }
                }
            }
            MemberFilter::Restricted => {
                and["safety_signals"] = json!({
                    "communication_disabled_until": { "range": { "gte": now * 1000 } }
                });
            }
            MemberFilter::All | MemberFilter::Banned => {}
        }
        let mut question = json!({ "limit": PAGE, "sort": 1, "and_query": and, "or_query": or });
        if let Some((user, joined)) = after.and_then(|after| after.split_once(':')) {
            question["after"] = json!({
                "user_id": user, "guild_joined_at": joined.parse::<i64>().unwrap_or(0)
            });
        }
        question
    }
}

/// Where the page after this one starts.
fn after(member: &Value) -> Option<String> {
    let member = &member["member"];
    let user = member["user"]["id"].as_str()?;
    let joined = time::OffsetDateTime::parse(
        member["joined_at"].as_str()?,
        &time::format_description::well_known::Rfc3339,
    );
    let joined = joined.ok()?.unix_timestamp_nanos() / 1_000_000;
    Some(format!("{user}:{joined}"))
}

impl Client {
    /// What this account is in a server, or in one of its channels: which
    /// changes it may make. The owner is an admin with every right.
    pub async fn role_in(&self, server: &str, channel: &str) -> Role {
        let state = self.state().read().await;
        let me = state.account.as_ref().map_or("", |own| own.id.as_str());
        let known = state.servers.get(server);
        known.map_or(Role::Member, |known| role_of(known.rights(me, channel)))
    }

    /// The people of a server; `None`: Discord tells them to those who
    /// manage it only.
    pub async fn server_members(
        &self,
        server: &str,
        filter: MemberFilter,
        query: &str,
        next: Option<&str>,
        now: i64,
    ) -> Result<Option<ServerMembers>> {
        let guild = parse_id(server)?;
        let (known, rights) = {
            let state = self.state().read().await;
            let me = state.account.as_ref().map_or("", |own| own.id.as_str());
            let Some(known) = state.servers.get(server) else {
                return Ok(None);
            };
            (known.clone(), known.rights(me, ""))
        };
        if filter == MemberFilter::Banned {
            if rights & right::BAN_MEMBERS == 0 {
                return Err(Error::Told("This account may not see who is banned".into()));
            }
            return self.banned(guild, query, next).await.map(Some);
        }
        if rights & right::MANAGE_SERVER == 0 {
            return Ok(None);
        }
        let route = format!("/guilds/{guild}/members-search");
        let question = known.question(filter, query, next, now);
        let answer: Value = self
            .rest()
            .request_json(
                Method::POST,
                &format!("POST {route}"),
                &route,
                Some(&question),
                true,
            )
            .await?;
        let Some(found) = answer["members"].as_array() else {
            // Discord makes its index of the server first.
            return Err(Error::Told(
                "Discord is still listing the members: try again in a moment".into(),
            ));
        };
        let mut people: Vec<_> = found
            .iter()
            .filter_map(|one| known.member(&one["member"], now))
            .collect();
        if filter == MemberFilter::Admins {
            people.retain(|one| matches!(one.role, Role::Owner | Role::Admin { .. }));
        }
        let mut state = self.state().write().await;
        for one in found {
            // By their usual name: a nickname is of this server alone.
            state.learn_user(&one["member"]["user"]);
        }
        drop(state);
        let total = answer["total_result_count"].as_u64().unwrap_or(0);
        Ok(Some(ServerMembers {
            total: usize::try_from(total).unwrap_or(0).max(people.len()),
            next: (found.len() >= PAGE)
                .then(|| after(found.last()?))
                .flatten(),
            people,
        }))
    }

    async fn banned(&self, guild: u64, query: &str, next: Option<&str>) -> Result<ServerMembers> {
        let bans = format!("/guilds/{guild}/bans");
        let (route, path, page) = if query.is_empty() {
            let after = match next {
                Some(user) => format!("&after={}", parse_id(user)?),
                None => String::new(),
            };
            (bans.clone(), format!("{bans}?limit={PAGE}{after}"), PAGE)
        } else {
            // At most 32 characters.
            let query: String = query.chars().take(32).collect();
            let query = crate::rest::utf8_encoded(&query);
            let search = format!("{bans}/search");
            let path = format!("{search}?query={query}&limit={FOUND_BANS}");
            (search, path, usize::MAX)
        };
        let answer: Vec<Value> = self
            .rest()
            .request_json(
                Method::GET,
                &format!("GET {route}"),
                &path,
                None::<&()>,
                true,
            )
            .await?;
        let last = answer.last().and_then(|ban| ban["user"]["id"].as_str());
        let next = last.filter(|_| answer.len() >= page).map(str::to_owned);
        let people: Vec<_> = answer
            .iter()
            .filter_map(|ban| serde_json::from_value::<WireUser>(ban["user"].clone()).ok())
            .map(|user| ServerMember {
                who: sender_from_wire(&user),
                role: Role::Banned { until: 0 },
                title: String::new(),
            })
            .collect();
        Ok(ServerMembers {
            total: people.len(),
            people,
            next,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server() -> Server {
        let guild = serde_json::from_value(json!({
            "id": "1", "properties": {"id": "1", "name": "Den", "owner_id": "77"},
            "roles": [
                {"id": "1", "name": "@everyone", "permissions": "1024", "position": 0},
                {"id": "2", "name": "Mods", "position": 2,
                    "permissions": (right::KICK_MEMBERS | right::MANAGE_CHANNELS).to_string()},
                {"id": "3", "name": "Bakers", "permissions": "0", "position": 3}
            ],
            "channels": []
        }));
        Server::of(&guild.expect("a server"), "5", &[])
    }

    fn user(id: &str, name: &str) -> Value {
        json!({"id": id, "username": name, "discriminator": "0", "global_name": null, "avatar": null})
    }

    #[test]
    fn rights_are_told_in_the_apps_words() {
        assert_eq!(
            role_of(right::SEND_MESSAGES | right::PIN_MESSAGES),
            Role::Member
        );
        let Role::Admin { rights } = role_of(u64::MAX) else {
            panic!("an admin");
        };
        assert!(rights.contains(&AdminRight::Ban) && rights.contains(&AdminRight::Topics));
        assert!(!rights.contains(&AdminRight::AddAdmins));
        // Who only reads the log looks after it, and changes nothing.
        assert_eq!(
            role_of(right::VIEW_AUDIT_LOG),
            Role::Admin { rights: vec![] }
        );
    }

    #[test]
    fn a_member_is_what_the_roles_make_of_them() {
        let den = server();
        let of = |member: Value| den.member(&member, 1000).expect("read");
        let mod_ = of(json!({"user": user("6", "ann"), "nick": "Annie", "roles": ["2", "3"]}));
        assert_eq!(
            (mod_.who.name.as_str(), mod_.title.as_str()),
            ("Annie", "Bakers")
        );
        assert_eq!(
            mod_.role,
            Role::Admin {
                rights: vec![AdminRight::Ban, AdminRight::Topics]
            }
        );
        let owner = of(json!({"user": user("77", "bo"), "roles": []}));
        assert_eq!((owner.role, owner.title), (Role::Owner, String::new()));
        let silenced = json!({"user": user("8", "cy"), "roles": [],
            "communication_disabled_until": "1970-01-01T00:20:00+00:00"});
        let refused = MemberRight::SENDING.to_vec();
        let until = 1200;
        assert_eq!(
            of(silenced.clone()).role,
            Role::Restricted { refused, until }
        );
        assert_eq!(
            den.member(&silenced, 1200).expect("read").role,
            Role::Member
        );
    }

    #[test]
    fn a_question_asks_for_those_picked() {
        let den = server();
        let admins = den.question(MemberFilter::Admins, "", None, 1);
        assert_eq!(admins["or_query"]["user_id"]["or_query"], json!(["77"]));
        assert_eq!(admins["or_query"]["role_ids"]["or_query"], json!(["2"]));
        let silenced = den.question(MemberFilter::Restricted, "", None, 2);
        let until = &silenced["and_query"]["safety_signals"]["communication_disabled_until"];
        assert_eq!(until["range"]["gte"], 2000);
        let named = den.question(MemberFilter::All, "ann", Some("6:1500"), 1);
        assert_eq!(named["or_query"]["usernames"]["or_query"], json!(["ann"]));
        assert_eq!(
            named["after"],
            json!({"user_id": "6", "guild_joined_at": 1500})
        );
    }

    #[test]
    fn the_next_page_starts_after_the_last_member() {
        let last =
            json!({"member": {"user": {"id": "6"}, "joined_at": "1970-01-01T00:00:01.500+00:00"}});
        assert_eq!(after(&last), Some("6:1500".into()));
        assert_eq!(after(&json!({})), None);
    }
}
