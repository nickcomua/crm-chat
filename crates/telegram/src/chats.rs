//! A chat's own menu: "Delete chat", which deletes or leaves it as
//! Telegram's apps do for each kind of chat, and the auto-delete timer for
//! its new messages.

use tdlib_rs::enums::{self, ChatMemberStatus, ChatType};
use tdlib_rs::functions;

use super::{chat_tdlib_id, public_error, Chat, ChatKind, Client};

/// What Telegram's "Delete chat" does to a chat of each type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Removal {
    /// A private chat (Saved Messages too): its history goes and it leaves
    /// the list.
    History,
    /// A secret chat: closed, then as a private chat.
    Secret(i32),
    /// A basic group: left, then as a private chat ("Delete and leave").
    LeaveAndDelete(i64),
    /// A supergroup or channel: left.
    Leave,
}

fn removal(chat_type: &ChatType) -> Removal {
    match chat_type {
        ChatType::Private(_) => Removal::History,
        ChatType::Secret(secret) => Removal::Secret(secret.secret_chat_id),
        ChatType::BasicGroup(group) => Removal::LeaveAndDelete(group.basic_group_id),
        ChatType::Supergroup(_) => Removal::Leave,
    }
}

/// Whether the account is still in the chat (and so has it to leave).
pub(crate) fn is_member(status: &ChatMemberStatus) -> bool {
    match status {
        ChatMemberStatus::Creator(creator) => creator.is_member,
        ChatMemberStatus::Administrator(_) | ChatMemberStatus::Member(_) => true,
        ChatMemberStatus::Restricted(restricted) => restricted.is_member,
        ChatMemberStatus::Left | ChatMemberStatus::Banned(_) => false,
    }
}

/// `deleteChatHistory` that also takes the chat off every list.
async fn delete_history(td_chat_id: i64, revoke: bool, client_id: i32) -> Result<(), String> {
    functions::delete_chat_history(td_chat_id, true, revoke, client_id)
        .await
        .map_err(public_error)
}

impl Client {
    /// Telegram's "Delete chat": a private or secret chat loses its history
    /// (for the other side too with `revoke`, where Telegram allows it) and
    /// leaves the list; a basic group is left and then removed the same
    /// way; a supergroup or channel is left.
    pub async fn delete_chat(&self, id: &str, chat_id: &str, revoke: bool) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let enums::Chat::Chat(chat) = functions::get_chat(td_chat_id, client_id)
            .await
            .map_err(public_error)?;
        match removal(&chat.r#type) {
            Removal::History => {
                delete_history(
                    td_chat_id,
                    revoke && chat.can_be_deleted_for_all_users,
                    client_id,
                )
                .await
            }
            Removal::Secret(secret_chat_id) => {
                // The other side may have closed it already; the history
                // goes either way. TDLib deletes an open secret chat only
                // for both sides, a closed one only for this one, and with
                // `revoke` falls back to the latter itself.
                let _ = functions::close_secret_chat(secret_chat_id, client_id).await;
                delete_history(td_chat_id, true, client_id).await
            }
            Removal::LeaveAndDelete(basic_group_id) => {
                // A group the account was removed from is only taken off
                // the list.
                let member = match functions::get_basic_group(basic_group_id, client_id).await {
                    Ok(enums::BasicGroup::BasicGroup(group)) => is_member(&group.status),
                    Err(_) => true,
                };
                if member {
                    functions::leave_chat(td_chat_id, client_id)
                        .await
                        .map_err(public_error)?;
                }
                delete_history(td_chat_id, false, client_id).await
            }
            Removal::Leave => {
                // Its owner deleting it for everyone takes it down; leaving
                // would leave it without an owner.
                if let (true, enums::ChatType::Supergroup(supergroup)) = (revoke, &chat.r#type) {
                    if let Ok(enums::Supergroup::Supergroup(found)) =
                        functions::get_supergroup(supergroup.supergroup_id, client_id).await
                    {
                        if matches!(found.status, enums::ChatMemberStatus::Creator(_)) {
                            return functions::delete_chat(td_chat_id, client_id)
                                .await
                                .map_err(public_error);
                        }
                    }
                }
                functions::leave_chat(td_chat_id, client_id)
                    .await
                    .map_err(public_error)
            }
        }
    }

    /// Sets how long after sending new messages in a chat are deleted
    /// (`setChatMessageAutoDeleteTime`); 0 turns it off. Telegram's menu
    /// offers a day, a week and a month (31 days).
    pub async fn set_auto_delete(
        &self,
        id: &str,
        chat_id: &str,
        seconds: i32,
    ) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        functions::set_chat_message_auto_delete_time(td_chat_id, seconds.max(0), client_id)
            .await
            .map_err(public_error)
    }

    /// The timer the account's new chats start with; 0 when it is off.
    pub async fn new_chat_timer(&self, id: &str) -> Result<i32, String> {
        let client_id = self.ready_client(id)?;
        let enums::MessageAutoDeleteTime::MessageAutoDeleteTime(default) =
            functions::get_default_message_auto_delete_time(client_id)
                .await
                .map_err(public_error)?;
        Ok(default.time)
    }

    /// Changes that timer; Telegram has it in whole days.
    pub async fn set_new_chat_timer(&self, id: &str, seconds: i32) -> Result<i32, String> {
        let client_id = self.ready_client(id)?;
        let time = seconds.max(0);
        let default = tdlib_rs::types::MessageAutoDeleteTime { time };
        functions::set_default_message_auto_delete_time(default, client_id)
            .await
            .map_err(public_error)?;
        Ok(time)
    }

    /// The account's own user id, as another account names it in
    /// [`create_group`](Self::create_group).
    pub async fn own_user_id(&self, id: &str) -> Result<String, String> {
        Ok(self.me(id).await?.0.to_string())
    }

    /// A new group of the account and `members` (user ids, `user:` or
    /// bare), as Telegram's "New Group" makes it: a basic group. Those
    /// Telegram would not add (their privacy) make it fail, and the group
    /// is left again.
    pub async fn create_group(
        &self,
        id: &str,
        title: &str,
        members: &[String],
    ) -> Result<Chat, String> {
        let client_id = self.ready_client(id)?;
        let mut user_ids = Vec::with_capacity(members.len());
        for member in members {
            let user = crate::places::user_id(member)
                .or_else(|| member.parse().ok())
                .ok_or_else(|| format!("{member} is not a Telegram user id"))?;
            // TDLib adds only users it knows.
            functions::get_user(user, client_id)
                .await
                .map_err(public_error)?;
            user_ids.push(user);
        }
        // As Telegram's apps do; a group without one is better than none.
        let timer = self.new_chat_timer(id).await.unwrap_or(0);
        let enums::CreatedBasicGroupChat::CreatedBasicGroupChat(made) =
            functions::create_new_basic_group_chat(user_ids, title.to_owned(), timer, client_id)
                .await
                .map_err(public_error)?;
        let chat_id = format!("{id}:{}", made.chat_id);
        if !made.failed_to_add_members.failed_to_add_members.is_empty() {
            let _ = self.delete_chat(id, &chat_id, true).await;
            return Err("Telegram would not add everyone to the group (their privacy)".into());
        }
        let enums::Chat::Chat(chat) = functions::get_chat(made.chat_id, client_id)
            .await
            .map_err(public_error)?;
        Ok(Chat {
            id: chat_id,
            title: chat.title,
            kind: ChatKind::Group,
        })
    }

    /// Leaves a group, which goes from the list.
    pub async fn leave_group(&self, id: &str, chat_id: &str) -> Result<(), String> {
        self.delete_chat(id, chat_id, false).await
    }

    /// Takes a group the account made down for everyone
    /// (`deleteChat`, where `can_be_deleted_for_all_users`).
    pub async fn delete_group(&self, id: &str, chat_id: &str) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let enums::Chat::Chat(mut chat) = functions::get_chat(td_chat_id, client_id)
            .await
            .map_err(public_error)?;
        if let (false, enums::ChatType::Supergroup(kind)) =
            (chat.can_be_deleted_for_all_users, &chat.r#type)
        {
            // TDLib knows it of a channel or big group only once it has read
            // all about it, and says no until then.
            let _ = functions::get_supergroup_full_info(kind.supergroup_id, client_id).await;
            let enums::Chat::Chat(now) = functions::get_chat(td_chat_id, client_id)
                .await
                .map_err(public_error)?;
            chat = now;
        }
        if !chat.can_be_deleted_for_all_users {
            return Err("Only the group's owner can delete it for everyone".into());
        }
        functions::delete_chat(td_chat_id, client_id)
            .await
            .map_err(public_error)
    }
}

#[cfg(test)]
mod tests {
    use super::{is_member, removal, Removal};
    use tdlib_rs::enums::{ChatMemberStatus, ChatType};
    use tdlib_rs::types;

    #[test]
    fn delete_chat_deletes_or_leaves_by_chat_type() {
        let private = ChatType::Private(types::ChatTypePrivate { user_id: 7 });
        let secret = ChatType::Secret(types::ChatTypeSecret {
            secret_chat_id: 3,
            user_id: 7,
        });
        let group = ChatType::BasicGroup(types::ChatTypeBasicGroup { basic_group_id: 9 });
        let channel = ChatType::Supergroup(types::ChatTypeSupergroup {
            supergroup_id: 5,
            is_channel: true,
        });
        let supergroup = ChatType::Supergroup(types::ChatTypeSupergroup {
            supergroup_id: 6,
            is_channel: false,
        });
        assert_eq!(removal(&private), Removal::History);
        assert_eq!(removal(&secret), Removal::Secret(3));
        assert_eq!(removal(&group), Removal::LeaveAndDelete(9));
        assert_eq!(removal(&channel), Removal::Leave);
        assert_eq!(removal(&supergroup), Removal::Leave);
    }

    #[test]
    fn a_group_left_or_banned_from_has_nothing_to_leave() {
        assert!(is_member(&ChatMemberStatus::Member(Default::default())));
        assert!(!is_member(&ChatMemberStatus::Left));
        assert!(!is_member(&ChatMemberStatus::Creator(
            types::ChatMemberStatusCreator {
                is_member: false,
                ..Default::default()
            }
        )));
    }
}
