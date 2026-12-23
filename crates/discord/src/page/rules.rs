//! Who may do what in a server, and this account's own name in it.

use crm_chat_core::{AdminAction, AdminLog, GroupRules, MemberRight, Role, Sender, WriteRule};
use crm_chat_network::{Error, Moderation, OwnNames, Result, WriteRules};

use super::{AccountRuntime, Accounts, Arc};
use crate::rules::Verdict;

fn said(error: crate::Error) -> Error {
    Error::new(error.to_string())
}

fn now() -> i64 {
    time::OffsetDateTime::now_utc().unix_timestamp()
}

impl AccountRuntime {
    /// The server of a chat, and its channel where the chat is one.
    fn server_of(&self, chat_id: &str) -> Result<(String, Option<String>)> {
        let target = self.resolve_target(chat_id)?;
        Ok(match target.forum_topic {
            Some((server, channel)) => (server, Some(channel)),
            None => (target.raw_chat_id, None),
        })
    }
}

impl Accounts {
    async fn in_channel(
        &self,
        id: &str,
        chat_id: &str,
    ) -> Result<(Arc<AccountRuntime>, String, String)> {
        let rt = self.active(id).await?;
        let (server, channel) = rt.server_of(chat_id)?;
        let channel = channel
            .ok_or_else(|| Error::new("Discord sets this for a channel, not for a server"))?;
        Ok((rt, server, channel))
    }
}

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl WriteRules for Accounts {
    /// A server's channels have rules; a DM, a group DM and a server as a
    /// whole do not.
    async fn write_rule(&self, id: &str, chat_id: &str) -> Result<WriteRule> {
        let rt = self.active(id).await?;
        let (server, Some(channel)) = rt.server_of(chat_id)? else {
            return Ok(WriteRule::default());
        };
        let wrote = {
            let inner = rt.inner.lock().expect("discord account lock");
            inner.wrote.get(&channel).copied()
        };
        let state = rt.client()?.state().read().await;
        let me = state.account.as_ref().map_or("", |own| own.id.as_str());
        let known = state.servers.get(&server);
        Ok(known.map_or_else(WriteRule::default, |known| {
            known.write_rule(me, &channel, wrote, now())
        }))
    }
}

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Moderation for Accounts {
    /// For the whole server, whichever of its channels is named. Discord
    /// has roles of each server's own in place of admins.
    async fn set_role(&self, id: &str, chat_id: &str, user: &str, role: Role) -> Result<()> {
        let verdict = match role {
            Role::Owner | Role::Admin { .. } => {
                return Err(Error::new(
                    "Discord's servers have roles of their own: give one in Discord itself",
                ));
            }
            Role::Member => Verdict::Free,
            Role::Restricted { refused, until } => {
                if !MemberRight::SENDING
                    .iter()
                    .all(|kind| refused.contains(kind))
                {
                    return Err(Error::new(
                        "Discord silences someone whole: leave no kind of message ticked",
                    ));
                }
                Verdict::Silenced { until }
            }
            Role::Banned { until: 0 } => Verdict::Banned,
            Role::Banned { .. } => {
                return Err(Error::new("A ban does not end by itself on Discord"));
            }
            Role::Left => Verdict::Out,
        };
        let rt = self.active(id).await?;
        let (server, _) = rt.server_of(chat_id)?;
        let user = user.strip_prefix("user:").unwrap_or(user);
        rt.client()?
            .judge(&server, user, verdict, now())
            .await
            .map_err(said)
    }

    async fn group_rules(&self, id: &str, chat_id: &str) -> Result<GroupRules> {
        let (rt, server, channel) = self.in_channel(id, chat_id).await?;
        Ok(rt.client()?.group_rules(&server, &channel).await)
    }

    async fn set_refused(&self, id: &str, chat_id: &str, refused: &[MemberRight]) -> Result<()> {
        let (rt, server, channel) = self.in_channel(id, chat_id).await?;
        rt.client()?
            .set_refused(&server, &channel, refused)
            .await
            .map_err(said)
    }

    async fn set_slow_mode(&self, id: &str, chat_id: &str, seconds: i32) -> Result<()> {
        let (rt, server, channel) = self.in_channel(id, chat_id).await?;
        rt.client()?
            .set_slow_mode(&server, &channel, seconds)
            .await
            .map_err(said)
    }

    /// An admin has the roles its server made.
    fn chooses_rights(&self) -> bool {
        false
    }

    fn tags_members(&self) -> bool {
        false
    }

    async fn admin_log(&self, id: &str, chat_id: &str, next: Option<&str>) -> Result<AdminLog> {
        let rt = self.active(id).await?;
        let (server, _) = rt.server_of(chat_id)?;
        let (deeds, next) = rt.client()?.deeds(&server, next).await.map_err(said)?;
        let actions = deeds.into_iter().map(|deed| AdminAction {
            id: deed.id,
            date: deed.date,
            who: Sender {
                id: deed.who,
                name: deed.name,
            },
            text: deed.text,
        });
        Ok(AdminLog {
            actions: actions.collect(),
            next,
        })
    }

    /// A group DM has an owner and nothing to moderate; servers have.
    fn moderates_groups(&self) -> bool {
        false
    }

    /// They are a channel's: the server's own are its roles'.
    fn rules_of_topics(&self) -> bool {
        true
    }
}

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl OwnNames for Accounts {
    async fn own_name_in(&self, id: &str, chat_id: &str) -> Result<String> {
        let rt = self.active(id).await?;
        let (server, _) = rt.server_of(chat_id)?;
        let name = rt.client()?.server_name(&server).await;
        name.ok_or_else(|| Error::new("Only a server has names of its own"))
    }

    async fn set_own_name_in(&self, id: &str, chat_id: &str, name: &str) -> Result<()> {
        let rt = self.active(id).await?;
        let (server, _) = rt.server_of(chat_id)?;
        rt.client()?
            .set_server_name(&server, name.trim())
            .await
            .map_err(said)
    }
}
