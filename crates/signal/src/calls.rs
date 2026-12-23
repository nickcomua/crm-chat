//! Calls, as grey lines: this app takes none, and says which there were.
//!
//! A caller rings every device of the account and hangs up on each with the
//! reason; the phone tells the others of the calls it took or made. A call
//! nobody hung up on (this device was away) was missed once it has rung for
//! as long as Signal's apps let one ring.

use crm_chat_account_kit::model::Message;
use crm_chat_account_kit::Hub;
use crm_chat_core::ServiceEvent;
use crm_chat_network::Result;
use presage::libsignal_service::prelude::Uuid;
use presage::libsignal_service::proto::{call_message, sync_message, CallMessage};
use presage::libsignal_service::protocol::ServiceId;
use presage::store::Thread;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::convert::chat_id;

/// How long a call rings, in milliseconds.
const RINGS: i64 = 60_000;
/// The calls that may still be ringing.
const RINGING: &str = "ringing";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ring {
    pub id: u64,
    pub who: Uuid,
    /// When it began (milliseconds).
    pub at: i64,
    pub video: bool,
}

/// Something about a call with one person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Call {
    Rings(Ring),
    /// The caller is done with this device.
    Over {
        id: u64,
        how: How,
    },
    /// Another device of this account says how a call went.
    Known {
        ring: Ring,
        outgoing: bool,
        how: How,
    },
    /// It was taken out of the list of calls on another device.
    Gone {
        who: Uuid,
        id: u64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    Taken,
    Declined,
    Missed,
}

/// What a call message from `who` says.
pub fn read(who: Uuid, time: u64, call: &CallMessage) -> Option<Call> {
    use call_message::hangup::Type;
    if let Some(offer) = &call.offer {
        return Some(Call::Rings(Ring {
            id: offer.id?,
            who,
            at: i64::try_from(time).ok()?,
            video: offer.r#type() == call_message::offer::Type::OfferVideoCall,
        }));
    }
    let hangup = call.hangup.as_ref()?;
    Some(Call::Over {
        id: hangup.id?,
        how: match hangup.r#type() {
            Type::HangupAccepted => How::Taken,
            Type::HangupDeclined => How::Declined,
            Type::HangupNormal | Type::HangupBusy | Type::HangupNeedPermission => How::Missed,
        },
    })
}

/// What another device of this account says of a call.
pub fn read_sync(event: &sync_message::CallEvent) -> Option<Call> {
    use sync_message::call_event::{Direction, Event, Type};
    let bytes = event.conversation_id.as_ref()?;
    let who = match Uuid::from_slice(bytes) {
        Ok(who) => who,
        Err(_) => ServiceId::parse_from_service_id_binary(bytes)?.raw_uuid(),
    };
    let video = match event.r#type() {
        Type::AudioCall => false,
        Type::VideoCall => true,
        _ => return None,
    };
    let id = event.call_id?;
    let outgoing = event.direction() == Direction::Outgoing;
    let how = match event.event() {
        Event::Accepted => How::Taken,
        Event::NotAccepted if outgoing => How::Missed,
        Event::NotAccepted => How::Declined,
        Event::Delete => return Some(Call::Gone { who, id }),
        Event::Observed | Event::UnknownEvent => return None,
    };
    let at = i64::try_from(event.timestamp?).ok()?;
    let ring = Ring { id, who, at, video };
    Some(Call::Known {
        ring,
        outgoing,
        how,
    })
}

fn ringing(hub: &Hub) -> Vec<Ring> {
    hub.kept(RINGING)
        .and_then(|kept| serde_json::from_str(&kept).ok())
        .unwrap_or_default()
}

fn line_id(id: u64) -> String {
    format!("call-{id}")
}

fn chat_of(who: Uuid) -> String {
    use presage::libsignal_service::protocol::Aci;
    chat_id(&Thread::Contact(Aci::from(who).into()))
}

/// The line for a call that went so.
pub fn event(how: How, video: bool) -> ServiceEvent {
    match how {
        How::Declined => ServiceEvent::Note {
            text: format!("Declined {}", if video { "video call" } else { "call" }),
        },
        how => ServiceEvent::Call {
            missed: how == How::Missed,
            video,
            seconds: 0,
        },
    }
}

fn tell(hub: &Hub, ring: &Ring, outgoing: bool, how: How) -> Result<()> {
    let sender = if outgoing {
        hub.me().to_owned()
    } else {
        ring.who.to_string()
    };
    let line = Message {
        id: line_id(ring.id),
        chat: chat_of(ring.who),
        at: ring.at,
        outgoing,
        sender,
        service: Some(event(how, ring.video)),
        ..Message::default()
    };
    hub.message(line, None)
}

/// Follows a call. Only the chat with the person must be there already.
pub fn follow(hub: &Hub, call: Call) -> Result<()> {
    let mut waiting = ringing(hub);
    match call {
        Call::Rings(ring) => {
            // The phone may have told of it first.
            let known = hub.find_message(&chat_of(ring.who), &line_id(ring.id))?;
            if known.is_none() && !waiting.iter().any(|one| one.id == ring.id) {
                waiting.push(ring);
            }
        }
        Call::Over { id, how } => {
            let Some(index) = waiting.iter().position(|ring| ring.id == id) else {
                return Ok(());
            };
            tell(hub, &waiting.remove(index), false, how)?;
        }
        Call::Known {
            ring,
            outgoing,
            how,
        } => {
            waiting.retain(|one| one.id != ring.id);
            tell(hub, &ring, outgoing, how)?;
        }
        Call::Gone { who, id } => {
            waiting.retain(|one| one.id != id);
            hub.deleted(&chat_of(who), &[line_id(id)])?;
        }
    }
    hub.keep(RINGING, &json!(waiting).to_string())
}

/// Somebody is in a group's call. Everyone who comes in says so, with the
/// same `era`: the first of them is told.
pub fn group(hub: &Hub, chat: &str, who: Uuid, time: u64, era: &str) -> Result<()> {
    let id = format!("call-{era}");
    if hub.find_message(chat, &id)?.is_some() {
        return Ok(());
    }
    let sender = who.to_string();
    let line = Message {
        id,
        chat: chat.to_owned(),
        at: i64::try_from(time).unwrap_or(i64::MAX),
        outgoing: sender == hub.me(),
        sender,
        service: Some(ServiceEvent::Did {
            text: "started a group call".to_owned(),
        }),
        ..Message::default()
    };
    hub.message(line, None)
}

/// Tells of the calls that nobody answered by `now` (milliseconds).
pub fn sweep(hub: &Hub, now: i64) -> Result<()> {
    let (over, left): (Vec<_>, Vec<_>) = ringing(hub)
        .into_iter()
        .partition(|ring| ring.at + RINGS <= now);
    if over.is_empty() {
        return Ok(());
    }
    for ring in &over {
        tell(hub, ring, false, How::Missed)?;
    }
    hub.keep(RINGING, &json!(left).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use presage::libsignal_service::proto::call_message::{Hangup, Offer};
    use presage::libsignal_service::proto::sync_message::{call_event, CallEvent};

    const ANN: Uuid = Uuid::from_u128(2);

    #[test]
    fn a_call_is_told_once_it_is_known_how_it_went() {
        let dir =
            std::env::temp_dir().join(format!("crm-chat-signal-calls-{}", std::process::id()));
        let hub = Hub::for_test("a", &dir, "me").expect("a hub");
        let lines = || {
            let mut lines = Vec::new();
            for id in 1..=5 {
                let line = hub.find_message(&chat_of(ANN), &line_id(id)).expect("read");
                lines.extend(line.map(|line| line.summary()));
            }
            lines
        };
        let offer = |id, video: bool| CallMessage {
            offer: Some(Offer {
                id: Some(id),
                r#type: Some(i32::from(video)),
                ..Default::default()
            }),
            ..Default::default()
        };
        let hangup = |id, how: call_message::hangup::Type| CallMessage {
            hangup: Some(Hangup {
                id: Some(id),
                r#type: Some(how.into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let heard = |call: &CallMessage, time| {
            follow(&hub, read(ANN, time, call).expect("a call")).expect("followed");
        };
        use call_message::hangup::Type;
        heard(&offer(1, true), 1_000);
        assert!(lines().is_empty());
        heard(&hangup(1, Type::HangupNormal), 2_000);
        heard(&offer(2, false), 3_000);
        heard(&hangup(2, Type::HangupAccepted), 4_000);
        // Nobody hung up on this one.
        heard(&offer(3, false), 5_000);
        sweep(&hub, 64_999).expect("swept");
        assert_eq!(lines(), ["Missed video call", "Incoming call"]);
        sweep(&hub, 65_000).expect("swept");
        assert_eq!(lines()[2], "Missed call");

        // The phone knows better, and of its own calls.
        let event = |id, direction: call_event::Direction, event: call_event::Event| CallEvent {
            conversation_id: Some(ANN.as_bytes().to_vec()),
            call_id: Some(id),
            timestamp: Some(6_000),
            r#type: Some(call_event::Type::AudioCall.into()),
            direction: Some(direction.into()),
            event: Some(event.into()),
        };
        let told = |event: &CallEvent| {
            follow(&hub, read_sync(event).expect("a call")).expect("followed");
        };
        use call_event::{Direction, Event};
        told(&event(3, Direction::Incoming, Event::NotAccepted));
        told(&event(4, Direction::Outgoing, Event::NotAccepted));
        told(&event(5, Direction::Outgoing, Event::Accepted));
        heard(&offer(5, false), 6_000);
        sweep(&hub, i64::MAX - RINGS).expect("swept");
        assert_eq!(
            lines()[2..],
            [
                "Declined call",
                "Your call was not answered",
                "Outgoing call"
            ]
        );
        told(&event(4, Direction::Outgoing, Event::Delete));
        assert_eq!(lines().len(), 4);
        assert_eq!(read(ANN, 1, &CallMessage::default()), None);
        let _ = std::fs::remove_dir_all(dir);
    }
}
