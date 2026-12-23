//! What the phone tells of a chat between its messages: "Ann joined", "now
//! RCS". Such a line has a status from 200 to 299. Most come with the
//! phone's own sentence; Google's page makes the ones about people itself,
//! from who did it and to whom, and so does this.

use crm_chat_account_kit::model::{Chat, Message};
use crm_chat_core::{Carriage, Sender, ServiceEvent};

use crate::convert::{is_mine, text_of, ME};
use crate::wire;

/// The line as it is kept; `None` where the phone says nothing that can be
/// told. Whether a chat is encrypted is told in the phone's words only.
pub fn line(chat: Option<&Chat>, text: &wire::Text) -> Option<Message> {
    let status = text.status.as_ref()?.status;
    let about = text.about.clone().unwrap_or_default();
    let person = |id: &String| {
        if is_mine(chat, id) {
            ME.to_owned()
        } else {
            id.clone()
        }
    };
    let by = person(&about.by);
    let words = text_of(text);
    let event = match status {
        // The person themselves is among those who came.
        200 | 225 | 226 if !by.is_empty() && !about.who.is_empty() => {
            if about.who.contains(&about.by) {
                ServiceEvent::Joined
            } else {
                let who = about.who.iter().map(|id| {
                    let id = person(id);
                    let name = if id == ME { "you" } else { "" };
                    Sender {
                        id,
                        name: name.to_owned(),
                    }
                });
                ServiceEvent::Added { who: who.collect() }
            }
        }
        203 | 204 | 229 if !by.is_empty() => ServiceEvent::Created {
            title: String::new(),
        },
        202 | 228 => ServiceEvent::Left,
        214 => ServiceEvent::Carriage {
            carriage: Carriage::Sms,
        },
        215 => ServiceEvent::Carriage {
            carriage: Carriage::Rcs,
        },
        _ if !words.is_empty() => ServiceEvent::Note { text: words },
        244 => ServiceEvent::Call {
            missed: true,
            video: true,
            seconds: 0,
        },
        _ => return None,
    };
    // 202 and 228 are this account's own leaving.
    let sender = if matches!(event, ServiceEvent::Left) {
        ME.to_owned()
    } else if by.is_empty() {
        text.sender.clone()
    } else {
        by
    };
    Some(Message {
        id: text.id.clone(),
        chat: text.conversation.clone(),
        at: text.at / 1000,
        outgoing: sender == ME,
        sender,
        service: Some(event),
        ..Message::default()
    })
}
