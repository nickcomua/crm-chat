//! What the account may write in a chat, and running a group or channel.
//!
//! TDLib tells of every group and channel before anything in it
//! (`updateSupergroup`, `updateBasicGroup`): what this account is in it is
//! kept here, so that a chat's row can say at once that nothing can be
//! written there. The rest (which kinds are refused, slow mode's wait) is
//! asked when the page opens the chat.

use std::collections::HashMap;
use std::time::Duration;

use crm_chat_core::{AdminRight, Closed, GroupRules, LiveEvent, MemberRight, Role, WriteRule};
use tdlib_rs::enums::{self, BlockList, ChatMemberStatus, ChatType, Update};
use tdlib_rs::{functions, types};

use super::threads::Thread;
use super::{
    chat_kind, chat_row, chat_tdlib_id, public_error, ChatKind, ChatPreview, Client, Shared,
};

/// What this account is in one group or channel.
#[derive(Debug, Clone, PartialEq)]
struct Standing {
    status: ChatMemberStatus,
    /// A channel, or a group only admins write in.
    broadcast: bool,
    slow: bool,
    /// The group goes on (a basic group may have ended).
    active: bool,
}

/// By client, then by the group's own id: supergroups and channels, and
/// basic groups.
#[derive(Default)]
pub(crate) struct Standings {
    supergroups: HashMap<(i32, i64), Standing>,
    basic: HashMap<(i32, i64), Standing>,
}

/// The chat of a supergroup or channel.
pub(crate) fn supergroup_chat(id: i64) -> i64 {
    -1_000_000_000_000 - id
}

fn of_supergroup(group: &types::Supergroup) -> Standing {
    Standing {
        status: group.status.clone(),
        broadcast: group.is_channel || group.is_broadcast_group,
        slow: group.is_slow_mode_enabled,
        active: true,
    }
}

fn of_basic(group: &types::BasicGroup) -> Standing {
    Standing {
        status: group.status.clone(),
        broadcast: false,
        slow: false,
        active: group.is_active,
    }
}

impl Standings {
    fn of(&self, client_id: i32, chat_type: &ChatType) -> Option<&Standing> {
        match chat_type {
            ChatType::Supergroup(group) => self.supergroups.get(&(client_id, group.supergroup_id)),
            ChatType::BasicGroup(group) => self.basic.get(&(client_id, group.basic_group_id)),
            ChatType::Private(_) | ChatType::Secret(_) => None,
        }
    }

    /// Keeps what an update says; answers the chat whose rights it changed.
    /// The first word of a group changes nothing: its row comes after it.
    fn take(&mut self, client_id: i32, update: &Update) -> Option<i64> {
        match update {
            Update::Supergroup(update) => {
                let group = &update.supergroup;
                keep(
                    &mut self.supergroups,
                    (client_id, group.id),
                    of_supergroup(group),
                )
                .then(|| supergroup_chat(group.id))
            }
            Update::BasicGroup(update) => {
                let group = &update.basic_group;
                keep(&mut self.basic, (client_id, group.id), of_basic(group)).then_some(-group.id)
            }
            _ => None,
        }
    }
}

/// Keeps a group's standing; whether another one was known.
fn keep(known: &mut HashMap<(i32, i64), Standing>, group: (i32, i64), now: Standing) -> bool {
    let changed = known.get(&group).is_some_and(|was| *was != now);
    known.insert(group, now);
    changed
}

/// Keeps what an update says of the account's rights. Answers the chat
/// whose row they changed, and whether the page must ask for them again.
pub(crate) fn record(shared: &Shared, client_id: i32, update: &Update) -> Option<i64> {
    match update {
        Update::ChatPermissions(update) => Some(update.chat_id),
        Update::ChatBlockList(update) => Some(update.chat_id),
        // Slow mode's wait began anew.
        Update::SupergroupFullInfo(update) => {
            let info = &update.supergroup_full_info;
            (info.slow_mode_delay_expires_in > 0.0).then(|| supergroup_chat(update.supergroup_id))
        }
        update => shared
            .standings
            .lock()
            .expect("standings")
            .take(client_id, update),
    }
}

/// `LiveEvent::Rules` for the chat.
pub(crate) fn event(account: &str, chat_id: i64) -> LiveEvent {
    LiveEvent::Rules {
        chat_id: format!("{account}:{chat_id}"),
    }
}

/// The kinds a chat's permissions leave out.
fn refused(may: &types::ChatPermissions) -> Vec<MemberRight> {
    let kinds = [
        (MemberRight::Text, may.can_send_basic_messages),
        (MemberRight::Photos, may.can_send_photos),
        (MemberRight::Videos, may.can_send_videos),
        (MemberRight::Files, may.can_send_documents),
        (MemberRight::Music, may.can_send_audios),
        (MemberRight::Voice, may.can_send_voice_notes),
        (MemberRight::RoundVideo, may.can_send_video_notes),
        (MemberRight::Stickers, may.can_send_other_messages),
        (MemberRight::Polls, may.can_send_polls),
        (MemberRight::Links, may.can_add_link_previews),
        (MemberRight::Invite, may.can_invite_users),
        (MemberRight::Pin, may.can_pin_messages),
        (MemberRight::ChangeInfo, may.can_change_info),
        (MemberRight::Topics, may.can_create_topics),
    ];
    let refused = kinds.into_iter().filter(|(_, may)| !may);
    refused.map(|(kind, _)| kind).collect()
}

/// `was` with exactly `refused` taken out.
fn permissions(was: &types::ChatPermissions, refused: &[MemberRight]) -> types::ChatPermissions {
    let may = |kind: MemberRight| !refused.contains(&kind);
    types::ChatPermissions {
        can_send_basic_messages: may(MemberRight::Text),
        can_send_audios: may(MemberRight::Music),
        can_send_documents: may(MemberRight::Files),
        can_send_photos: may(MemberRight::Photos),
        can_send_videos: may(MemberRight::Videos),
        can_send_video_notes: may(MemberRight::RoundVideo),
        can_send_voice_notes: may(MemberRight::Voice),
        can_send_polls: may(MemberRight::Polls),
        can_send_other_messages: may(MemberRight::Stickers),
        can_add_link_previews: may(MemberRight::Links),
        can_invite_users: may(MemberRight::Invite),
        can_pin_messages: may(MemberRight::Pin),
        can_change_info: may(MemberRight::ChangeInfo),
        can_create_topics: may(MemberRight::Topics),
        ..was.clone()
    }
}

/// What an admin's rights let them do.
fn given(may: &types::ChatAdministratorRights) -> Vec<AdminRight> {
    let rights = [
        (AdminRight::ChangeInfo, may.can_change_info),
        (AdminRight::Post, may.can_post_messages),
        (AdminRight::EditPosts, may.can_edit_messages),
        (AdminRight::DeleteMessages, may.can_delete_messages),
        (AdminRight::Invite, may.can_invite_users),
        (AdminRight::Ban, may.can_restrict_members),
        (AdminRight::Pin, may.can_pin_messages),
        (AdminRight::Topics, may.can_manage_topics),
        (AdminRight::AddAdmins, may.can_promote_members),
        (AdminRight::Calls, may.can_manage_video_chats),
        (AdminRight::Stories, may.can_post_stories),
        (AdminRight::Tags, may.can_manage_tags),
        (AdminRight::Anonymous, may.is_anonymous),
    ];
    let given = rights.into_iter().filter(|(_, may)| *may);
    given.map(|(right, _)| right).collect()
}

/// What Telegram says someone is in a chat.
pub(crate) fn role_of(status: &ChatMemberStatus) -> Role {
    match status {
        ChatMemberStatus::Creator(_) => Role::Owner,
        ChatMemberStatus::Administrator(admin) => Role::Admin {
            rights: given(&admin.rights),
        },
        ChatMemberStatus::Member(_) => Role::Member,
        ChatMemberStatus::Restricted(limited) if limited.is_member => Role::Restricted {
            refused: refused(&limited.permissions),
            until: limited.restricted_until_date.into(),
        },
        ChatMemberStatus::Banned(banned) => Role::Banned {
            until: banned.banned_until_date.into(),
        },
        ChatMemberStatus::Restricted(_) | ChatMemberStatus::Left => Role::Left,
    }
}

fn admin_rights(channel: bool, given: &[AdminRight]) -> types::ChatAdministratorRights {
    let may = |right: AdminRight| given.contains(&right);
    let stories = may(AdminRight::Stories);
    types::ChatAdministratorRights {
        can_manage_chat: true,
        can_change_info: may(AdminRight::ChangeInfo),
        can_post_messages: channel && may(AdminRight::Post),
        can_edit_messages: channel && may(AdminRight::EditPosts),
        can_delete_messages: may(AdminRight::DeleteMessages),
        can_invite_users: may(AdminRight::Invite),
        can_restrict_members: may(AdminRight::Ban),
        can_pin_messages: !channel && may(AdminRight::Pin),
        can_manage_topics: !channel && may(AdminRight::Topics),
        can_promote_members: may(AdminRight::AddAdmins),
        can_manage_video_chats: may(AdminRight::Calls),
        can_post_stories: stories,
        can_edit_stories: stories,
        can_delete_stories: stories,
        can_manage_tags: !channel && may(AdminRight::Tags),
        is_anonymous: !channel && may(AdminRight::Anonymous),
        ..types::ChatAdministratorRights::default()
    }
}

/// What the account may write in a chat, as far as its row knows: slow
/// mode's wait is not in it.
fn rule_of(
    chat_type: &ChatType,
    everyone: &types::ChatPermissions,
    blocked: bool,
    standing: Option<&Standing>,
) -> WriteRule {
    let closed = |why: Closed| WriteRule {
        closed: Some(why),
        ..WriteRule::default()
    };
    if blocked {
        return closed(Closed::Blocked);
    }
    let everyone = refused(everyone);
    let Some(standing) = standing else {
        // A private chat, whose permissions are the other side's.
        return WriteRule::default();
    };
    if !standing.active {
        return closed(Closed::NotMember);
    }
    match &standing.status {
        ChatMemberStatus::Creator(_) => WriteRule::default(),
        ChatMemberStatus::Administrator(admin) => {
            if standing.broadcast && !admin.rights.can_post_messages && is_channel(chat_type) {
                closed(Closed::AdminsOnly)
            } else {
                WriteRule::default()
            }
        }
        _ if standing.broadcast => closed(Closed::AdminsOnly),
        ChatMemberStatus::Banned(_) => closed(Closed::NotMember),
        ChatMemberStatus::Left if matches!(chat_type, ChatType::BasicGroup(_)) => {
            closed(Closed::NotMember)
        }
        ChatMemberStatus::Restricted(own) => WriteRule::of(&everyone, &refused(&own.permissions)),
        ChatMemberStatus::Member(_) | ChatMemberStatus::Left => WriteRule::of(&everyone, &[]),
    }
}

fn is_channel(chat_type: &ChatType) -> bool {
    matches!(chat_type, ChatType::Supergroup(group) if group.is_channel)
}

/// [`rule_of`] a chat as TDLib has it.
fn rule_in(chat: &types::Chat, standing: Option<&Standing>) -> WriteRule {
    let blocked = matches!(chat.block_list, Some(BlockList::Main));
    rule_of(&chat.r#type, &chat.permissions, blocked, standing)
}

/// How long the rest of a rule waits for the group's full info, which has no
/// answer without a network.
const FULL_INFO: Duration = Duration::from_secs(5);

/// The supergroup in which someone of this status may have to wait between
/// messages.
fn may_be_slow(chat_type: &ChatType, status: &ChatMemberStatus) -> Option<i64> {
    match chat_type {
        ChatType::Supergroup(group) if !group.is_channel && slowed(status) => {
            Some(group.supergroup_id)
        }
        _ => None,
    }
}

/// Whether slow mode binds someone of this status.
fn slowed(status: &ChatMemberStatus) -> bool {
    !matches!(
        status,
        ChatMemberStatus::Creator(_) | ChatMemberStatus::Administrator(_)
    )
}

/// The chat as a list row, with what the account may write in it.
pub(crate) fn row(
    shared: &Shared,
    client_id: i32,
    account: &str,
    chat: types::Chat,
    me: i64,
) -> ChatPreview {
    let closed = {
        let standings = shared.standings.lock().expect("standings");
        rule_in(&chat, standings.of(client_id, &chat.r#type)).closed
    };
    let words = crate::service::row_words(shared, &chat, me);
    let by = match &chat.last_message {
        Some(last) if words.is_none() => {
            let kind = crate::chat_kind(&chat.r#type, me);
            ChatPreview::by(&kind, last.is_outgoing, || {
                crate::service::name_in(shared, &chat, &last.sender_id)
            })
        }
        _ => None,
    };
    let by_id = match &chat.last_message {
        Some(last) if by.is_some() => {
            let kind = crate::chat_kind(&chat.r#type, me);
            ChatPreview::by_id(&kind, last.is_outgoing, || {
                crate::sender_ref(&last.sender_id)
            })
        }
        _ => String::new(),
    };
    let badge = (chat_kind(&chat.r#type, me) != ChatKind::Saved)
        .then(|| shared.told.badge(&chat.r#type, chat.id))
        .flatten();
    let bot = shared.told.bot(&chat.r#type);
    let (chat_id, raw) = (chat.id, chat.unread_count.max(0));
    let row = chat_row(account, chat, me);
    let (unread, unread_at_least) = if row.forum {
        shared.forums.row(client_id, chat_id, raw)
    } else {
        (raw, false)
    };
    ChatPreview {
        unread,
        unread_at_least,
        closed,
        badge,
        bot,
        label: words.is_some() || row.label,
        text: words.unwrap_or(row.text),
        by,
        by_id,
        ..row
    }
}

/// Telegram's word on a private chat, where it is no: from what this
/// client knows, without asking the server.
async fn private_closed(user_id: i64, client_id: i32) -> Option<Closed> {
    use enums::CanSendMessageToUserResult as Answer;
    match functions::can_send_message_to_user(user_id, true, client_id).await {
        Ok(Answer::UserIsDeleted) => Some(Closed::Gone),
        Ok(Answer::UserRestrictsNewChats) => Some(Closed::ContactsOnly),
        _ => None,
    }
}

fn user_sender(user: &str) -> Result<enums::MessageSender, String> {
    let user_id = crate::places::user_id(user)
        .or_else(|| user.parse().ok())
        .ok_or_else(|| format!("{user} is not a Telegram user id"))?;
    Ok(enums::MessageSender::User(types::MessageSenderUser {
        user_id,
    }))
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64)
}

impl Client {
    /// What the account may write in a chat now. A topic may be closed; a
    /// comment thread goes by its group.
    pub async fn write_rule(&self, id: &str, chat_id: &str) -> Result<WriteRule, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let enums::Chat::Chat(chat) = functions::get_chat(td_chat_id, client_id)
            .await
            .map_err(public_error)?;
        let standing = {
            let standings = self.shared.standings.lock().expect("standings");
            standings.of(client_id, &chat.r#type).cloned()
        };
        let mut rule = rule_in(&chat, standing.as_ref());
        if rule.closed.is_some() {
            return Ok(rule);
        }
        if let ChatType::Private(private) = &chat.r#type {
            rule.closed = private_closed(private.user_id, client_id).await;
        }
        let Some(standing) = standing else {
            return Ok(rule);
        };
        if let Some(Thread::Topic(topic)) = Thread::of(chat_id) {
            let manages = match &standing.status {
                ChatMemberStatus::Creator(_) => true,
                ChatMemberStatus::Administrator(admin) => admin.rights.can_manage_topics,
                _ => false,
            };
            if let Ok(enums::ForumTopic::ForumTopic(topic)) =
                functions::get_forum_topic(td_chat_id, topic, client_id).await
            {
                if topic.info.is_closed && !manages && !topic.info.is_outgoing {
                    rule.closed = Some(Closed::TopicClosed);
                }
            }
        }
        if let Some(group) = may_be_slow(&chat.r#type, &standing.status) {
            // Not only where TDLib has the group down as slow: it may not
            // have heard yet, and this is what tells it.
            let asked = functions::get_supergroup_full_info(group, client_id);
            if let Ok(Ok(enums::SupergroupFullInfo::SupergroupFullInfo(info))) =
                crate::rt::timeout(FULL_INFO, asked).await
            {
                rule.slow = info.slow_mode_delay;
                if info.slow_mode_delay_expires_in > 0.0 {
                    rule.next_at = now() + info.slow_mode_delay_expires_in.ceil() as i64;
                }
            }
        }
        Ok(rule)
    }

    /// Makes someone an admin, a plain member, limited, banned or removed
    /// (`setChatMemberStatus`).
    pub async fn set_role(
        &self,
        id: &str,
        chat_id: &str,
        user: &str,
        role: Role,
    ) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let member = user_sender(user)?;
        let enums::Chat::Chat(chat) = functions::get_chat(td_chat_id, client_id)
            .await
            .map_err(public_error)?;
        let until = |seconds: i64| i32::try_from(seconds).unwrap_or(0);
        let status = match role {
            Role::Owner => return Err("Telegram gives a chat to another owner elsewhere".into()),
            Role::Admin { rights } => {
                ChatMemberStatus::Administrator(types::ChatMemberStatusAdministrator {
                    can_be_edited: true,
                    rights: admin_rights(is_channel(&chat.r#type), &rights),
                })
            }
            Role::Member => ChatMemberStatus::Member(types::ChatMemberStatusMember {
                member_until_date: 0,
            }),
            Role::Restricted {
                refused,
                until: end,
            } => ChatMemberStatus::Restricted(types::ChatMemberStatusRestricted {
                is_member: true,
                restricted_until_date: until(end),
                permissions: permissions(&chat.permissions, &refused),
            }),
            Role::Banned { until: end } => {
                ChatMemberStatus::Banned(types::ChatMemberStatusBanned {
                    banned_until_date: until(end),
                })
            }
            Role::Left => ChatMemberStatus::Left,
        };
        functions::set_chat_member_status(td_chat_id, member, status, client_id)
            .await
            .map_err(public_error)
    }

    /// What plain members may not do (`setChatPermissions`).
    pub async fn set_refused(
        &self,
        id: &str,
        chat_id: &str,
        refused: &[MemberRight],
    ) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let enums::Chat::Chat(chat) = functions::get_chat(td_chat_id, client_id)
            .await
            .map_err(public_error)?;
        let may = permissions(&chat.permissions, refused);
        functions::set_chat_permissions(td_chat_id, may, client_id)
            .await
            .map_err(public_error)
    }

    /// What plain members may not do, and slow mode.
    pub async fn group_rules(&self, id: &str, chat_id: &str) -> Result<GroupRules, String> {
        let client_id = self.ready_client(id)?;
        let enums::Chat::Chat(chat) = functions::get_chat(chat_tdlib_id(id, chat_id)?, client_id)
            .await
            .map_err(public_error)?;
        let slow = match &chat.r#type {
            ChatType::Supergroup(group) if !group.is_channel => {
                let enums::SupergroupFullInfo::SupergroupFullInfo(info) =
                    functions::get_supergroup_full_info(group.supergroup_id, client_id)
                        .await
                        .map_err(public_error)?;
                info.slow_mode_delay
            }
            _ => 0,
        };
        Ok(GroupRules {
            refused: refused(&chat.permissions),
            slow,
            choices: Vec::new(),
        })
    }

    /// Slow mode (`setChatSlowModeDelay`). Only a supergroup has it, so a
    /// basic group becomes one first, as in Telegram's apps: its chat ends
    /// and goes on as another.
    pub async fn set_slow_mode(&self, id: &str, chat_id: &str, seconds: i32) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let mut td_chat_id = chat_tdlib_id(id, chat_id)?;
        let enums::Chat::Chat(chat) = functions::get_chat(td_chat_id, client_id)
            .await
            .map_err(public_error)?;
        if matches!(chat.r#type, ChatType::BasicGroup(_)) {
            if seconds == 0 {
                return Ok(());
            }
            let enums::Chat::Chat(grown) =
                functions::upgrade_basic_group_chat_to_supergroup_chat(td_chat_id, client_id)
                    .await
                    .map_err(public_error)?;
            td_chat_id = grown.id;
        }
        functions::set_chat_slow_mode_delay(td_chat_id, seconds, client_id)
            .await
            .map_err(public_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn everything() -> types::ChatPermissions {
        permissions(&types::ChatPermissions::default(), &[])
    }

    fn standing(status: ChatMemberStatus, broadcast: bool) -> Standing {
        Standing {
            status,
            broadcast,
            slow: false,
            active: true,
        }
    }

    fn admin(rights: &[AdminRight]) -> ChatMemberStatus {
        ChatMemberStatus::Administrator(types::ChatMemberStatusAdministrator {
            can_be_edited: false,
            rights: admin_rights(true, rights),
        })
    }

    fn supergroup(is_channel: bool) -> ChatType {
        ChatType::Supergroup(types::ChatTypeSupergroup {
            supergroup_id: 7,
            is_channel,
        })
    }

    const MEMBER: ChatMemberStatus = ChatMemberStatus::Member(types::ChatMemberStatusMember {
        member_until_date: 0,
    });

    #[test]
    fn an_admins_rights_read_back_as_given() {
        let rights = vec![AdminRight::Invite, AdminRight::Pin, AdminRight::Tags];
        let status = ChatMemberStatus::Administrator(types::ChatMemberStatusAdministrator {
            can_be_edited: true,
            rights: admin_rights(false, &rights),
        });
        assert_eq!(role_of(&status), Role::Admin { rights });
        assert_eq!(role_of(&MEMBER), Role::Member);
    }

    #[test]
    fn only_the_right_to_post_opens_a_channel() {
        let closed = |status| {
            let standing = standing(status, true);
            rule_of(&supergroup(true), &everything(), false, Some(&standing)).closed
        };
        assert_eq!(closed(MEMBER), Some(Closed::AdminsOnly));
        assert_eq!(closed(ChatMemberStatus::Left), Some(Closed::AdminsOnly));
        assert_eq!(closed(admin(&[AdminRight::Pin])), Some(Closed::AdminsOnly));
        assert_eq!(closed(admin(&[AdminRight::Post])), None);
        let creator = ChatMemberStatus::Creator(types::ChatMemberStatusCreator {
            is_anonymous: false,
            is_member: true,
        });
        assert_eq!(closed(creator), None);
    }

    #[test]
    fn a_groups_and_ones_own_limits_add_up() {
        let quiet = permissions(&everything(), &[MemberRight::Voice]);
        let group = |may: &types::ChatPermissions, status| {
            rule_of(
                &supergroup(false),
                may,
                false,
                Some(&standing(status, false)),
            )
        };
        let rule = group(&quiet, MEMBER);
        assert_eq!(
            (rule.closed, rule.refused),
            (None, vec![MemberRight::Voice])
        );
        let restricted = |refused: &[MemberRight]| {
            ChatMemberStatus::Restricted(types::ChatMemberStatusRestricted {
                is_member: true,
                restricted_until_date: 0,
                permissions: permissions(&everything(), refused),
            })
        };
        let own = restricted(&[MemberRight::Text]);
        let rule = group(&quiet, own);
        assert_eq!(rule.refused, [MemberRight::Text, MemberRight::Voice]);
        let own = restricted(&MemberRight::SENDING);
        let rule = group(&quiet, own);
        assert_eq!(rule.closed, Some(Closed::Restricted));
        // An admin is bound by none of it.
        let rule = group(&quiet, admin(&[]));
        assert_eq!(rule, WriteRule::default());
        let shut = permissions(&everything(), &MemberRight::SENDING);
        let rule = group(&shut, MEMBER);
        assert_eq!(rule.closed, Some(Closed::AdminsOnly));
    }

    #[test]
    fn a_blocked_person_and_an_ended_group_take_nothing() {
        let private = ChatType::Private(types::ChatTypePrivate { user_id: 7 });
        let rule = |blocked| rule_of(&private, &everything(), blocked, None);
        assert_eq!(rule(true).closed, Some(Closed::Blocked));
        assert_eq!(rule(false), WriteRule::default());
        let ended = Standing {
            active: false,
            ..standing(MEMBER, false)
        };
        let rule = rule_of(&supergroup(false), &everything(), false, Some(&ended));
        assert_eq!(rule.closed, Some(Closed::NotMember));
    }

    #[test]
    fn a_change_of_standing_is_told_once() {
        let mut known = HashMap::new();
        let member = || standing(MEMBER, true);
        let posts = || standing(admin(&[AdminRight::Post]), true);
        assert!(!keep(&mut known, (1, 7), member()));
        assert!(!keep(&mut known, (1, 7), member()));
        assert!(keep(&mut known, (1, 7), posts()));
        assert!(!keep(&mut known, (1, 7), posts()));
        // Another account's own standing is its own.
        assert!(!keep(&mut known, (2, 7), posts()));
        assert_eq!(supergroup_chat(7), -1_000_000_000_007);
    }

    #[test]
    fn a_plain_member_of_any_supergroup_may_have_to_wait() {
        let of = |is_channel| {
            ChatType::Supergroup(types::ChatTypeSupergroup {
                supergroup_id: 7,
                is_channel,
            })
        };
        let member = ChatMemberStatus::Member(types::ChatMemberStatusMember::default());
        let admin = ChatMemberStatus::Administrator(Default::default());
        assert_eq!(may_be_slow(&of(false), &member), Some(7));
        assert_eq!(may_be_slow(&of(false), &admin), None);
        assert_eq!(may_be_slow(&of(true), &member), None);
        let small = ChatType::BasicGroup(types::ChatTypeBasicGroup { basic_group_id: 7 });
        assert_eq!(may_be_slow(&small, &member), None);
    }
}
