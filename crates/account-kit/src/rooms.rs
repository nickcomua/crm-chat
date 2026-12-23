//! Groups looked after from here: their name and who is in them
//! ([`crm_chat_network::Members`] and its kin). The client says what this
//! account may do ([`Client::group_role`](crate::Client::group_role)) and
//! does it; limits, links and admins' logs none of the kit's networks has.

use crm_chat_core::{
    AdminRight, ChatPreview, EditRule, GroupRules, Joined, LinkTarget, Member, MemberFilter,
    MemberRight, MemberRole, Membership, Relation, Role, Roster, Sender,
};
use crm_chat_network::{
    async_trait, user_id, vocabulary as v, EditChat, Error, Joining, Members, Moderation, Result,
};

use crate::accounts::{local, Accounts};
use crate::protocol::Protocol;

fn may(role: &Role, right: AdminRight) -> bool {
    match role {
        Role::Owner => true,
        Role::Admin { rights } => rights.contains(&right),
        _ => false,
    }
}

impl<P: Protocol> Accounts<P> {
    async fn allowed(&self, id: &str, chat_id: &str, right: AdminRight) -> Result<()> {
        if may(&Members::own_role(self, id, chat_id).await?, right) {
            Ok(())
        } else {
            Err(Error::new("This group cannot be changed from here"))
        }
    }
}

#[async_trait]
impl<P: Protocol> Members for Accounts<P> {
    async fn members(
        &self,
        id: &str,
        chat_id: &str,
        filter: MemberFilter,
        query: &str,
        next: Option<&str>,
    ) -> Result<Roster> {
        let live = self.live(id)?;
        let page = live.client.group_members(local(id, chat_id)?, next).await?;
        let query = query.trim().to_lowercase();
        let members: Vec<Member> = page
            .members
            .into_iter()
            .filter(|member| match filter {
                MemberFilter::All => true,
                MemberFilter::Admins => member.role != MemberRole::Member,
                MemberFilter::Restricted | MemberFilter::Banned => false,
            })
            .filter(|member| member.person.name.to_lowercase().contains(&query))
            .map(|member| Member {
                own: member.person.relation == Relation::Me,
                user: Sender {
                    id: format!("user:{}", member.person.user),
                    name: member.person.name,
                },
                role: match member.role {
                    MemberRole::Owner => Role::Owner,
                    MemberRole::Admin => Role::Admin { rights: Vec::new() },
                    MemberRole::Member => Role::Member,
                },
                tag: String::new(),
                online: false,
                photo: member.person.photo,
                mini: None,
            })
            .collect();
        Ok(Roster {
            total: i32::try_from(members.len()).unwrap_or(i32::MAX),
            members,
            next: page.next,
        })
    }

    async fn own_role(&self, id: &str, chat_id: &str) -> Result<Role> {
        let live = self.live(id)?;
        live.client.group_role(local(id, chat_id)?).await
    }
}

#[async_trait]
impl<P: Protocol> EditChat for Accounts<P> {
    async fn edit_rule(&self, id: &str, chat_id: &str) -> Result<EditRule> {
        let role = Members::own_role(self, id, chat_id).await?;
        Ok(EditRule {
            title: may(&role, AdminRight::ChangeInfo),
            ..EditRule::default()
        })
    }

    async fn set_title(&self, id: &str, chat_id: &str, title: &str) -> Result<()> {
        let title = title.trim();
        if title.is_empty() {
            return Err(Error::new("A group needs a name"));
        }
        self.allowed(id, chat_id, AdminRight::ChangeInfo).await?;
        let live = self.live(id)?;
        let chat = local(id, chat_id)?;
        live.client.rename_group(chat, title).await?;
        live.hub.chat(chat, |row| title.clone_into(&mut row.title))
    }
}

/// Only taking someone out.
#[async_trait]
impl<P: Protocol> Moderation for Accounts<P> {
    async fn set_role(&self, id: &str, chat_id: &str, user: &str, role: Role) -> Result<()> {
        if role != Role::Left {
            return Err(Error::unsupported(v::MODERATION));
        }
        self.allowed(id, chat_id, AdminRight::Ban).await?;
        let live = self.live(id)?;
        let chat = local(id, chat_id)?;
        live.client.remove_from_group(chat, user_id(user)).await
    }

    async fn group_rules(&self, _: &str, _: &str) -> Result<GroupRules> {
        Err(Error::unsupported(v::GROUP_RULES))
    }

    async fn set_refused(&self, _: &str, _: &str, _: &[MemberRight]) -> Result<()> {
        Err(Error::unsupported(v::GROUP_RULES))
    }

    async fn set_slow_mode(&self, _: &str, _: &str, _: i32) -> Result<()> {
        Err(Error::unsupported(v::SLOW_MODE))
    }

    fn sets_rules(&self) -> bool {
        false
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
}

/// Only adding someone: there are no links into these groups.
#[async_trait]
impl<P: Protocol> Joining for Accounts<P> {
    fn public_channels(&self) -> bool {
        false
    }

    fn by_invites(&self) -> bool {
        false
    }

    async fn membership(&self, id: &str, chat_id: &str) -> Result<Membership> {
        let row = self.live(id)?.hub.find_chat(local(id, chat_id)?)?;
        Ok(Membership {
            member: row.is_some_and(|row| !row.left),
            can_join: false,
            request: false,
            join_to_send: true,
        })
    }

    async fn open_link(&self, _: &str, _: &str) -> Result<LinkTarget> {
        Ok(LinkTarget::External)
    }

    fn link_hosts(&self) -> &'static [&'static str] {
        &[]
    }

    async fn join_chat(&self, _: &str, _: &str) -> Result<Joined> {
        Err(Error::unsupported(v::JOIN))
    }

    async fn join_by_invite(&self, _: &str, _: &str) -> Result<Joined> {
        Err(Error::unsupported(v::INVITES))
    }

    async fn invite_link(&self, _: &str, _: &str) -> Result<String> {
        Err(Error::unsupported(v::INVITES))
    }

    async fn create_chat(&self, _: &str, _: &str, _: &str, _: bool) -> Result<ChatPreview> {
        Err(Error::unsupported(v::NEW_CHANNEL))
    }

    async fn add_member(&self, id: &str, chat_id: &str, user: &str) -> Result<()> {
        self.allowed(id, chat_id, AdminRight::Invite).await?;
        let live = self.live(id)?;
        let chat = local(id, chat_id)?;
        live.client.add_to_group(chat, user_id(user)).await
    }
}
