//! What Telegram tells of a chat in service messages, as the shared grey
//! lines ([`ServiceEvent`]), and the kinds of message this client cannot
//! show yet, by name, so that nothing is silently missing.

use std::collections::HashMap;
use std::sync::Mutex;

use crm_chat_core::{Sender, ServiceEvent};
use tdlib_rs::enums::{CallDiscardReason, MessageContent, MessageSender, Update};
use tdlib_rs::types;

use super::{chat_kind, message_from_td, Message, Shared};

/// The names of the people TDLib told of. It does so before anything of
/// theirs, so a chat's row can say who joined without asking.
#[derive(Default)]
pub(crate) struct People(Mutex<HashMap<i64, String>>);

pub(crate) fn full_name(user: &types::User) -> String {
    let name = format!("{} {}", user.first_name, user.last_name);
    let name = name.trim();
    if name.is_empty() {
        "Deleted Account".into()
    } else {
        name.into()
    }
}

/// Keeps the name an update tells.
pub(crate) fn record(shared: &Shared, update: &Update) {
    if let Update::User(update) = update {
        let mut names = shared.people.0.lock().expect("people");
        names.insert(update.user.id, full_name(&update.user));
    }
}

fn person(user_id: i64) -> Sender {
    Sender {
        id: format!("user:{user_id}"),
        name: String::new(),
    }
}

fn people(ids: &[i64]) -> Vec<Sender> {
    ids.iter().copied().map(person).collect()
}

/// Of a contact who has an account now; Telegram makes a chat of it.
const JOINED: &str = "joined Telegram";

/// Whether a line is only that. Others are something the person did: a gift,
/// a call, a timer.
pub(crate) fn is_joined(event: &ServiceEvent) -> bool {
    matches!(event, ServiceEvent::Did { text } if text == JOINED)
}

fn did(text: impl Into<String>) -> Option<ServiceEvent> {
    Some(ServiceEvent::Did { text: text.into() })
}

fn note(text: impl Into<String>) -> Option<ServiceEvent> {
    Some(ServiceEvent::Note { text: text.into() })
}

fn counted(count: i32, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

/// What a service message tells, `sender` being a `Sender::id`; `None` for
/// a message somebody wrote or sent.
pub(crate) fn event_of(content: &MessageContent, sender: &str) -> Option<ServiceEvent> {
    use MessageContent as C;
    match content {
        // People.
        C::MessageChatAddMembers(added) => match added.member_user_ids.as_slice() {
            [one] if person(*one).id == sender => Some(ServiceEvent::Joined),
            ids => Some(ServiceEvent::Added { who: people(ids) }),
        },
        C::MessageChatJoinByLink
        | C::MessageChatJoinByRequest
        | C::MessageChatJoinFromCommunity(_) => Some(ServiceEvent::Joined),
        C::MessageChatDeleteMember(gone) if person(gone.user_id).id == sender => {
            Some(ServiceEvent::Left)
        }
        C::MessageChatDeleteMember(gone) => Some(ServiceEvent::Removed {
            who: people(&[gone.user_id]),
        }),
        C::MessageContactRegistered => did(JOINED),
        // The chat itself.
        C::MessageBasicGroupChatCreate(made) => Some(ServiceEvent::Created {
            title: made.title.clone(),
        }),
        C::MessageSupergroupChatCreate(made) => Some(ServiceEvent::Created {
            title: made.title.clone(),
        }),
        C::MessageChatChangeTitle(named) => Some(ServiceEvent::Renamed {
            title: named.title.clone(),
        }),
        C::MessageChatChangePhoto(_) => Some(ServiceEvent::PhotoChanged),
        C::MessageChatDeletePhoto => Some(ServiceEvent::PhotoRemoved),
        C::MessagePinMessage(pinned) => Some(ServiceEvent::Pinned {
            message_id: if pinned.message_id == 0 {
                String::new()
            } else {
                pinned.message_id.to_string()
            },
        }),
        C::MessageChatSetMessageAutoDeleteTime(timer) => Some(ServiceEvent::Timer {
            seconds: timer.message_auto_delete_time,
        }),
        C::MessageChatUpgradeTo(_) | C::MessageChatUpgradeFrom(_) => {
            note("The group became a supergroup")
        }
        C::MessageChatSetBackground(_) => did("changed the wallpaper"),
        C::MessageChatSetTheme(_) => did("changed the chat's theme"),
        C::MessageChatHasProtectedContentToggled(now) if now.new_has_protected_content => {
            did("turned off saving and forwarding here")
        }
        C::MessageChatHasProtectedContentToggled(_) => did("allowed saving and forwarding here"),
        C::MessageChatOwnerLeft(_) => note("The owner left the group"),
        C::MessageChatOwnerChanged(_) => note("The group has a new owner"),
        C::MessageChatBoost(boost) => did(format!(
            "boosted the group {}",
            counted(boost.boost_count.max(1), "time", "times")
        )),
        C::MessageForumTopicCreated(topic) => did(format!("created the topic “{}”", topic.name)),
        C::MessageForumTopicEdited(topic) if topic.name.is_empty() => {
            did("changed the topic's icon")
        }
        C::MessageForumTopicEdited(topic) => {
            did(format!("changed the topic's name to “{}”", topic.name))
        }
        C::MessageForumTopicIsClosedToggled(topic) if topic.is_closed => did("closed the topic"),
        C::MessageForumTopicIsClosedToggled(_) => did("reopened the topic"),
        C::MessageForumTopicIsHiddenToggled(topic) if topic.is_hidden => did("hid the topic"),
        C::MessageForumTopicIsHiddenToggled(_) => did("showed the topic again"),
        // Calls.
        C::MessageCall(call) => Some(ServiceEvent::Call {
            missed: matches!(
                call.discard_reason,
                CallDiscardReason::Missed | CallDiscardReason::Declined
            ),
            video: call.is_video,
            seconds: call.duration,
        }),
        C::MessageGroupCall(call) if call.is_active => did("started a group call"),
        C::MessageGroupCall(call) => Some(ServiceEvent::Call {
            missed: call.was_missed,
            video: call.is_video,
            seconds: call.duration,
        }),
        C::MessageVideoChatScheduled(_) => did("scheduled a video chat"),
        C::MessageVideoChatStarted(_) => did("started a video chat"),
        C::MessageVideoChatEnded(_) => note("The video chat ended"),
        C::MessageInviteVideoChatParticipants(_) => did("invited people to the video chat"),
        // The rest that people do.
        C::MessageScreenshotTaken => did("took a screenshot"),
        C::MessageCustomServiceAction(action) => note(action.text.clone()),
        C::MessageGameScore(game) => did(format!("scored {}", game.score)),
        C::MessagePollOptionAdded(option) => {
            did(format!("added “{}” to the poll", option.text.text))
        }
        C::MessagePollOptionDeleted(option) => {
            did(format!("removed “{}” from the poll", option.text.text))
        }
        C::MessageChecklistTasksDone(_) => did("ticked tasks in the checklist"),
        C::MessageChecklistTasksAdded(_) => did("added tasks to the checklist"),
        C::MessageSuggestProfilePhoto(_) => did("suggested a profile photo"),
        C::MessageSuggestBirthdate(_) => did("suggested adding a birthday"),
        C::MessageProximityAlertTriggered(_) => note("Someone you share a location with is near"),
        // Gifts and payments: named, with nothing to do about them here.
        C::MessageGift(_) | C::MessageUpgradedGift(_) => did("sent a gift"),
        C::MessageGiftedPremium(_) | C::MessagePremiumGiftCode(_) => {
            did("gave Telegram Premium as a gift")
        }
        C::MessageGiftedStars(_) => did("gave Telegram Stars as a gift"),
        C::MessagePaymentSuccessful(_) | C::MessagePaymentSuccessfulBot(_) => {
            note("A payment was made")
        }
        C::MessagePaymentRefunded(_) => note("A payment was refunded"),
        C::MessageGiveawayCreated(_) => did("started a giveaway"),
        C::MessageGiveawayCompleted(_) => note("The giveaway ended"),
        content if unshown(content).is_some() || is_ordinary(content) => None,
        // A kind too new or too rare to have words of its own.
        _ => note("Something happened here that this app has no words for yet"),
    }
}

/// The kinds this client shows as messages.
fn is_ordinary(content: &MessageContent) -> bool {
    use MessageContent as C;
    matches!(
        content,
        C::MessageText(_)
            | C::MessageAnimation(_)
            | C::MessageAudio(_)
            | C::MessageDocument(_)
            | C::MessagePhoto(_)
            | C::MessageSticker(_)
            | C::MessageVideo(_)
            | C::MessageVideoNote(_)
            | C::MessageVoiceNote(_)
            | C::MessageExpiredPhoto
            | C::MessageExpiredVideo
            | C::MessageExpiredVideoNote
            | C::MessageExpiredVoiceNote
            | C::MessageLocation(_)
            | C::MessageLiveLocation(_)
            | C::MessageVenue(_)
            | C::MessageContact(_)
            | C::MessageAnimatedEmoji(_)
            | C::MessageDice(_)
            | C::MessagePoll(_)
    )
}

/// The name of a kind of message somebody sent that this client cannot
/// show yet.
pub(crate) fn unshown(content: &MessageContent) -> Option<&'static str> {
    use MessageContent as C;
    Some(match content {
        C::MessageRichMessage(_) => "Long formatted post",
        C::MessagePaidMedia(_) => "Paid photos or videos",
        C::MessageStory(_) => "Story",
        C::MessageChecklist(_) => "Checklist",
        C::MessageInvoice(_) => "Bill",
        C::MessageGame(_) => "Game",
        C::MessageStakeDice(_) => "Dice",
        C::MessageWidget(_) => "Interactive message",
        C::MessageGiveaway(_) => "Giveaway",
        C::MessageGiveawayWinners(_) => "Giveaway winners",
        C::MessageUnsupported => "A message this version of the app does not know",
        _ => return None,
    })
}

/// What an unshown message still says: a caption, a title.
pub(crate) fn said(content: &MessageContent) -> Option<&str> {
    use MessageContent as C;
    match content {
        C::MessagePaidMedia(paid) => Some(&paid.caption.text),
        C::MessageChecklist(checklist) => Some(&checklist.list.title.text),
        C::MessageInvoice(bill) => Some(&bill.product_info.title),
        C::MessageGame(game) => Some(&game.game.title),
        C::MessageWidget(widget) => Some(&widget.caption.text),
        _ => None,
    }
    .map(String::as_str)
    .filter(|text| !text.trim().is_empty())
}

/// The words of a chat's newest message for its row, when that is a service
/// line; `None` for any other.
pub(crate) fn row_words(shared: &Shared, chat: &types::Chat, me: i64) -> Option<String> {
    let last = chat.last_message.as_ref()?;
    let sender = super::sender_ref(&last.sender_id);
    event_of(&last.content, &sender)?;
    let mut message: Message = message_from_td(last.clone());
    // What is a card has the card's words.
    message.service.as_ref()?;
    let names = shared.people.0.lock().expect("people");
    let name = |person: &mut Sender| {
        let known = match person.id.split_once(':') {
            Some(("user", id)) => id.parse().ok().and_then(|id: i64| names.get(&id).cloned()),
            Some(("chat", id)) if *id == *chat.id.to_string() => {
                Some(super::chat_title(chat, &chat_kind(&chat.r#type, me)))
            }
            _ => None,
        };
        person.name = known.unwrap_or_default();
    };
    if let Some(sender) = message.sender.as_mut() {
        name(sender);
    }
    if let Some(ServiceEvent::Added { who } | ServiceEvent::Removed { who }) =
        message.service.as_mut()
    {
        who.iter_mut().for_each(name);
    }
    message.tell(&format!("user:{me}"));
    Some(message.text)
}

/// The name of who wrote a group's message, as far as it is known: a
/// member's, or the group's for an anonymous admin.
pub(crate) fn name_in(shared: &Shared, chat: &types::Chat, sender: &MessageSender) -> String {
    match sender {
        MessageSender::User(user) => {
            let names = shared.people.0.lock().expect("people");
            names.get(&user.user_id).cloned().unwrap_or_default()
        }
        MessageSender::Chat(from) if from.chat_id == chat.id => chat.title.clone(),
        MessageSender::Chat(_) => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn people_come_go_and_are_added() {
        let added = |ids: &[i64]| {
            MessageContent::MessageChatAddMembers(types::MessageChatAddMembers {
                member_user_ids: ids.to_vec(),
            })
        };
        assert_eq!(event_of(&added(&[7]), "user:7"), Some(ServiceEvent::Joined));
        assert_eq!(
            event_of(&added(&[7, 8]), "user:1"),
            Some(ServiceEvent::Added {
                who: people(&[7, 8])
            })
        );
        let gone =
            MessageContent::MessageChatDeleteMember(types::MessageChatDeleteMember { user_id: 7 });
        assert_eq!(event_of(&gone, "user:7"), Some(ServiceEvent::Left));
        let who = people(&[7]);
        assert_eq!(
            event_of(&gone, "user:1"),
            Some(ServiceEvent::Removed { who })
        );
    }

    #[test]
    fn what_cannot_be_shown_is_named_and_never_a_service_line() {
        let unsupported = MessageContent::MessageUnsupported;
        assert!(unshown(&unsupported).is_some());
        assert_eq!(event_of(&unsupported, "user:1"), None);
        assert_eq!(unshown(&MessageContent::MessageExpiredPhoto), None);
        assert_eq!(event_of(&MessageContent::MessageExpiredPhoto, ""), None);
        // A kind without words of its own is said all the same.
        let rare = MessageContent::MessageUnpaidMessagesAllowedByLink;
        assert!(matches!(
            event_of(&rare, "user:1"),
            Some(ServiceEvent::Note { .. })
        ));
    }
}
