//! Instagram's groups behind the network contract: names, people, admins.

use crm_chat_core::{EditRule, GroupRules, MemberFilter, MemberRight, Role, Roster};
use crm_chat_network::{EditChat, Error, Members, Moderation, Result};

use crate::page::Accounts;

/// Instagram names all of a group's people at once.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Members for Accounts {
    async fn members(
        &self,
        id: &str,
        chat_id: &str,
        filter: MemberFilter,
        query: &str,
        _next: Option<&str>,
    ) -> Result<Roster> {
        Ok(Accounts::roster(self, id, chat_id, filter, query).await?)
    }

    async fn own_role(&self, id: &str, chat_id: &str) -> Result<Role> {
        Ok(Accounts::own_role(self, id, chat_id).await?)
    }
}

/// Only its name.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl EditChat for Accounts {
    async fn edit_rule(&self, id: &str, chat_id: &str) -> Result<EditRule> {
        Ok(Accounts::edit_rule(self, id, chat_id).await?)
    }

    async fn set_title(&self, id: &str, chat_id: &str, title: &str) -> Result<()> {
        Ok(Accounts::set_title(self, id, chat_id, title).await?)
    }
}

/// Admins, and who is put out. Nobody is limited, and there are no rules.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Moderation for Accounts {
    fn rules(&self) -> bool {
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

    async fn set_role(&self, id: &str, chat_id: &str, user: &str, role: Role) -> Result<()> {
        Ok(Accounts::set_role(self, id, chat_id, user, role).await?)
    }

    async fn group_rules(&self, _: &str, _: &str) -> Result<GroupRules> {
        Err(Error::unsupported("groupRules"))
    }

    async fn set_refused(&self, _: &str, _: &str, _: &[MemberRight]) -> Result<()> {
        Err(Error::unsupported("groupRules"))
    }

    async fn set_slow_mode(&self, _: &str, _: &str, _: i32) -> Result<()> {
        Err(Error::unsupported("groupRules"))
    }
}
