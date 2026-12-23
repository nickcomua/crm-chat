//! Grey lines among the mock's messages (`serviceLines`): what happened in a
//! chat, and messages of a kind the client cannot show, by name.
//!
//! | op (`/world/…`) | body | answers |
//! |---|---|---|
//! | `service` | `{chat, user?: "b", event: ServiceEvent}` | `{}`: `user` did that in the chat |
//! | `unshown` | `{chat, name, text?}` | `{}`: B sent a message of the kind `name` |

use crm_chat_core::{Sender, ServiceEvent};
use crm_chat_network::{vocabulary, Network as _, Result};
use serde_json::{json, Value};

use crate::control::{arg, arg_or, place};
use crate::world::{name_of, Content, Msg, State, Who, B};
use crate::MockNetwork;

/// A line's words for A's chat list.
pub(crate) fn words(m: &Msg, service: &ServiceEvent) -> String {
    let sender = Sender {
        id: format!("user:{}", m.from),
        name: name_of(&m.from).into(),
    };
    let me = crate::world::A;
    service.words(Some(&sender), m.from == me, &format!("user:{me}"))
}

impl State {
    /// `who` did something the network tells of in the chat, where the
    /// network the mock poses as has such lines.
    pub(crate) fn tell_line(&mut self, who: Who, key: &str, event: ServiceEvent) -> Result<()> {
        if !crate::poses::has(self.pose, vocabulary::SERVICE_LINES) {
            return Ok(());
        }
        let content = Content {
            service: Some(event),
            ..Content::default()
        };
        self.post(who, key, None, content).map(|_| ())
    }
}

/// The world's operations of the module's table; `None` for any other.
pub(crate) fn world_op(network: &MockNetwork, op: &str, body: &Value) -> Option<Result<Value>> {
    matches!(op, "service" | "unshown").then(|| tell(network, op, body))
}

fn tell(network: &MockNetwork, op: &str, body: &Value) -> Result<Value> {
    let at = place(body, "chat")?;
    let peer = network.peer_b();
    let user: String = arg_or(body, "user", B.to_owned())?;
    let content = if op == "service" {
        Content {
            service: Some(arg(body, "event")?),
            ..Content::default()
        }
    } else {
        let name: String = arg(body, "name")?;
        Content {
            text: arg_or(body, "text", name.clone())?,
            unshown: Some(name),
            ..Content::default()
        }
    };
    network.write(|state| {
        let (key, _) = peer.resolve(state, &at)?;
        state.post(Who::user(&user), &key, None, content)?;
        Ok(json!({}))
    })
}
