//! A server's people for those who look after it (`crate::members`).

use std::time::Duration;

use crm_chat_core::{Member, MemberFilter, Role, Roster, Sender};
use crm_chat_network::{Error, Members, Result};

use super::{dmodel, AccountInner, AccountRuntime, Accounts};
use crate::members::ServerMember;

/// A name is looked for once nothing more was typed for this long: Discord
/// is asked for words, not for letters.
const TYPED: Duration = Duration::from_millis(500);

fn now() -> i64 {
    time::OffsetDateTime::now_utc().unix_timestamp()
}

/// What this account looks for among `members` it has seen itself.
fn matches(person: &dmodel::Sender, query: &str) -> bool {
    let query = query.to_lowercase();
    [&person.name, &person.username]
        .into_iter()
        .any(|name| name.to_lowercase().contains(&query))
}

impl AccountInner {
    fn row(&mut self, member: ServerMember, me: &str) -> Member {
        let ServerMember { who, role, title } = member;
        let photo = who
            .avatar_url
            .as_deref()
            .map(|url| self.register_file(url, &format!("avatar_{}.png", who.id)));
        Member {
            own: who.id == me,
            user: Sender {
                id: who.id,
                name: who.name,
            },
            role,
            tag: title,
            online: false,
            photo,
            mini: None,
        }
    }
}

impl AccountRuntime {
    /// Those who wrote in a server while this app looked, last first, and
    /// its owner: what is known without asking.
    async fn seen_in(&self, server: &str, admins: bool) -> Result<Vec<ServerMember>> {
        let mut seen: Vec<String> = {
            let inner = self.inner.lock().expect("discord account lock");
            let spoke = inner.spoke.get(server);
            spoke.into_iter().flatten().cloned().collect()
        };
        let state = self.client()?.state().read().await;
        let owner = state.servers.get(server).map(|known| known.owner.clone());
        let owner = owner.unwrap_or_default();
        if !seen.contains(&owner) {
            seen.insert(0, owner.clone());
        }
        Ok(seen
            .iter()
            .filter(|user| !admins || **user == owner)
            .filter_map(|user| state.users.get(user))
            .map(|who| ServerMember {
                role: if who.id == owner {
                    Role::Owner
                } else {
                    Role::Member
                },
                who: who.clone(),
                title: String::new(),
            })
            .collect())
    }

    /// Whether nothing else was asked for while the person may still type.
    async fn typed_out(&self) -> bool {
        let asked = {
            let mut inner = self.inner.lock().expect("discord account lock");
            inner.asked_members += 1;
            inner.asked_members
        };
        tokio::time::sleep(TYPED).await;
        self.inner
            .lock()
            .expect("discord account lock")
            .asked_members
            == asked
    }
}

#[crm_chat_network::async_trait]
impl Members for Accounts {
    async fn members(
        &self,
        id: &str,
        chat_id: &str,
        filter: MemberFilter,
        query: &str,
        next: Option<&str>,
    ) -> Result<Roster> {
        let rt = self.active(id).await?;
        let server = rt.resolve_target(chat_id)?.raw_chat_id;
        let me = rt.client()?.current_user_id().await;
        let query = query.trim();
        if !rt
            .client()?
            .state()
            .read()
            .await
            .servers
            .contains_key(&server)
        {
            return self.group_roster(id, chat_id, filter, query).await;
        }
        if !query.is_empty() && !rt.typed_out().await {
            // Nobody waits for this answer any more.
            return Ok(Roster::default());
        }
        let told = rt
            .client()?
            .server_members(&server, filter, query, next, now())
            .await
            .map_err(|error| Error::new(error.to_string()))?;
        let (people, total, next) = match told {
            Some(told) => (told.people, told.total, told.next),
            None if filter == MemberFilter::Restricted => {
                return Err(Error::new(
                    "Discord tells who is silenced only to those who manage the server",
                ));
            }
            None => {
                let mut people = rt.seen_in(&server, filter == MemberFilter::Admins).await?;
                people.retain(|one| matches(&one.who, query));
                let total = people.len();
                (people, total, None)
            }
        };
        let mut inner = rt.inner.lock().expect("discord account lock");
        Ok(Roster {
            members: people.into_iter().map(|one| inner.row(one, &me)).collect(),
            total: i32::try_from(total).unwrap_or(i32::MAX),
            next,
        })
    }

    async fn own_role(&self, id: &str, chat_id: &str) -> Result<Role> {
        let rt = self.active(id).await?;
        let target = rt.resolve_target(chat_id)?;
        let (server, channel) = match &target.forum_topic {
            Some((server, channel)) => (server.as_str(), channel.as_str()),
            None => (target.raw_chat_id.as_str(), ""),
        };
        Ok(rt.client()?.role_in(server, channel).await)
    }
}

impl Accounts {
    /// A group DM's people, as its Members tab has them.
    async fn group_roster(
        &self,
        id: &str,
        chat_id: &str,
        filter: MemberFilter,
        query: &str,
    ) -> Result<Roster> {
        let me = self.own_user_id(id).await?;
        let page = self.group_members(id, chat_id).await?;
        let query = query.to_lowercase();
        let members: Vec<Member> = page
            .members
            .into_iter()
            .map(|member| Member {
                own: member.person.user == me,
                user: Sender {
                    id: member.person.user,
                    name: member.person.name,
                },
                role: match member.role {
                    crm_chat_core::MemberRole::Owner => Role::Owner,
                    _ => Role::Member,
                },
                tag: String::new(),
                online: false,
                photo: member.person.photo,
                mini: None,
            })
            .filter(|member| match filter {
                MemberFilter::All => true,
                MemberFilter::Admins => member.role == Role::Owner,
                MemberFilter::Restricted | MemberFilter::Banned => false,
            })
            .filter(|member| member.user.name.to_lowercase().contains(&query))
            .collect();
        Ok(Roster {
            total: i32::try_from(members.len()).unwrap_or(i32::MAX),
            members,
            next: None,
        })
    }
}
