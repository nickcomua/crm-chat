//! What a chat holds, for the list ([`Network::talk`]): the network's own
//! lines, and whether A ever answered. `POST /world/talk` `{on?}` has the
//! mock prove it, as Messenger does; until then it does not know, and every
//! chat is shown.
//!
//! [`Network::talk`]: crm_chat_network::Network::talk

use crm_chat_core::{Said, ServiceEvent, Talk, Talked};
use crm_chat_network::{Error, Result};
use serde_json::{json, Value};

use crate::network::MockNetwork;
use crate::world::{Msg, State, Who};

/// Whether a message is only the network's own line.
pub(crate) fn is_line(message: &Msg) -> bool {
    message.service.as_ref().is_some_and(line)
}

fn line(event: &ServiceEvent) -> bool {
    matches!(event, ServiceEvent::Note { .. })
}

/// Kinds of message with nothing of the sender's own, by the names
/// `/world/unshown` takes.
pub(crate) fn passes_on(message: &Msg) -> bool {
    matches!(
        message.unshown.as_deref(),
        Some("Story" | "Shared post" | "Reel")
    )
}

pub(crate) fn talk(state: &State, chat: &str, who: Who) -> Result<Talked> {
    if !state.world.settings.talk {
        return Ok(Talk::Unknown.into());
    }
    let messages = state.visible_messages(chat, None, who)?;
    let said = messages.iter().rev().map(|message| Said::of(message, line));
    Ok(Talked::of(said, true))
}

pub(crate) fn world_op(network: &MockNetwork, op: &str, body: &Value) -> Option<Result<Value>> {
    if op != "talk" {
        return None;
    }
    let on = body.get("on").and_then(Value::as_bool).unwrap_or(true);
    Some(
        network
            .write(|state| {
                state.world.settings.talk = on;
                Ok::<_, Error>(())
            })
            .map(|()| json!({})),
    )
}
