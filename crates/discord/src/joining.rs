//! Servers joined by an invite and left again, and what Discord's links
//! lead to.
//!
//! The requests are those of the site's own page (`GET` and
//! `POST /invites/{code}`, `DELETE /users/@me/guilds/{id}`). Discord asks
//! many accounts for a captcha before they join: that is said, not solved.

use std::time::Duration;

use http::Method;
use serde_json::{json, Value};

use crate::model::{ClientStateCache, TopicKind};
use crate::proto::gateway::ReadyGuild;
use crate::rest::RestClient;
use crate::server::right;
use crate::{Client, Error, Result};

/// How long the Gateway may take to say that the account is in the server.
const ARRIVES: Duration = Duration::from_secs(15);
/// How long it may take to say what else changed.
const CHANGES: Duration = Duration::from_secs(5);
/// An invite made here ends after a week, as the site's own.
const INVITE_LASTS: u64 = 7 * 24 * 60 * 60;

/// Where the links [`Link::read`] knows lead: the rest of the site is for
/// the browser.
pub const HOSTS: &[&str] = &[
    "discord.gg",
    "discord.com/invite",
    "discord.com/channels",
    "discordapp.com/invite",
    "discordapp.com/channels",
    "ptb.discord.com/invite",
    "ptb.discord.com/channels",
    "canary.discord.com/invite",
    "canary.discord.com/channels",
];

/// What a link names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Link {
    Invite(String),
    /// A channel or DM (`server` is `None`), and a message in it.
    Channel {
        server: Option<String>,
        channel: String,
        message: Option<String>,
    },
}

fn is_id(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

fn invite_code(text: &str) -> Option<Link> {
    let fits = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_';
    (!text.is_empty() && text.bytes().all(fits)).then(|| Link::Invite(text.to_owned()))
}

impl Link {
    /// `None` for what is no link into Discord.
    pub fn read(url: &str) -> Option<Self> {
        let url = url.trim();
        let rest = url
            .strip_prefix("https://")
            .or_else(|| url.strip_prefix("http://"))
            .unwrap_or(url);
        let rest = rest.split(['?', '#']).next().unwrap_or_default();
        let (host, path) = rest.split_once('/')?;
        let host = host.to_ascii_lowercase();
        let host = host.strip_prefix("www.").unwrap_or(&host);
        let parts: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
        match host {
            "discord.gg" => match parts[..] {
                [code] | ["invite", code] => invite_code(code),
                _ => None,
            },
            "discord.com" | "discordapp.com" | "ptb.discord.com" | "canary.discord.com" => {
                match parts[..] {
                    ["invite", code] => invite_code(code),
                    ["channels", server, channel] => Self::channel(server, channel, None),
                    ["channels", server, channel, message] => {
                        Self::channel(server, channel, Some(message))
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn channel(server: &str, channel: &str, message: Option<&str>) -> Option<Self> {
        let known = (server == "@me" || is_id(server)) && is_id(channel);
        (known && message.is_none_or(is_id)).then(|| Self::Channel {
            server: (server != "@me").then(|| server.to_owned()),
            channel: channel.to_owned(),
            message: message.map(str::to_owned),
        })
    }
}

/// What an invite leads to.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Invite {
    pub code: String,
    /// The server; none for a group DM's.
    pub server: Option<String>,
    pub channel: Option<String>,
    channel_kind: Option<u64>,
    pub title: String,
    pub description: String,
    pub icon: Option<String>,
    pub members: i32,
    /// The server lets in whom its admins approve, after questions.
    pub asks: bool,
}

impl Invite {
    /// `None` for one that leads to no chat (a friend's).
    fn read(code: &str, answer: &Value) -> Option<Self> {
        let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
        let id = |value: &Value| value.as_str().map(str::to_owned);
        let server = &answer["guild"];
        let channel = &answer["channel"];
        let place = if server.is_object() {
            server
        } else if channel["type"] == 3 {
            channel
        } else {
            return None;
        };
        let of = if server.is_object() {
            "icons"
        } else {
            "channel-icons"
        };
        let features = server["features"].as_array();
        Some(Self {
            code: code.to_owned(),
            server: id(&server["id"]),
            channel: id(&channel["id"]),
            channel_kind: channel["type"].as_u64(),
            title: match text(&place["name"]) {
                name if name.is_empty() => "Group".to_owned(),
                name => name,
            },
            description: text(&server["description"]),
            icon: place["icon"].as_str().map(|icon| {
                let id = text(&place["id"]);
                format!("https://cdn.discordapp.com/{of}/{id}/{icon}.png?size=128")
            }),
            members: answer["approximate_member_count"]
                .as_i64()
                .and_then(|count| count.try_into().ok())
                .unwrap_or(0),
            asks: features.is_some_and(|all| {
                all.iter()
                    .any(|name| name == "MEMBER_VERIFICATION_MANUAL_APPROVAL")
            }),
        })
    }

    /// Where in the site's app the invite is taken.
    fn context(&self) -> Value {
        let mut said = json!({ "location": "Join Guild" });
        if let Some(server) = &self.server {
            said["location_guild_id"] = json!(server);
        }
        if let Some(channel) = &self.channel {
            said["location_channel_id"] = json!(channel);
        }
        if let Some(kind) = self.channel_kind {
            said["location_channel_type"] = json!(kind);
        }
        said
    }
}

impl RestClient {
    pub(crate) async fn invite(&self, code: &str) -> Result<Invite> {
        let answer: Value = self
            .request_json(
                Method::GET,
                "GET /invites/:code",
                &format!(
                    "/invites/{code}?with_counts=true&with_expiration=true&with_permissions=true"
                ),
                Option::<&()>::None,
                true,
            )
            .await?;
        Invite::read(code, &answer)
            .ok_or_else(|| Error::Told("This invite is to add a friend, not a chat".to_owned()))
    }

    pub(crate) async fn accept_invite(&self, invite: &Invite) -> Result<()> {
        let session = self.session_snapshot().await;
        let session = session.and_then(|session| session.gateway_session_id);
        self.request_from(
            Method::POST,
            "POST /invites/:code",
            &format!("/invites/{}", invite.code),
            &json!({ "session_id": session }),
            &invite.context(),
        )
        .await
    }

    pub(crate) async fn leave_server(&self, server: &str) -> Result<()> {
        let server = crate::snowflake::parse_id(server)?;
        self.request_empty(
            Method::DELETE,
            "DELETE /users/@me/guilds/:id",
            &format!("/users/@me/guilds/{server}"),
            Some(&json!({ "lurking": false })),
            true,
        )
        .await
    }

    /// Makes an invite into a server, from the menu under its name.
    pub(crate) async fn post_invite(&self, channel: &str, body: &Value) -> Result<Value> {
        let id = crate::snowflake::parse_id(channel)?;
        self.request_json_from(
            Method::POST,
            &format!("POST /channels/{id}/invites"),
            &format!("/channels/{id}/invites"),
            body,
            &json!({ "location": "Guild Header" }),
        )
        .await
    }
}

impl ClientStateCache {
    /// A server the account came into, or one that is there again.
    pub fn hear_server(&mut self, server: &ReadyGuild) {
        if server.unavailable {
            return;
        }
        let me = self.account.as_ref().map(|own| own.id.clone());
        let usual = server.properties.as_ref();
        let usual = usual.and_then(|own| own.default_message_notifications);
        self.quiet.hear_usual(&server.id, usual);
        self.add_server(server, &me.unwrap_or_default(), &server.members);
    }

    /// Left, removed from, or taken down.
    pub fn forget_server(&mut self, server: &str) {
        self.forums.remove(server);
        self.servers.remove(server);
        self.stickers.retain(|known| known.server != server);
        self.topic_to_forum.retain(|_, forum| forum != server);
    }

    pub(crate) fn has_chat(&self, chat: &str) -> bool {
        self.forums.contains_key(chat) || self.dialogs_and_groups.contains_key(chat)
    }
}

impl Client {
    pub async fn invite(&self, code: &str) -> Result<Invite> {
        self.rest().invite(code).await
    }

    /// Comes in by an invite; answers the chat's id once it is in the list.
    pub async fn accept_invite(&self, code: &str) -> Result<String> {
        let invite = self.rest().invite(code).await?;
        let chat = invite.server.clone().or_else(|| invite.channel.clone());
        let chat = chat.ok_or_else(|| Error::Protocol("an invite to no chat".to_owned()))?;
        if self.state().read().await.has_chat(&chat) {
            return Ok(chat);
        }
        if invite.asks {
            return Err(Error::Told(
                "This server asks questions before it lets anyone in. Join it in Discord itself."
                    .to_owned(),
            ));
        }
        self.rest().accept_invite(&invite).await?;
        if !self.comes(&chat).await {
            return Err(Error::Told(
                "Joined, but Discord has not listed the server yet. It will come by itself."
                    .to_owned(),
            ));
        }
        Ok(chat)
    }

    /// Whether the Gateway tells of a chat the account just came into.
    pub(crate) async fn comes(&self, chat: &str) -> bool {
        self.within(ARRIVES, |state| state.has_chat(chat)).await
    }

    /// Whether the Gateway tells of a change this account just made.
    pub(crate) async fn becomes(&self, so: impl Fn(&ClientStateCache) -> bool) -> bool {
        self.within(CHANGES, so).await
    }

    async fn within(&self, time: Duration, so: impl Fn(&ClientStateCache) -> bool) -> bool {
        let until = tokio::time::Instant::now() + time;
        loop {
            if so(&*self.state().read().await) {
                return true;
            }
            if tokio::time::Instant::now() > until {
                return false;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// Leaves a server; one's own cannot be left.
    pub async fn leave_server(&self, server: &str) -> Result<()> {
        let own = {
            let state = self.state().read().await;
            let me = state.account.as_ref().map(|own| own.id.as_str());
            let known = state.servers.get(server);
            known.is_some_and(|known| Some(known.owner.as_str()) == me)
        };
        if own {
            return Err(Error::Told(
                "This server is your own: delete it, or give it to someone else in Discord itself."
                    .to_owned(),
            ));
        }
        self.rest().leave_server(server).await?;
        self.state().write().await.forget_server(server);
        Ok(())
    }

    /// An invite into a server that ends in a week, as the site makes one
    /// when its dialog opens.
    pub async fn make_invite(&self, server: &str) -> Result<String> {
        let channel = self.invited_to(server, None).await?;
        let made = self
            .rest()
            .post_invite(
                &channel,
                &json!({ "validate": null, "max_age": INVITE_LASTS, "max_uses": 0,
                    "temporary": false, "flags": 0 }),
            )
            .await?;
        let code = made["code"].as_str();
        let code = code.ok_or_else(|| Error::Protocol("an invite without its code".to_owned()))?;
        Ok(format!("https://discord.gg/{code}"))
    }

    /// Where an invite leads: `channel`, or the first channel this account
    /// may invite to.
    pub(crate) async fn invited_to(&self, server: &str, channel: Option<&str>) -> Result<String> {
        let found = {
            let state = self.state().read().await;
            let me = state.account.as_ref().map(|own| own.id.clone());
            let me = me.unwrap_or_default();
            let mut topics = state.forum_topics(server);
            let rights = state.servers.get(server);
            // A text channel before the text chat of a voice one.
            topics.sort_by_key(|topic| topic.kind != TopicKind::Text);
            let mut asked = topics
                .into_iter()
                .filter(|topic| topic.kind != TopicKind::Thread)
                .map(|topic| topic.id)
                .filter(|known| channel.is_none_or(|channel| channel == known));
            asked.find(|channel| {
                rights.is_none_or(|own| own.rights(&me, channel) & right::CREATE_INVITE != 0)
            })
        };
        found.ok_or_else(|| Error::Told("This account may invite nobody here".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::{Invite, Link, HOSTS};
    use crate::model::ClientStateCache;
    use serde_json::json;

    #[test]
    fn links_into_discord_are_read() {
        let invite = |code: &str| Some(Link::Invite(code.to_owned()));
        assert_eq!(Link::read("https://discord.gg/abc-DE1"), invite("abc-DE1"));
        assert_eq!(Link::read("discord.gg/abc?event=1"), invite("abc"));
        assert_eq!(
            Link::read("https://www.discord.com/invite/abc/"),
            invite("abc")
        );
        assert_eq!(
            Link::read("https://discord.com/channels/1/2/3"),
            Some(Link::Channel {
                server: Some("1".into()),
                channel: "2".into(),
                message: Some("3".into()),
            })
        );
        assert_eq!(
            Link::read("https://discord.com/channels/@me/2"),
            Some(Link::Channel {
                server: None,
                channel: "2".into(),
                message: None,
            })
        );
        for host in HOSTS {
            let link = match host.split_once('/') {
                Some((_, "channels")) => format!("{host}/1/2"),
                _ => format!("{host}/abc"),
            };
            assert!(Link::read(&link).is_some(), "{link}");
        }
        for other in [
            "https://discord.com/download",
            "https://discord.gg/a/b",
            "https://discord.com/channels/1/x",
            "https://discord.gg.example/abc",
            "https://example.com/discord.gg/abc",
            "https://discord.gg/%2e%2e",
            "",
        ] {
            assert_eq!(Link::read(other), None, "{other}");
        }
    }

    #[test]
    fn an_invite_says_what_it_leads_to() {
        let answer = json!({
            "type": 0, "code": "abc", "approximate_member_count": 12,
            "guild": {"id": "1", "name": "Den", "icon": "i", "description": null,
                "features": ["MEMBER_VERIFICATION_MANUAL_APPROVAL"]},
            "channel": {"id": "10", "type": 0, "name": "general"}
        });
        let invite = Invite::read("abc", &answer).expect("a server");
        assert_eq!((invite.title.as_str(), invite.members), ("Den", 12));
        assert!(invite.asks);
        assert_eq!(
            invite.context(),
            json!({"location": "Join Guild", "location_guild_id": "1",
                "location_channel_id": "10", "location_channel_type": 0})
        );
        let friend = json!({"type": 2, "code": "abc", "channel": null, "inviter": {"id": "5"}});
        assert_eq!(Invite::read("abc", &friend), None);
    }

    #[test]
    fn a_server_comes_and_goes() {
        let ready = serde_json::from_value(json!({
            "session_id": "s",
            "user": {"id": "5", "username": "me", "discriminator": "0"},
            "guilds": []
        }));
        let mut state = ClientStateCache::default();
        state.apply_ready(&ready.expect("a READY"));
        let server = serde_json::from_value(json!({
            "id": "1", "properties": {"id": "1", "name": "Den"}, "owner_id": "9",
            "roles": [{"id": "1", "name": "@everyone", "permissions": "1024"}],
            "members": [{"user": {"id": "5"}, "roles": []}],
            "channels": [{"id": "10", "type": 0, "name": "general"}]
        }));
        state.hear_server(&server.expect("a server"));
        assert_eq!(state.all_chats()[0].title, "Den");
        assert_eq!(state.forum_topics("1").len(), 1);
        assert!(!state.servers["1"].may_write("5", "10"));
        state.forget_server("1");
        assert!(state.all_chats().is_empty());
        assert!(!state.has_chat("1"));
    }
}
