//! Looking after groups, channels, folders and people
//! (`crm_chat_network::rooms`): who is in a chat, its name, links and
//! history, the account's folders, and what a profile leads to.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use crm_chat_core::{
    AdminAction, AdminLog, AdminRight, Badge, Birthday, ClearRule, EditRule, FolderRules,
    InviteLink, JoinAsk, LinkRules, Member, MemberFilter, NamedChat, NamedChats, Role, Roster,
    Sender, TopicIcon,
};
use tdlib_rs::enums::{self, ChatEventAction, ChatMemberStatus, ChatType, Update};
use tdlib_rs::{functions, types};

use super::places::{user_id, user_ref};
use super::rights::role_of;
use super::{
    chat_kind, chat_tdlib_id, enrich, public_error, sender_ref, Client, LiveEvent, Shared,
};

/// How many members, actions or chats a page has.
const PAGE: i32 = 50;

/// What TDLib only tells once, and the rows and profiles say.
#[derive(Default)]
pub(crate) struct Told(Mutex<Kept>);

#[derive(Default)]
struct Kept {
    /// By the chat's id, which for a person is the user's.
    badges: HashMap<i64, Badge>,
    /// The users who are bots.
    bots: HashSet<i64>,
    online: HashMap<(i32, i64), i32>,
    /// The group each client counts who is online in.
    counted: HashMap<i32, i64>,
    /// Where "All chats" is among the folders.
    main_list: HashMap<i32, i32>,
    /// The notes on people that were asked for, by the client and the user;
    /// `None` while the answer is awaited.
    notes: HashMap<(i32, i64), Option<String>>,
}

/// Telegram says how many are online in groups only.
fn has_headcount(chat: &ChatType) -> bool {
    match chat {
        ChatType::BasicGroup(_) => true,
        ChatType::Supergroup(group) => !group.is_channel,
        _ => false,
    }
}

fn badge_of(status: Option<&types::VerificationStatus>, premium: bool) -> Option<Badge> {
    match status {
        Some(status) if status.is_scam => Some(Badge::Scam),
        Some(status) if status.is_fake => Some(Badge::Fake),
        Some(status) if status.is_verified => Some(Badge::Verified),
        _ => premium.then_some(Badge::Premium),
    }
}

pub(crate) fn is_bot(user: &types::User) -> bool {
    matches!(user.r#type, enums::UserType::Bot(_))
}

impl Told {
    pub(crate) fn badge(&self, chat: &ChatType, chat_id: i64) -> Option<Badge> {
        let id = match chat {
            ChatType::Private(private) => private.user_id,
            ChatType::Secret(secret) => secret.user_id,
            _ => chat_id,
        };
        self.0.lock().expect("told").badges.get(&id).copied()
    }

    /// Whether the chat is one with a bot.
    pub(crate) fn bot(&self, chat: &ChatType) -> bool {
        matches!(chat, ChatType::Private(private)
            if self.0.lock().expect("told").bots.contains(&private.user_id))
    }

    pub(crate) fn online(&self, client_id: i32, chat_id: i64) -> i32 {
        let kept = self.0.lock().expect("told");
        kept.online.get(&(client_id, chat_id)).copied().unwrap_or(0)
    }

    /// Whether to open the group to have it counted, and the group to close
    /// for it: one is counted at a time.
    fn counts(&self, client_id: i32, group: i64) -> (bool, Option<i64>) {
        let mut kept = self.0.lock().expect("told");
        match kept.counted.insert(client_id, group) {
            Some(before) if before == group => (false, None),
            before => (true, before),
        }
    }

    /// Whether to close the group: only what was opened for this, and not
    /// when another took its place meanwhile.
    fn counts_no_more(&self, client_id: i32, group: i64) -> bool {
        let mut kept = self.0.lock().expect("told");
        let counted = kept.counted.get(&client_id) == Some(&group);
        if counted {
            kept.counted.remove(&client_id);
        }
        counted
    }

    fn main_list(&self, client_id: i32) -> i32 {
        let kept = self.0.lock().expect("told");
        kept.main_list.get(&client_id).copied().unwrap_or(0)
    }

    /// A note is asked for: what TDLib tells of it from now on counts.
    pub(crate) fn asks_note(&self, client_id: i32, user: i64) {
        let mut kept = self.0.lock().expect("told");
        kept.notes.insert((client_id, user), None);
    }

    /// The answer came. What TDLib told meanwhile is newer than it.
    pub(crate) fn note_answered(&self, client_id: i32, user: i64, answer: String) -> String {
        let mut kept = self.0.lock().expect("told");
        let note = kept.notes.entry((client_id, user)).or_default();
        note.get_or_insert(answer).clone()
    }

    /// TDLib told of a person's full info: whether the note in it is another
    /// one than was read. Nobody waits for the notes nobody read.
    pub(crate) fn note_told(&self, client_id: i32, user: i64, text: &str) -> bool {
        let mut kept = self.0.lock().expect("told");
        match kept.notes.get_mut(&(client_id, user)) {
            Some(note) if note.as_deref() != Some(text) => {
                *note = Some(text.to_owned());
                true
            }
            _ => false,
        }
    }

    fn mark(&self, id: i64, badge: Option<Badge>) {
        let mut kept = self.0.lock().expect("told");
        match badge {
            Some(badge) => kept.badges.insert(id, badge),
            None => kept.badges.remove(&id),
        };
    }
}

/// Keeps what an update says of badges, headcounts and folders.
pub(crate) fn record(shared: &Shared, client_id: i32, update: &Update) {
    let told = &shared.told;
    match update {
        Update::User(update) => {
            let user = &update.user;
            told.mark(
                user.id,
                badge_of(user.verification_status.as_ref(), user.is_premium),
            );
            if is_bot(user) {
                told.0.lock().expect("told").bots.insert(user.id);
            }
        }
        Update::Supergroup(update) => {
            let group = &update.supergroup;
            told.mark(
                super::rights::supergroup_chat(group.id),
                badge_of(group.verification_status.as_ref(), false),
            );
        }
        Update::ChatOnlineMemberCount(update) => {
            let mut kept = told.0.lock().expect("told");
            kept.online
                .insert((client_id, update.chat_id), update.online_member_count);
        }
        Update::ChatFolders(update) => {
            let mut kept = told.0.lock().expect("told");
            kept.main_list
                .insert(client_id, update.main_chat_list_position);
        }
        _ => {}
    }
}

/// `LiveEvent::Views` of an interaction update.
pub(crate) fn views(
    account: &str,
    update: &types::UpdateMessageInteractionInfo,
) -> Option<LiveEvent> {
    let views = update.interaction_info.as_ref()?.view_count;
    (views > 0).then(|| LiveEvent::Views {
        chat_id: format!("{account}:{}", update.chat_id),
        message_id: update.message_id.to_string(),
        views,
    })
}

pub(crate) fn birthday_of(date: &types::Birthdate) -> Option<Birthday> {
    Some(Birthday {
        day: u32::try_from(date.day).ok()?,
        month: u32::try_from(date.month).ok()?,
        year: (date.year > 0).then_some(date.year),
    })
}

fn invite_of(link: types::ChatInviteLink) -> InviteLink {
    InviteLink {
        link: link.invite_link,
        name: link.name,
        expires: link.expiration_date.into(),
        limit: link.member_limit,
        used: link.member_count,
        asks: link.creates_join_request,
        waiting: link.pending_join_request_count,
        ended: link.is_revoked,
        main: link.is_primary,
    }
}

fn seconds(time: i64) -> i32 {
    i32::try_from(time).unwrap_or(0)
}

/// Whether an account of this status may do what `right` says.
fn may(status: &ChatMemberStatus, right: AdminRight) -> bool {
    match role_of(status) {
        Role::Owner => true,
        Role::Admin { rights } => rights.contains(&right),
        _ => false,
    }
}

/// Whether plain members may change a chat's name and photo in it.
fn anyone_changes(chat: &types::Chat, status: &ChatMemberStatus) -> bool {
    let inside = matches!(status, ChatMemberStatus::Member(_));
    let channel = matches!(&chat.r#type, ChatType::Supergroup(group) if group.is_channel);
    inside && !channel && chat.permissions.can_change_info
}

/// A folder as the page edits it; its pinned chats are among `chats`.
fn rules_of(account: &str, folder: &types::ChatFolder) -> FolderRules {
    let named = |ids: &[i64]| ids.iter().map(|id| format!("{account}:{id}")).collect();
    let mut chats: Vec<String> = named(&folder.pinned_chat_ids);
    chats.extend::<Vec<String>>(named(&folder.included_chat_ids));
    FolderRules {
        title: folder.name.text.text.clone(),
        icon: folder
            .icon
            .as_ref()
            .map(|icon| icon.name.clone())
            .unwrap_or_default(),
        chats,
        without: named(&folder.excluded_chat_ids),
        contacts: folder.include_contacts,
        others: folder.include_non_contacts,
        groups: folder.include_groups,
        channels: folder.include_channels,
        bots: folder.include_bots,
        no_muted: folder.exclude_muted,
        no_read: folder.exclude_read,
        no_archived: folder.exclude_archived,
    }
}

/// `was` as the page changed it: what the page does not show (its colour,
/// pinned chats, custom emoji in an unchanged name) stays.
fn folder_from(
    account: &str,
    rules: &FolderRules,
    was: Option<types::ChatFolder>,
) -> Result<types::ChatFolder, String> {
    let ids = |chats: &[String]| {
        chats
            .iter()
            .map(|chat| chat_tdlib_id(account, chat))
            .collect::<Result<Vec<i64>, String>>()
    };
    let title = rules.title.trim();
    let name = was
        .as_ref()
        .map(|was| was.name.clone())
        .filter(|name| name.text.text == title)
        .unwrap_or_else(|| types::ChatFolderName {
            text: types::FormattedText {
                text: title.to_owned(),
                entities: Vec::new(),
            },
            animate_custom_emoji: false,
        });
    let chats = ids(&rules.chats)?;
    let mut pinned = was
        .as_ref()
        .map(|was| was.pinned_chat_ids.clone())
        .unwrap_or_default();
    pinned.retain(|id| chats.contains(id));
    Ok(types::ChatFolder {
        name,
        icon: (!rules.icon.is_empty()).then(|| types::ChatFolderIcon {
            name: rules.icon.clone(),
        }),
        color_id: was.as_ref().map_or(-1, |was| was.color_id),
        is_shareable: was.as_ref().is_some_and(|was| was.is_shareable),
        included_chat_ids: chats
            .into_iter()
            .filter(|id| !pinned.contains(id))
            .collect(),
        pinned_chat_ids: pinned,
        excluded_chat_ids: ids(&rules.without)?,
        exclude_muted: rules.no_muted,
        exclude_read: rules.no_read,
        exclude_archived: rules.no_archived,
        include_contacts: rules.contacts,
        include_non_contacts: rules.others,
        include_bots: rules.bots,
        include_groups: rules.groups,
        include_channels: rules.channels,
    })
}

/// "1 hour", "30 seconds", for the log.
fn wait(seconds: i32) -> String {
    let (count, unit) = match seconds {
        s if s >= 3600 && s % 3600 == 0 => (s / 3600, "hour"),
        s if s >= 60 && s % 60 == 0 => (s / 60, "minute"),
        s => (s, "second"),
    };
    format!("{count} {unit}{}", if count == 1 { "" } else { "s" })
}

/// Whom a log's line is about, if someone: their name goes for `{}`.
fn about(action: &ChatEventAction) -> Option<String> {
    use ChatEventAction as E;
    match action {
        E::ChatEventMemberInvited(event) => Some(user_ref(event.user_id)),
        E::ChatEventMemberPromoted(event) => Some(user_ref(event.user_id)),
        E::ChatEventMemberRestricted(event) => Some(sender_ref(&event.member_id)),
        E::ChatEventMemberTagChanged(event) => Some(user_ref(event.user_id)),
        _ => None,
    }
}

fn changed_role(was: &ChatMemberStatus, now: &ChatMemberStatus) -> &'static str {
    match (role_of(was), role_of(now)) {
        (_, Role::Owner) => "made {} the owner",
        (Role::Admin { .. }, Role::Admin { .. }) => "changed what {} may do as an admin",
        (_, Role::Admin { .. }) => "made {} an admin",
        (Role::Admin { .. }, _) => "took {}'s admin rights",
        (_, Role::Banned { .. }) => "banned {}",
        (_, Role::Restricted { .. }) => "restricted {}",
        (Role::Banned { .. }, _) => "took {} off the banned",
        (Role::Restricted { .. }, _) => "lifted {}'s restrictions",
        (_, Role::Left) => "removed {}",
        _ => "changed what {} may do",
    }
}

/// What a log's line says after the name; `{}` is [`about`]'s name.
fn action_words(action: &ChatEventAction) -> String {
    use ChatEventAction as E;
    let on = |on: bool, what: &str| {
        if on {
            format!("turned on {what}")
        } else {
            format!("turned off {what}")
        }
    };
    match action {
        E::ChatEventMessageEdited(_) => "edited a message".into(),
        E::ChatEventMessageDeleted(_) => "deleted a message".into(),
        E::ChatEventMessagePinned(_) => "pinned a message".into(),
        E::ChatEventMessageUnpinned(_) => "unpinned a message".into(),
        E::ChatEventPollStopped(_) => "ended a poll".into(),
        E::ChatEventMemberJoined => "joined".into(),
        E::ChatEventMemberJoinedByInviteLink(_) => "joined by an invite link".into(),
        E::ChatEventMemberJoinedByRequest(_) => "was let in".into(),
        E::ChatEventMemberInvited(_) => "added {}".into(),
        E::ChatEventMemberLeft => "left".into(),
        E::ChatEventMemberPromoted(event) => {
            changed_role(&event.old_status, &event.new_status).into()
        }
        E::ChatEventMemberRestricted(event) => {
            changed_role(&event.old_status, &event.new_status).into()
        }
        E::ChatEventMemberTagChanged(event) if event.new_tag.is_empty() => {
            "removed {}'s tag".into()
        }
        E::ChatEventMemberTagChanged(event) => {
            format!("changed {{}}'s tag to “{}”", event.new_tag)
        }
        E::ChatEventAvailableReactionsChanged(_) => "changed the reactions".into(),
        E::ChatEventDescriptionChanged(_) => "changed the description".into(),
        E::ChatEventLinkedChatChanged(_) => "changed the linked chat".into(),
        E::ChatEventMessageAutoDeleteTimeChanged(event) => {
            match event.new_message_auto_delete_time {
                0 => "turned auto-delete off".into(),
                time => format!("set messages to go after {}", wait(time)),
            }
        }
        E::ChatEventPermissionsChanged(_) => "changed what members may do".into(),
        E::ChatEventPhotoChanged(event) if event.new_photo.is_none() => "removed the photo".into(),
        E::ChatEventPhotoChanged(_) => "changed the photo".into(),
        E::ChatEventSlowModeDelayChanged(event) => match event.new_slow_mode_delay {
            0 => "turned slow mode off".into(),
            delay => format!("set slow mode to {}", wait(delay)),
        },
        E::ChatEventTitleChanged(event) => {
            format!("changed the name to “{}”", event.new_title)
        }
        E::ChatEventUsernameChanged(_) | E::ChatEventActiveUsernamesChanged(_) => {
            "changed the public link".into()
        }
        E::ChatEventHasProtectedContentToggled(event) => {
            on(event.has_protected_content, "the protection of content")
        }
        E::ChatEventSignMessagesToggled(event) => on(event.sign_messages, "signatures"),
        E::ChatEventInviteLinkEdited(_) => "changed an invite link".into(),
        E::ChatEventInviteLinkRevoked(_) => "ended an invite link".into(),
        E::ChatEventInviteLinkDeleted(_) => "deleted an invite link".into(),
        E::ChatEventVideoChatCreated(_) => "started a video chat".into(),
        E::ChatEventVideoChatEnded(_) => "ended the video chat".into(),
        E::ChatEventIsForumToggled(event) => on(event.is_forum, "topics"),
        E::ChatEventForumTopicCreated(event) => {
            format!("made the topic “{}”", event.topic_info.name)
        }
        E::ChatEventForumTopicEdited(event) => {
            format!("changed the topic “{}”", event.new_topic_info.name)
        }
        E::ChatEventForumTopicToggleIsClosed(event) if event.topic_info.is_closed => {
            format!("closed the topic “{}”", event.topic_info.name)
        }
        E::ChatEventForumTopicToggleIsClosed(event) => {
            format!("opened the topic “{}”", event.topic_info.name)
        }
        E::ChatEventForumTopicDeleted(event) => {
            format!("deleted the topic “{}”", event.topic_info.name)
        }
        E::ChatEventForumTopicPinned(_) => "changed the pinned topics".into(),
        _ => "changed the settings".into(),
    }
}

fn person_id(user: &str) -> Result<i64, String> {
    user_id(user)
        .or_else(|| user.parse().ok())
        .ok_or_else(|| format!("{user} is not a Telegram user id"))
}

fn offset(next: Option<&str>) -> Result<i64, String> {
    next.map_or(Ok(0), |next| {
        next.parse().map_err(|_| "no such page".to_owned())
    })
}

/// A basic group's people come whole: those of `filter` whose name has a
/// word starting with `query`.
fn wanted(member: &Member, filter: MemberFilter, query: &str) -> bool {
    let kind = match filter {
        MemberFilter::All => !matches!(member.role, Role::Left | Role::Banned { .. }),
        MemberFilter::Admins => matches!(member.role, Role::Owner | Role::Admin { .. }),
        MemberFilter::Restricted => matches!(member.role, Role::Restricted { .. }),
        MemberFilter::Banned => matches!(member.role, Role::Banned { .. }),
    };
    let name = member.user.name.to_lowercase();
    kind && (query.is_empty() || name.split_whitespace().any(|word| word.starts_with(query)))
}

impl Client {
    /// Has TDLib count who is online in a group while its profile is looked
    /// at. It does so only in an open chat, and tells it by itself then
    /// (`LiveEvent::Headcount`). Opening a chat marks nothing read and does
    /// not show the account online (`viewMessages` and the option `online`
    /// do). TDLib counts the openings, so closing this one leaves a chat
    /// open that is open for another reason (`comment_thread`).
    pub async fn count_online(&self, id: &str, chat_id: &str, on: bool) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let told = &self.shared.told;
        if !on {
            if told.counts_no_more(client_id, td_chat_id) {
                functions::close_chat(td_chat_id, client_id)
                    .await
                    .map_err(public_error)?;
            }
            return Ok(());
        }
        let (_, chat) = self.chat_of(id, chat_id).await?;
        if !has_headcount(&chat.r#type) {
            return Ok(());
        }
        let (opens, closes) = told.counts(client_id, td_chat_id);
        if let Some(before) = closes {
            let _ = functions::close_chat(before, client_id).await;
        }
        if opens {
            if let Err(error) = functions::open_chat(td_chat_id, client_id).await {
                told.counts_no_more(client_id, td_chat_id);
                return Err(public_error(error));
            }
        }
        Ok(())
    }

    async fn chat_of(&self, id: &str, chat_id: &str) -> Result<(i32, types::Chat), String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let enums::Chat::Chat(chat) = functions::get_chat(td_chat_id, client_id)
            .await
            .map_err(public_error)?;
        Ok((client_id, chat))
    }

    async fn status_in(
        &self,
        chat: &types::Chat,
        client_id: i32,
    ) -> Result<ChatMemberStatus, String> {
        match &chat.r#type {
            ChatType::Supergroup(group) => {
                let enums::Supergroup::Supergroup(group) =
                    functions::get_supergroup(group.supergroup_id, client_id)
                        .await
                        .map_err(public_error)?;
                Ok(group.status)
            }
            ChatType::BasicGroup(group) => {
                let enums::BasicGroup::BasicGroup(group) =
                    functions::get_basic_group(group.basic_group_id, client_id)
                        .await
                        .map_err(public_error)?;
                Ok(group.status)
            }
            _ => Err("not a group or channel".into()),
        }
    }

    async fn member_from(
        &self,
        member: types::ChatMember,
        me: i64,
        names: &mut enrich::Names,
        client_id: i32,
    ) -> Member {
        let reference = sender_ref(&member.member_id);
        let mut found = Member {
            user: Sender {
                name: names.of(&reference, client_id).await,
                id: reference,
            },
            role: role_of(&member.status),
            tag: member.tag,
            online: false,
            photo: None,
            mini: None,
            own: false,
        };
        if let enums::MessageSender::User(user) = &member.member_id {
            found.own = user.user_id == me;
            if let Ok(enums::User::User(user)) = functions::get_user(user.user_id, client_id).await
            {
                found.online = matches!(user.status, enums::UserStatus::Online(_));
                found.mini = user
                    .profile_photo
                    .as_ref()
                    .and_then(|photo| photo.minithumbnail.as_ref())
                    .map(|mini| mini.data.clone());
                found.photo = user.profile_photo.map(|photo| photo.small.id);
            }
        }
        found
    }

    /// Who is in a group or channel. A channel shows its people to its
    /// admins only, and a group may hide them: the error says so.
    pub async fn members(
        &self,
        id: &str,
        chat_id: &str,
        filter: MemberFilter,
        query: &str,
        next: Option<&str>,
    ) -> Result<Roster, String> {
        let (client_id, chat) = self.chat_of(id, chat_id).await?;
        let me = self.me_id(client_id).await;
        let from = offset(next)?;
        let query = query.trim().to_owned();
        let mut names = enrich::Names::default();
        let mut members = Vec::new();
        match &chat.r#type {
            ChatType::Supergroup(group) => {
                use enums::SupergroupMembersFilter as F;
                let kind = match filter {
                    MemberFilter::All if query.is_empty() => F::Recent,
                    MemberFilter::All => F::Search(types::SupergroupMembersFilterSearch {
                        query: query.clone(),
                    }),
                    MemberFilter::Admins => F::Administrators,
                    MemberFilter::Restricted => {
                        F::Restricted(types::SupergroupMembersFilterRestricted {
                            query: query.clone(),
                        })
                    }
                    MemberFilter::Banned => F::Banned(types::SupergroupMembersFilterBanned {
                        query: query.clone(),
                    }),
                };
                let from = seconds(from);
                let enums::ChatMembers::ChatMembers(found) = functions::get_supergroup_members(
                    group.supergroup_id,
                    Some(kind),
                    from,
                    PAGE,
                    client_id,
                )
                .await
                .map_err(public_error)?;
                let (total, got) = (found.total_count, found.members.len() as i32);
                for member in found.members {
                    members.push(self.member_from(member, me, &mut names, client_id).await);
                }
                // Admins come whole: Telegram does not search among them.
                if filter == MemberFilter::Admins {
                    let query = query.to_lowercase();
                    members.retain(|member| wanted(member, filter, &query));
                }
                Ok(Roster {
                    members,
                    total,
                    next: (got > 0 && from + got < total).then(|| (from + got).to_string()),
                })
            }
            ChatType::BasicGroup(group) => {
                let enums::BasicGroupFullInfo::BasicGroupFullInfo(full) =
                    functions::get_basic_group_full_info(group.basic_group_id, client_id)
                        .await
                        .map_err(public_error)?;
                for member in full.members {
                    members.push(self.member_from(member, me, &mut names, client_id).await);
                }
                let query = query.to_lowercase();
                members.retain(|member| wanted(member, filter, &query));
                Ok(Roster {
                    total: members.len() as i32,
                    members,
                    next: None,
                })
            }
            _ => Err("not a group or channel".into()),
        }
    }

    pub async fn own_role(&self, id: &str, chat_id: &str) -> Result<Role, String> {
        let (client_id, chat) = self.chat_of(id, chat_id).await?;
        Ok(role_of(&self.status_in(&chat, client_id).await?))
    }

    pub async fn edit_rule(&self, id: &str, chat_id: &str) -> Result<EditRule, String> {
        let (client_id, chat) = self.chat_of(id, chat_id).await?;
        let status = self.status_in(&chat, client_id).await?;
        let changes = may(&status, AdminRight::ChangeInfo) || anyone_changes(&chat, &status);
        Ok(EditRule {
            title: changes,
            description: changes,
            // A basic group has none until it grows into a supergroup.
            public_name: matches!(chat.r#type, ChatType::Supergroup(_))
                && matches!(status, ChatMemberStatus::Creator(_)),
            photo: changes,
        })
    }

    pub async fn set_title(&self, id: &str, chat_id: &str, title: &str) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        functions::set_chat_title(chat_tdlib_id(id, chat_id)?, title.to_owned(), client_id)
            .await
            .map_err(public_error)
    }

    pub async fn invite_links(&self, id: &str, chat_id: &str) -> Result<Vec<InviteLink>, String> {
        let (client_id, chat) = self.chat_of(id, chat_id).await?;
        let me = self.me_id(client_id).await;
        let mut links = Vec::new();
        for ended in [false, true] {
            let enums::ChatInviteLinks::ChatInviteLinks(found) = functions::get_chat_invite_links(
                chat.id,
                me,
                ended,
                0,
                String::new(),
                100,
                client_id,
            )
            .await
            .map_err(public_error)?;
            links.extend(found.invite_links.into_iter().map(invite_of));
        }
        links.sort_by_key(|link| (link.ended, !link.main));
        Ok(links)
    }

    pub async fn make_link(
        &self,
        id: &str,
        chat_id: &str,
        rules: &LinkRules,
    ) -> Result<InviteLink, String> {
        let client_id = self.ready_client(id)?;
        let enums::ChatInviteLink::ChatInviteLink(link) = functions::create_chat_invite_link(
            chat_tdlib_id(id, chat_id)?,
            rules.name.clone(),
            seconds(rules.expires),
            rules.limit,
            rules.asks,
            client_id,
        )
        .await
        .map_err(public_error)?;
        Ok(invite_of(link))
    }

    pub async fn change_link(
        &self,
        id: &str,
        chat_id: &str,
        link: &str,
        rules: &LinkRules,
    ) -> Result<InviteLink, String> {
        let client_id = self.ready_client(id)?;
        let enums::ChatInviteLink::ChatInviteLink(link) = functions::edit_chat_invite_link(
            chat_tdlib_id(id, chat_id)?,
            link.to_owned(),
            rules.name.clone(),
            seconds(rules.expires),
            rules.limit,
            rules.asks,
            client_id,
        )
        .await
        .map_err(public_error)?;
        Ok(invite_of(link))
    }

    pub async fn end_link(&self, id: &str, chat_id: &str, link: &str) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        functions::revoke_chat_invite_link(chat_tdlib_id(id, chat_id)?, link.to_owned(), client_id)
            .await
            .map(drop)
            .map_err(public_error)
    }

    pub async fn join_asks(&self, id: &str, chat_id: &str) -> Result<Vec<JoinAsk>, String> {
        let client_id = self.ready_client(id)?;
        let enums::ChatJoinRequests::ChatJoinRequests(found) = functions::get_chat_join_requests(
            chat_tdlib_id(id, chat_id)?,
            String::new(),
            String::new(),
            None,
            100,
            client_id,
        )
        .await
        .map_err(public_error)?;
        let mut names = enrich::Names::default();
        let mut asks = Vec::new();
        for ask in found.requests {
            let reference = user_ref(ask.user_id);
            asks.push(JoinAsk {
                user: Sender {
                    name: names.of(&reference, client_id).await,
                    id: reference,
                },
                about: ask.bio,
                date: ask.date.into(),
            });
        }
        Ok(asks)
    }

    pub async fn answer_ask(
        &self,
        id: &str,
        chat_id: &str,
        user: &str,
        accept: bool,
    ) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        functions::process_chat_join_request(
            chat_tdlib_id(id, chat_id)?,
            person_id(user)?,
            accept,
            client_id,
        )
        .await
        .map_err(public_error)
    }

    pub async fn set_tag(
        &self,
        id: &str,
        chat_id: &str,
        user: &str,
        tag: &str,
    ) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        functions::set_chat_member_tag(
            chat_tdlib_id(id, chat_id)?,
            person_id(user)?,
            tag.to_owned(),
            client_id,
        )
        .await
        .map_err(public_error)
    }

    /// The last 48 hours, which is as far as Telegram keeps them.
    pub async fn admin_log(
        &self,
        id: &str,
        chat_id: &str,
        next: Option<&str>,
    ) -> Result<AdminLog, String> {
        let client_id = self.ready_client(id)?;
        let enums::ChatEvents::ChatEvents(found) = functions::get_chat_event_log(
            chat_tdlib_id(id, chat_id)?,
            String::new(),
            offset(next)?,
            PAGE,
            None,
            Vec::new(),
            client_id,
        )
        .await
        .map_err(public_error)?;
        let next = found
            .events
            .last()
            .filter(|_| found.events.len() as i32 >= PAGE)
            .map(|event| event.id.to_string());
        let mut names = enrich::Names::default();
        let mut actions = Vec::new();
        for event in found.events {
            let who = sender_ref(&event.member_id);
            let whom = match about(&event.action) {
                Some(whom) => names.of(&whom, client_id).await,
                None => String::new(),
            };
            actions.push(AdminAction {
                id: event.id.to_string(),
                date: event.date.into(),
                who: Sender {
                    name: names.of(&who, client_id).await,
                    id: who,
                },
                text: action_words(&event.action).replacen("{}", &whom, 1),
            });
        }
        Ok(AdminLog { actions, next })
    }

    pub async fn clear_rule(&self, id: &str, chat_id: &str) -> Result<ClearRule, String> {
        let (_, chat) = self.chat_of(id, chat_id).await?;
        Ok(ClearRule {
            own: chat.can_be_deleted_only_for_self,
            everyone: chat.can_be_deleted_for_all_users,
            // Telegram empties no supergroup or channel by days, and a small
            // group only for the account itself.
            days: matches!(chat.r#type, ChatType::Private(_) | ChatType::BasicGroup(_)),
            days_everyone: matches!(chat.r#type, ChatType::Private(_)),
        })
    }

    /// Clears a chat or some days of it, and keeps no copies of what goes:
    /// the person asked for it.
    pub async fn clear_history(
        &self,
        id: &str,
        chat_id: &str,
        from: i64,
        to: i64,
        everyone: bool,
    ) -> Result<(), String> {
        let (client_id, chat) = self.chat_of(id, chat_id).await?;
        let days = from != 0 || to != 0;
        self.shared
            .history
            .lock()
            .expect("history")
            .forget(client_id, chat.id, |date| {
                !days || (from..=to).contains(&i64::from(date))
            });
        if days {
            functions::delete_chat_messages_by_date(
                chat.id,
                seconds(from),
                seconds(to),
                everyone,
                client_id,
            )
            .await
        } else {
            functions::delete_chat_history(chat.id, false, everyone, client_id).await
        }
        .map_err(public_error)
    }

    async fn folder_in(&self, folder: i32, client_id: i32) -> Result<types::ChatFolder, String> {
        let enums::ChatFolder::ChatFolder(found) = functions::get_chat_folder(folder, client_id)
            .await
            .map_err(public_error)?;
        Ok(found)
    }

    pub async fn folder_rules(&self, id: &str, folder: i32) -> Result<FolderRules, String> {
        let client_id = self.ready_client(id)?;
        Ok(rules_of(id, &self.folder_in(folder, client_id).await?))
    }

    pub async fn save_folder(
        &self,
        id: &str,
        folder: Option<i32>,
        rules: &FolderRules,
    ) -> Result<i32, String> {
        let client_id = self.ready_client(id)?;
        let was = match folder {
            Some(folder) => Some(self.folder_in(folder, client_id).await?),
            None => None,
        };
        let now = folder_from(id, rules, was)?;
        let saved = match folder {
            Some(folder) => functions::edit_chat_folder(folder, now, client_id).await,
            None => functions::create_chat_folder(now, client_id).await,
        };
        let enums::ChatFolderInfo::ChatFolderInfo(info) = saved.map_err(public_error)?;
        Ok(info.id)
    }

    pub async fn delete_folder(&self, id: &str, folder: i32) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        functions::delete_chat_folder(folder, Vec::new(), client_id)
            .await
            .map_err(public_error)
    }

    pub async fn order_folders(&self, id: &str, folders: &[i32]) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let main = self.shared.told.main_list(client_id);
        functions::reorder_chat_folders(folders.to_vec(), main, client_id)
            .await
            .map_err(public_error)
    }

    /// The folder's link, made with every chat Telegram lets it share when
    /// it has none yet.
    pub async fn folder_link(&self, id: &str, folder: i32) -> Result<String, String> {
        let client_id = self.ready_client(id)?;
        if let Ok(enums::ChatFolderInviteLinks::ChatFolderInviteLinks(known)) =
            functions::get_chat_folder_invite_links(folder, client_id).await
        {
            if let Some(link) = known.invite_links.into_iter().next() {
                return Ok(link.invite_link);
            }
        }
        let enums::Chats::Chats(chats) =
            functions::get_chats_for_chat_folder_invite_link(folder, client_id)
                .await
                .map_err(public_error)?;
        if chats.chat_ids.is_empty() {
            return Err("There is no chat in this folder you can invite others to".into());
        }
        let mut tries = 1;
        loop {
            let made = functions::create_chat_folder_invite_link(
                folder,
                String::new(),
                chats.chat_ids.clone(),
                client_id,
            )
            .await;
            match made {
                Ok(enums::ChatFolderInviteLink::ChatFolderInviteLink(link)) => {
                    return Ok(link.invite_link)
                }
                Err(error) if folder_on_its_way(&error, tries) => {
                    tries += 1;
                    crate::rt::sleep(FOLDER_PAUSE).await;
                }
                Err(error) => return Err(public_error(error)),
            }
        }
    }

    async fn named_chats(&self, id: &str, chats: &[i64], client_id: i32) -> Vec<NamedChat> {
        let me = self.me_id(client_id).await;
        let mut named = Vec::new();
        for chat in chats {
            let Ok(enums::Chat::Chat(chat)) = functions::get_chat(*chat, client_id).await else {
                continue;
            };
            let members = match &chat.r#type {
                ChatType::Supergroup(group) => {
                    match functions::get_supergroup(group.supergroup_id, client_id).await {
                        Ok(enums::Supergroup::Supergroup(group)) => group.member_count,
                        Err(_) => 0,
                    }
                }
                ChatType::BasicGroup(group) => {
                    match functions::get_basic_group(group.basic_group_id, client_id).await {
                        Ok(enums::BasicGroup::BasicGroup(group)) => group.member_count,
                        Err(_) => 0,
                    }
                }
                _ => 0,
            };
            named.push(NamedChat {
                id: format!("{id}:{}", chat.id),
                kind: chat_kind(&chat.r#type, me),
                members,
                mini: chat
                    .photo
                    .as_ref()
                    .and_then(|photo| photo.minithumbnail.as_ref())
                    .map(|mini| mini.data.clone()),
                photo: chat.photo.as_ref().map(|photo| photo.small.id),
                title: chat.title,
            });
        }
        named
    }

    pub async fn common_groups(
        &self,
        id: &str,
        chat_id: &str,
        next: Option<&str>,
    ) -> Result<NamedChats, String> {
        let (client_id, chat) = self.chat_of(id, chat_id).await?;
        let user = other_in(&chat)?;
        let enums::Chats::Chats(found) =
            functions::get_groups_in_common(user, offset(next)?, PAGE, client_id)
                .await
                .map_err(public_error)?;
        Ok(NamedChats {
            chats: self.named_chats(id, &found.chat_ids, client_id).await,
            total: found.total_count,
            next: found
                .chat_ids
                .last()
                .filter(|_| found.chat_ids.len() as i32 >= PAGE)
                .map(ToString::to_string),
        })
    }

    pub async fn similar_channels(&self, id: &str, chat_id: &str) -> Result<NamedChats, String> {
        let (client_id, chat) = self.chat_of(id, chat_id).await?;
        let enums::Chats::Chats(found) = functions::get_chat_similar_chats(chat.id, client_id)
            .await
            .map_err(public_error)?;
        Ok(NamedChats {
            chats: self.named_chats(id, &found.chat_ids, client_id).await,
            total: found.total_count,
            next: None,
        })
    }

    pub async fn order_pinned(
        &self,
        id: &str,
        chat_ids: &[String],
        archived: bool,
    ) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let chats = chat_ids.iter().map(|chat| chat_tdlib_id(id, chat));
        let chats = chats.collect::<Result<Vec<i64>, String>>()?;
        let list = if archived {
            enums::ChatList::Archive
        } else {
            enums::ChatList::Main
        };
        functions::set_pinned_chats(list, chats, client_id)
            .await
            .map_err(public_error)
    }

    pub async fn topic_icons(&self, id: &str) -> Result<Vec<TopicIcon>, String> {
        let client_id = self.ready_client(id)?;
        let enums::Stickers::Stickers(found) = functions::get_forum_topic_default_icons(client_id)
            .await
            .map_err(public_error)?;
        let icon = |sticker: types::Sticker| match sticker.full_type {
            enums::StickerFullType::CustomEmoji(custom) => Some(TopicIcon {
                id: custom.custom_emoji_id.to_string(),
                emoji: sticker.emoji,
            }),
            _ => None,
        };
        Ok(found.stickers.into_iter().filter_map(icon).collect())
    }

    pub async fn edit_topic(
        &self,
        id: &str,
        chat_id: &str,
        topic_id: i32,
        name: &str,
        icon: Option<&str>,
    ) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let emoji = match icon {
            None | Some("") => 0,
            Some(icon) => icon.parse().map_err(|_| "no such icon".to_owned())?,
        };
        functions::edit_forum_topic(
            chat_tdlib_id(id, chat_id)?,
            topic_id,
            name.to_owned(),
            icon.is_some(),
            emoji,
            client_id,
        )
        .await
        .map_err(public_error)
    }

    pub async fn set_topic_closed(
        &self,
        id: &str,
        chat_id: &str,
        topic_id: i32,
        closed: bool,
    ) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let chat = chat_tdlib_id(id, chat_id)?;
        functions::toggle_forum_topic_is_closed(chat, topic_id, closed, client_id)
            .await
            .map_err(public_error)
    }

    pub async fn set_topic_pinned(
        &self,
        id: &str,
        chat_id: &str,
        topic_id: i32,
        pinned: bool,
    ) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let chat = chat_tdlib_id(id, chat_id)?;
        functions::toggle_forum_topic_is_pinned(chat, topic_id, pinned, client_id)
            .await
            .map_err(public_error)
    }

    pub async fn set_topic_muted(
        &self,
        id: &str,
        chat_id: &str,
        topic_id: i32,
        muted: bool,
    ) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let chat = chat_tdlib_id(id, chat_id)?;
        let enums::ForumTopic::ForumTopic(topic) =
            functions::get_forum_topic(chat, topic_id, client_id)
                .await
                .map_err(public_error)?;
        let settings = types::ChatNotificationSettings {
            use_default_mute_for: false,
            mute_for: if muted { super::actions::FOREVER } else { 0 },
            ..topic.notification_settings
        };
        functions::set_forum_topic_notification_settings(chat, topic_id, settings, client_id)
            .await
            .map_err(public_error)
    }
}

/// Test hooks for the network half (`scenarios/live-only/rooms.feature`):
/// what the app does not offer, but its test needs around what it does.
#[cfg(all(feature = "testing", not(target_os = "emscripten")))]
impl Client {
    /// The posts of a channel of the account's own carry their author's name
    /// from now on.
    pub async fn sign_test_posts(&self, id: &str, chat_id: &str) -> Result<(), String> {
        let (client_id, chat) = self.chat_of(id, chat_id).await?;
        let ChatType::Supergroup(channel) = &chat.r#type else {
            return Err("not a channel".into());
        };
        functions::toggle_supergroup_sign_messages(channel.supergroup_id, true, false, client_id)
            .await
            .map_err(public_error)
    }

    /// The name of the folder a link gives, and how many chats are in it.
    /// Nothing is joined or added.
    pub async fn read_test_folder_link(
        &self,
        id: &str,
        link: &str,
    ) -> Result<(String, usize), String> {
        let client_id = self.ready_client(id)?;
        let enums::ChatFolderInviteLinkInfo::ChatFolderInviteLinkInfo(info) =
            functions::check_chat_folder_invite_link(link.to_owned(), client_id)
                .await
                .map_err(public_error)?;
        Ok((
            info.chat_folder_info.name.text.text,
            info.missing_chat_ids.len() + info.added_chat_ids.len(),
        ))
    }

    pub async fn end_test_folder_link(
        &self,
        id: &str,
        folder: i32,
        link: &str,
    ) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        functions::delete_chat_folder_invite_link(folder, link.to_owned(), client_id)
            .await
            .map_err(public_error)
    }
}

/// The other person of a private chat.
fn other_in(chat: &types::Chat) -> Result<i64, String> {
    match &chat.r#type {
        ChatType::Private(private) => Ok(private.user_id),
        ChatType::Secret(secret) => Ok(secret.user_id),
        _ => Err("not a private chat".into()),
    }
}

/// How often a new folder's link is asked for, and the pause between.
const FOLDER_TRIES: u32 = 10;
const FOLDER_PAUSE: std::time::Duration = std::time::Duration::from_secs(1);

/// TDLib says a folder is made before it tells Telegram, which knows no such
/// folder for a moment. Any other error, a wait above all, is final.
fn folder_on_its_way(error: &types::Error, tries: u32) -> bool {
    error.message == "FILTER_ID_INVALID" && tries < FOLDER_TRIES
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_folder_not_known_yet_is_asked_for_again() {
        let error = |message: &str| types::Error {
            code: 400,
            message: message.to_owned(),
        };
        assert!(folder_on_its_way(&error("FILTER_ID_INVALID"), 1));
        assert!(!folder_on_its_way(
            &error("FILTER_ID_INVALID"),
            FOLDER_TRIES
        ));
        assert!(!folder_on_its_way(
            &error("Too Many Requests: retry after 3"),
            1
        ));
        assert!(!folder_on_its_way(&error("CHATLISTS_TOO_MUCH"), 1));
    }

    /// TDLib answers from what it kept and asks Telegram behind it.
    #[test]
    fn an_old_note_is_set_right() {
        let told = Told::default();
        // Nobody read it.
        assert!(!told.note_told(1, 20, "new"));
        told.asks_note(1, 20);
        assert_eq!(told.note_answered(1, 20, "old".into()), "old");
        assert!(!told.note_told(1, 20, "old"));
        assert!(told.note_told(1, 20, ""));
        assert!(!told.note_told(1, 20, ""));
        // Another account's note on the same person is its own.
        assert!(!told.note_told(2, 20, "theirs"));
        // Told before the answer is looked at: the answer is the older one.
        told.asks_note(1, 20);
        assert!(told.note_told(1, 20, "newest"));
        assert_eq!(told.note_answered(1, 20, "old".into()), "newest");
    }

    #[test]
    fn one_group_at_a_time_is_counted_and_only_that_is_closed() {
        let told = super::Told::default();
        // Never opened for this: open for another reason, it stays so.
        assert!(!told.counts_no_more(1, -5));
        assert_eq!(told.counts(1, -5), (true, None));
        // Asked again: it is open, and is not opened twice.
        assert_eq!(told.counts(1, -5), (false, None));
        assert_eq!(told.counts(2, -5), (true, None));
        assert_eq!(told.counts(1, -6), (true, Some(-5)));
        // The end of the first comes after the start of the next.
        assert!(!told.counts_no_more(1, -5));
        assert!(told.counts_no_more(1, -6));
        assert!(!told.counts_no_more(1, -6));
        // After an error, or closed: the next look opens it again.
        assert_eq!(told.counts(1, -6), (true, None));
        assert!(told.counts_no_more(2, -5));
    }

    #[test]
    fn only_a_group_is_opened_to_be_counted() {
        use super::{has_headcount, ChatType};
        let large = |is_channel| {
            ChatType::Supergroup(super::types::ChatTypeSupergroup {
                supergroup_id: 1,
                is_channel,
            })
        };
        assert!(has_headcount(&large(false)));
        assert!(!has_headcount(&large(true)));
        assert!(!has_headcount(&ChatType::Private(
            super::types::ChatTypePrivate { user_id: 1 }
        )));
    }

    #[test]
    fn only_the_chat_with_a_bot_is_a_bots() {
        let told = Told::default();
        told.0.lock().expect("told").bots.insert(5);
        let private = |user_id| ChatType::Private(types::ChatTypePrivate { user_id });
        assert!(told.bot(&private(5)));
        assert!(!told.bot(&private(6)));
        assert!(!told.bot(&ChatType::BasicGroup(types::ChatTypeBasicGroup {
            basic_group_id: 5
        })));
    }

    #[test]
    fn a_warning_comes_before_any_other_badge() {
        let status = |verified, scam, fake| types::VerificationStatus {
            is_verified: verified,
            is_scam: scam,
            is_fake: fake,
            bot_verification_icon_custom_emoji_id: 0,
        };
        let badge = |status: types::VerificationStatus, premium| badge_of(Some(&status), premium);
        assert_eq!(badge(status(true, true, false), true), Some(Badge::Scam));
        assert_eq!(badge(status(true, false, true), true), Some(Badge::Fake));
        assert_eq!(
            badge(status(true, false, false), true),
            Some(Badge::Verified)
        );
        assert_eq!(badge_of(None, true), Some(Badge::Premium));
        assert_eq!(badge_of(None, false), None);
    }

    #[test]
    fn a_changed_folder_keeps_what_the_page_does_not_show() {
        let was = types::ChatFolder {
            name: types::ChatFolderName {
                text: types::FormattedText {
                    text: "Work".into(),
                    entities: Vec::new(),
                },
                animate_custom_emoji: true,
            },
            icon: None,
            color_id: 3,
            is_shareable: true,
            pinned_chat_ids: vec![-5, -6],
            included_chat_ids: vec![-7],
            excluded_chat_ids: Vec::new(),
            exclude_muted: false,
            exclude_read: false,
            exclude_archived: false,
            include_contacts: false,
            include_non_contacts: false,
            include_bots: false,
            include_groups: false,
            include_channels: true,
        };
        let mut rules = rules_of("a", &was);
        assert_eq!(rules.chats, ["a:-5", "a:-6", "a:-7"]);
        assert!(rules.channels);
        // Unchanged, it is as it was.
        assert_eq!(
            folder_from("a", &rules, Some(was.clone())).expect("folder"),
            was
        );
        rules.chats = vec!["a:-6".into(), "a:-9".into()];
        rules.title = "Jobs".into();
        let now = folder_from("a", &rules, Some(was)).expect("folder");
        assert_eq!(now.pinned_chat_ids, [-6]);
        assert_eq!(now.included_chat_ids, [-9]);
        assert_eq!((now.color_id, now.is_shareable), (3, true));
        assert_eq!(now.name.text.text, "Jobs");
        assert!(folder_from("b", &rules, None).is_err(), "another account's");
    }

    #[test]
    fn the_log_says_what_was_done_to_whom() {
        let member = || {
            ChatMemberStatus::Member(types::ChatMemberStatusMember {
                member_until_date: 0,
            })
        };
        let banned = ChatMemberStatus::Banned(types::ChatMemberStatusBanned {
            banned_until_date: 0,
        });
        let action = ChatEventAction::ChatEventMemberRestricted(types::ChatEventMemberRestricted {
            member_id: enums::MessageSender::User(types::MessageSenderUser { user_id: 7 }),
            old_status: member(),
            new_status: banned,
        });
        assert_eq!(about(&action).as_deref(), Some("user:7"));
        assert_eq!(action_words(&action), "banned {}");
        let slow =
            ChatEventAction::ChatEventSlowModeDelayChanged(types::ChatEventSlowModeDelayChanged {
                old_slow_mode_delay: 0,
                new_slow_mode_delay: 60,
            });
        assert_eq!(action_words(&slow), "set slow mode to 1 minute");
    }
}
