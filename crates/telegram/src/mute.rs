//! Whether a chat makes no sound, as Telegram's apps show it: by its own
//! setting, or, where it has none, by the account's default for chats of
//! its kind ("Notifications for private chats" off mutes them all). TDLib
//! gives a chat that follows the default `use_default_mute_for` and a
//! `mute_for` of 0, whatever the default is.

use tdlib_rs::enums::{ChatType, NotificationSettingsScope, ScopeNotificationSettings};
use tdlib_rs::{functions, types};

use crate::{chat_kind, ChatKind};

fn scope_of(chat_type: &ChatType) -> NotificationSettingsScope {
    match chat_type {
        ChatType::Private(_) | ChatType::Secret(_) => NotificationSettingsScope::PrivateChats,
        ChatType::Supergroup(supergroup) if supergroup.is_channel => {
            NotificationSettingsScope::ChannelChats
        }
        ChatType::BasicGroup(_) | ChatType::Supergroup(_) => NotificationSettingsScope::GroupChats,
    }
}

/// Whether the account's default decides for this chat. Saved Messages
/// makes no notifications: it is not shown muted.
fn follows_default(chat_type: &ChatType, use_default: bool, me: i64) -> bool {
    use_default && chat_kind(chat_type, me) != ChatKind::Saved
}

/// Puts the account's default into a chat that follows it. TDLib keeps the
/// defaults, so this asks Telegram for nothing once they are loaded.
pub(crate) async fn with_default(mut chat: types::Chat, me: i64, client_id: i32) -> types::Chat {
    let settings = &chat.notification_settings;
    if follows_default(&chat.r#type, settings.use_default_mute_for, me) {
        if let Ok(ScopeNotificationSettings::ScopeNotificationSettings(default)) =
            functions::get_scope_notification_settings(scope_of(&chat.r#type), client_id).await
        {
            chat.notification_settings.mute_for = default.mute_for;
        }
    }
    chat
}

#[cfg(test)]
mod tests {
    use tdlib_rs::enums::{ChatType, NotificationSettingsScope};
    use tdlib_rs::types;

    use super::{follows_default, scope_of};

    fn private(user_id: i64) -> ChatType {
        ChatType::Private(types::ChatTypePrivate { user_id })
    }

    #[test]
    fn only_a_chat_without_its_own_setting_follows_the_default() {
        assert!(follows_default(&private(7), true, 1));
        assert!(!follows_default(&private(7), false, 1));
        assert!(!follows_default(&private(1), true, 1), "Saved Messages");
    }

    #[test]
    fn a_chats_default_is_its_kinds() {
        let supergroup = |is_channel| {
            ChatType::Supergroup(types::ChatTypeSupergroup {
                supergroup_id: 1,
                is_channel,
            })
        };
        assert_eq!(
            scope_of(&private(7)),
            NotificationSettingsScope::PrivateChats
        );
        assert_eq!(
            scope_of(&supergroup(true)),
            NotificationSettingsScope::ChannelChats
        );
        assert_eq!(
            scope_of(&supergroup(false)),
            NotificationSettingsScope::GroupChats
        );
    }
}
