//! Groups as their admins see them: what each of their people is, what they
//! are called, their link, and those who ask to come in.

use crm_chat_core::{
    AdminRight, EditRule, InviteLink, JoinAsk, LinkRules, Member, MemberFilter, Role, Roster,
    Sender,
};
use crm_chat_network::{async_trait, user_id, EditChat, Error, InviteLinks, Members, Result};

use crate::accounts::{local, Accounts};
use crate::protocol::Protocol;

/// What an admin may do where all of them may do everything.
pub const EVERY_RIGHT: [AdminRight; 6] = [
    AdminRight::ChangeInfo,
    AdminRight::DeleteMessages,
    AdminRight::Invite,
    AdminRight::Ban,
    AdminRight::Pin,
    AdminRight::AddAdmins,
];

/// A network here has one link to a group, and it does not end by itself.
fn plain(rules: &LinkRules) -> Result<bool> {
    if rules.expires != 0 || rules.limit != 0 {
        return Err(Error::new(
            "This network's links have no end and no limit of their own",
        ));
    }
    Ok(rules.asks)
}

#[async_trait]
impl<P: Protocol> Members for Accounts<P> {
    /// All of them at once, admins first.
    async fn members(
        &self,
        id: &str,
        chat_id: &str,
        filter: MemberFilter,
        query: &str,
        _next: Option<&str>,
    ) -> Result<Roster> {
        let live = self.live(id)?;
        let chat = local(id, chat_id)?;
        let mut people = live.client.roster(chat, filter).await?;
        people.retain(|(_, role)| match filter {
            MemberFilter::All => !matches!(role, Role::Banned { .. } | Role::Left),
            MemberFilter::Admins => matches!(role, Role::Owner | Role::Admin { .. }),
            MemberFilter::Restricted => matches!(role, Role::Restricted { .. }),
            MemberFilter::Banned => matches!(role, Role::Banned { .. }),
        });
        people.sort_by_key(|(_, role)| match role {
            Role::Owner => 0,
            Role::Admin { .. } => 1,
            _ => 2,
        });
        let ids: Vec<String> = people.iter().map(|(who, _)| who.clone()).collect();
        let query = query.trim().to_lowercase();
        let known = live.hub.members(&ids)?.into_iter().zip(people);
        let members: Vec<Member> = known
            .filter(|(known, _)| known.person.name.to_lowercase().contains(&query))
            .map(|(known, (who, role))| Member {
                own: who == live.hub.me(),
                user: Sender {
                    id: format!("user:{who}"),
                    name: known.person.name,
                },
                role,
                tag: String::new(),
                online: false,
                photo: known.person.photo,
                mini: None,
            })
            .collect();
        Ok(Roster {
            total: i32::try_from(members.len()).unwrap_or(i32::MAX),
            members,
            next: None,
        })
    }

    async fn own_role(&self, id: &str, chat_id: &str) -> Result<Role> {
        let live = self.live(id)?;
        let chat = local(id, chat_id)?;
        if live.hub.find_chat(chat)?.is_some_and(|row| row.left) {
            return Ok(Role::Left);
        }
        live.client.own_role(chat).await
    }
}

#[async_trait]
impl<P: Protocol> EditChat for Accounts<P> {
    async fn edit_rule(&self, id: &str, chat_id: &str) -> Result<EditRule> {
        let live = self.live(id)?;
        let chat = local(id, chat_id)?;
        let row = live.hub.find_chat(chat)?;
        if row.is_none_or(|row| row.left || !row.group) {
            return Ok(EditRule::default());
        }
        live.client.edit_rule(chat).await
    }

    async fn set_title(&self, id: &str, chat_id: &str, title: &str) -> Result<()> {
        let title = title.trim();
        if title.is_empty() {
            return Err(Error::new("A group needs a name"));
        }
        let live = self.live(id)?;
        let chat = local(id, chat_id)?;
        live.client.set_title(chat, title).await?;
        live.hub.chat(chat, |row| title.clone_into(&mut row.title))
    }
}

#[async_trait]
impl<P: Protocol> InviteLinks for Accounts<P> {
    async fn invite_links(&self, id: &str, chat_id: &str) -> Result<Vec<InviteLink>> {
        let live = self.live(id)?;
        let link = live.client.group_link(local(id, chat_id)?).await?;
        Ok(link.into_iter().collect())
    }

    fn many_links(&self) -> bool {
        false
    }

    async fn make_link(&self, id: &str, chat_id: &str, rules: &LinkRules) -> Result<InviteLink> {
        let live = self.live(id)?;
        let chat = local(id, chat_id)?;
        live.client.rule_link(chat, plain(rules)?).await
    }

    async fn change_link(
        &self,
        id: &str,
        chat_id: &str,
        _link: &str,
        rules: &LinkRules,
    ) -> Result<InviteLink> {
        self.make_link(id, chat_id, rules).await
    }

    async fn end_link(&self, id: &str, chat_id: &str, _link: &str) -> Result<()> {
        let live = self.live(id)?;
        live.client.renew_link(local(id, chat_id)?).await
    }

    async fn join_asks(&self, id: &str, chat_id: &str) -> Result<Vec<JoinAsk>> {
        let live = self.live(id)?;
        let asks = live.client.join_asks(local(id, chat_id)?).await?;
        let named = asks.into_iter().map(|(who, date)| JoinAsk {
            user: Sender {
                name: live
                    .hub
                    .known_as(&who)
                    .unwrap_or_else(|| "Someone".to_owned()),
                id: format!("user:{who}"),
            },
            about: String::new(),
            date,
        });
        Ok(named.collect())
    }

    async fn answer_ask(&self, id: &str, chat_id: &str, user: &str, accept: bool) -> Result<()> {
        let live = self.live(id)?;
        let chat = local(id, chat_id)?;
        live.client.answer_ask(chat, user_id(user), accept).await
    }
}
