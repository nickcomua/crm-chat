//! A group's name, people and admins.

use crm_chat_core as core;

use super::{local, lock, shown, Accounts, Live};
use crate::model::{Chat, ChatChange, ChatKind, User};

/// What an admin of an Instagram group may do; there are no admins with
/// some of it only.
const RIGHTS: [core::AdminRight; 5] = [
    core::AdminRight::ChangeInfo,
    core::AdminRight::Invite,
    core::AdminRight::Ban,
    core::AdminRight::Pin,
    core::AdminRight::AddAdmins,
];

fn admin() -> core::Role {
    core::Role::Admin {
        rights: RIGHTS.to_vec(),
    }
}

/// Whether a name has these letters in it; both as the person writes them.
fn named(user: &User, query: &str) -> bool {
    let query = query.trim().trim_start_matches('@').to_lowercase();
    user.name.to_lowercase().contains(&query) || user.username.to_lowercase().contains(&query)
}

impl Live {
    /// The group with this id, as the list has it.
    pub(super) fn group(&self, chat: &str) -> Result<Chat, String> {
        let overview = lock(&self.overview);
        let mut chats = overview.chats.iter();
        let group = chats.find(|known| known.id == chat && known.kind == ChatKind::Group);
        let group = group.cloned();
        group.ok_or_else(|| "This group is not in the list any more".to_owned())
    }

    /// A group with its admins, read from it when the list did not say who
    /// they are.
    pub(super) async fn group_and_admins(&self, chat: &str) -> Result<(Chat, Vec<String>), String> {
        let group = self.group(chat)?;
        if let Some(admins) = group.admins.clone() {
            return Ok((group, admins));
        }
        let page = self.client()?.history(chat, None, 1).await;
        let admins = page.map_err(shown)?.admins;
        let admins = admins.ok_or("Instagram does not say who the group's admins are")?;
        if let Some(known) = lock(&self.overview).chat_mut(chat) {
            known.admins = Some(admins.clone());
        }
        self.save(false);
        Ok((group, admins))
    }

    /// This account as a member.
    pub(super) fn myself(&self) -> User {
        let overview = lock(&self.overview);
        User {
            id: overview.user_id.clone(),
            username: overview.username.clone(),
            name: overview.name.clone(),
            ..User::default()
        }
    }

    /// Someone by their user id or the id messages know them by, as the
    /// chat list has them.
    fn known_as(&self, user: &str) -> Option<User> {
        let overview = lock(&self.overview);
        let mut members = overview.chats.iter().flat_map(|chat| &chat.members);
        let known = members.find(|member| {
            member.id == user || (!member.interop.is_empty() && member.interop == user)
        });
        known.cloned()
    }
}

impl Accounts {
    /// Who is in a group and what they are there, admins first.
    pub async fn roster(
        &self,
        id: &str,
        chat_id: &str,
        filter: core::MemberFilter,
        query: &str,
    ) -> Result<core::Roster, String> {
        let live = self.live(id).await?;
        let (group, admins) = live.group_and_admins(local(id, chat_id)?).await?;
        let me = live.myself();
        let people = std::iter::once((me, true));
        let people = people.chain(group.members.into_iter().map(|user| (user, false)));
        let mut members: Vec<core::Member> = people
            .filter(|(user, _)| named(user, query))
            .map(|(user, own)| core::Member {
                role: if admins.contains(&user.id) {
                    admin()
                } else {
                    core::Role::Member
                },
                tag: String::new(),
                online: false,
                photo: live.picture(user.picture.as_deref()),
                mini: None,
                own,
                user: core::Sender {
                    name: user.shown_name().to_owned(),
                    id: user.id,
                },
            })
            .collect();
        match filter {
            core::MemberFilter::All => {}
            core::MemberFilter::Admins => {
                members.retain(|member| member.role != core::Role::Member)
            }
            // Instagram has neither.
            core::MemberFilter::Restricted | core::MemberFilter::Banned => members.clear(),
        }
        members.sort_by_key(|member| member.role == core::Role::Member);
        Ok(core::Roster {
            total: i32::try_from(members.len()).unwrap_or(i32::MAX),
            members,
            next: None,
        })
    }

    /// What this account is in a group.
    pub async fn own_role(&self, id: &str, chat_id: &str) -> Result<core::Role, String> {
        let live = self.live(id).await?;
        let (_, admins) = live.group_and_admins(local(id, chat_id)?).await?;
        let me = lock(&live.overview).user_id.clone();
        Ok(if admins.contains(&me) {
            admin()
        } else {
            core::Role::Member
        })
    }

    /// Anyone in a group may name it. Its picture is changed by a call of
    /// the phone app's only.
    pub async fn edit_rule(&self, id: &str, chat_id: &str) -> Result<core::EditRule, String> {
        let live = self.live(id).await?;
        let title = live.group(local(id, chat_id)?).is_ok();
        Ok(core::EditRule {
            title,
            description: false,
            public_name: false,
            photo: false,
        })
    }

    pub async fn set_title(&self, id: &str, chat_id: &str, title: &str) -> Result<(), String> {
        let title = title.trim();
        if title.is_empty() {
            return Err("A group needs a name".into());
        }
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        live.group(chat)?;
        live.client()?.rename(chat, title).await.map_err(shown)?;
        self.changed(&live, chat, |row, _| {
            row.change(ChatChange::Named(title.to_owned()));
        });
        Ok(())
    }

    /// Adds someone this account has a chat with.
    pub async fn add_to_group(&self, id: &str, chat_id: &str, user: &str) -> Result<(), String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        live.group(chat)?;
        // Instagram takes no other id here than the one it lists them by.
        let person = live.known_as(user);
        let person = person.ok_or("Instagram adds people you have a chat with")?;
        let client = live.client()?;
        client.add_to_group(chat, &person.id).await.map_err(shown)?;
        self.changed(&live, chat, |row, _| {
            row.change(ChatChange::Came(vec![person]));
        });
        Ok(())
    }

    /// Makes someone an admin, a plain member again, or puts them out.
    pub async fn set_role(
        &self,
        id: &str,
        chat_id: &str,
        user: &str,
        role: core::Role,
    ) -> Result<(), String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        let (group, mut admins) = live.group_and_admins(chat).await?;
        let mut members = group.members.into_iter();
        let person = members.find(|member| {
            member.id == user || (!member.interop.is_empty() && member.interop == user)
        });
        let person = person.ok_or("They are not in this group")?.id;
        let client = live.client()?;
        let was = admins.contains(&person);
        match role {
            core::Role::Admin { .. } | core::Role::Member => {
                let becomes = role != core::Role::Member;
                if becomes == was {
                    return Ok(());
                }
                let told = client.set_admin(chat, &person, becomes).await;
                told.map_err(shown)?;
                admins.retain(|admin| *admin != person);
                if becomes {
                    admins.push(person);
                }
                self.changed(&live, chat, |row, _| row.admins = Some(admins));
            }
            core::Role::Left => {
                client.put_out(chat, &person).await.map_err(shown)?;
                self.changed(&live, chat, |row, _| row.change(ChatChange::Left(person)));
            }
            core::Role::Owner | core::Role::Restricted { .. } | core::Role::Banned { .. } => {
                return Err("Instagram's groups have admins and members only".into());
            }
        }
        Ok(())
    }
}
