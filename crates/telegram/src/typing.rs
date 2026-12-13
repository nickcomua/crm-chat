//! Typing status, as Telegram's apps show and send it. Others': TDLib's
//! `updateChatAction` ("typing…", "recording a voice message…") becomes an
//! `Activity` live event with the sender's first name, for the open chat's
//! header and the chat's row. This account's own: `sendChatAction`, which
//! the page calls while text is typed or a voice or round video message is
//! recorded, and never in ghost mode (the page decides).

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use tdlib_rs::enums;
use tdlib_rs::{functions, types};

use super::live::LiveEvent;
use super::{chat_tdlib_id, public_error, Client};

/// What someone is doing in a chat (TDLib's `ChatAction`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Activity {
    Typing,
    RecordingVideo,
    UploadingVideo,
    RecordingVoice,
    UploadingVoice,
    UploadingPhoto,
    UploadingDocument,
    ChoosingSticker,
    ChoosingLocation,
    ChoosingContact,
    PlayingGame,
    RecordingVideoNote,
    UploadingVideoNote,
    /// Stopped.
    Cancel,
}

/// Someone's activity in a chat, for the page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatActivity {
    pub chat_id: String,
    /// Who is doing it, as a message's author is named: `user:<id>` or
    /// `chat:<id>`.
    pub sender_id: String,
    /// Their first name (a chat's title), for a group's "Ann is typing…";
    /// empty in a private chat, which needs none.
    pub name: String,
    pub action: Activity,
}

/// TDLib's action as the page names it. Watching an emoji's animation
/// shows as nothing, so it ends what was shown.
pub(crate) fn activity_of(action: &enums::ChatAction) -> Activity {
    use enums::ChatAction as Action;
    match action {
        Action::Typing => Activity::Typing,
        Action::RecordingVideo => Activity::RecordingVideo,
        Action::UploadingVideo(_) => Activity::UploadingVideo,
        Action::RecordingVoiceNote => Activity::RecordingVoice,
        Action::UploadingVoiceNote(_) => Activity::UploadingVoice,
        Action::UploadingPhoto(_) => Activity::UploadingPhoto,
        Action::UploadingDocument(_) => Activity::UploadingDocument,
        Action::ChoosingSticker => Activity::ChoosingSticker,
        Action::ChoosingLocation => Activity::ChoosingLocation,
        Action::ChoosingContact => Activity::ChoosingContact,
        Action::StartPlayingGame => Activity::PlayingGame,
        Action::RecordingVideoNote => Activity::RecordingVideoNote,
        Action::UploadingVideoNote(_) => Activity::UploadingVideoNote,
        Action::WatchingAnimations(_) | Action::Cancel => Activity::Cancel,
    }
}

/// The action this account reports for `activity`; `None` cancels.
pub(crate) fn chat_action_of(activity: Activity) -> Option<enums::ChatAction> {
    use enums::ChatAction as Action;
    let progress = 0;
    Some(match activity {
        Activity::Typing => Action::Typing,
        Activity::RecordingVideo => Action::RecordingVideo,
        Activity::UploadingVideo => {
            Action::UploadingVideo(types::ChatActionUploadingVideo { progress })
        }
        Activity::RecordingVoice => Action::RecordingVoiceNote,
        Activity::UploadingVoice => {
            Action::UploadingVoiceNote(types::ChatActionUploadingVoiceNote { progress })
        }
        Activity::UploadingPhoto => {
            Action::UploadingPhoto(types::ChatActionUploadingPhoto { progress })
        }
        Activity::UploadingDocument => {
            Action::UploadingDocument(types::ChatActionUploadingDocument { progress })
        }
        Activity::ChoosingSticker => Action::ChoosingSticker,
        Activity::ChoosingLocation => Action::ChoosingLocation,
        Activity::ChoosingContact => Action::ChoosingContact,
        Activity::PlayingGame => Action::StartPlayingGame,
        Activity::RecordingVideoNote => Action::RecordingVideoNote,
        Activity::UploadingVideoNote => {
            Action::UploadingVideoNote(types::ChatActionUploadingVideoNote { progress })
        }
        Activity::Cancel => return None,
    })
}

/// The page's event for TDLib's `updateChatAction`. Activity in a forum
/// topic or a post's comments is the thread's (its chat id has the thread,
/// as `threads.rs` names it), not the chat's.
pub(crate) fn event_of(account: &str, update: types::UpdateChatAction) -> Option<LiveEvent> {
    let chat_id = match &update.topic_id {
        None => format!("{account}:{}", update.chat_id),
        Some(topic) => format!(
            "{account}:{}~{}",
            update.chat_id,
            crate::threads::thread_name(Some(topic))?
        ),
    };
    Some(LiveEvent::Activity(ChatActivity {
        chat_id,
        sender_id: super::sender_ref(&update.sender_id),
        name: String::new(),
        action: activity_of(&update.action),
    }))
}

/// A user's first name (or last, when that is all there is), or a chat's
/// title, from TDLib's cache; `sender` as `sender_ref` names it.
async fn sender_name(sender: &str, client_id: i32) -> String {
    let id = |text: &str| text.parse::<i64>().ok();
    if let Some(user) = sender.strip_prefix("user:").and_then(id) {
        match functions::get_user(user, client_id).await {
            Ok(enums::User::User(user)) if !user.first_name.is_empty() => user.first_name,
            Ok(enums::User::User(user)) => user.last_name,
            Err(_) => String::new(),
        }
    } else if let Some(chat) = sender.strip_prefix("chat:").and_then(id) {
        match functions::get_chat(chat, client_id).await {
            Ok(enums::Chat::Chat(chat)) => chat.title,
            Err(_) => String::new(),
        }
    } else {
        String::new()
    }
}

/// Names who is doing what in a group ("Ann is typing…"). A private chat's
/// is the other person, whom the header already names.
pub(crate) async fn name_senders(events: &mut [LiveEvent], client_id: i32) {
    let mut names: HashMap<String, String> = HashMap::new();
    for event in events {
        let LiveEvent::Activity(activity) = event else {
            continue;
        };
        let chat = activity
            .chat_id
            .rsplit_once(':')
            .map_or(activity.chat_id.as_str(), |(_, chat)| chat);
        let private = activity.sender_id.strip_prefix("user:") == Some(chat);
        if activity.action == Activity::Cancel || private {
            continue;
        }
        if !names.contains_key(&activity.sender_id) {
            let name = sender_name(&activity.sender_id, client_id).await;
            names.insert(activity.sender_id.clone(), name);
        }
        activity.name = names[&activity.sender_id].clone();
    }
}

impl Client {
    /// Tells a chat what this account is doing ("typing…", "recording a
    /// voice message…"); Telegram shows it for a few seconds. `Cancel`
    /// ends it. In a forum topic or a post's comments it is the thread's.
    pub async fn chat_action(
        &self,
        id: &str,
        chat_id: &str,
        activity: Activity,
    ) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        functions::send_chat_action(
            td_chat_id,
            crate::threads::topic_of(chat_id),
            chat_action_of(activity),
            client_id,
        )
        .await
        .map_err(public_error)
    }
}

#[cfg(test)]
mod tests {
    use tdlib_rs::{enums, types};

    use super::{activity_of, chat_action_of, event_of, Activity, ChatActivity};
    use crate::live::LiveEvent;

    fn update(action: serde_json::Value, topic: serde_json::Value) -> types::UpdateChatAction {
        serde_json::from_value(serde_json::json!({
            "@type": "updateChatAction", "chat_id": -100_123, "topic_id": topic,
            "sender_id": {"@type": "messageSenderUser", "user_id": 42}, "action": action
        }))
        .expect("TDLib update")
    }

    #[test]
    fn telegram_actions_map_to_what_the_page_shows() {
        let typing = update(
            serde_json::json!({"@type": "chatActionTyping"}),
            serde_json::Value::Null,
        );
        assert_eq!(
            event_of("a", typing),
            Some(LiveEvent::Activity(ChatActivity {
                chat_id: "a:-100123".into(),
                sender_id: "user:42".into(),
                name: String::new(),
                action: Activity::Typing,
            }))
        );
        for (action, activity) in [
            ("chatActionRecordingVoiceNote", Activity::RecordingVoice),
            ("chatActionRecordingVideoNote", Activity::RecordingVideoNote),
            ("chatActionChoosingSticker", Activity::ChoosingSticker),
            ("chatActionCancel", Activity::Cancel),
        ] {
            let action: enums::ChatAction =
                serde_json::from_value(serde_json::json!({"@type": action})).expect("action");
            assert_eq!(activity_of(&action), activity);
        }
        let photo: enums::ChatAction = serde_json::from_value(
            serde_json::json!({"@type": "chatActionUploadingPhoto", "progress": 40}),
        )
        .expect("action");
        assert_eq!(activity_of(&photo), Activity::UploadingPhoto);
        let watching: enums::ChatAction = serde_json::from_value(
            serde_json::json!({"@type": "chatActionWatchingAnimations", "emoji": "🎉"}),
        )
        .expect("action");
        assert_eq!(activity_of(&watching), Activity::Cancel);
    }

    #[test]
    fn a_topics_activity_is_the_topics() {
        let in_topic = update(
            serde_json::json!({"@type": "chatActionTyping"}),
            serde_json::json!({"@type": "messageTopicForum", "forum_topic_id": 7}),
        );
        assert!(matches!(
            event_of("a", in_topic),
            Some(LiveEvent::Activity(ChatActivity { chat_id, .. })) if chat_id == "a:-100123~t7"
        ));
        let in_comments = update(
            serde_json::json!({"@type": "chatActionTyping"}),
            serde_json::json!({"@type": "messageTopicThread", "message_thread_id": 1_048_576}),
        );
        assert!(matches!(
            event_of("a", in_comments),
            Some(LiveEvent::Activity(ChatActivity { chat_id, .. })) if chat_id == "a:-100123~c1048576"
        ));
    }

    #[test]
    fn this_accounts_actions_go_to_telegram_as_its_own() {
        assert_eq!(
            chat_action_of(Activity::Typing),
            Some(enums::ChatAction::Typing)
        );
        assert_eq!(
            chat_action_of(Activity::RecordingVoice),
            Some(enums::ChatAction::RecordingVoiceNote)
        );
        assert_eq!(
            chat_action_of(Activity::RecordingVideoNote),
            Some(enums::ChatAction::RecordingVideoNote)
        );
        assert_eq!(chat_action_of(Activity::Cancel), None);
        // The page names them as the events do.
        assert_eq!(
            serde_json::from_value::<Activity>(serde_json::json!("RecordingVoice")).expect("name"),
            Activity::RecordingVoice
        );
    }

    #[test]
    fn an_activity_serializes_for_the_page() {
        let event = LiveEvent::Activity(ChatActivity {
            chat_id: "a:7".into(),
            sender_id: "user:7".into(),
            name: String::new(),
            action: Activity::RecordingVoice,
        });
        assert_eq!(
            serde_json::to_value(&event).expect("json"),
            serde_json::json!({"_tag": "Activity", "chatId": "a:7", "senderId": "user:7",
                "name": "", "action": "RecordingVoice"})
        );
    }
}
