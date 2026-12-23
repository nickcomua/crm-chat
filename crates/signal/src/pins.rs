//! Pinned messages. Signal pins at most three in a chat, each for a day, a
//! week, thirty days or for good; every device takes a pin off by itself
//! when its time is up, so this one does too.

use crm_chat_account_kit::model::Message;
use crm_chat_account_kit::Hub;
use crm_chat_core::ServiceEvent;
use crm_chat_network::{Error, Result};
use presage::libsignal_service::prelude::Uuid;
use presage::libsignal_service::proto::data_message::{
    pin_message::PinDuration, PinMessage, UnpinMessage,
};
use presage::libsignal_service::proto::DataMessage;
use presage::store::Thread;
use serde_json::json;

use crate::client::{named, Worker};
use crate::convert::chat_id;
use crate::lines;

/// Signal's own limit for a chat.
const MOST: usize = 3;
/// The pins of all chats: chat, message, when it was pinned and when that
/// ends (milliseconds; none: never).
const PINS: &str = "pins";

type Pin = (String, String, i64, Option<i64>);

/// Somebody pinned a message, or took the pin off.
#[derive(Debug, Clone, PartialEq)]
pub struct Pinning {
    pub thread: Thread,
    pub who: Uuid,
    pub time: u64,
    /// The message: its author, and when it was sent.
    pub author: Uuid,
    pub target: u64,
    /// `None`: no longer pinned.
    pub until: Option<Until>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Until {
    Always,
    /// This many seconds after it was pinned.
    After(u32),
}

fn uuid(bytes: Option<&Vec<u8>>) -> Option<Uuid> {
    Uuid::from_slice(bytes?).ok()
}

/// What a message says of pins, if it is about them.
pub fn read(thread: &Thread, who: Uuid, time: u64, data: &DataMessage) -> Option<Pinning> {
    let about = |author: Option<&Vec<u8>>, target: Option<u64>, until| {
        Some(Pinning {
            thread: thread.clone(),
            who,
            time,
            author: uuid(author)?,
            target: target?,
            until,
        })
    };
    if let Some(pin) = &data.pin_message {
        let until = match pin.pin_duration? {
            PinDuration::PinDurationSeconds(seconds) => Until::After(seconds),
            PinDuration::PinDurationForever(_) => Until::Always,
        };
        let author = pin.target_author_aci_binary.as_ref();
        return about(author, pin.target_sent_timestamp, Some(until));
    }
    let unpin = data.unpin_message.as_ref()?;
    let author = unpin.target_author_aci_binary.as_ref();
    about(author, unpin.target_sent_timestamp, None)
}

fn kept(hub: &Hub) -> Vec<Pin> {
    hub.kept(PINS)
        .and_then(|kept| serde_json::from_str(&kept).ok())
        .unwrap_or_default()
}

/// Pins `id` at `at`, or takes the pin off. The oldest goes for a fourth.
fn set(hub: &Hub, chat: &str, id: &str, at: i64, until: Option<Until>) -> Result<()> {
    let mut pins = kept(hub);
    pins.retain(|(known, message, ..)| known != chat || message != id);
    if let Some(until) = until {
        let end = match until {
            Until::Always => None,
            Until::After(seconds) => Some(at + i64::from(seconds) * 1000),
        };
        pins.push((chat.to_owned(), id.to_owned(), at, end));
        let mut here: Vec<_> = pins.iter().filter(|pin| pin.0 == chat).cloned().collect();
        here.sort_by_key(|pin| pin.2);
        for over in &here[..here.len().saturating_sub(MOST)] {
            pins.retain(|pin| pin != over);
            hub.set_pinned(chat, &over.1, false)?;
        }
    }
    hub.keep(PINS, &json!(pins).to_string())?;
    hub.set_pinned(chat, id, until.is_some())
}

/// Takes off the pins whose time is up at `now`.
pub fn sweep(hub: &Hub, now: i64) -> Result<()> {
    let (over, left): (Vec<_>, Vec<_>) = kept(hub)
        .into_iter()
        .partition(|(.., until)| until.is_some_and(|until| until <= now));
    if over.is_empty() {
        return Ok(());
    }
    for (chat, id, ..) in over {
        hub.set_pinned(&chat, &id, false)?;
    }
    hub.keep(PINS, &json!(left).to_string())
}

impl Worker {
    /// Follows a pin made here, on another device or by someone else.
    pub(crate) fn pinned(&self, pinning: &Pinning) -> Result<()> {
        // One from before this device was linked cannot be shown.
        let Some(message) = self.target(pinning.target, pinning.author)? else {
            return Ok(());
        };
        let at = i64::try_from(pinning.time).unwrap_or(i64::MAX);
        set(&self.hub, &message.chat, &message.id, at, pinning.until)?;
        if pinning.until.is_none() || message.chat != chat_id(&pinning.thread) {
            return Ok(());
        }
        let event = ServiceEvent::Pinned {
            message_id: message.id,
        };
        lines::tell(&self.hub, &message.chat, pinning.time, pinning.who, event)
    }

    pub(crate) async fn pin(&self, message: &Message, pinned: bool) -> Result<()> {
        let (target, author) = named(message)?;
        let thread = self.thread(&message.chat)?;
        if !self.may_pin(&thread).await? {
            return Err(Error::new("Only admins can pin messages in this group"));
        }
        let author_id = Some(author.as_bytes().to_vec());
        let mut data = DataMessage::default();
        if pinned {
            data.pin_message = Some(PinMessage {
                target_author_aci_binary: author_id,
                target_sent_timestamp: Some(target),
                pin_duration: Some(PinDuration::PinDurationForever(true)),
            });
        } else {
            data.unpin_message = Some(UnpinMessage {
                target_author_aci_binary: author_id,
                target_sent_timestamp: Some(target),
            });
        }
        let time = self.now();
        self.post_at(&thread, data, time).await?;
        self.pinned(&Pinning {
            thread,
            who: self.me,
            time,
            author,
            target,
            until: pinned.then_some(Until::Always),
        })
    }

    /// Pinning goes with changing what the group is called: some groups
    /// leave it to their admins.
    pub(crate) async fn may_pin(&self, thread: &Thread) -> Result<bool> {
        Ok(match self.rights(thread).await? {
            None => true,
            Some(rights) => rights.admin || !rights.admins_change,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fourth_pin_takes_the_oldest_off_and_each_ends_in_time() {
        let dir = std::env::temp_dir().join(format!("crm-chat-signal-pins-{}", std::process::id()));
        let hub = Hub::for_test("a", &dir, "me").expect("a hub");
        for id in ["1", "2", "3", "4"] {
            let message = Message {
                id: id.into(),
                chat: "ann".into(),
                text: id.into(),
                ..Message::default()
            };
            hub.message(message, None).expect("kept");
        }
        let pinned = || {
            let chat = hub.find_chat("ann").expect("read").expect("a chat");
            chat.pins.join(" ")
        };
        for (id, at, until) in [
            ("1", 10, Until::Always),
            ("2", 20, Until::After(5)),
            ("3", 30, Until::After(1)),
        ] {
            set(&hub, "ann", id, at, Some(until)).expect("pinned");
        }
        assert_eq!(pinned(), "1 2 3");
        set(&hub, "ann", "4", 40, Some(Until::Always)).expect("pinned");
        assert_eq!(pinned(), "2 3 4");
        sweep(&hub, 1_029).expect("swept");
        assert_eq!(pinned(), "2 3 4");
        sweep(&hub, 1_030).expect("swept");
        assert_eq!(pinned(), "2 4");
        set(&hub, "ann", "2", 50, None).expect("taken off");
        sweep(&hub, i64::MAX).expect("swept");
        assert_eq!(pinned(), "4");
        assert!(
            hub.find_message("ann", "4")
                .expect("read")
                .expect("kept")
                .pinned
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_pin_names_its_message_and_how_long() {
        let (ann, thread) = (Uuid::from_u128(2), Thread::Group([7; 32]));
        let pin = |pin_duration| DataMessage {
            pin_message: Some(PinMessage {
                target_author_aci_binary: Some(ann.as_bytes().to_vec()),
                target_sent_timestamp: Some(4),
                pin_duration,
            }),
            ..Default::default()
        };
        let until = |data: &DataMessage| read(&thread, ann, 9, data).map(|pinning| pinning.until);
        let day = pin(Some(PinDuration::PinDurationSeconds(86_400)));
        assert_eq!(until(&day), Some(Some(Until::After(86_400))));
        let always = pin(Some(PinDuration::PinDurationForever(true)));
        assert_eq!(until(&always), Some(Some(Until::Always)));
        assert_eq!(until(&pin(None)), None);
        let off = DataMessage {
            unpin_message: Some(UnpinMessage {
                target_author_aci_binary: Some(ann.as_bytes().to_vec()),
                target_sent_timestamp: Some(4),
            }),
            ..Default::default()
        };
        assert_eq!(until(&off), Some(None));
        assert_eq!(until(&DataMessage::default()), None);
    }
}
