//! Groups looked after: people brought in and put out, admins, what plain
//! members may do, and the links that let people in.

use crm_chat_core::{
    ChatPreview, GroupRules, InviteInfo, Joined, LinkTarget, MemberRight, Membership, Role,
    WriteRule,
};
use crm_chat_network::{async_trait, Error, Joining, Moderation, Result, WriteRules};

use crate::accounts::{local, Accounts};
use crate::people::row;
use crate::protocol::Protocol;

/// What an invite leads to, for [`Client::open_invite`](crate::Client).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invite {
    pub info: InviteInfo,
    /// The client's chat, where this account is in it already.
    pub chat: Option<String>,
}

/// The network's id of a person the page names `user:7` or `7`.
fn user_id(user: &str) -> &str {
    user.strip_prefix("user:").unwrap_or(user)
}

#[async_trait]
impl<P: Protocol> Joining for Accounts<P> {
    /// One comes into a group by its link alone.
    fn public_channels(&self) -> bool {
        false
    }

    fn link_hosts(&self) -> &'static [&'static str] {
        self.protocol.features().link_hosts
    }

    async fn membership(&self, id: &str, chat_id: &str) -> Result<Membership> {
        let live = self.live(id)?;
        let row = live.hub.find_chat(local(id, chat_id)?)?;
        let member = !row.is_some_and(|row| row.left);
        Ok(Membership {
            member,
            ..Membership::default()
        })
    }

    async fn open_link(&self, id: &str, url: &str) -> Result<LinkTarget> {
        let live = self.live(id)?;
        let Some(invite) = live.client.open_invite(url).await? else {
            return Ok(LinkTarget::External);
        };
        let chat = invite.chat.map(|chat| row(&live, &chat)).transpose()?;
        Ok(LinkTarget::Invite {
            invite: invite.info,
            chat,
        })
    }

    /// Nothing is open to all here: one comes in by a link.
    async fn join_chat(&self, _id: &str, _chat_id: &str) -> Result<Joined> {
        Err(Error::new("This group needs an invite link"))
    }

    async fn join_by_invite(&self, id: &str, link: &str) -> Result<Joined> {
        let live = self.live(id)?;
        let Some(chat) = live.client.join_by_invite(link).await? else {
            return Ok(Joined::Requested);
        };
        live.hub.chat(&chat, |row| {
            row.group = true;
            row.left = false;
        })?;
        Ok(Joined::Joined {
            chat: Box::new(row(&live, &chat)?),
        })
    }

    async fn invite_link(&self, id: &str, chat_id: &str) -> Result<String> {
        let live = self.live(id)?;
        live.client.invite_link(local(id, chat_id)?).await
    }

    async fn create_chat(
        &self,
        id: &str,
        title: &str,
        description: &str,
        channel: bool,
    ) -> Result<ChatPreview> {
        if channel {
            return Err(Error::new("This network has no channels"));
        }
        let live = self.live(id)?;
        let chat = live.client.create_group(title, &[]).await?;
        live.hub.chat(&chat, |row| {
            row.group = true;
            row.left = false;
            if row.title.is_empty() {
                title.clone_into(&mut row.title);
            }
        })?;
        if !description.trim().is_empty() {
            live.client
                .describe_group(&chat, description.trim())
                .await?;
        }
        row(&live, &chat)
    }

    async fn add_member(&self, id: &str, chat_id: &str, user: &str) -> Result<()> {
        let live = self.live(id)?;
        let chat = local(id, chat_id)?;
        live.client.add_member(chat, user_id(user)).await
    }
}

#[async_trait]
impl<P: Protocol> Moderation for Accounts<P> {
    async fn set_role(&self, id: &str, chat_id: &str, user: &str, role: Role) -> Result<()> {
        let live = self.live(id)?;
        let user = user_id(user);
        if user == live.hub.me() {
            return Err(Error::new(
                "Your own part in the group is for others to change",
            ));
        }
        live.client.set_role(local(id, chat_id)?, user, role).await
    }

    async fn group_rules(&self, id: &str, chat_id: &str) -> Result<GroupRules> {
        let live = self.live(id)?;
        live.client.group_rules(local(id, chat_id)?).await
    }

    fn rules(&self) -> bool {
        self.protocol.features().moderation
    }

    fn slows(&self) -> bool {
        false
    }

    fn refuses_kinds(&self) -> bool {
        false
    }

    fn limits_members(&self) -> bool {
        false
    }

    fn chooses_rights(&self) -> bool {
        false
    }

    fn tags_members(&self) -> bool {
        false
    }

    fn logs_admins(&self) -> bool {
        false
    }

    async fn set_refused(&self, id: &str, chat_id: &str, refused: &[MemberRight]) -> Result<()> {
        let live = self.live(id)?;
        live.client.set_refused(local(id, chat_id)?, refused).await
    }

    async fn set_slow_mode(&self, _id: &str, _chat_id: &str, seconds: i32) -> Result<()> {
        if seconds == 0 {
            return Ok(());
        }
        Err(Error::new("This network has no slow mode"))
    }
}

#[async_trait]
impl<P: Protocol> WriteRules for Accounts<P> {
    async fn write_rule(&self, id: &str, chat_id: &str) -> Result<WriteRule> {
        let live = self.live(id)?;
        live.client.write_rule(local(id, chat_id)?).await
    }
}
