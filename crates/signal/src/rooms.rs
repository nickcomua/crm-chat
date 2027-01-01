//! Groups made and looked after: who is in one, its admins, what plain
//! members may do, and its link.
//!
//! Signal's server checks each change against the group's rules and refuses
//! a wrong one. Its members read a change from the group; who is not in it
//! (invited, or put out by it) gets the change itself.

use std::cell::Cell;
use std::time::Duration;

use crm_chat_account_kit::model::Chat;
use crm_chat_account_kit::rooms::Invite;
use crm_chat_core::{
    ChatKind, Closed, GroupRules, InviteInfo, MemberRight, Role as PageRole, ServiceEvent,
    WriteRule,
};
use crm_chat_network::{Error, Result};
use presage::libsignal_service::configuration::{ServiceConfiguration, SignalServers};
use presage::libsignal_service::groups_v2::{
    AccessControl, AccessRequired, Group, GroupInviteLink, GroupJoinInfo, GroupMemberCandidate,
    GroupOperations, Role,
};
use presage::libsignal_service::prelude::{ProtobufMessage, ServiceError, Uuid};
use presage::libsignal_service::proto::group_change::actions::{
    AddMemberBannedAction, AddMemberPendingProfileKeyAction, DeleteMemberBannedAction,
    ModifyAnnouncementsOnlyAction, ModifyAttributesAccessControlAction,
    ModifyMembersAccessControlAction,
};
use presage::libsignal_service::proto::group_change::Actions;
use presage::libsignal_service::proto::{
    self, DataMessage, GroupChange, GroupContextV2, MemberBanned, MemberPendingProfileKey,
};
use presage::libsignal_service::protocol::{Aci, ServiceId};
use presage::libsignal_service::zkgroup::profiles::ExpiringProfileKeyCredential;
use presage::store::{ContentsStore, Thread};

use crate::client::Worker;
use crate::convert::chat_id;
use crate::groups::{operations, refused};
use crate::lines;
use crate::sending;

/// Signal's own limits, in characters.
pub(crate) const TITLE: usize = 32;
const DESCRIPTION: usize = 480;
/// Between two groups read only to see who writes in them.
const BREATH: Duration = Duration::from_millis(500);

pub(crate) fn wrong(error: impl std::fmt::Display) -> Error {
    Error::new(format!("The group cannot be changed: {error}"))
}

pub(crate) fn person(user: &str) -> Result<Aci> {
    let id: Uuid = user
        .parse()
        .map_err(|_| Error::new("That is nobody on Signal"))?;
    Ok(Aci::from(id))
}

/// Someone's id as the group has it written, locked with its key.
fn locked(operations: &GroupOperations, who: Aci) -> Result<Vec<u8>> {
    let action = operations.build_remove_pending_member_action(who.into());
    Ok(action.map_err(wrong)?.deleted_user_id)
}

/// Where someone stands in a group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    In,
    Invited,
    Asking,
    Banned,
    Out,
}

fn place(group: &Group, who: Aci) -> Place {
    let id = ServiceId::from(who);
    if group.members.iter().any(|member| member.aci == who) {
        Place::In
    } else if group
        .members_pending_profile_key
        .iter()
        .any(|member| member.address == id)
    {
        Place::Invited
    } else if group
        .members_pending_admin_approval
        .iter()
        .any(|member| member.aci == who)
    {
        Place::Asking
    } else if group.members_banned.iter().any(|one| one.user_id == id) {
        Place::Banned
    } else {
        Place::Out
    }
}

/// Brings someone in: as they are when `credential` is known, or with an
/// invitation from `me`.
fn bring_in(
    group: &Group,
    operations: &GroupOperations,
    me: Aci,
    who: Aci,
    credential: Option<&ExpiringProfileKeyCredential>,
) -> Result<Actions> {
    let mut actions = Actions::default();
    match place(group, who) {
        Place::In => return Err(Error::new("They are in the group already")),
        Place::Invited => return Err(Error::new("They are invited already")),
        Place::Asking => {
            let action = operations.build_promote_requesting_member_action(who, Role::Default);
            actions.promote_members_pending_admin_approval = vec![action.map_err(wrong)?];
            return Ok(actions);
        }
        Place::Banned => {
            actions.delete_members_banned = vec![DeleteMemberBannedAction {
                deleted_user_id: locked(operations, who)?,
            }];
        }
        Place::Out => {}
    }
    if let Some(credential) = credential {
        let config = ServiceConfiguration::from(SignalServers::Production);
        let server = config.zkgroup_server_public_params;
        actions.add_members = vec![operations.build_add_member_action_with_credential(
            credential,
            Role::Default,
            &server,
        )];
    } else {
        actions.add_members_pending_profile_key = vec![AddMemberPendingProfileKeyAction {
            added: Some(MemberPendingProfileKey {
                member: Some(proto::Member {
                    user_id: locked(operations, who)?,
                    role: Role::Default.into(),
                    ..Default::default()
                }),
                added_by_user_id: locked(operations, me)?,
                timestamp: 0,
            }),
        }];
    }
    Ok(actions)
}

/// Makes someone what `role` says.
fn become_role(
    group: &Group,
    operations: &GroupOperations,
    who: Aci,
    role: &PageRole,
) -> Result<Actions> {
    let mut actions = Actions::default();
    let place = place(group, who);
    match role {
        PageRole::Owner | PageRole::Restricted { .. } => {
            return Err(Error::new("Signal's groups have admins and members only"));
        }
        PageRole::Admin { .. } | PageRole::Member => {
            let role = match role {
                PageRole::Member => Role::Default,
                _ => Role::Administrator,
            };
            match place {
                Place::In => {
                    let action = operations.build_modify_member_role_action(who, role);
                    actions.modify_member_roles = vec![action.map_err(wrong)?];
                }
                Place::Asking => {
                    let action = operations.build_promote_requesting_member_action(who, role);
                    actions.promote_members_pending_admin_approval = vec![action.map_err(wrong)?];
                }
                Place::Banned if role == Role::Default => {
                    actions.delete_members_banned = vec![DeleteMemberBannedAction {
                        deleted_user_id: locked(operations, who)?,
                    }];
                }
                _ => return Err(Error::new("They are not in the group")),
            }
        }
        PageRole::Left | PageRole::Banned { .. } => {
            match place {
                Place::In => {
                    let action = operations.build_remove_member_action(who);
                    actions.delete_members = vec![action.map_err(wrong)?];
                }
                Place::Invited => {
                    let action = operations.build_remove_pending_member_action(who.into());
                    actions.delete_members_pending_profile_key = vec![action.map_err(wrong)?];
                }
                Place::Asking => {
                    let action = operations.build_remove_requesting_member_action(who);
                    actions.delete_members_pending_admin_approval = vec![action.map_err(wrong)?];
                }
                Place::Banned if *role == PageRole::Left => {
                    return Err(Error::new("They are not in the group"));
                }
                Place::Banned => return Err(Error::new("They are kept out already")),
                Place::Out if *role == PageRole::Left => {
                    return Err(Error::new("They are not in the group"));
                }
                Place::Out => {}
            }
            if matches!(role, PageRole::Banned { .. }) {
                actions.add_members_banned = vec![AddMemberBannedAction {
                    added: Some(MemberBanned {
                        user_id: locked(operations, who)?,
                        timestamp: 0,
                    }),
                }];
            }
        }
    }
    Ok(actions)
}

/// What plain members may do: write, or not; change the group's name and
/// picture; bring others in. `None` when it is so already.
fn rules(group: &Group, not: &[MemberRight]) -> Result<Option<Actions>> {
    let silent = MemberRight::SENDING.iter().filter(|one| not.contains(one));
    let silent = match silent.count() {
        0 => false,
        count if count == MemberRight::SENDING.len() => true,
        // As the group's rules offer it: writing as a whole.
        1 if not.contains(&MemberRight::Text) => true,
        _ => {
            return Err(Error::new(
                "On Signal members write everything, or only admins write",
            ))
        }
    };
    let access = |right| {
        if not.contains(&right) {
            AccessRequired::Administrator
        } else {
            AccessRequired::Member
        }
    };
    let (info, invite) = (access(MemberRight::ChangeInfo), access(MemberRight::Invite));
    let mut actions = Actions::default();
    let now = group.access_control.as_ref();
    if now.is_none_or(|now| now.attributes != info) {
        actions.modify_attributes_access = Some(ModifyAttributesAccessControlAction {
            attributes_access: info.into(),
        });
    }
    if now.is_none_or(|now| now.members != invite) {
        actions.modify_member_access = Some(ModifyMembersAccessControlAction {
            members_access: invite.into(),
        });
    }
    if group.announcements_only != silent {
        actions.modify_announcements_only = Some(ModifyAnnouncementsOnlyAction {
            announcements_only: silent,
        });
    }
    Ok((actions != Actions::default()).then_some(actions))
}

/// The group's rules as the page has them: [`rules`] the other way.
fn told_rules(group: &Group) -> GroupRules {
    let mut refused = Vec::new();
    if group.announcements_only {
        refused.extend(MemberRight::SENDING);
    }
    if let Some(access) = &group.access_control {
        if access.members == AccessRequired::Administrator {
            refused.push(MemberRight::Invite);
        }
        if access.attributes == AccessRequired::Administrator {
            refused.push(MemberRight::ChangeInfo);
        }
    }
    GroupRules {
        refused,
        slow: 0,
        choices: vec![
            MemberRight::Text,
            MemberRight::Invite,
            MemberRight::ChangeInfo,
        ],
    }
}

/// The group's link, where it lets people in now.
pub(crate) fn open_link(key: [u8; 32], group: &Group) -> Option<String> {
    let access = group.access_control.as_ref()?.add_from_invite_link;
    let open = matches!(access, AccessRequired::Any | AccessRequired::Administrator);
    (open && !group.invite_link_password.is_empty()).then(|| {
        GroupInviteLink {
            master_key: key,
            password: group.invite_link_password.clone(),
        }
        .to_url()
    })
}

/// What a link to a group says of it.
fn told(link: &str, info: &GroupJoinInfo) -> InviteInfo {
    InviteInfo {
        link: link.trim().to_owned(),
        title: info.title.clone(),
        kind: ChatKind::Group,
        description: info.description_text.clone().unwrap_or_default(),
        members: i32::try_from(info.member_count).unwrap_or(i32::MAX),
        photo: None,
        mini: None,
        request: info.add_from_invite_link == AccessRequired::Administrator,
        member: false,
    }
}

fn no_way_in(error: ServiceError) -> Error {
    match error {
        ServiceError::Unauthorized => Error::new("This invite link does not work any more"),
        error => refused(error),
    }
}

impl Worker {
    pub(crate) fn group_key(&self, chat: &str) -> Result<[u8; 32]> {
        match self.thread(chat)? {
            Thread::Group(key) => Ok(key),
            Thread::Contact(_) => Err(Error::new("This is not a group")),
        }
    }

    /// Someone's credential, by which a group takes them in at once; `None`
    /// where they gave this account no profile key.
    async fn credential_of(&self, who: Aci) -> Option<ExpiringProfileKeyCredential> {
        let key = self.store.profile_key(&who.into()).await.ok().flatten()?;
        self.credential(who, key).await.ok().flatten()
    }

    /// Tells someone who is not in the group (now) of a change.
    pub(crate) async fn tell_outside(&self, key: [u8; 32], who: Aci, change: Option<&GroupChange>) {
        let revision = match self.store.group(key).await {
            Ok(Some(group)) => group.revision,
            _ => return,
        };
        let time = self.now();
        let word = DataMessage {
            group_v2: Some(GroupContextV2 {
                master_key: Some(key.to_vec()),
                revision: Some(revision),
                group_change: change.map(ProtobufMessage::encode_to_vec),
            }),
            timestamp: Some(time),
            ..Default::default()
        };
        // The change stands; they see it when they next look.
        if let Err(error) = self.post_at(&Thread::Contact(who.into()), word, time).await {
            tracing::warn!("someone outside a group was not told of a change: {error}");
        }
    }

    pub(crate) async fn new_group(&self, title: &str, members: &[String]) -> Result<String> {
        sending::allowed()?;
        let title = fitting(title, TITLE, "A group's name")?;
        if title.is_empty() {
            return Err(Error::new("A group needs a name"));
        }
        let me = Aci::from(self.me);
        let own = self.own_credential().await?;
        let mut people = Vec::new();
        for member in members {
            let who = person(member)?;
            if who != me
                && !people
                    .iter()
                    .any(|one: &GroupMemberCandidate| one.service_id == who)
            {
                people.push(GroupMemberCandidate {
                    service_id: who.into(),
                    credential: self.credential_of(who).await,
                });
            }
        }
        let key: [u8; 32] = rand::random();
        let config = ServiceConfiguration::from(SignalServers::Production);
        // As Signal's own apps begin a group.
        let access = AccessControl {
            attributes: AccessRequired::Member,
            members: AccessRequired::Member,
            add_from_invite_link: AccessRequired::Unsatisfiable,
            member_label: AccessRequired::Member,
        };
        let group = operations(&key).encrypt_group_with_credentials(
            &title,
            None,
            None,
            Some(&access),
            &own,
            &people,
            &config.zkgroup_server_public_params,
            String::new(),
            &mut rand::rng(),
        );
        let group = group.map_err(wrong)?;
        {
            let mut groups = self.kept_groups().await?;
            let mut rng = rand::rng();
            let made = groups.create_group(&mut rng, &key, group);
            Box::pin(made).await.map_err(refused)?;
        }
        let group = self.read_group(key).await?;
        let saved = self.store.save_group(key, group).await;
        saved.map_err(|error| Error::new(error.to_string()))?;
        let thread = Thread::Group(key);
        self.open_chat(&thread)?;
        self.made(&chat_id(&thread)).await?;
        let time = self.announce(&thread).await;
        let (chat, title) = (chat_id(&thread), String::new());
        lines::tell(
            &self.hub,
            &chat,
            time,
            self.me,
            ServiceEvent::Created { title },
        )?;
        for one in people.iter().filter(|one| one.credential.is_none()) {
            if let ServiceId::Aci(who) = one.service_id {
                self.tell_outside(key, who, None).await;
            }
        }
        self.people().await?;
        Ok(chat_id(&thread))
    }

    pub(crate) async fn describe_group(&self, chat: &str, text: &str) -> Result<()> {
        let key = self.group_key(chat)?;
        let text = fitting(text, DESCRIPTION, "A group's description")?;
        self.change_group(key, |_, operations| {
            let action = operations.build_modify_description_action(&text, &mut rand::rng());
            Ok(Actions {
                modify_description: Some(action),
                ..Default::default()
            })
        })
        .await
        .map(drop)
    }

    pub(crate) async fn add_member(&self, chat: &str, user: &str) -> Result<()> {
        let (key, who) = (self.group_key(chat)?, person(user)?);
        let credential = self.credential_of(who).await;
        let me = Aci::from(self.me);
        let make = |group: &Group, operations: &GroupOperations| {
            bring_in(group, operations, me, who, credential.as_ref())
        };
        let change = self.change_group(key, make).await?;
        if credential.is_none() {
            self.tell_outside(key, who, Some(&change)).await;
        }
        Ok(())
    }

    pub(crate) async fn set_role(&self, chat: &str, user: &str, role: &PageRole) -> Result<()> {
        let (key, who) = (self.group_key(chat)?, person(user)?);
        let make =
            |group: &Group, operations: &GroupOperations| become_role(group, operations, who, role);
        let change = self.change_group(key, make).await?;
        if matches!(role, PageRole::Left | PageRole::Banned { .. }) {
            self.tell_outside(key, who, Some(&change)).await;
        }
        Ok(())
    }

    pub(crate) async fn group_rules(&self, chat: &str) -> Result<GroupRules> {
        let key = self.group_key(chat)?;
        Ok(told_rules(&self.read_group(key).await?))
    }

    pub(crate) async fn set_refused(&self, chat: &str, not: &[MemberRight]) -> Result<()> {
        let key = self.group_key(chat)?;
        let same = Cell::new(false);
        let make = |group: &Group, _: &GroupOperations| {
            let actions = rules(group, not)?;
            same.set(actions.is_none());
            actions.ok_or_else(|| Error::new("The group is so already"))
        };
        match self.change_group(key, make).await {
            Err(_) if same.get() => Ok(()),
            done => done.map(drop),
        }
    }

    /// Whether only admins write in the group, as its present version says.
    /// presage does not keep this, so the group is read once a version.
    async fn announces(&self, key: [u8; 32]) -> Result<bool> {
        let group = self.store.group(key).await;
        let group = group.map_err(|error| Error::new(error.to_string()))?;
        let version = group.map_or(0, |group| group.revision);
        if let Some(known) = self.known_to_announce(key, version) {
            return Ok(known);
        }
        let kept = format!("announces/{}", chat_id(&Thread::Group(key)));
        let group = self.read_group(key).await?;
        let told = if group.announcements_only {
            "yes"
        } else {
            "no"
        };
        self.hub.keep(&kept, &format!("{} {told}", group.version))?;
        Ok(group.announcements_only)
    }

    /// What `who` did to make `group` of the group last seen here.
    pub(crate) async fn new_in(
        &self,
        key: [u8; 32],
        chat: &str,
        group: &presage::model::groups::Group,
        who: Uuid,
    ) -> Vec<ServiceEvent> {
        let Some(before) = lines::seen(&self.hub, chat) else {
            return Vec::new();
        };
        let now = lines::Seen::from(group);
        let mut events = before.until(&now, who, &|who| self.name(who));
        if events.is_empty() && before.just_before(&now) {
            let silenced = self.silenced(key, before.version, now.version);
            let silenced = tokio::time::timeout(crate::client::PROFILE_WAIT, silenced).await;
            events.extend(silenced.ok().flatten().map(lines::silenced));
        }
        events
    }

    /// Whether only admins write since version `now`, where that is what is
    /// new in it. `None` also where it is not known how it was before.
    pub(crate) async fn silenced(&self, key: [u8; 32], before: u32, now: u32) -> Option<bool> {
        let before = self.known_to_announce(key, before)?;
        // Keeps what it reads by its version, which may be a later one.
        self.announces(key).await.ok()?;
        self.known_to_announce(key, now)
            .filter(|now| *now != before)
    }

    /// The same, where that version was read before.
    fn known_to_announce(&self, key: [u8; 32], version: u32) -> Option<bool> {
        let kept = format!("announces/{}", chat_id(&Thread::Group(key)));
        let kept = self.hub.kept(&kept)?;
        let told = kept.strip_prefix(&format!("{version} "))?;
        Some(told == "yes")
    }

    /// Shows in the chat list where only admins write, for as long as the
    /// account is connected. Each new version of a group is read once.
    pub(crate) async fn keep_closed(&self) -> std::convert::Infallible {
        loop {
            self.regrouped.notified().await;
            if let Err(error) = self.close_groups().await {
                tracing::warn!("who writes in the groups was not looked at: {error}");
            }
        }
    }

    async fn close_groups(&self) -> Result<()> {
        let groups = self.store.groups().await;
        let groups = groups.map_err(|error| Error::new(error.to_string()))?;
        let me = Aci::from(self.me);
        let mut unread = Vec::new();
        for (key, group) in groups.flatten() {
            let Some(row) = self.hub.find_chat(&chat_id(&Thread::Group(key)))? else {
                continue;
            };
            let Some(member) = group.members.iter().find(|member| member.aci == me) else {
                continue;
            };
            if row.left {
                continue;
            }
            if member.role == Role::Administrator {
                self.close(&row, false)?;
            } else if let Some(only_admins) = self.known_to_announce(key, group.revision) {
                self.close(&row, only_admins)?;
            } else {
                unread.push((row.date, key, row));
            }
        }
        // Those last spoken in first.
        unread.sort_by_key(|(date, _, _)| std::cmp::Reverse(*date));
        for (_, key, row) in unread {
            match self.announces(key).await {
                Ok(only_admins) => self.close(&row, only_admins)?,
                Err(error) => tracing::info!("who writes in a group was not read: {error}"),
            }
            tokio::time::sleep(BREATH).await;
        }
        Ok(())
    }

    fn close(&self, row: &Chat, only_admins: bool) -> Result<()> {
        let closed = only_admins.then_some(Closed::AdminsOnly);
        if row.closed == closed {
            return Ok(());
        }
        self.hub.chat(&row.id, |row| row.closed = closed)
    }

    pub(crate) async fn write_rule(&self, chat: &str) -> Result<WriteRule> {
        let thread = self.thread(chat)?;
        let (Thread::Group(key), Some(rights)) = (&thread, self.rights(&thread).await?) else {
            return Ok(WriteRule::default());
        };
        if rights.admin || !self.announces(*key).await? {
            return Ok(WriteRule::default());
        }
        Ok(WriteRule::of(&MemberRight::SENDING, &[]))
    }

    /// Signal's apps leave out what a plain member says where only admins
    /// write: it is not sent, rather than lost.
    pub(crate) async fn may_write(&self, thread: &Thread) -> Result<()> {
        let Thread::Group(key) = thread else {
            return Ok(());
        };
        let admin = self
            .rights(thread)
            .await?
            .is_some_and(|rights| rights.admin);
        // Away from the network there is nothing to send with either.
        if !admin && self.announces(*key).await.unwrap_or(false) {
            return Err(Error::new("Only admins write in this group"));
        }
        Ok(())
    }

    /// The group's link; one is made where there is none, which lets in
    /// whoever has it.
    pub(crate) async fn invite_link(&self, chat: &str) -> Result<String> {
        let key = self.group_key(chat)?;
        if let Some(link) = open_link(key, &self.read_group(key).await?) {
            return Ok(link);
        }
        self.change_group(key, |group, operations| {
            let mut actions = Actions {
                modify_add_from_invite_link_access: Some(
                    operations.build_modify_invite_link_access_action(AccessRequired::Any),
                ),
                ..Default::default()
            };
            if group.invite_link_password.is_empty() {
                let password = GroupInviteLink::new_password(&mut rand::rng());
                actions.modify_invite_link_password =
                    Some(operations.build_modify_invite_link_password_action(password));
            }
            Ok(actions)
        })
        .await?;
        let link = open_link(key, &self.read_group(key).await?);
        link.ok_or_else(|| Error::new("The group has no link now"))
    }

    /// The chat of a group this account is in.
    async fn within(&self, key: [u8; 32]) -> Result<Option<Chat>> {
        let group = self.store.group(key).await;
        let group = group.map_err(|error| Error::new(error.to_string()))?;
        let left = self.store.is_group_left(key).await.unwrap_or(false);
        if left || !group.is_some_and(|group| group.is_member(&Aci::from(self.me))) {
            return Ok(None);
        }
        self.hub.find_chat(&chat_id(&Thread::Group(key)))
    }

    /// What a link to a group leads to; `None` for any other link.
    pub(crate) async fn open_invite(&self, url: &str) -> Result<Option<Invite>> {
        let Some(link) = GroupInviteLink::parse(url) else {
            return Ok(None);
        };
        if let Some(chat) = self.within(link.master_key).await? {
            let group = self.store.group(link.master_key).await.ok().flatten();
            let members = group.as_ref().map_or(0, |group| group.members.len());
            let info = InviteInfo {
                link: url.trim().to_owned(),
                title: chat.title.clone(),
                kind: ChatKind::Group,
                description: group.and_then(|it| it.description).unwrap_or_default(),
                members: i32::try_from(members).unwrap_or(i32::MAX),
                photo: chat.photo,
                mini: None,
                request: false,
                member: true,
            };
            let chat = Some(chat.id);
            return Ok(Some(Invite { info, chat }));
        }
        let info = self.join_info(&link).await?;
        Ok(Some(Invite {
            info: told(url, &info),
            chat: None,
        }))
    }

    async fn join_info(&self, link: &GroupInviteLink) -> Result<GroupJoinInfo> {
        let mut groups = self.kept_groups().await?;
        let mut rng = rand::rng();
        let asked = groups.group_join_info(&mut rng, link);
        Box::pin(asked).await.map_err(no_way_in)
    }

    /// Comes into a group by its link; `None` where an admin has to let this
    /// account in first.
    pub(crate) async fn join_by_invite(&self, url: &str) -> Result<Option<String>> {
        let link = GroupInviteLink::parse(url)
            .ok_or_else(|| Error::new("This is no link to a Signal group"))?;
        let key = link.master_key;
        if let Some(chat) = self.within(key).await? {
            return Ok(Some(chat.id));
        }
        sending::allowed()?;
        let info = self.join_info(&link).await?;
        let asks = match info.add_from_invite_link {
            AccessRequired::Any => false,
            AccessRequired::Administrator if info.pending_admin_approval => return Ok(None),
            AccessRequired::Administrator => true,
            _ => return Err(Error::new("This invite link does not work any more")),
        };
        let own = self.own_credential().await?;
        let config = ServiceConfiguration::from(SignalServers::Production);
        let server = config.zkgroup_server_public_params;
        let operations = operations(&key);
        let mut actions = Actions {
            version: info.version + 1,
            ..Default::default()
        };
        if asks {
            let ask = operations.build_request_to_join_action(&own, &server);
            actions.add_members_pending_admin_approval = vec![ask];
        } else {
            let join = operations.build_join_from_invite_link_action(&own, &server);
            actions.add_members = vec![join];
        }
        let change = {
            let mut groups = self.kept_groups().await?;
            let mut rng = rand::rng();
            let joined = groups.modify_group_from_invite_link(&mut rng, &link, actions);
            Box::pin(joined).await.map_err(no_way_in)?
        };
        if asks {
            return Ok(None);
        }
        let group = self.read_group(key).await?;
        let saved = self.store.save_group(key, group).await;
        saved.map_err(|error| Error::new(error.to_string()))?;
        let thread = Thread::Group(key);
        self.open_chat(&thread)?;
        self.tell_change(&thread, change).await?;
        self.people().await?;
        Ok(Some(chat_id(&thread)))
    }
}

/// `text` without the space around it, where Signal's apps take it.
pub(crate) fn fitting(text: &str, most: usize, what: &str) -> Result<String> {
    let text = text.trim();
    if text.chars().count() > most {
        return Err(Error::new(format!(
            "{what} has {most} characters at most on Signal"
        )));
    }
    Ok(text.to_owned())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crm_chat_core::Sender;
    use presage::libsignal_service::groups_v2::{Member, PendingMember};
    use presage::libsignal_service::prelude::ProfileKey;

    pub(crate) const KEY: [u8; 32] = [3; 32];

    fn who(number: u128) -> Aci {
        Aci::from(Uuid::from_u128(number))
    }

    /// 1 is its admin, 2 a member, 3 invited.
    pub(crate) fn group() -> Group {
        let member = |number, role| Member {
            aci: who(number),
            role,
            profile_key: ProfileKey::create([1; 32]),
            joined_at_version: 0,
            label: None,
            label_emoji: None,
        };
        Group {
            title: "Team".into(),
            avatar: String::new(),
            disappearing_messages_timer: None,
            access_control: Some(AccessControl {
                attributes: AccessRequired::Member,
                members: AccessRequired::Member,
                add_from_invite_link: AccessRequired::Unsatisfiable,
                member_label: AccessRequired::Member,
            }),
            version: 1,
            members: vec![member(1, Role::Administrator), member(2, Role::Default)],
            members_pending_profile_key: vec![PendingMember {
                address: who(3).into(),
                role: Role::Default,
                added_by_aci: who(1),
                timestamp: 0,
            }],
            members_pending_admin_approval: Vec::new(),
            invite_link_password: Vec::new(),
            description_text: None,
            announcements_only: false,
            members_banned: Vec::new(),
            terminated: false,
        }
    }

    #[test]
    fn a_role_is_changed_by_where_someone_stands() {
        let (group, operations) = (group(), operations(&KEY));
        let become_it = |number, role| become_role(&group, &operations, who(number), &role);
        let admin = PageRole::Admin { rights: Vec::new() };
        let made = become_it(2, admin.clone()).expect("a member");
        assert_eq!(made.modify_member_roles.len(), 1);
        assert!(become_it(3, admin).is_err());
        let out = become_it(2, PageRole::Left).expect("a member");
        assert_eq!(
            (out.delete_members.len(), out.add_members_banned.len()),
            (1, 0)
        );
        let out = become_it(3, PageRole::Banned { until: 0 }).expect("invited");
        assert_eq!(out.delete_members_pending_profile_key.len(), 1);
        assert_eq!(out.add_members_banned.len(), 1);
        assert!(become_it(4, PageRole::Left).is_err());
    }

    #[test]
    fn who_gave_no_key_is_invited() {
        let (group, operations) = (group(), operations(&KEY));
        let bring = |number| bring_in(&group, &operations, who(1), who(number), None);
        let actions = bring(4).expect("from outside");
        let added = actions.add_members_pending_profile_key[0].added.as_ref();
        let member = added.and_then(|added| added.member.as_ref()).expect("one");
        assert_eq!(member.user_id, locked(&operations, who(4)).expect("an id"));
        assert!(actions.add_members.is_empty());
        assert!(bring(2).is_err());
        assert!(bring(3).is_err());
    }

    #[test]
    fn only_what_differs_is_changed_in_the_rules() {
        let mut group = group();
        assert_eq!(rules(&group, &[]), Ok(None));
        let actions = rules(&group, &[MemberRight::Invite]).expect("fine");
        let actions = actions.expect("a change");
        assert!(actions.modify_member_access.is_some());
        assert!(actions.modify_attributes_access.is_none());
        assert!(rules(&group, &[MemberRight::Photos]).is_err());
        let silent = rules(&group, &MemberRight::SENDING).expect("fine");
        assert!(silent
            .expect("a change")
            .modify_announcements_only
            .is_some());
        assert_eq!(told_rules(&group).refused, []);
        group.announcements_only = true;
        assert_eq!(rules(&group, &MemberRight::SENDING), Ok(None));
        assert_eq!(rules(&group, &[MemberRight::Text]), Ok(None));
        assert_eq!(told_rules(&group).refused, MemberRight::SENDING);
    }

    #[test]
    fn a_link_is_told_only_while_it_lets_people_in() {
        let mut group = group();
        assert_eq!(open_link(KEY, &group), None);
        group.invite_link_password = vec![5; 16];
        assert_eq!(open_link(KEY, &group), None);
        if let Some(access) = &mut group.access_control {
            access.add_from_invite_link = AccessRequired::Administrator;
        }
        let link = open_link(KEY, &group).expect("open");
        assert_eq!(GroupInviteLink::parse(&link).expect("ours").master_key, KEY);
    }

    #[test]
    fn a_long_name_is_refused() {
        assert_eq!(fitting(" Team ", TITLE, "It"), Ok("Team".into()));
        assert!(fitting(&"é".repeat(33), TITLE, "It").is_err());
        assert!(fitting(&"é".repeat(32), TITLE, "It").is_ok());
    }

    #[test]
    fn who_let_this_account_in_is_told_by_the_version_that_did() {
        let (ann, me) = (Uuid::from(who(1)), Uuid::from(who(2)));
        let mut group = group();
        group.version = 5;
        group.members[1].joined_at_version = 4;
        let group = presage::model::groups::Group::from(group);
        let added = ServiceEvent::Added {
            who: vec![Sender {
                id: me.to_string(),
                name: String::new(),
            }],
        };
        assert_eq!(lines::let_in(&group, 4, ann, me), Some(added));
        assert_eq!(
            lines::let_in(&group, 4, me, me),
            Some(ServiceEvent::Joined),
            "by a link, on another device"
        );
        assert_eq!(lines::let_in(&group, 5, ann, me), None, "a later change");
        assert_eq!(lines::let_in(&group, 4, me, ann), None, "someone else");
    }

    #[tokio::test]
    async fn who_may_write_is_told_only_where_it_changed() {
        let dir = std::env::temp_dir().join(format!("crm-signal-silenced-{}", std::process::id()));
        let me = Uuid::from(who(2));
        let hub = crm_chat_account_kit::Hub::for_test("signal", &dir, &me.to_string());
        let store = crate::store::SignalStore::in_memory();
        store.save_group(KEY, group()).await.expect("kept");
        let worker = Worker::new(&dir, store, hub.expect("a hub"), me);
        // Nothing is known of the version before: nothing is asked.
        assert_eq!(worker.silenced(KEY, 0, 1).await, None);
        let kept = format!("announces/{}", chat_id(&Thread::Group(KEY)));
        worker.hub.keep(&kept, "1 yes").expect("kept");
        assert_eq!(worker.silenced(KEY, 1, 1).await, None, "as before");
        std::fs::remove_dir_all(&dir).expect("removed");
    }

    #[tokio::test]
    async fn the_list_shows_where_only_admins_write_to_who_is_none() {
        let dir = std::env::temp_dir().join(format!("crm-signal-closed-{}", std::process::id()));
        let thread = Thread::Group(KEY);
        let row = chat_id(&thread);
        // The admin of the group, and a plain member.
        for (me, closed) in [(who(1), None), (who(2), Some(Closed::AdminsOnly))] {
            let me = Uuid::from(me);
            let dir = dir.join(me.to_string());
            let hub = crm_chat_account_kit::Hub::for_test("signal", &dir, &me.to_string());
            let store = crate::store::SignalStore::in_memory();
            store.save_group(KEY, group()).await.expect("kept");
            let worker = Worker::new(&dir, store, hub.expect("a hub"), me);
            worker.open_chat(&thread).expect("a row");
            let shown = || {
                let row = worker.hub.find_chat(&row).expect("read");
                row.expect("a row").closed
            };
            for (told, closed) in [("1 yes", closed), ("1 no", None)] {
                let kept = worker.hub.keep(&format!("announces/{row}"), told);
                kept.expect("kept");
                worker.close_groups().await.expect("looked at");
                assert_eq!(shown(), closed);
            }
        }
        std::fs::remove_dir_all(&dir).expect("removed");
    }
}
