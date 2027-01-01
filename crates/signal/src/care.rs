//! A group as its admins see it: who is in it and as what, its name, its
//! one link, and those who ask to come in by it.
//!
//! Who is banned, who asks and what the link lets do is only with Signal's
//! server; the rest this device keeps.

use crm_chat_account_kit::care::EVERY_RIGHT;
use crm_chat_core::{EditRule, InviteLink, MemberFilter, Role as PageRole};
use crm_chat_network::{Error, Result};
use presage::libsignal_service::groups_v2::{
    AccessRequired, Group, GroupInviteLink, GroupOperations, Role,
};
use presage::libsignal_service::proto::group_change::Actions;
use presage::store::ContentsStore;

use crate::client::Worker;
use crate::rooms::{fitting, open_link, person, wrong, TITLE};

fn role_of(role: Role) -> PageRole {
    match role {
        Role::Administrator => PageRole::Admin {
            rights: EVERY_RIGHT.to_vec(),
        },
        _ => PageRole::Member,
    }
}

/// The group's link as the page has it, where it lets people in now.
fn link_of(key: [u8; 32], group: &Group) -> Option<InviteLink> {
    let access = group.access_control.as_ref()?.add_from_invite_link;
    let waiting = group.members_pending_admin_approval.len();
    Some(InviteLink {
        link: open_link(key, group)?,
        asks: access == AccessRequired::Administrator,
        waiting: i32::try_from(waiting).unwrap_or(i32::MAX),
        main: true,
        ..InviteLink::default()
    })
}

/// The change that has the group's link let people in: at once, or once an
/// admin said yes. `None` when it does so already.
fn let_in(group: &Group, operations: &GroupOperations, asks: bool) -> Option<Actions> {
    let wanted = if asks {
        AccessRequired::Administrator
    } else {
        AccessRequired::Any
    };
    let mut actions = Actions::default();
    let now = group.access_control.as_ref();
    if now.is_none_or(|now| now.add_from_invite_link != wanted) {
        let action = operations.build_modify_invite_link_access_action(wanted);
        actions.modify_add_from_invite_link_access = Some(action);
    }
    if group.invite_link_password.is_empty() {
        let password = GroupInviteLink::new_password(&mut rand::rng());
        let action = operations.build_modify_invite_link_password_action(password);
        actions.modify_invite_link_password = Some(action);
    }
    (actions != Actions::default()).then_some(actions)
}

impl Worker {
    pub(crate) async fn roster(
        &self,
        chat: &str,
        filter: MemberFilter,
    ) -> Result<Vec<(String, PageRole)>> {
        let key = self.group_key(chat)?;
        if filter == MemberFilter::Banned {
            let group = self.read_group(key).await?;
            let banned = group.members_banned.iter().map(|one| {
                let who = one.user_id.raw_uuid().to_string();
                (who, PageRole::Banned { until: 0 })
            });
            return Ok(banned.collect());
        }
        let group = self.store.group(key).await;
        let group = group.map_err(|error| Error::new(error.to_string()))?;
        let group = group.ok_or_else(|| Error::new("This device does not have the group yet"))?;
        let members = group.members.iter();
        Ok(members
            .map(|member| (member.aci.service_id_string(), role_of(member.role)))
            .collect())
    }

    pub(crate) async fn own_role(&self, chat: &str) -> Result<PageRole> {
        let own = self.me.to_string();
        let mut all = self.roster(chat, MemberFilter::All).await?.into_iter();
        let mine = all.find(|(who, _)| *who == own);
        Ok(mine.map_or(PageRole::Left, |(_, role)| role))
    }

    pub(crate) async fn edit_rule(&self, chat: &str) -> Result<EditRule> {
        let rights = self.rights(&self.thread(chat)?).await?;
        let may = rights.is_some_and(|rights| rights.admin || !rights.admins_change);
        Ok(EditRule {
            title: may,
            description: may,
            public_name: false,
            photo: may,
        })
    }

    pub(crate) async fn set_title(&self, chat: &str, title: &str) -> Result<()> {
        let key = self.group_key(chat)?;
        let title = fitting(title, TITLE, "A group's name")?;
        self.change_group(key, |_, operations| {
            let action = operations.build_modify_title_action(&title, &mut rand::rng());
            Ok(Actions {
                modify_title: Some(action),
                ..Default::default()
            })
        })
        .await
        .map(drop)
    }

    pub(crate) async fn group_link(&self, chat: &str) -> Result<Option<InviteLink>> {
        let key = self.group_key(chat)?;
        Ok(link_of(key, &self.read_group(key).await?))
    }

    pub(crate) async fn rule_link(&self, chat: &str, asks: bool) -> Result<InviteLink> {
        let key = self.group_key(chat)?;
        let operations = crate::groups::operations(&key);
        // Nothing to change is no change to the others.
        if let_in(&self.read_group(key).await?, &operations, asks).is_some() {
            self.change_group(key, |group, operations| {
                Ok(let_in(group, operations, asks).unwrap_or_default())
            })
            .await?;
        }
        let link = self.group_link(chat).await?;
        link.ok_or_else(|| Error::new("The group has no link now"))
    }

    /// Another password: the link given out so far lets nobody in.
    pub(crate) async fn renew_link(&self, chat: &str) -> Result<()> {
        let key = self.group_key(chat)?;
        self.change_group(key, |_, operations| {
            let password = GroupInviteLink::new_password(&mut rand::rng());
            let action = operations.build_modify_invite_link_password_action(password);
            Ok(Actions {
                modify_invite_link_password: Some(action),
                ..Default::default()
            })
        })
        .await
        .map(drop)
    }

    pub(crate) async fn join_asks(&self, chat: &str) -> Result<Vec<(String, i64)>> {
        let group = self.read_group(self.group_key(chat)?).await?;
        let asks = group.members_pending_admin_approval.iter().map(|one| {
            let date = i64::try_from(one.timestamp / 1000).unwrap_or(0);
            (one.aci.service_id_string(), date)
        });
        Ok(asks.collect())
    }

    pub(crate) async fn answer_ask(&self, chat: &str, user: &str, accept: bool) -> Result<()> {
        let (key, who) = (self.group_key(chat)?, person(user)?);
        let change = self
            .change_group(key, |group, operations| {
                let mut asks = group.members_pending_admin_approval.iter();
                if !asks.any(|one| one.aci == who) {
                    return Err(Error::new("They do not ask to come in any more"));
                }
                let mut actions = Actions::default();
                if accept {
                    let action = operations
                        .build_promote_requesting_member_action(who, Role::Default)
                        .map_err(wrong)?;
                    actions.promote_members_pending_admin_approval = vec![action];
                } else {
                    let action = operations
                        .build_remove_requesting_member_action(who)
                        .map_err(wrong)?;
                    actions.delete_members_pending_admin_approval = vec![action];
                }
                Ok(actions)
            })
            .await?;
        // Who is let in hears it as a member; who is not, only from here.
        if !accept {
            self.tell_outside(key, who, Some(&change)).await;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rooms::tests::{group, KEY};

    #[test]
    fn a_link_is_opened_as_wanted_and_only_when_it_is_not_so() {
        let operations = crate::groups::operations(&KEY);
        let mut group = group();
        assert_eq!(link_of(KEY, &group), None);
        let actions = let_in(&group, &operations, true).expect("a change");
        assert!(actions.modify_invite_link_password.is_some());
        assert!(actions.modify_add_from_invite_link_access.is_some());
        group.invite_link_password = vec![5; 16];
        let mut access = group.access_control.take().expect("access");
        access.add_from_invite_link = AccessRequired::Administrator;
        group.access_control = Some(access);
        assert!(let_in(&group, &operations, true).is_none());
        let link = link_of(KEY, &group).expect("a link");
        assert!(link.asks && link.main && link.waiting == 0);
        let actions = let_in(&group, &operations, false).expect("a change");
        assert!(actions.modify_invite_link_password.is_none());
    }
}
