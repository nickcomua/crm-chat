//! What this account may write in a server's channel, and what it may
//! change there for others: silence, remove, ban, slow mode, and what
//! everyone may send.

use crm_chat_core::{Closed, GroupRules, MemberRight, WriteRule};
use http::Method;
use serde_json::{json, Value};

use crate::client::Client;
use crate::error::{Error, Result};
use crate::server::{right, Server};
use crate::snowflake::parse_id;

/// Discord silences nobody for longer: 28 days.
const LONGEST_SILENCE: i64 = 28 * 24 * 3600;
/// The slowest slow mode: six hours.
const SLOWEST: i32 = 6 * 3600;

/// Discord's right for a kind of message, or for something done in a
/// channel. Files of every kind are one right.
fn bit(right: MemberRight) -> Option<u64> {
    Some(match right {
        MemberRight::Text => right::SEND_MESSAGES,
        MemberRight::Photos
        | MemberRight::Videos
        | MemberRight::Files
        | MemberRight::Music
        | MemberRight::RoundVideo => right::ATTACH_FILES,
        MemberRight::Voice => right::SEND_VOICE_MESSAGES,
        MemberRight::Polls => right::SEND_POLLS,
        MemberRight::Links => right::EMBED_LINKS,
        MemberRight::Invite => right::CREATE_INVITE,
        MemberRight::Pin => right::PIN_MESSAGES,
        MemberRight::Topics => right::CREATE_PUBLIC_THREADS,
        // A server's own stickers need no right, and GIFs are links.
        MemberRight::Stickers | MemberRight::ChangeInfo => return None,
    })
}

const ASKED: [MemberRight; 11] = [
    MemberRight::Photos,
    MemberRight::Videos,
    MemberRight::Files,
    MemberRight::Music,
    MemberRight::RoundVideo,
    MemberRight::Voice,
    MemberRight::Polls,
    MemberRight::Links,
    MemberRight::Invite,
    MemberRight::Pin,
    MemberRight::Topics,
];

impl Server {
    /// What `me` may write in a channel or thread; `wrote`: when it wrote
    /// there last.
    pub fn write_rule(&self, me: &str, channel: &str, wrote: Option<i64>, now: i64) -> WriteRule {
        let rights = self.rights(me, channel);
        let silenced = rights & right::ADMINISTRATOR == 0
            && self.silenced_until.is_some_and(|until| until > now);
        let closed = if silenced {
            Some(Closed::Restricted)
        } else if self.may_write(me, channel) {
            None
        } else {
            Some(Closed::AdminsOnly)
        };
        let slow = if rights & right::BYPASS_SLOWMODE == 0 {
            self.slow(channel)
        } else {
            0
        };
        let next = wrote
            .filter(|_| slow > 0)
            .map_or(0, |wrote| wrote + i64::from(slow));
        WriteRule {
            closed,
            refused: ASKED
                .into_iter()
                .filter(|kind| bit(*kind).is_some_and(|bit| rights & bit == 0))
                .collect(),
            slow,
            next_at: if next > now { next } else { 0 },
        }
    }
}

/// What a channel's exception for everyone refuses. What the server's roles
/// do not give anyway is not in it: a channel cannot give that back, and
/// `set_refused` would write it into the channel.
fn refused_by(deny: u64) -> Vec<MemberRight> {
    [MemberRight::Text]
        .into_iter()
        .chain(ASKED)
        .filter(|kind| bit(*kind).is_some_and(|bit| deny & bit != 0))
        .collect()
}

/// The exception a channel has for everyone, with `refused` refused and the
/// rest of what this client knows left to the server's roles. Other rights
/// stay as they are.
fn exception(allow: u64, deny: u64, refused: &[MemberRight]) -> Option<(u64, u64)> {
    let ours = |rights: &mut dyn Iterator<Item = MemberRight>| {
        rights.filter_map(bit).fold(0, |all, bit| all | bit)
    };
    let known = ours(&mut ASKED.into_iter().chain([MemberRight::Text]));
    let refuse = ours(&mut refused.iter().copied());
    // Text not taken in the channel is not taken in its threads either.
    let threads = right::SEND_MESSAGES_IN_THREADS;
    let with_threads = |bits: u64| {
        if bits & right::SEND_MESSAGES == 0 {
            bits
        } else {
            bits | threads
        }
    };
    let (known, refuse) = (with_threads(known), with_threads(refuse));
    let changed = (allow & !refuse, deny & !known | refuse);
    (changed != (allow, deny)).then_some(changed)
}

/// Of someone in a server, by a moderator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Nothing written until then (Unix seconds; 0: as long as can be).
    Silenced {
        until: i64,
    },
    /// Free to write, and to come back.
    Free,
    /// Out, and may come back by an invite.
    Out,
    Banned,
}

impl Client {
    async fn told<B: serde::Serialize>(
        &self,
        method: Method,
        route: &str,
        path: &str,
        body: Option<&B>,
    ) -> Result<()> {
        let route = format!("{method} {route}");
        self.rest()
            .request_empty(method, &route, path, body, true)
            .await
    }

    /// Whether this account may do that in the server at all: a call that is
    /// sure to be refused is not made.
    pub(crate) async fn moderates(&self, server: &str, channel: &str, needed: u64) -> Result<()> {
        let state = self.state().read().await;
        let me = state.account.as_ref().map_or("", |own| own.id.as_str());
        let may = state
            .servers
            .get(server)
            .is_some_and(|server| server.rights(me, channel) & needed != 0);
        if may {
            Ok(())
        } else {
            Err(Error::Told("This account may not do that here".to_owned()))
        }
    }

    pub async fn judge(&self, server: &str, user: &str, verdict: Verdict, now: i64) -> Result<()> {
        let (guild, person) = (parse_id(server)?, parse_id(user)?);
        let needed = match verdict {
            Verdict::Silenced { .. } | Verdict::Free => right::MODERATE_MEMBERS,
            Verdict::Out => right::KICK_MEMBERS,
            Verdict::Banned => right::BAN_MEMBERS,
        };
        self.moderates(server, "", needed).await?;
        let member = format!("/guilds/{guild}/members/{person}");
        let route = format!("/guilds/{guild}/members/:id");
        let ban = format!("/guilds/{guild}/bans/{person}");
        let ban_route = format!("/guilds/{guild}/bans/:id");
        let nothing = None::<&Value>;
        match verdict {
            Verdict::Silenced { until } => {
                let latest = now + LONGEST_SILENCE;
                let until = if until == 0 {
                    latest
                } else {
                    until.min(latest)
                };
                let until = time::OffsetDateTime::from_unix_timestamp(until)
                    .ok()
                    .and_then(|at| {
                        at.format(&time::format_description::well_known::Rfc3339)
                            .ok()
                    })
                    .ok_or_else(|| Error::Protocol("a time out of range".to_owned()))?;
                let body = json!({ "communication_disabled_until": until });
                self.told(Method::PATCH, &route, &member, Some(&body)).await
            }
            Verdict::Free => {
                let body = json!({ "communication_disabled_until": null });
                match self.told(Method::PATCH, &route, &member, Some(&body)).await {
                    // Not in the server: perhaps banned from it.
                    Err(Error::Api { status: 404, .. }) => {
                        self.told(Method::DELETE, &ban_route, &ban, nothing).await
                    }
                    other => other,
                }
            }
            Verdict::Out => self.told(Method::DELETE, &route, &member, nothing).await,
            // Their messages stay: Discord's own form asks for that apart.
            Verdict::Banned => {
                let body = json!({ "delete_message_seconds": 0 });
                self.told(Method::PUT, &ban_route, &ban, Some(&body)).await
            }
        }
    }

    pub async fn set_slow_mode(&self, server: &str, channel: &str, seconds: i32) -> Result<()> {
        let id = parse_id(channel)?;
        self.moderates(server, channel, right::MANAGE_CHANNELS)
            .await?;
        let body = json!({ "rate_limit_per_user": seconds.clamp(0, SLOWEST) });
        let path = format!("/channels/{id}");
        self.told(Method::PATCH, &path, &path, Some(&body)).await
    }

    /// What a channel refuses everyone, and its slow mode.
    pub async fn group_rules(&self, server: &str, channel: &str) -> GroupRules {
        let state = self.state().read().await;
        let known = state.servers.get(server);
        known.map_or_else(GroupRules::default, |server| GroupRules {
            refused: refused_by(server.everyone_in(channel).1),
            slow: server.slow(channel),
            choices: [MemberRight::Text].into_iter().chain(ASKED).collect(),
        })
    }

    /// What everyone may not do in a channel, all of it.
    pub async fn set_refused(
        &self,
        server: &str,
        channel: &str,
        refused: &[MemberRight],
    ) -> Result<()> {
        if let Some(other) = refused.iter().find(|kind| bit(**kind).is_none()) {
            return Err(Error::Told(format!(
                "Discord has no such right in a channel: {other:?}"
            )));
        }
        let (id, everyone) = (parse_id(channel)?, parse_id(server)?);
        self.moderates(server, channel, right::MANAGE_ROLES).await?;
        let (allow, deny) = {
            let state = self.state().read().await;
            let known = state.servers.get(server);
            known.map_or((0, 0), |server| server.everyone_in(channel))
        };
        let Some((allow, deny)) = exception(allow, deny, refused) else {
            return Ok(());
        };
        let body = json!({
            "id": everyone.to_string(), "type": 0,
            "allow": allow.to_string(), "deny": deny.to_string()
        });
        self.told(
            Method::PUT,
            &format!("/channels/{id}/permissions/:id"),
            &format!("/channels/{id}/permissions/{everyone}"),
            Some(&body),
        )
        .await
    }

    /// This account's name in a server; empty where it has none of its own.
    pub async fn server_name(&self, server: &str) -> Option<String> {
        let state = self.state().read().await;
        state.servers.get(server).map(|known| known.nick.clone())
    }

    /// Changes it; "" takes it off.
    pub async fn set_server_name(&self, server: &str, name: &str) -> Result<()> {
        let guild = parse_id(server)?;
        self.moderates(server, "", right::CHANGE_NICKNAME).await?;
        let path = format!("/guilds/{guild}/members/@me");
        let body = json!({ "nick": name });
        self.told(Method::PATCH, &path, &path, Some(&body)).await?;
        if let Some(known) = self.state().write().await.servers.get_mut(server) {
            known.nick = name.to_owned();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{exception, refused_by, right};
    use crate::server::Server;
    use crm_chat_core::{Closed, MemberRight, WriteRule};
    use serde_json::json;

    const PLAIN: u64 = right::VIEW_CHANNEL
        | right::SEND_MESSAGES
        | right::ATTACH_FILES
        | right::EMBED_LINKS
        | right::SEND_VOICE_MESSAGES
        | right::CREATE_INVITE
        | right::PIN_MESSAGES
        | right::CREATE_PUBLIC_THREADS;

    fn server(member: serde_json::Value) -> Server {
        let guild = serde_json::from_value(json!({
            "id": "1", "properties": {"id": "1", "name": "Den", "owner_id": "77"},
            "roles": [
                {"id": "1", "name": "@everyone", "permissions": PLAIN.to_string()},
                {"id": "2", "name": "Fast", "permissions": right::BYPASS_SLOWMODE.to_string()}
            ],
            "channels": [
                {"id": "10", "type": 0, "name": "general", "rate_limit_per_user": 30},
                {"id": "11", "type": 0, "name": "news", "permission_overwrites": [
                    {"id": "1", "type": 0, "allow": "0", "deny": right::SEND_MESSAGES.to_string()}
                ]}
            ]
        }));
        Server::of(&guild.expect("a server"), "5", &[member])
    }

    #[test]
    fn a_channel_says_what_it_takes() {
        let plain = server(json!({"user_id": "5", "roles": []}));
        let rule = plain.write_rule("5", "10", None, 1000);
        assert_eq!(
            rule,
            WriteRule {
                closed: None,
                refused: vec![MemberRight::Polls],
                slow: 30,
                next_at: 0
            }
        );
        assert_eq!(plain.write_rule("5", "10", Some(990), 1000).next_at, 1020);
        assert_eq!(plain.write_rule("5", "10", Some(900), 1000).next_at, 0);
        let news = plain.write_rule("5", "11", None, 1000);
        assert_eq!(news.closed, Some(Closed::AdminsOnly));
        let fast = server(json!({"user_id": "5", "roles": ["2"]}));
        assert_eq!(fast.write_rule("5", "10", Some(990), 1000).slow, 0);
        let own = plain.write_rule("77", "11", Some(999), 1000);
        assert_eq!(own, WriteRule::default());
    }

    #[test]
    fn the_silenced_write_nothing_until_it_ends() {
        let member = json!({"user_id": "5", "roles": [], "nick": "Me here",
            "communication_disabled_until": "1970-01-01T00:20:00+00:00"});
        let silenced = server(member);
        assert_eq!(silenced.nick, "Me here");
        let closed = |now| silenced.write_rule("5", "10", None, now).closed;
        assert_eq!(closed(1199), Some(Closed::Restricted));
        assert_eq!(closed(1200), None);
    }

    #[test]
    fn a_channels_exception_keeps_what_is_not_asked() {
        // CONNECT, and SPEAK after it: nothing the app asks about.
        let other = 1 << 20;
        let changed = exception(
            other | right::ATTACH_FILES,
            other << 1,
            &[MemberRight::Photos],
        );
        assert_eq!(changed, Some((other, other << 1 | right::ATTACH_FILES)));
        // Text goes for threads too, and comes back with nothing refused.
        let both = right::SEND_MESSAGES | right::SEND_MESSAGES_IN_THREADS;
        assert_eq!(exception(0, 0, &[MemberRight::Text]), Some((0, both)));
        assert_eq!(exception(0, both, &[]), Some((0, 0)));
        assert_eq!(exception(0, 0, &[]), None);
        // What is read back is what was refused; files are one right.
        assert_eq!(refused_by(both), vec![MemberRight::Text]);
        let read = refused_by(right::ATTACH_FILES | right::SEND_POLLS | other);
        assert_eq!(read.len(), 6);
        let again = exception(0, 0, &read);
        assert_eq!(again, Some((0, right::ATTACH_FILES | right::SEND_POLLS)));
    }
}
