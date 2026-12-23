//! The SIM cards of A's phone (`simCards`), as Google Messages has them: none
//! until the control port puts some in, and a chat goes by the first until A
//! or the phone takes another.
//!
//! | op (`/world/…`) | body | answers |
//! |---|---|---|
//! | `sims` | `{cards: [{id, name, number?, rcs?}]}` | `{}`: the phone has these cards from now on |
//! | `sim` | `{chat, sim?}` | the id of the card the chat goes by, after taking `sim` if given, as if on the phone |

use async_trait::async_trait;
use crm_chat_core::{ChatPreview, SimCard};
use crm_chat_network::{vocabulary, Error, Result, SimCards};
use serde_json::{json, Value};

use crate::control::{arg, arg_or, place};
use crate::world::{ChatData, State, Who};
use crate::MockNetwork;

impl State {
    /// The card the chat goes by, where there are several.
    pub(crate) fn sim_of(&self, chat: &ChatData) -> Option<&SimCard> {
        let cards = &self.world.sims;
        if cards.len() < 2 || !crate::poses::has(self.pose, vocabulary::SIM_CARDS) {
            return None;
        }
        let taken = cards
            .iter()
            .find(|card| Some(&card.id) == chat.sim.as_ref());
        taken.or_else(|| cards.first())
    }

    fn take_sim(&mut self, key: &str, sim: &str) -> Result<()> {
        if !self.world.sims.iter().any(|card| card.id == sim) {
            return Err(Error::new("The phone does not have this SIM card"));
        }
        self.chat_mut(key)?.sim = Some(sim.to_owned());
        self.refresh(key);
        Ok(())
    }
}

#[async_trait]
impl SimCards for MockNetwork {
    async fn sim_cards(&self, id: &str, chat_id: &str) -> Result<Vec<SimCard>> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            state.parse_chat(id, chat_id)?;
            Ok(state.world.sims.clone())
        })
    }

    async fn set_sim_card(&self, id: &str, chat_id: &str, sim: &str) -> Result<ChatPreview> {
        self.write(|state| {
            Self::signed_in(state, id)?;
            let (key, _) = state.parse_chat(id, chat_id)?;
            state.take_sim(&key, sim)?;
            Ok(state.preview(state.chat(&key)?, Who::device(id)))
        })
    }
}

/// The world's operations of the module's table; `None` for any other.
pub(crate) fn world_op(network: &MockNetwork, op: &str, body: &Value) -> Option<Result<Value>> {
    match op {
        "sims" => Some(arg(body, "cards").and_then(|cards| {
            network.write(|state| {
                state.world.sims = cards;
                state.refresh_all();
                Ok(json!({}))
            })
        })),
        "sim" => Some(sim_op(network, body)),
        _ => None,
    }
}

fn sim_op(network: &MockNetwork, body: &Value) -> Result<Value> {
    let at = place(body, "chat")?;
    let sim: Option<String> = arg_or(body, "sim", None)?;
    let peer = network.peer_b();
    network.write(|state| {
        let (key, _) = peer.resolve(state, &at)?;
        if let Some(sim) = sim {
            state.take_sim(&key, &sim)?;
        }
        let card = state.sim_of(state.chat(&key)?);
        Ok(json!(card.map(|card| &card.id)))
    })
}
