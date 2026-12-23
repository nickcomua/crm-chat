//! Communities: groups under one roof. A community is a group of its own
//! that nobody writes in; the page never lists it. It has a group for
//! announcements, which everyone in the community is in, and up to a
//! hundred others, which people of the community may join.
//!
//! A group's community is kept in the store (`chat.community`), from the
//! groups' own answers and from the notices that change it ([`learn`]).
//! What a community has now is asked each time: WhatsApp tells nothing of
//! groups this account is not in.

use std::sync::Arc;

use crm_chat_core::{
    ChatPreview, Community, CommunityGroup, CommunityPlace, Joined, MemberRole, NamedCommunity,
};
use whatsapp_rust::prelude::{Client, Jid};
use whatsapp_rust::wacore::stanza::groups::GroupNotificationAction;
use whatsapp_rust::wacore_binary::Node;
use whatsapp_rust::{
    CommunityError, CommunitySubgroup, CreateCommunityOptions, GroupDescription, GroupError,
    IqError, SubgroupFailure,
};

use crate::bio::Group;
use crate::live::refresh_titles;
use crate::page::{namespaced, preview, Accounts};
use crate::rooms::Place;
use crate::session::{store_error, Inner};
use crate::store::Db;
use crate::{ids, wa_error, ChatKind, Error, Update, WhatsApp};

/// The server's number for why it refused.
fn code_of(error: &CommunityError) -> Option<u16> {
    match error {
        CommunityError::Iq(IqError::ServerError { code, .. })
        | CommunityError::Group(GroupError::Iq(IqError::ServerError { code, .. })) => Some(*code),
        _ => None,
    }
}

fn refused(error: CommunityError) -> Error {
    match code_of(&error) {
        Some(401 | 403) => Error::Unsupported("Only the community's admins can do this".into()),
        _ => wa_error(error),
    }
}

/// An answer about each group: the first that says no.
fn taken(failed: &[SubgroupFailure]) -> Result<(), Error> {
    match failed.first() {
        None => Ok(()),
        Some(failure) => Err(Error::Unsupported(match failure.code {
            401 | 403 => "Only an admin of both the group and the community can do this".into(),
            code => format!("WhatsApp refused it for this group: {code}"),
        })),
    }
}

/// The group a notice names.
fn named(node: &Node) -> impl Iterator<Item = (String, String)> + '_ {
    node.get_children_by_tag("group").filter_map(|group| {
        let mut attrs = group.attrs();
        let jid = attrs.optional_jid("jid")?;
        let subject = attrs.optional_string("subject");
        let subject = subject.map(|subject| subject.to_string());
        Some((ids::bare(&jid).to_string(), subject.unwrap_or_default()))
    })
}

/// Keeps the community itself, which no list shows.
fn adopt(db: &Db<'_>, community: &str, title: &str) -> rusqlite::Result<()> {
    let (mut row, _) = db.ensure_chat(community, ChatKind::Group)?;
    row.is_community = true;
    if !title.is_empty() {
        title.clone_into(&mut row.title);
    }
    db.put_chat(&row)
}

fn place(db: &Db<'_>, group: &str, community: Option<&str>) -> rusqlite::Result<()> {
    let Some(mut row) = db.chat(group)? else {
        return Ok(());
    };
    if row.community.as_deref() != community {
        row.community = community.map(str::to_owned);
        db.put_chat(&row)?;
    }
    Ok(())
}

/// Keeps what a group's notice says of communities.
pub(crate) fn learn(
    db: &Db<'_>,
    chat: &str,
    action: &GroupNotificationAction,
) -> rusqlite::Result<()> {
    use GroupNotificationAction as Action;
    match action {
        Action::Create { raw, .. } => {
            let Some(group) = raw.get_optional_child("group") else {
                return Ok(());
            };
            if group.get_optional_child("parent").is_some() {
                return adopt(db, chat, "");
            }
            let parent = group.get_optional_child("linked_parent");
            if let Some(parent) = parent.and_then(|one| one.attrs().optional_jid("jid")) {
                place(db, chat, Some(&ids::bare(&parent).to_string()))?;
            }
        }
        // To the group: which community it is in now. To the community:
        // which groups.
        Action::Link { link_type, raw, .. } => {
            for (other, title) in named(raw) {
                if link_type == "parent_group" {
                    adopt(db, &other, &title)?;
                    place(db, chat, Some(&other))?;
                } else {
                    place(db, &other, Some(chat))?;
                }
            }
        }
        Action::Unlink {
            unlink_type, raw, ..
        } => {
            if unlink_type == "parent_group" {
                place(db, chat, None)?;
            } else {
                for (other, _) in named(raw) {
                    place(db, &other, None)?;
                }
            }
        }
        _ => {}
    }
    Ok(())
}

impl Inner {
    fn runs(&self, group: &Group) -> bool {
        matches!(
            self.own_place(group),
            Some(MemberRole::Admin | MemberRole::Owner)
        )
    }
}

impl WhatsApp {
    /// The community the group is in.
    async fn roof(&self, group: &Jid) -> Result<Jid, Error> {
        self.group(group)
            .await?
            .community
            .ok_or_else(|| Error::Unsupported("This group is in no community".into()))
    }

    /// Both the group and its community are asked for anew.
    fn moved(&self, group: &Jid, community: &Jid, inside: bool) -> Result<(), Error> {
        self.inner.asked_for.forget(group);
        self.inner.asked_for.forget(community);
        let group = ids::bare(group).to_string();
        let community = ids::bare(community).to_string();
        self.inner
            .store
            .write(|db| place(db, &group, inside.then_some(community.as_str())))
            .map_err(store_error)
    }

    /// A group of the community as the page shows it; one kept from those
    /// not in it is told of only to those who are.
    fn listed(&self, id: &str, group: &CommunitySubgroup) -> Result<Option<CommunityGroup>, Error> {
        let chat = ids::bare(&group.id).to_string();
        let joined = self
            .inner
            .store
            .read(|db| Ok(db.chat(&chat)?.is_some() && db.room(&chat)?.1 != Place::Out))
            .map_err(store_error)?;
        if group.is_hidden_group && !joined {
            return Ok(None);
        }
        Ok(Some(CommunityGroup {
            id: namespaced(id, &chat),
            title: group.subject.clone(),
            members: group
                .participant_count
                .and_then(|count| i32::try_from(count).ok()),
            joined,
            announcements: group.is_default_sub_group,
        }))
    }

    async fn community(&self, id: &str, community: &Jid) -> Result<Community, Error> {
        let client = self.ready_client().await?;
        let groups = client.community().get_subgroups(community).await;
        let groups = groups.map_err(refused)?;
        let known = self.group(community).await?;
        let mut listed = Vec::new();
        for group in &groups {
            listed.extend(self.listed(id, group)?);
        }
        listed.sort_by_key(|group| !group.announcements);
        Ok(Community {
            id: namespaced(id, &ids::bare(community).to_string()),
            title: known.title.clone(),
            description: known.description.clone(),
            runs: self.inner.runs(&known),
            groups: listed,
        })
    }

    /// The communities this account looks after.
    async fn own_communities(&self, id: &str) -> Result<Vec<NamedCommunity>, Error> {
        let client = self.ready_client().await?;
        let all = client.community().fetch_participating_metadata().await;
        let mut own: Vec<NamedCommunity> = all
            .map_err(refused)?
            .into_iter()
            .map(|(jid, known)| (jid, Group::from(known)))
            .filter(|(_, known)| self.inner.runs(known))
            .map(|(jid, known)| NamedCommunity {
                id: namespaced(id, &ids::bare(&jid).to_string()),
                title: known.title,
            })
            .collect();
        own.sort_by_key(|one| one.title.to_lowercase());
        Ok(own)
    }

    async fn put_in(&self, client: &Client, group: &Jid, community: &Jid) -> Result<(), Error> {
        let put = client
            .community()
            .link_subgroups(community, std::slice::from_ref(group))
            .await
            .map_err(refused)?;
        taken(&put.failed_groups)?;
        self.moved(group, community, true)
    }

    async fn make_community(
        &self,
        group: &Jid,
        title: &str,
        description: &str,
    ) -> Result<(), Error> {
        self.inner.may_send(None)?;
        let client = self.ready_client().await?;
        let mut options = CreateCommunityOptions::new(title.trim()).map_err(wa_error)?;
        // Only the group it is made of, beside the one for announcements.
        options.create_general_chat = false;
        if !description.trim().is_empty() {
            let text = GroupDescription::new(description.trim()).map_err(wa_error)?;
            options = options.with_description(text);
        }
        let (community, undone) = match client.community().create(options).await {
            Ok(made) => (made.metadata.id, None),
            // It is there, without its description.
            Err(CommunityError::ConfigurationFailed {
                created_jid,
                source,
                ..
            }) => (created_jid, Some(source)),
            Err(error) => return Err(refused(error)),
        };
        self.inner
            .store
            .write(|db| adopt(db, &ids::bare(&community).to_string(), title.trim()))
            .map_err(store_error)?;
        self.put_in(&client, group, &community).await?;
        // Its group for announcements joins the chat list.
        if let Err(error) = refresh_titles(&self.inner, &client).await {
            log::warn!("whatsapp: a new community's groups: {error}");
        }
        match undone {
            None => Ok(()),
            Some(error) => Err(wa_error(format!(
                "The community was made, but without its description: {error}"
            ))),
        }
    }

    async fn take_out(&self, group: &Jid) -> Result<(), Error> {
        let community = self.roof(group).await?;
        let client = self.ready_client().await?;
        let taken_out = client
            .community()
            .unlink_subgroups(&community, std::slice::from_ref(group), false)
            .await
            .map_err(refused)?;
        taken(&taken_out.failed_groups)?;
        self.moved(group, &community, false)
    }

    async fn make_group_in(&self, group: &Jid, title: &str) -> Result<crate::Chat, Error> {
        self.inner.may_send(None)?;
        let community = self.roof(group).await?;
        let client = self.ready_client().await?;
        let made = client
            .community()
            .create_subgroup(title.trim(), &[], &community)
            .await
            .map_err(refused)?;
        self.come_in(&made.metadata.id, title.trim(), &community, Place::Admin)
    }

    /// The group is in the chat list from now on.
    fn come_in(
        &self,
        group: &Jid,
        title: &str,
        community: &Jid,
        as_what: Place,
    ) -> Result<crate::Chat, Error> {
        let chat = self.list_group(group, title)?;
        self.inner
            .place_room(group, |(quiet, _)| (quiet, as_what))?;
        self.moved(group, community, true)?;
        Ok(chat)
    }

    /// Joins a group of the community; `None` when its admins have to let
    /// this account in first.
    async fn join_in(&self, beside: &Jid, group: &Jid) -> Result<Option<crate::Chat>, Error> {
        let community = self.roof(beside).await?;
        let client = self.ready_client().await?;
        match client.community().join_subgroup(&community, group).await {
            Ok(joined) => {
                let title = joined.subject.unwrap_or_default();
                self.come_in(group, &title, &community, Place::Member)
                    .map(Some)
            }
            Err(CommunityError::MembershipApprovalRequired(_)) => Ok(None),
            Err(error) => Err(refused(error)),
        }
    }

    async fn end_community(&self, group: &Jid) -> Result<(), Error> {
        let community = self.roof(group).await?;
        let client = self.ready_client().await?;
        let groups = client.community().get_subgroups(&community).await;
        let groups = groups.map_err(refused)?;
        client
            .community()
            .deactivate(&community)
            .await
            .map_err(refused)?;
        for one in &groups {
            self.moved(&one.id, &community, false)?;
            let chat = ids::bare(&one.id).to_string();
            if one.is_default_sub_group {
                self.forget_chat(&chat)?;
            }
        }
        let community = ids::bare(&community).to_string();
        self.inner
            .store
            .write(|db| db.delete_chat(&community))
            .map_err(store_error)?;
        self.inner.emit(Update::ChatRemoved { chat_id: community });
        Ok(())
    }
}

impl Accounts {
    pub async fn community_of(&self, id: &str, chat_id: &str) -> Result<CommunityPlace, String> {
        let (live, group) = self.room(id, chat_id).await?;
        let whatsapp = &live.whatsapp;
        let found = async {
            let known = whatsapp.group(&group).await?;
            if let Some(community) = &known.community {
                return Ok(CommunityPlace {
                    community: Some(whatsapp.community(id, community).await?),
                    ..CommunityPlace::default()
                });
            }
            if !whatsapp.inner.runs(&known) {
                return Ok(CommunityPlace::default());
            }
            Ok(CommunityPlace {
                community: None,
                own: whatsapp.own_communities(id).await?,
                may_make: true,
            })
        };
        found.await.map_err(|error: Error| error.to_string())
    }

    pub async fn make_community(
        &self,
        id: &str,
        chat_id: &str,
        title: &str,
        description: &str,
    ) -> Result<(), String> {
        let (live, group) = self.room(id, chat_id).await?;
        let made = live.whatsapp.make_community(&group, title, description);
        made.await.map_err(|error| error.to_string())
    }

    pub async fn put_in_community(
        &self,
        id: &str,
        chat_id: &str,
        community: &str,
    ) -> Result<(), String> {
        let (live, group) = self.room(id, chat_id).await?;
        let (_, community) = self.room(id, community).await?;
        let put = async {
            let client: Arc<Client> = live.whatsapp.ready_client().await?;
            live.whatsapp.put_in(&client, &group, &community).await
        };
        put.await.map_err(|error: Error| error.to_string())
    }

    pub async fn take_out_of_community(&self, id: &str, chat_id: &str) -> Result<(), String> {
        let (live, group) = self.room(id, chat_id).await?;
        let taken = live.whatsapp.take_out(&group).await;
        taken.map_err(|error| error.to_string())
    }

    pub async fn make_community_group(
        &self,
        id: &str,
        chat_id: &str,
        title: &str,
    ) -> Result<ChatPreview, String> {
        let (live, group) = self.room(id, chat_id).await?;
        let made = live.whatsapp.make_group_in(&group, title).await;
        Ok(preview(id, &made.map_err(|error| error.to_string())?))
    }

    pub async fn join_community_group(
        &self,
        id: &str,
        chat_id: &str,
        group: &str,
    ) -> Result<Joined, String> {
        let (live, beside) = self.room(id, chat_id).await?;
        let (_, group) = self.room(id, group).await?;
        let joined = live.whatsapp.join_in(&beside, &group).await;
        let joined = joined.map_err(|error| error.to_string())?;
        Ok(joined.map_or(Joined::Requested, |chat| Joined::Joined {
            chat: Box::new(preview(id, &chat)),
        }))
    }

    pub async fn end_community(&self, id: &str, chat_id: &str) -> Result<(), String> {
        let (live, group) = self.room(id, chat_id).await?;
        let ended = live.whatsapp.end_community(&group).await;
        ended.map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;
    use whatsapp_rust::wacore_binary::builder::NodeBuilder;

    const GROUP: &str = "120363000000000001@g.us";
    const ROOF: &str = "120363000000000002@g.us";

    fn naming(tag: &'static str, group: &str) -> Node {
        let group = NodeBuilder::new("group")
            .attr("jid", group)
            .attr("subject", "Roof")
            .build();
        NodeBuilder::new(tag).children([group]).build()
    }

    #[test]
    fn a_group_goes_into_a_community_and_out_of_it() {
        Store::memory()
            .write(|db| {
                db.ensure_chat(GROUP, ChatKind::Group)?;
                let link = |kind: &str, group| {
                    GroupNotificationAction::link()
                        .link_type(kind.into())
                        .raw(naming("link", group))
                        .build()
                };
                let unlink = |kind: &str, group| {
                    GroupNotificationAction::unlink()
                        .unlink_type(kind.into())
                        .raw(naming("unlink", group))
                        .build()
                };
                let roof =
                    |db: &Db<'_>| db.chat(GROUP).map(|row| row.and_then(|row| row.community));

                learn(db, GROUP, &link("parent_group", ROOF))?;
                assert_eq!(roof(db)?.as_deref(), Some(ROOF));
                let community = db.chat(ROOF)?.expect("the community");
                assert!(community.is_community);
                assert_eq!(community.title, "Roof");
                learn(db, GROUP, &unlink("parent_group", ROOF))?;
                assert_eq!(roof(db)?, None);

                // The community is told of its groups the same way.
                learn(db, ROOF, &link("sub_group", GROUP))?;
                assert_eq!(roof(db)?.as_deref(), Some(ROOF));
                learn(db, ROOF, &unlink("sub_group", GROUP))?;
                assert_eq!(roof(db)?, None);
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn a_refusal_for_a_group_is_said() {
        assert!(taken(&[]).is_ok());
        let group = ids::parse(GROUP).unwrap();
        let no = taken(&[SubgroupFailure::new(group.clone(), 403)]);
        assert!(no.unwrap_err().to_string().contains("admin of both"));
        let odd = taken(&[SubgroupFailure::new(group, 419)]);
        assert!(odd.unwrap_err().to_string().contains("419"));
    }
}
