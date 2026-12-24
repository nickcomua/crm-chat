//! Servers made and run from the app: a server, its channels and
//! categories, the invites into it, and taking it down.
//!
//! The requests are those of the site's own page: a server from its "Create
//! My Own" template, a channel by its "Create Channel" dialog, an invite by
//! its invite settings. A channel is renamed by its new name alone, where
//! the site's settings send every field of it again. Discord watches new
//! accounts that make servers: a captcha or a password it asks for is said,
//! never answered.

use http::Method;
use serde_json::{json, Value};

use crate::client::Client;
use crate::error::{Error, Result};
use crate::model::{ClientStateCache, Topic, TopicKind};
use crate::proto::gateway::WireGuildChannel;
use crate::server::right;
use crate::snowflake::parse_id;

/// The site's template behind "Create My Own": a text and a voice channel.
const OWN_TEMPLATE: &str = "2TffvPucqHkN";
/// The site's form for a server's name.
const SERVER_NAME: std::ops::RangeInclusive<usize> = 2..=100;
const CHANNEL_NAME: usize = 100;
/// The ends the site offers for an invite, in seconds; 0 is none.
const AGES: [i64; 6] = [1800, 3600, 21_600, 43_200, 86_400, 604_800];
/// How many may come by an invite, as the site offers; 0 is any number.
const USES: [i32; 7] = [0, 1, 5, 10, 25, 50, 100];

/// What can be made in a server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelKind {
    Text,
    Voice,
    Category,
    Forum,
}

impl ChannelKind {
    fn number(self) -> u8 {
        match self {
            Self::Text => 0,
            Self::Voice => 2,
            Self::Category => 4,
            Self::Forum => 15,
        }
    }
}

/// A heading channels stand under.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Category {
    pub id: String,
    pub name: String,
}

/// An invite into a server.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ServerInvite {
    pub code: String,
    /// Unix seconds; 0: it does not end by itself.
    pub expires: i64,
    pub limit: i32,
    pub used: i32,
    made: i64,
}

impl ServerInvite {
    fn read(answer: &Value) -> Option<Self> {
        let number = |name: &str| answer[name].as_i64().unwrap_or(0);
        let small = |name: &str| i32::try_from(number(name)).unwrap_or(0);
        let at = |name: &str| {
            let text = answer[name].as_str()?;
            let at = twilight_model::util::Timestamp::parse(text).ok()?;
            Some(at.as_secs())
        };
        let made = at("created_at").unwrap_or(0);
        let expires = at("expires_at").unwrap_or(match number("max_age") {
            0 => 0,
            age => made + age,
        });
        Some(Self {
            code: answer["code"].as_str()?.to_owned(),
            expires,
            limit: small("max_uses"),
            used: small("uses"),
            made,
        })
    }

    pub fn link(&self) -> String {
        format!("https://discord.gg/{}", self.code)
    }
}

fn server_name(name: &str) -> Result<&str> {
    let name = name.trim();
    if SERVER_NAME.contains(&name.chars().count()) {
        return Ok(name);
    }
    Err(Error::Told(format!(
        "Give the server a name of {} to {} characters",
        SERVER_NAME.start(),
        SERVER_NAME.end()
    )))
}

/// The name as the site's own box writes it: that of a text channel or a
/// forum has no capitals and no spaces.
fn channel_name(name: &str, plain: bool) -> Result<String> {
    let name = if plain {
        name.trim().to_owned()
    } else {
        let words: Vec<&str> = name.split_whitespace().collect();
        words.join("-").to_lowercase()
    };
    if name.is_empty() || name.chars().count() > CHANNEL_NAME {
        return Err(Error::Told(format!(
            "Give it a name of at most {CHANNEL_NAME} characters"
        )));
    }
    Ok(name)
}

/// The site's end nearest to `seconds` from now.
fn age(seconds: i64) -> i64 {
    let far = |age: &i64| (age - seconds).abs();
    AGES.into_iter().min_by_key(far).unwrap_or(0)
}

impl ClientStateCache {
    fn is_mine(&self, server: &str) -> bool {
        let me = self.account.as_ref().map(|own| own.id.as_str());
        let known = self.servers.get(server);
        known.is_some_and(|known| Some(known.owner.as_str()) == me)
    }
}

impl Client {
    /// Makes a server of this account's own; answers its id once the
    /// Gateway has it.
    pub async fn make_server(&self, name: &str, picture: Option<&[u8]>) -> Result<String> {
        let name = server_name(name)?;
        let icon = picture.map(crate::account::data_url).transpose()?;
        let made: Value = self
            .rest()
            .request_json(
                Method::POST,
                "POST /guilds",
                "/guilds",
                Some(&json!({
                    "name": name,
                    "icon": icon,
                    "channels": [],
                    "system_channel_id": null,
                    "guild_template_code": OWN_TEMPLATE,
                })),
                true,
            )
            .await?;
        let id = made["id"].as_str();
        let id = id.ok_or_else(|| Error::Protocol("a server without its id".to_owned()))?;
        if !self.comes(id).await {
            return Err(Error::Told(
                "The server is made, but Discord has not listed it yet. It will come by itself."
                    .to_owned(),
            ));
        }
        Ok(id.to_owned())
    }

    /// Renames a server. Its settings on the site send every field of theirs;
    /// here only the name goes.
    pub async fn rename_server(&self, server: &str, name: &str) -> Result<()> {
        self.moderates(server, "", right::MANAGE_SERVER).await?;
        let name = server_name(name)?;
        let id = parse_id(server)?;
        let renamed: Value = self
            .rest()
            .request_json(
                Method::PATCH,
                &format!("PATCH /guilds/{id}"),
                &format!("/guilds/{id}"),
                Some(&json!({ "name": name })),
                true,
            )
            .await?;
        self.state().write().await.hear_server_details(&renamed);
        Ok(())
    }

    /// Takes down a server of this account's own, for everyone in it.
    pub async fn delete_server(&self, server: &str) -> Result<()> {
        if !self.state().read().await.is_mine(server) {
            return Err(Error::Told("Only its owner can delete a server".to_owned()));
        }
        let id = parse_id(server)?;
        self.rest()
            .request_empty(
                Method::POST,
                &format!("POST /guilds/{id}/delete"),
                &format!("/guilds/{id}/delete"),
                Option::<&()>::None,
                true,
            )
            .await?;
        self.state().write().await.forget_server(server);
        Ok(())
    }

    /// Whether this account may make channels in a server, look after its
    /// invites, and delete it.
    pub async fn runs_server(&self, server: &str) -> (bool, bool, bool) {
        let state = self.state().read().await;
        let me = state.account.as_ref().map_or("", |own| own.id.as_str());
        let rights = state.servers.get(server);
        let rights = rights.map_or(0, |known| known.rights(me, ""));
        (
            rights & right::MANAGE_CHANNELS != 0,
            rights & right::MANAGE_SERVER != 0,
            state.is_mine(server),
        )
    }

    /// The server's categories, in their order.
    pub async fn categories(&self, server: &str) -> Vec<Category> {
        let state = self.state().read().await;
        let known = state.servers.get(server);
        known.map_or_else(Vec::new, |known| {
            let named = known.categories().into_iter();
            named.map(|(id, name)| Category { id, name }).collect()
        })
    }

    async fn make(
        &self,
        server: &str,
        name: &str,
        kind: ChannelKind,
        category: Option<&str>,
    ) -> Result<WireGuildChannel> {
        self.moderates(server, category.unwrap_or(""), right::MANAGE_CHANNELS)
            .await?;
        let plain = matches!(kind, ChannelKind::Voice | ChannelKind::Category);
        let id = parse_id(server)?;
        let mut body = json!({
            "type": kind.number(),
            "name": channel_name(name, plain)?,
            "permission_overwrites": [],
        });
        if let Some(category) = category {
            body["parent_id"] = json!(parse_id(category)?.to_string());
        }
        let made: WireGuildChannel = self
            .rest()
            .request_json(
                Method::POST,
                &format!("POST /guilds/{id}/channels"),
                &format!("/guilds/{id}/channels"),
                Some(&body),
                true,
            )
            .await?;
        let made = WireGuildChannel {
            guild_id: Some(server.to_owned()),
            ..made
        };
        self.state().write().await.upsert_guild_topic(&made);
        Ok(made)
    }

    pub async fn make_channel(
        &self,
        server: &str,
        name: &str,
        kind: ChannelKind,
        category: Option<&str>,
    ) -> Result<Topic> {
        let made = self.make(server, name, kind, category).await?;
        let state = self.state().read().await;
        let topic = state.topic(server, &made.id).cloned();
        topic.ok_or_else(|| Error::Protocol("Discord did not say what it made".to_owned()))
    }

    pub async fn make_category(&self, server: &str, name: &str) -> Result<Category> {
        let kind = ChannelKind::Category;
        let made = self.make(server, name, kind, None).await?;
        Ok(Category {
            name: made.name.unwrap_or_default(),
            id: made.id,
        })
    }

    /// What this account must be allowed to change a channel or thread.
    async fn changes(&self, server: &str, channel: &str) -> Result<Option<TopicKind>> {
        let kind = {
            let state = self.state().read().await;
            state.topic(server, channel).map(|topic| topic.kind)
        };
        // Who started a thread may change it: Discord knows.
        if kind != Some(TopicKind::Thread) {
            self.moderates(server, channel, right::MANAGE_CHANNELS)
                .await?;
        }
        Ok(kind)
    }

    pub async fn rename_channel(&self, server: &str, channel: &str, name: &str) -> Result<()> {
        let kind = self.changes(server, channel).await?;
        let plain = matches!(kind, Some(TopicKind::Thread | TopicKind::VoiceText));
        self.rename(server, channel, channel_name(name, plain)?)
            .await
    }

    pub async fn rename_category(&self, server: &str, category: &str, name: &str) -> Result<()> {
        self.moderates(server, category, right::MANAGE_CHANNELS)
            .await?;
        self.rename(server, category, channel_name(name, true)?)
            .await
    }

    async fn rename(&self, server: &str, channel: &str, name: String) -> Result<()> {
        let id = parse_id(channel)?;
        let renamed: WireGuildChannel = self
            .rest()
            .request_json(
                Method::PATCH,
                &format!("PATCH /channels/{id}"),
                &format!("/channels/{id}"),
                Some(&json!({ "name": name })),
                true,
            )
            .await?;
        let renamed = WireGuildChannel {
            guild_id: Some(server.to_owned()),
            ..renamed
        };
        self.state().write().await.upsert_guild_topic(&renamed);
        Ok(())
    }

    /// Deletes a channel, a thread or a category; a category's channels
    /// stay. Answers once the Gateway told the app of it too.
    pub async fn delete_channel(&self, server: &str, channel: &str) -> Result<()> {
        self.changes(server, channel).await?;
        let id = parse_id(channel)?;
        self.rest()
            .request_empty(
                Method::DELETE,
                &format!("DELETE /channels/{id}"),
                &format!("/channels/{id}"),
                Option::<&()>::None,
                true,
            )
            .await?;
        let here = |state: &ClientStateCache| {
            let known = state.servers.get(server);
            known.is_some_and(|known| known.has_channel(channel))
        };
        if !self.becomes(|state| !here(state)).await {
            self.state().write().await.forget_channel(server, channel);
        }
        Ok(())
    }

    /// The invites into a server, those that do not end first, then the
    /// newest.
    pub async fn invites(&self, server: &str) -> Result<Vec<ServerInvite>> {
        self.moderates(server, "", right::MANAGE_SERVER).await?;
        let id = parse_id(server)?;
        let answer: Vec<Value> = self
            .rest()
            .request_json(
                Method::GET,
                &format!("GET /guilds/{id}/invites"),
                &format!("/guilds/{id}/invites"),
                Option::<&()>::None,
                true,
            )
            .await?;
        let mut invites: Vec<_> = answer.iter().filter_map(ServerInvite::read).collect();
        invites.sort_by_key(|invite| (invite.expires != 0, -invite.made));
        Ok(invites)
    }

    /// Makes an invite that ends in about `seconds` (0: never) and lets in
    /// `limit` people (0: any number).
    pub async fn new_invite(
        &self,
        server: &str,
        channel: Option<&str>,
        seconds: i64,
        limit: i32,
    ) -> Result<ServerInvite> {
        if !USES.contains(&limit) {
            return Err(Error::Told(
                "Discord's invites let in 1, 5, 10, 25, 50 or 100 people, or any number".to_owned(),
            ));
        }
        let ends = if seconds > 0 { age(seconds) } else { 0 };
        let channel = self.invited_to(server, channel).await?;
        let made = self
            .rest()
            .post_invite(
                &channel,
                &json!({ "max_age": ends, "max_uses": limit, "temporary": false, "flags": 0 }),
            )
            .await?;
        ServerInvite::read(&made)
            .ok_or_else(|| Error::Protocol("an invite without its code".to_owned()))
    }

    pub async fn end_invite(&self, code: &str) -> Result<()> {
        self.rest()
            .request_empty(
                Method::DELETE,
                "DELETE /invites/:code",
                &format!("/invites/{code}"),
                Option::<&()>::None,
                true,
            )
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channels_are_named_as_the_site_names_them() {
        assert_eq!(channel_name(" Big  Plans ", false).unwrap(), "big-plans");
        assert_eq!(channel_name(" Big Plans ", true).unwrap(), "Big Plans");
        assert!(channel_name("  ", false).is_err());
        assert!(channel_name(&"x".repeat(101), true).is_err());
    }

    #[test]
    fn an_invite_ends_at_a_time_the_site_offers() {
        assert_eq!(age(60), 1800);
        assert_eq!(age(86_399), 86_400);
        assert_eq!(age(40 * 86_400), 604_800);
    }

    #[test]
    fn an_invites_end_is_read() {
        let mut answer = json!({ "code": "abc", "uses": 2, "max_uses": 5, "max_age": 3600,
            "created_at": "2026-12-23T10:00:00.000000+00:00" });
        let made = ServerInvite::read(&answer).expect("an invite");
        assert_eq!((made.used, made.limit), (2, 5));
        assert_eq!(made.expires - made.made, 3600);
        assert_eq!(made.link(), "https://discord.gg/abc");
        answer["expires_at"] = json!("2026-12-23T10:30:00+00:00");
        let made = ServerInvite::read(&answer).expect("an invite");
        assert_eq!(made.expires - made.made, 1800);
        answer["max_age"] = json!(0);
        answer["expires_at"] = Value::Null;
        assert_eq!(ServerInvite::read(&answer).expect("an invite").expires, 0);
    }
}
