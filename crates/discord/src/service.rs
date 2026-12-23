//! What Discord tells in messages of its own kinds (who joined, a pin, a
//! call, a boost), as the shared grey lines.

use crm_chat_core::{Sender, ServiceEvent};
use twilight_model::channel::message::{Embed, MessageType};
use twilight_model::channel::Message as WireMessage;

fn did(text: impl Into<String>) -> ServiceEvent {
    ServiceEvent::Did { text: text.into() }
}

fn note(text: impl Into<String>) -> ServiceEvent {
    ServiceEvent::Note { text: text.into() }
}

/// What a message tells; none for one that was written. `me` is this
/// account's id.
pub fn event_of(wire: &WireMessage, me: &str) -> Option<ServiceEvent> {
    let content = wire.content.trim();
    // Whom it is about, where that is not who did it.
    let other = wire.mentions.first().map(|user| Sender {
        id: format!("user:{}", user.id),
        name: user.name.clone(),
    });
    let own = format!("user:{}", wire.author.id);
    let about = other.filter(|other| other.id != own);
    Some(match wire.kind {
        MessageType::RecipientAdd => match about {
            Some(who) => ServiceEvent::Added { who: vec![who] },
            None => ServiceEvent::Joined,
        },
        MessageType::RecipientRemove => match about {
            Some(who) => ServiceEvent::Removed { who: vec![who] },
            None => ServiceEvent::Left,
        },
        MessageType::Call => call(wire, me),
        MessageType::ChannelNameChange => ServiceEvent::Renamed {
            title: content.to_owned(),
        },
        MessageType::ChannelIconChange => ServiceEvent::PhotoChanged,
        MessageType::ChannelMessagePinned => ServiceEvent::Pinned {
            message_id: wire
                .reference
                .as_ref()
                .and_then(|to| to.message_id)
                .map(|id| id.to_string())
                .unwrap_or_default(),
        },
        MessageType::UserJoin => ServiceEvent::Joined,
        MessageType::GuildBoost => match content.parse::<u32>() {
            Ok(times) if times > 1 => did(format!("boosted the server {times} times")),
            _ => did("boosted the server"),
        },
        MessageType::GuildBoostTier1 => did("boosted the server: it is now at level 1"),
        MessageType::GuildBoostTier2 => did("boosted the server: it is now at level 2"),
        MessageType::GuildBoostTier3 => did("boosted the server: it is now at level 3"),
        MessageType::ChannelFollowAdd => did(format!(
            "followed “{content}”: its news come to this channel"
        )),
        MessageType::ThreadCreated => did(format!("started the thread “{content}”")),
        MessageType::ThreadStarterMessage => match &wire.referenced_message {
            Some(first) if !first.content.is_empty() => {
                let name = first.author.global_name.as_ref();
                let name = name.unwrap_or(&first.author.name);
                note(format!("The thread is on {name}’s “{}”", first.content))
            }
            _ => note("The thread is on a message of the channel"),
        },
        MessageType::AutoModerationAction => did("wrote something the server’s AutoMod stopped"),
        MessageType::RoleSubscriptionPurchase => {
            let tier = wire.role_subscription_data.as_ref();
            match tier.map(|tier| tier.tier_name.as_str()) {
                Some(name) if !name.is_empty() => did(format!("subscribed to “{name}”")),
                _ => did("subscribed to a role"),
            }
        }
        MessageType::StageStart => did(format!("started the stage “{content}”")),
        MessageType::StageEnd => did(format!("ended the stage “{content}”")),
        MessageType::StageSpeaker => did("is now a speaker"),
        MessageType::StageTopic => did(format!("changed the stage’s topic to “{content}”")),
        MessageType::GuildApplicationPremiumSubscription => did("upgraded an app of the server"),
        MessageType::GuildIncidentAlertModeEnabled => did("paused invites or DMs in the server"),
        MessageType::GuildIncidentAlertModeDisabled => {
            did("let invites and DMs work again in the server")
        }
        MessageType::GuildIncidentReportRaid => did("reported a raid on the server"),
        MessageType::GuildIncidentReportRaidFalseAlarm => {
            did("said that the raid on the server was none")
        }
        MessageType::PurchaseNotification => did("bought something in the server’s shop"),
        MessageType::PollResult => note(poll_result(wire.embeds.first())),
        MessageType::GuildDiscoveryDisqualified => {
            note("The server is no longer shown in Server Discovery")
        }
        MessageType::GuildDiscoveryRequalified => {
            note("The server is shown in Server Discovery again")
        }
        MessageType::GuildDiscoveryGracePeriodInitialWarning
        | MessageType::GuildDiscoveryGracePeriodFinalWarning => {
            note("The server may leave Server Discovery soon")
        }
        MessageType::GuildInviteReminder => note("Discord suggests to invite people here"),
        _ => return None,
    })
}

/// A call as this account had it: missed when it was over without it, or
/// without anyone else in one's own.
fn call(wire: &WireMessage, me: &str) -> ServiceEvent {
    let Some(call) = &wire.call else {
        return did("started a call");
    };
    let Some(ended) = call.ended_timestamp else {
        return did("started a call");
    };
    let own = wire.author.id.to_string() == me;
    let there = |user: &str| call.participants.iter().any(|id| id.to_string() == user);
    let missed = if own {
        !call.participants.iter().any(|id| id.to_string() != me)
    } else {
        !there(me)
    };
    let long = ended.as_secs() - wire.timestamp.as_secs();
    ServiceEvent::Call {
        missed,
        // Discord does not say whether a camera was on.
        video: false,
        seconds: i32::try_from(long.max(0)).unwrap_or(i32::MAX),
    }
}

/// How a poll ended, which Discord puts in the fields of a card.
fn poll_result(card: Option<&Embed>) -> String {
    let field = |name: &str| {
        let fields = card.map(|card| card.fields.as_slice()).unwrap_or_default();
        let found = fields.iter().find(|field| field.name == name);
        found.map(|field| field.value.as_str()).unwrap_or_default()
    };
    let question = field("poll_question_text");
    let winner = field("victor_answer_text");
    match (question, winner) {
        ("", _) => "A poll ended".to_owned(),
        (question, "") => format!("The poll “{question}” ended without a winner"),
        (question, winner) => format!(
            "The poll “{question}” ended: “{winner}”, {} of {} votes",
            field("victor_answer_votes"),
            field("total_votes")
        ),
    }
}

/// A kind of message this app cannot show: a newer one, with nothing in it
/// that could be.
pub fn unshown(wire: &WireMessage) -> Option<String> {
    let empty = wire.content.is_empty()
        && wire.attachments.is_empty()
        && wire.embeds.is_empty()
        && wire.sticker_items.is_empty()
        && wire.message_snapshots.is_empty()
        && wire.poll.is_none();
    match wire.kind {
        MessageType::Unknown(_) if empty => Some("Message of a new kind".to_owned()),
        _ if empty && !wire.components.is_empty() => Some("Message of an app".to_owned()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{event_of, unshown};
    use crm_chat_core::{Sender, ServiceEvent};
    use serde_json::{json, Value};
    use twilight_model::channel::Message as WireMessage;

    fn user(id: &str, name: &str) -> Value {
        json!({"id": id, "username": name, "discriminator": "0", "avatar": null,
            "public_flags": 0})
    }

    fn message(kind: u8, more: Value) -> WireMessage {
        let mut message = json!({
            "id": "900", "channel_id": "10", "author": user("20", "ann"), "content": "",
            "timestamp": "2026-12-22T10:00:00.000000+00:00", "edited_timestamp": null,
            "tts": false, "mention_everyone": false, "mentions": [], "mention_roles": [],
            "attachments": [], "embeds": [], "pinned": false, "type": kind
        });
        for (key, value) in more.as_object().expect("an object") {
            message[key] = value.clone();
        }
        serde_json::from_value(message).expect("a message")
    }

    fn words(kind: u8, more: Value) -> String {
        let ann = Sender {
            id: "user:20".into(),
            name: "Ann".into(),
        };
        let event = event_of(&message(kind, more), "5").expect("a line");
        event.words(Some(&ann), false, "user:5")
    }

    fn bob() -> Value {
        json!({"mentions": [user("30", "bob")]})
    }

    #[test]
    fn what_happened_is_told() {
        assert_eq!(words(1, bob()), "Ann added bob");
        let me = json!({"mentions": [user("5", "me")]});
        assert_eq!(words(1, me), "Ann added you");
        assert_eq!(words(2, bob()), "Ann removed bob");
        let herself = json!({"mentions": [user("20", "ann")]});
        assert_eq!(words(2, herself), "Ann left");
        assert_eq!(
            words(4, json!({"content": "Trip"})),
            "Ann changed the name to “Trip”"
        );
        assert_eq!(words(7, json!({})), "Ann joined");
        assert_eq!(
            words(8, json!({"content": "3"})),
            "Ann boosted the server 3 times"
        );
        assert_eq!(
            words(18, json!({"content": "Side talk"})),
            "Ann started the thread “Side talk”"
        );
        let pin = json!({"message_reference": {"channel_id": "10", "message_id": "77"}});
        assert_eq!(
            event_of(&message(6, pin), "5"),
            Some(ServiceEvent::Pinned {
                message_id: "77".into()
            })
        );
    }

    #[test]
    fn a_call_is_missed_only_without_this_account() {
        let with = |people: Value| {
            json!({"call": {"participants": people,
                "ended_timestamp": "2026-12-22T10:02:05.000000+00:00"}})
        };
        assert_eq!(words(3, with(json!(["20"]))), "Missed call");
        assert_eq!(
            words(3, with(json!(["20", "5"]))),
            "Incoming call, 2 minutes"
        );
        let on = json!({"call": {"participants": ["20"], "ended_timestamp": null}});
        assert_eq!(words(3, on), "Ann started a call");
        // One's own, which nobody took.
        let own = message(3, with(json!(["20"])));
        let own = event_of(&own, "20").expect("a line");
        assert_eq!(own.words(None, true, ""), "Your call was not answered");
    }

    #[test]
    fn a_poll_says_what_won() {
        let field =
            |name: &str, value: &str| json!({"name": name, "value": value, "inline": false});
        let card = json!({"embeds": [{"type": "poll_result", "fields": [
            field("poll_question_text", "Lunch?"), field("victor_answer_text", "Soup"),
            field("victor_answer_votes", "3"), field("total_votes", "4")
        ]}]});
        assert_eq!(
            words(46, card),
            "The poll “Lunch?” ended: “Soup”, 3 of 4 votes"
        );
    }

    #[test]
    fn what_was_written_is_no_line_and_a_new_kind_is_named() {
        for kind in [0, 19, 20, 23] {
            let wire = message(kind, json!({"content": "hi"}));
            assert_eq!((event_of(&wire, "5"), unshown(&wire)), (None, None));
        }
        assert_eq!(event_of(&message(99, json!({})), "5"), None);
        assert!(unshown(&message(99, json!({}))).is_some());
        assert_eq!(unshown(&message(99, json!({"content": "hi"}))), None);
    }
}
