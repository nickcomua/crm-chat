//! Grey lines: what happened in a chat, among its messages.

use crm_chat_account_kit::model::Message;
use crm_chat_account_kit::Hub;
use crm_chat_core::ServiceEvent;
use crm_chat_network::Result;
use presage::libsignal_service::prelude::Uuid;

use crate::convert::message_id;

/// Puts a line in `chat`: `who` did it at `time`.
pub fn tell(hub: &Hub, chat: &str, time: u64, who: Uuid, event: ServiceEvent) -> Result<()> {
    let sender = who.to_string();
    let message = Message {
        id: message_id(time, who),
        chat: chat.to_owned(),
        at: i64::try_from(time).unwrap_or(i64::MAX),
        outgoing: sender == hub.me(),
        sender,
        service: Some(event),
        ..Message::default()
    };
    hub.message(message, None)
}
