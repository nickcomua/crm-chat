//! Where a forwarded message came from, and going there. A tap on its
//! "Forwarded from" opens the original message in its chat (a channel
//! post, or the message a Saved Messages copy was forwarded from), else the
//! chat of whoever sent it, else says why it cannot, as Telegram's apps do.

use serde::{Deserialize, Serialize};
use tdlib_rs::enums::{self, ChatMemberStatus, ChatType};
use tdlib_rs::{functions, types};

use super::chats::is_member;
use super::{chat_row, origin_name, origin_source, ChatPreview, Client, Forward};

/// Telegram's words for a forward from someone who hides their account.
pub const HIDDEN_ACCOUNT: &str = "The account was hidden by the user";
/// The original is gone, or this account cannot see it.
pub const UNAVAILABLE: &str = "The original message is not available";
const PRIVATE_CHANNEL: &str = "This channel is private";
const PRIVATE_GROUP: &str = "This group is private";

/// What a forwarded message's origin is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ForwardOrigin {
    /// A user Telegram names.
    #[default]
    User,
    /// A user who hides their account in forwards: only a name.
    Hidden,
    /// A chat that posted as itself (a group's anonymous admin).
    Chat,
    /// A channel's post.
    Channel,
}

/// Where a tap on "Forwarded from" goes. `chat` is a list row, so a chat the
/// account is not in (a public channel) can open too.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "_tag")]
pub enum ForwardTarget {
    /// The chat, on the history around this message.
    Message {
        chat: ChatPreview,
        #[serde(rename = "messageId")]
        message_id: String,
    },
    /// The chat at its newest: a user's chat, or the message is gone.
    Chat { chat: ChatPreview },
    /// Nothing to open, and why.
    Notice { reason: String },
}

/// A forward as the page shows and follows it.
pub(crate) fn forward_of(info: &types::MessageForwardInfo) -> Forward {
    let (origin, chat_id, message_id) = match &info.origin {
        enums::MessageOrigin::User(_) => (ForwardOrigin::User, 0, 0),
        enums::MessageOrigin::HiddenUser(_) => (ForwardOrigin::Hidden, 0, 0),
        enums::MessageOrigin::Chat(chat) => (ForwardOrigin::Chat, chat.sender_chat_id, 0),
        enums::MessageOrigin::Channel(channel) => {
            (ForwardOrigin::Channel, channel.chat_id, channel.message_id)
        }
    };
    let (saved_chat_id, saved_message_id) = info
        .source
        .as_ref()
        .map_or((0, 0), |source| (source.chat_id, source.message_id));
    Forward {
        from: origin_name(&info.origin),
        source: origin_source(&info.origin),
        origin,
        chat_id: id_text(chat_id),
        message_id: id_text(message_id),
        saved_chat_id: id_text(saved_chat_id),
        saved_message_id: id_text(saved_message_id),
    }
}

fn id_text(id: i64) -> String {
    if id == 0 {
        String::new()
    } else {
        id.to_string()
    }
}

/// A place a tap may go (TDLib ids).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Message(i64, i64),
    /// A chat at its newest.
    Chat(i64),
    /// A user's private chat.
    User(i64),
}

/// Where a forward may go, best first: the message it was forwarded from
/// last (a Saved Messages copy's), the original post or chat, then the chat
/// of the user who sent it.
fn places(forward: &Forward) -> Vec<Place> {
    let id = |text: &str| text.parse::<i64>().ok().filter(|id| *id != 0);
    let in_chat = |chat: &str, message: &str| {
        id(chat).map(|chat| match id(message) {
            Some(message) => Place::Message(chat, message),
            None => Place::Chat(chat),
        })
    };
    let mut places: Vec<Place> = [
        in_chat(&forward.saved_chat_id, &forward.saved_message_id),
        in_chat(&forward.chat_id, &forward.message_id),
        forward
            .source
            .strip_prefix("user:")
            .and_then(id)
            .map(Place::User),
    ]
    .into_iter()
    .flatten()
    .collect();
    places.dedup();
    places
}

/// Why nothing opened: a hidden account says so; else a private chat
/// found on the way, or that the original is gone.
fn notice(forward: &Forward, private: Option<&'static str>) -> &'static str {
    if forward.origin == ForwardOrigin::Hidden {
        HIDDEN_ACCOUNT
    } else {
        private.unwrap_or(UNAVAILABLE)
    }
}

/// Whether the account may read a supergroup or channel: one it is in, or a
/// public one it was not banned from.
fn open_to(status: &ChatMemberStatus, usernames: Option<&types::Usernames>) -> bool {
    let public = usernames.is_some_and(|names| !names.active_usernames.is_empty());
    !matches!(status, ChatMemberStatus::Banned(_)) && (is_member(status) || public)
}

/// Whether the account may read a chat, or what to say if not.
async fn readable(chat: &types::Chat, client_id: i32) -> Result<(), &'static str> {
    match &chat.r#type {
        ChatType::Private(_) | ChatType::Secret(_) => Ok(()),
        ChatType::BasicGroup(group) => {
            match functions::get_basic_group(group.basic_group_id, client_id).await {
                Ok(enums::BasicGroup::BasicGroup(group)) if is_member(&group.status) => Ok(()),
                _ => Err(PRIVATE_GROUP),
            }
        }
        ChatType::Supergroup(supergroup) => {
            let private = if supergroup.is_channel {
                PRIVATE_CHANNEL
            } else {
                PRIVATE_GROUP
            };
            match functions::get_supergroup(supergroup.supergroup_id, client_id).await {
                Ok(enums::Supergroup::Supergroup(group))
                    if open_to(&group.status, group.usernames.as_ref()) =>
                {
                    Ok(())
                }
                _ => Err(private),
            }
        }
    }
}

impl Client {
    /// Where a tap on a forward's "Forwarded from" goes: the first of its
    /// places whose message exists, else the first chat the account may
    /// read (at its newest), else a notice saying why.
    pub async fn forward_target(
        &self,
        id: &str,
        forward: &Forward,
    ) -> Result<ForwardTarget, String> {
        let client_id = self.ready_client(id)?;
        let me = self.me_id(client_id).await;
        let mut fallback: Option<types::Chat> = None;
        let mut private = None;
        for place in places(forward) {
            // Once a chat can open, only a message can do better.
            if fallback.is_some() && !matches!(place, Place::Message(..)) {
                continue;
            }
            let chat = match place {
                Place::Message(chat, _) | Place::Chat(chat) => {
                    functions::get_chat(chat, client_id).await
                }
                Place::User(user) => functions::create_private_chat(user, false, client_id).await,
            };
            let Ok(enums::Chat::Chat(chat)) = chat else {
                continue;
            };
            if let Err(reason) = readable(&chat, client_id).await {
                private.get_or_insert(reason);
                continue;
            }
            if let Place::Message(chat_id, message_id) = place {
                if functions::get_message(chat_id, message_id, client_id)
                    .await
                    .is_ok()
                {
                    return Ok(ForwardTarget::Message {
                        chat: chat_row(id, chat, me),
                        message_id: message_id.to_string(),
                    });
                }
            }
            fallback.get_or_insert(chat);
        }
        Ok(match fallback {
            Some(chat) => ForwardTarget::Chat {
                chat: chat_row(id, chat, me),
            },
            None => ForwardTarget::Notice {
                reason: notice(forward, private).to_owned(),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use tdlib_rs::enums::ChatMemberStatus;
    use tdlib_rs::types;

    use super::{
        forward_of, notice, open_to, places, ForwardOrigin, ForwardTarget, Place, HIDDEN_ACCOUNT,
        PRIVATE_CHANNEL, UNAVAILABLE,
    };
    use crate::Forward;

    fn info(origin: serde_json::Value, source: serde_json::Value) -> types::MessageForwardInfo {
        serde_json::from_value(serde_json::json!({
            "@type": "messageForwardInfo", "origin": origin, "date": 1,
            "source": source, "public_service_announcement_type": ""
        }))
        .expect("TDLib forward info")
    }

    fn forward(origin: serde_json::Value) -> Forward {
        forward_of(&info(origin, serde_json::Value::Null))
    }

    #[test]
    fn a_channel_post_carries_its_chat_and_message() {
        let post = forward(serde_json::json!({"@type": "messageOriginChannel",
            "chat_id": -1_001_234, "message_id": 5_242_880, "author_signature": ""}));
        assert_eq!(post.origin, ForwardOrigin::Channel);
        assert_eq!(post.source, "chat:-1001234");
        assert_eq!(
            (post.chat_id.as_str(), post.message_id.as_str()),
            ("-1001234", "5242880")
        );
        assert_eq!(places(&post), [Place::Message(-1_001_234, 5_242_880)]);
    }

    #[test]
    fn a_chat_origin_opens_the_chat_and_a_user_their_chat() {
        let chat = forward(serde_json::json!({"@type": "messageOriginChat",
            "sender_chat_id": -77, "author_signature": "Ann"}));
        assert_eq!(chat.origin, ForwardOrigin::Chat);
        assert_eq!(
            (chat.chat_id.as_str(), chat.message_id.as_str()),
            ("-77", "")
        );
        assert_eq!(places(&chat), [Place::Chat(-77)]);
        let user = forward(serde_json::json!({"@type": "messageOriginUser",
            "sender_user_id": 42}));
        assert_eq!(user.origin, ForwardOrigin::User);
        assert_eq!(user.source, "user:42");
        assert!(user.chat_id.is_empty() && user.saved_chat_id.is_empty());
        assert_eq!(places(&user), [Place::User(42)]);
    }

    #[test]
    fn a_hidden_user_has_only_a_name_and_says_so() {
        let hidden = forward(serde_json::json!({"@type": "messageOriginHiddenUser",
            "sender_name": "Bob"}));
        assert_eq!(hidden.origin, ForwardOrigin::Hidden);
        assert_eq!(hidden.from, "Bob");
        assert!(places(&hidden).is_empty());
        assert_eq!(notice(&hidden, None), HIDDEN_ACCOUNT);
        assert_eq!(notice(&hidden, Some(PRIVATE_CHANNEL)), HIDDEN_ACCOUNT);
    }

    #[test]
    fn a_saved_copy_goes_first_to_where_it_was_forwarded_from() {
        let saved = forward_of(&info(
            serde_json::json!({"@type": "messageOriginUser", "sender_user_id": 42}),
            serde_json::json!({"@type": "forwardSource", "chat_id": 42,
                "message_id": 3_145_728, "sender_id": {"@type": "messageSenderUser", "user_id": 42},
                "sender_name": "", "date": 1, "is_outgoing": false}),
        ));
        assert_eq!(
            (
                saved.saved_chat_id.as_str(),
                saved.saved_message_id.as_str()
            ),
            ("42", "3145728")
        );
        assert_eq!(
            places(&saved),
            [Place::Message(42, 3_145_728), Place::User(42)]
        );
        // A discussion group's copy of a channel post: the same place once.
        let discussed = forward_of(&info(
            serde_json::json!({"@type": "messageOriginChannel", "chat_id": -5,
                "message_id": 1_048_576, "author_signature": ""}),
            serde_json::json!({"@type": "forwardSource", "chat_id": -5,
                "message_id": 1_048_576, "sender_id": null, "sender_name": "",
                "date": 1, "is_outgoing": false}),
        ));
        assert_eq!(places(&discussed), [Place::Message(-5, 1_048_576)]);
    }

    #[test]
    fn a_forward_in_a_message_keeps_its_place_and_kept_copies_still_read() {
        let message: types::Message = serde_json::from_value(serde_json::json!({
            "@type": "message", "id": 3_145_728, "chat_id": 9,
            "sender_id": {"@type": "messageSenderUser", "user_id": 9},
            "is_outgoing": true, "is_pinned": false, "is_from_offline": false,
            "can_be_saved": true, "has_timestamped_media": false,
            "is_channel_post": false, "is_paid_star_suggested_post": false,
            "is_paid_gram_suggested_post": false, "contains_unread_mention": false,
            "contains_unread_poll_votes": false, "date": 1_700_000_000, "edit_date": 0,
            "forward_info": {"@type": "messageForwardInfo",
                "origin": {"@type": "messageOriginChannel", "chat_id": -100,
                    "message_id": 2_097_152, "author_signature": ""},
                "source": {"@type": "forwardSource", "chat_id": -200,
                    "message_id": 7_340_032, "sender_id": null, "sender_name": "",
                    "date": 1, "is_outgoing": false},
                "date": 1, "public_service_announcement_type": ""},
            "unread_reactions": [], "self_destruct_in": 0.0, "auto_delete_in": 0.0,
            "via_bot_user_id": 0, "sender_business_bot_user_id": 0,
            "sender_boost_count": 0, "sender_tag": "", "paid_message_star_count": 0,
            "author_signature": "", "media_album_id": "0", "effect_id": "0",
            "summary_language_code": "",
            "content": {"@type": "messageText",
                "text": {"@type": "formattedText", "text": "news", "entities": []}},
            "ephemeral_message_id": 0, "chat_instance": "0"
        }))
        .expect("TDLib message");
        let forward = crate::message_from_td(message).forward.expect("forward");
        assert_eq!(
            serde_json::to_value(&forward).unwrap(),
            serde_json::json!({
                "from": "", "source": "chat:-100", "origin": "Channel",
                "chatId": "-100", "messageId": "2097152",
                "savedChatId": "-200", "savedMessageId": "7340032"
            })
        );
        assert_eq!(
            places(&forward),
            [
                Place::Message(-200, 7_340_032),
                Place::Message(-100, 2_097_152)
            ]
        );
        // A copy kept before forwards carried their place reads as a user's.
        let kept: Forward =
            serde_json::from_value(serde_json::json!({"from": "Ann", "source": "user:7"}))
                .expect("kept forward");
        assert_eq!(kept.origin, ForwardOrigin::User);
        assert_eq!(places(&kept), [Place::User(7)]);
        assert_eq!(notice(&kept, None), UNAVAILABLE);
    }

    #[test]
    fn a_channel_opens_to_members_and_to_anyone_when_public() {
        let public = types::Usernames {
            active_usernames: vec!["news".into()],
            ..types::Usernames::default()
        };
        let member = ChatMemberStatus::Member(types::ChatMemberStatusMember {
            member_until_date: 0,
        });
        let banned = ChatMemberStatus::Banned(types::ChatMemberStatusBanned {
            banned_until_date: 0,
        });
        assert!(open_to(&member, None));
        assert!(open_to(&ChatMemberStatus::Left, Some(&public)));
        assert!(!open_to(&ChatMemberStatus::Left, None));
        assert!(!open_to(&banned, Some(&public)));
    }

    #[test]
    fn a_notice_target_is_tagged_for_the_page() {
        let target = ForwardTarget::Notice {
            reason: HIDDEN_ACCOUNT.into(),
        };
        assert_eq!(
            serde_json::to_value(target).unwrap(),
            serde_json::json!({"_tag": "Notice", "reason": HIDDEN_ACCOUNT})
        );
    }
}
