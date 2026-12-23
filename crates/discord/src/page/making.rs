//! Servers made and run from the app, and the invites into them.

use crm_chat_core::TopicKind;
use crm_chat_core::{
    ForumRule, InviteLink, JoinAsk, LinkRules, NewTopic, TopicGroup, TopicInfo, TopicKind, Upload,
};
use crm_chat_network::{Error, InviteLinks, Result, RunForums};

use super::{convert_topic, read_upload_bytes, AccountRuntime, Accounts, Arc};
use crate::joining::Link;
use crate::making::{ChannelKind, ServerInvite};

fn said(error: crate::Error) -> Error {
    Error::new(error.to_string())
}

fn link_of(invite: &ServerInvite, now: i64) -> InviteLink {
    InviteLink {
        link: invite.link(),
        expires: invite.expires,
        limit: invite.limit,
        used: invite.used,
        ended: (invite.expires != 0 && invite.expires <= now)
            || (invite.limit != 0 && invite.used >= invite.limit),
        ..InviteLink::default()
    }
}

impl AccountRuntime {
    /// The server a chat id names, and the channel of it, if one.
    pub(super) async fn server_of(&self, chat_id: &str) -> Result<(String, Option<String>)> {
        let target = self.resolve_target(chat_id)?;
        let (server, channel) = match target.forum_topic {
            Some((server, channel)) => (server, Some(channel)),
            None => (target.raw_chat_id, None),
        };
        let known = self
            .client()?
            .state()
            .read()
            .await
            .forums
            .contains_key(&server);
        if known {
            Ok((server, channel))
        } else {
            Err(Error::new("This is no server of the account's"))
        }
    }

    fn channel_numbered(&self, topic_id: i32) -> Result<String> {
        let inner = self.inner.lock().expect("discord account lock");
        let known = inner.topic_snowflake(topic_id);
        known.ok_or_else(|| Error::new("unknown Discord topic"))
    }
}

impl Accounts {
    async fn server_at(&self, id: &str, chat_id: &str) -> Result<(Arc<AccountRuntime>, String)> {
        let rt = self.active(id).await?;
        let (server, _) = rt.server_of(chat_id).await?;
        Ok((rt, server))
    }

    pub(crate) async fn rename_topic(
        &self,
        id: &str,
        chat_id: &str,
        topic_id: i32,
        name: &str,
    ) -> Result<()> {
        let (rt, server) = self.server_at(id, chat_id).await?;
        let channel = rt.channel_numbered(topic_id)?;
        let client = rt.client()?;
        client
            .rename_channel(&server, &channel, name)
            .await
            .map_err(said)
    }
}

#[crm_chat_network::async_trait]
impl RunForums for Accounts {
    async fn new_forum(&self, id: &str, title: &str, photo: Option<Upload>) -> Result<String> {
        let rt = self.active(id).await?;
        let picture = match &photo {
            Some(photo) => Some(read_upload_bytes(&rt.dir, photo).await?),
            None => None,
        };
        let made = rt.client()?.make_server(title, picture.as_deref()).await;
        Ok(format!("{id}:{}", made.map_err(said)?))
    }

    async fn forum_rule(&self, id: &str, chat_id: &str) -> Result<ForumRule> {
        let (rt, server) = self.server_at(id, chat_id).await?;
        let (topics, links, delete) = rt.client()?.runs_server(&server).await;
        Ok(ForumRule {
            topics,
            links,
            delete,
        })
    }

    async fn new_topic(&self, id: &str, chat_id: &str, topic: &NewTopic) -> Result<TopicInfo> {
        let (rt, server) = self.server_at(id, chat_id).await?;
        let kind = match topic.kind {
            TopicKind::Text => ChannelKind::Text,
            TopicKind::Posts => ChannelKind::Forum,
            TopicKind::Voice => ChannelKind::Voice,
        };
        let category = Some(topic.group.as_str()).filter(|group| !group.is_empty());
        let made = rt
            .client()?
            .make_channel(&server, &topic.name, kind, category)
            .await
            .map_err(said)?;
        let mut inner = rt.inner.lock().expect("discord account lock");
        Ok(convert_topic(&made, &mut inner).info)
    }

    async fn delete_topic(&self, id: &str, chat_id: &str, topic_id: i32) -> Result<()> {
        let (rt, server) = self.server_at(id, chat_id).await?;
        let channel = rt.channel_numbered(topic_id)?;
        let gone = rt.client()?.delete_channel(&server, &channel).await;
        gone.map_err(said)
    }

    async fn topic_groups(&self, id: &str, chat_id: &str) -> Result<Vec<TopicGroup>> {
        let (rt, server) = self.server_at(id, chat_id).await?;
        let groups = rt.client()?.categories(&server).await.into_iter();
        Ok(groups
            .map(|group| TopicGroup {
                id: group.id,
                name: group.name,
            })
            .collect())
    }

    async fn new_topic_group(&self, id: &str, chat_id: &str, name: &str) -> Result<TopicGroup> {
        let (rt, server) = self.server_at(id, chat_id).await?;
        let made = rt.client()?.make_category(&server, name).await;
        let made = made.map_err(said)?;
        Ok(TopicGroup {
            id: made.id,
            name: made.name,
        })
    }

    async fn delete_topic_group(&self, id: &str, chat_id: &str, group: &str) -> Result<()> {
        let (rt, server) = self.server_at(id, chat_id).await?;
        let client = rt.client()?;
        // Never a channel by mistake: it would go with all that is in it.
        let known = client.categories(&server).await;
        if !known.iter().any(|known| known.id == group) {
            return Err(Error::new("There is no such category"));
        }
        client.delete_channel(&server, group).await.map_err(said)
    }
}

#[crm_chat_network::async_trait]
impl InviteLinks for Accounts {
    async fn invite_links(&self, id: &str, chat_id: &str) -> Result<Vec<InviteLink>> {
        let (rt, server) = self.server_at(id, chat_id).await?;
        let invites = rt.client()?.invites(&server).await.map_err(said)?;
        let now = (self.clock)();
        let mut links: Vec<_> = invites.iter().map(|one| link_of(one, now)).collect();
        links.sort_by_key(|link| link.ended);
        Ok(links)
    }

    fn changes_links(&self) -> bool {
        false
    }

    async fn make_link(&self, id: &str, chat_id: &str, rules: &LinkRules) -> Result<InviteLink> {
        if rules.asks || !rules.name.is_empty() {
            return Err(Error::unsupported("changeLinks"));
        }
        let rt = self.active(id).await?;
        let (server, channel) = rt.server_of(chat_id).await?;
        let now = (self.clock)();
        let seconds = match rules.expires {
            0 => 0,
            ends if ends > now => ends - now,
            _ => return Err(Error::new("The link would have ended already")),
        };
        let made = rt
            .client()?
            .new_invite(&server, channel.as_deref(), seconds, rules.limit)
            .await
            .map_err(said)?;
        Ok(link_of(&made, now))
    }

    async fn change_link(&self, _: &str, _: &str, _: &str, _: &LinkRules) -> Result<InviteLink> {
        Err(Error::unsupported("changeLinks"))
    }

    async fn end_link(&self, id: &str, chat_id: &str, link: &str) -> Result<()> {
        let (rt, _) = self.server_at(id, chat_id).await?;
        let Some(Link::Invite(code)) = Link::read(link) else {
            return Err(Error::new("This is no invite link of Discord"));
        };
        rt.client()?.end_invite(&code).await.map_err(said)
    }

    async fn join_asks(&self, _: &str, _: &str) -> Result<Vec<JoinAsk>> {
        Err(Error::unsupported("changeLinks"))
    }

    async fn answer_ask(&self, _: &str, _: &str, _: &str, _: bool) -> Result<()> {
        Err(Error::unsupported("changeLinks"))
    }
}
