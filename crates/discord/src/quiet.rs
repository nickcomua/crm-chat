//! What Discord tells the account of: muting a server, a channel or a DM,
//! for a time or for good, and whether it wants all messages of a place or
//! only those that mention it.
//!
//! The settings come with `READY` and with `USER_GUILD_SETTINGS_UPDATE`, and
//! are changed as the web client does: `PATCH /users/@me/guilds/settings`
//! for servers and their channels, `/users/@me/guilds/@me/settings` for DMs.

use std::collections::{HashMap, HashSet};

use crm_chat_core::NoticeLevel;
use http::Method;
use serde_json::{json, Value};

use crate::client::Client;
use crate::model::{ChatPreview, ClientStateCache, LiveEvent};
use crate::proto::gateway::{MuteConfig, UserGuildSettingsEntry};
use crate::rest::RestClient;
use crate::session::now_unix_secs;
use crate::snowflake;

/// How long something is muted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Muting {
    No,
    For { seconds: u32 },
    ForGood,
}

/// The settings of one place.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Rule {
    muted: bool,
    /// When it ends by itself, in Unix seconds.
    until: Option<i64>,
    /// `None`: as the place around it.
    level: Option<NoticeLevel>,
}

impl Rule {
    fn of(muted: bool, config: Option<&MuteConfig>, level: Option<u8>) -> Self {
        Self {
            muted,
            until: config.and_then(MuteConfig::end),
            level: match level {
                Some(0) => Some(NoticeLevel::All),
                Some(1) => Some(NoticeLevel::Mentions),
                Some(2) => Some(NoticeLevel::Nothing),
                _ => None,
            },
        }
    }

    fn quiet(&self, now: i64) -> bool {
        self.muted && self.until.is_none_or(|until| until > now)
    }

    /// When a mute for a time ends.
    fn end(&self) -> Option<i64> {
        self.until.filter(|_| self.muted)
    }

    fn mute(&mut self, muting: Muting, now: i64) {
        self.muted = muting != Muting::No;
        self.until = match muting {
            Muting::For { seconds } => Some(now + i64::from(seconds)),
            _ => None,
        };
    }
}

/// Every setting, by server and by channel (DMs are channels).
#[derive(Debug, Clone, Default)]
pub struct Quiet {
    servers: HashMap<String, Rule>,
    channels: HashMap<String, Rule>,
    /// What a server's owner set for those who set nothing.
    usual: HashMap<String, NoticeLevel>,
    /// The servers whose mentions of everyone, and of roles, do not count.
    no_everyone: HashSet<String>,
    no_roles: HashSet<String>,
}

fn put(set: &mut HashSet<String>, server: &str, there: bool) {
    if there {
        set.insert(server.to_owned());
    } else {
        set.remove(server);
    }
}

pub(crate) fn now() -> i64 {
    i64::try_from(now_unix_secs()).unwrap_or(i64::MAX)
}

impl Quiet {
    /// Takes in the settings of a server, or of the DMs (no server).
    pub fn hear(&mut self, entry: &UserGuildSettingsEntry) {
        if let Some(server) = &entry.guild_id {
            let config = entry.mute_config.as_ref();
            let rule = Rule::of(entry.muted, config, entry.message_notifications);
            self.servers.insert(server.clone(), rule);
            put(&mut self.no_everyone, server, entry.suppress_everyone);
            put(&mut self.no_roles, server, entry.suppress_roles);
        }
        for channel in &entry.channel_overrides {
            let config = channel.mute_config.as_ref();
            let rule = Rule::of(channel.muted, config, channel.message_notifications);
            self.channels.insert(channel.channel_id.clone(), rule);
        }
    }

    pub fn hear_usual(&mut self, server: &str, level: Option<u8>) {
        let level = match level {
            Some(1) => NoticeLevel::Mentions,
            _ => NoticeLevel::All,
        };
        self.usual.insert(server.to_owned(), level);
    }

    pub fn everyone_off(&self, server: &str) -> bool {
        self.no_everyone.contains(server)
    }

    pub fn roles_off(&self, server: &str) -> bool {
        self.no_roles.contains(server)
    }

    pub fn server_muted(&self, server: &str) -> bool {
        self.servers
            .get(server)
            .is_some_and(|rule| rule.quiet(now()))
    }

    pub fn channel_muted(&self, channel: &str) -> bool {
        self.channels
            .get(channel)
            .is_some_and(|rule| rule.quiet(now()))
    }

    /// When the next mute after `now` ends.
    pub fn next_end(&self, now: i64) -> Option<i64> {
        let rules = self.servers.values().chain(self.channels.values());
        rules.filter_map(Rule::end).filter(|end| *end > now).min()
    }

    /// What is told of a server (`channel` none), a channel of it, or a DM
    /// (`server` none).
    pub fn level(&self, server: Option<&str>, channel: Option<&str>) -> NoticeLevel {
        let own = channel.and_then(|channel| self.channels.get(channel)?.level);
        let around = server.and_then(|server| self.servers.get(server)?.level);
        let usual = server.and_then(|server| self.usual.get(server).copied());
        own.or(around).or(usual).unwrap_or(NoticeLevel::All)
    }

    fn rule(&mut self, server: Option<&str>, channel: Option<&str>) -> &mut Rule {
        match (channel, server) {
            (Some(channel), _) => self.channels.entry(channel.to_owned()).or_default(),
            (None, server) => {
                let server = server.unwrap_or_default().to_owned();
                self.servers.entry(server).or_default()
            }
        }
    }
}

impl ClientStateCache {
    /// Puts what is muted now on the chats and topics: a mute may have
    /// ended since they were made.
    pub fn quieten(&mut self) {
        for chat in self.dialogs_and_groups.values_mut() {
            chat.muted = self.quiet.channel_muted(&chat.id);
        }
        for forum in self.forums.values_mut() {
            forum.muted = self.quiet.server_muted(&forum.id);
            for topic in &mut forum.topics {
                topic.muted = forum.muted || self.quiet.channel_muted(&topic.id);
            }
            forum.unread = forum
                .topics
                .iter()
                .any(|topic| topic.unread && !topic.muted);
        }
    }

    /// What shows a mute of a server, or of one channel of it: the server's
    /// row, and those of the channels it changes. One with a mute of its own
    /// is as it was.
    pub fn muted_rows(&self, server: &str, channel: Option<&str>) -> LiveEvent {
        let topics = self.forums.get(server).map(|forum| &forum.topics);
        let ids = topics.into_iter().flatten().map(|topic| &topic.id);
        let changed = |id: &&String| match channel {
            Some(channel) => *id == channel,
            None => !self.quiet.channel_muted(id),
        };
        LiveEvent::TopicRows {
            chat_id: server.to_owned(),
            topic_ids: ids.filter(changed).cloned().collect(),
        }
    }

    /// What changed as mutes ended after `since`, up to `now`. Discord is
    /// not known to tell of it: a mute says its end as it is made.
    pub fn mutes_ended(&self, since: i64, now: i64) -> Vec<LiveEvent> {
        let ended = |rules: &HashMap<String, Rule>| -> Vec<String> {
            let over = |rule: &Rule| rule.end().is_some_and(|end| since < end && end <= now);
            let ended = rules.iter().filter(|(_, rule)| over(rule));
            ended.map(|(id, _)| id.clone()).collect()
        };
        let servers = ended(&self.quiet.servers).into_iter();
        let mut events: Vec<_> = servers.map(|id| self.muted_rows(&id, None)).collect();
        for channel in ended(&self.quiet.channels) {
            let has = |forum: &&ChatPreview| forum.topics.iter().any(|topic| topic.id == channel);
            let server = self.forums.values().find(has);
            events.push(match server {
                Some(server) => self.muted_rows(&server.id, Some(&channel)),
                None => LiveEvent::Row { chat_id: channel },
            });
        }
        events
    }

    /// Whether a chat's unread messages are to be told of.
    pub fn tells(&self, chat: &str) -> bool {
        let Some(forum) = self.forums.get(chat) else {
            return self.quiet.level(None, Some(chat)) != NoticeLevel::Nothing;
        };
        forum.topics.iter().any(|topic| {
            let level = self.quiet.level(Some(chat), Some(&topic.id));
            !topic.muted
                && match level {
                    NoticeLevel::All => topic.unread,
                    NoticeLevel::Mentions => topic.mentions > 0,
                    NoticeLevel::Nothing => false,
                }
        })
    }
}

fn muted_as(muting: Muting) -> Value {
    match muting {
        Muting::No => json!({ "muted": false }),
        Muting::ForGood => json!({
            "muted": true,
            "mute_config": { "selected_time_window": -1, "end_time": null },
        }),
        Muting::For { seconds } => {
            let end = time::OffsetDateTime::from_unix_timestamp(now() + i64::from(seconds));
            let end = end
                .ok()
                .and_then(|end| {
                    end.format(&time::format_description::well_known::Rfc3339)
                        .ok()
                })
                .unwrap_or_default();
            json!({
                "muted": true,
                "mute_config": { "selected_time_window": seconds, "end_time": end },
            })
        }
    }
}

impl RestClient {
    /// Changes the settings of a server, a channel of it, or a DM.
    async fn change_quiet(
        &self,
        server: Option<&str>,
        channel: Option<&str>,
        change: Value,
    ) -> crate::Result<()> {
        let change = match channel {
            Some(channel) => {
                let channel = snowflake::parse_id(channel)?.to_string();
                json!({ "channel_overrides": { channel: change } })
            }
            None => change,
        };
        let (label, path, body) = match server {
            Some(server) => {
                let server = snowflake::parse_id(server)?.to_string();
                (
                    "PATCH /users/@me/guilds/settings",
                    "/users/@me/guilds/settings",
                    json!({ "guilds": { server: change } }),
                )
            }
            None => (
                "PATCH /users/@me/guilds/@me/settings",
                "/users/@me/guilds/%40me/settings",
                change,
            ),
        };
        self.request_empty(Method::PATCH, label, path, Some(&body), true)
            .await
    }
}

impl Client {
    /// Mutes or unmutes a server, a channel of it, or a DM.
    pub async fn mute(
        &self,
        server: Option<&str>,
        channel: Option<&str>,
        muting: Muting,
    ) -> crate::Result<()> {
        self.rest()
            .change_quiet(server, channel, muted_as(muting))
            .await?;
        let mut state = self.state().write().await;
        state.quiet.rule(server, channel).mute(muting, now());
        state.quieten();
        Ok(())
    }

    pub async fn notice_level(&self, server: Option<&str>, channel: Option<&str>) -> NoticeLevel {
        self.state().read().await.quiet.level(server, channel)
    }

    pub async fn set_notice_level(
        &self,
        server: Option<&str>,
        channel: Option<&str>,
        level: NoticeLevel,
    ) -> crate::Result<()> {
        let number = match level {
            NoticeLevel::All => 0,
            NoticeLevel::Mentions => 1,
            NoticeLevel::Nothing => 2,
        };
        self.rest()
            .change_quiet(server, channel, json!({ "message_notifications": number }))
            .await?;
        let mut state = self.state().write().await;
        state.quiet.rule(server, channel).level = Some(level);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{muted_as, now, Muting, Quiet};
    use crate::proto::gateway::UserGuildSettingsEntry;
    use crm_chat_core::NoticeLevel;
    use serde_json::json;

    fn heard(entry: serde_json::Value) -> Quiet {
        let mut quiet = Quiet::default();
        let entry: UserGuildSettingsEntry = serde_json::from_value(entry).expect("settings");
        quiet.hear(&entry);
        quiet
    }

    #[test]
    fn a_mute_ends_when_it_says() {
        let past = json!({"guild_id": "1", "muted": true,
        "mute_config": {"selected_time_window": 3600, "end_time": "2020-01-01T00:00:00.000Z"},
        "channel_overrides": [
            {"channel_id": "5", "muted": true, "mute_config": {"end_time": null}},
            {"channel_id": "6", "muted": true, "mute_config": {"end_time": "2120-01-01T00:00:00.000Z"}}
        ]});
        let quiet = heard(past);
        assert!(!quiet.server_muted("1"));
        assert!(quiet.channel_muted("5"));
        assert!(quiet.channel_muted("6"));
        assert!(!quiet.channel_muted("7"));
    }

    #[test]
    fn a_channel_goes_by_its_server_until_it_says_otherwise() {
        let mut quiet = heard(json!({"guild_id": "1", "message_notifications": 1,
        "channel_overrides": [
            {"channel_id": "5", "message_notifications": 0},
            {"channel_id": "6", "message_notifications": 3}
        ]}));
        assert_eq!(quiet.level(Some("1"), None), NoticeLevel::Mentions);
        assert_eq!(quiet.level(Some("1"), Some("5")), NoticeLevel::All);
        assert_eq!(quiet.level(Some("1"), Some("6")), NoticeLevel::Mentions);
        // What the server's owner chose, for who chose nothing.
        quiet.hear_usual("2", Some(1));
        assert_eq!(quiet.level(Some("2"), Some("9")), NoticeLevel::Mentions);
        assert_eq!(quiet.level(None, Some("9")), NoticeLevel::All);
    }

    #[test]
    fn a_mute_is_sent_as_the_site_sends_it() {
        assert_eq!(muted_as(Muting::No), json!({"muted": false}));
        let good = muted_as(Muting::ForGood);
        assert_eq!(
            good["mute_config"],
            json!({"selected_time_window": -1, "end_time": null})
        );
        let hour = muted_as(Muting::For { seconds: 3600 });
        assert_eq!(hour["mute_config"]["selected_time_window"], 3600);
        let end = hour["mute_config"]["end_time"].as_str().expect("an end");
        let end = time::OffsetDateTime::parse(end, &time::format_description::well_known::Rfc3339)
            .expect("a moment");
        assert!((end.unix_timestamp() - now() - 3600).abs() < 5);
    }
}
