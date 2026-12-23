//! Which way a chat's messages go (`carrierTexts`), as Google Messages has
//! it: over the internet (RCS) or through the phone's carrier (SMS, MMS),
//! which A's account may use only once A allowed it.
//!
//! Every chat of a mock posing as Google Messages goes by RCS until the
//! control port says otherwise; on the other networks a chat has no way at
//! all until then. What A writes in a chat it may not write in is refused
//! here too, as the real client refuses it before the phone hears of it, so
//! a page that offered it anyway fails its scenario.
//!
//! | op (`/world/…`) | body | answers |
//! |---|---|---|
//! | `carriage` | `{chat, carriage?: "Rcs"\|"Sms"\|"Mms", noReplies?: bool, encrypted?: bool}` | `{}`: how the chat's messages go from now on, whether its sender takes answers, and whether they are encrypted; the page hears of it |
//! | `rcs` | `{on}` | `{}`: RCS is on on the phone, or off or not connected yet |
//! | `carrier_texts` | `{account?}` | whether A allowed SMS and MMS |

use async_trait::async_trait;
use crm_chat_core::{Carriage, Closed, Network};
use crm_chat_network::{vocabulary, CarrierTexts, Error, Result};
use serde_json::{json, Value};

use crate::control::{arg_or, place};
use crate::world::{ChatData, State, Who, A};
use crate::MockNetwork;

const CARRIER_OFF: &str = "This would go as SMS or MMS, which your carrier may charge for. Allow SMS and MMS for this account first";
const NO_REPLIES: &str = "This sender takes no answers";

impl State {
    /// The way the chat's next message goes.
    pub(crate) fn carriage_of(&self, chat: &ChatData) -> Option<Carriage> {
        let ways = crate::poses::has(self.pose, vocabulary::CARRIER_TEXTS);
        // A card without RCS sends SMS.
        let bare =
            self.world.rcs_off || self.sim_of(chat).is_some_and(|card| card.rcs != Some(true));
        bare.then_some(Carriage::Sms)
            .or(chat.carriage)
            .or((self.pose == Network::GoogleMessages).then_some(Carriage::Rcs))
            .filter(|_| ways)
    }

    /// The way a message with or without a file goes there: a file through
    /// the carrier is an MMS.
    pub(crate) fn way_of(&self, chat: &ChatData, file: bool) -> Option<Carriage> {
        self.carriage_of(chat).map(|way| match way {
            Carriage::Sms if file => Carriage::Mms,
            way => way,
        })
    }

    /// Why this device of A's cannot write there.
    pub(crate) fn closed_for(&self, chat: &ChatData, who: Who) -> Option<Closed> {
        let account = who.account?;
        if chat.one_way {
            return Some(Closed::NoReplies);
        }
        let rule = chat.rule_for(who.user, self.now());
        if rule.closed.is_some() {
            return rule.closed;
        }
        let carrier = self
            .carriage_of(chat)
            .is_some_and(crm_chat_core::Carriage::by_carrier);
        let why = if self.world.rcs_off {
            Closed::RcsOff
        } else {
            Closed::CarrierOff
        };
        (carrier && !self.world.carrier_texts.contains(account)).then_some(why)
    }

    /// Refuses what this device would write there, if it is closed.
    pub(crate) fn open_for(&self, key: &str, who: Who) -> Result<()> {
        if self.secret_ended(key) {
            return Err(Error::new("This secret chat has ended"));
        }
        match self.closed_for(self.chat(key)?, who) {
            Some(Closed::NoReplies) => Err(Error::new(NO_REPLIES)),
            Some(Closed::CarrierOff | Closed::RcsOff) => Err(Error::new(CARRIER_OFF)),
            // The chat's own rules are of messages (`crate::groups`): a
            // reaction may go where none can be written.
            _ => Ok(()),
        }
    }
}

#[async_trait]
impl CarrierTexts for MockNetwork {
    async fn carrier_texts(&self, id: &str) -> Result<bool> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            Ok(state.world.carrier_texts.contains(id))
        })
    }

    async fn set_carrier_texts(&self, id: &str, on: bool) -> Result<()> {
        self.write(|state| {
            Self::signed_in(state, id)?;
            if on {
                state.world.carrier_texts.insert(id.to_owned());
            } else {
                state.world.carrier_texts.remove(id);
            }
            Ok(())
        })
    }
}

/// The world's operations of the module's table; `None` for any other.
pub(crate) fn world_op(network: &MockNetwork, op: &str, body: &Value) -> Option<Result<Value>> {
    match op {
        "carriage" => Some(set_carriage(network, body)),
        "rcs" => Some(arg_or(body, "on", true).and_then(|on| {
            network.write(|state| {
                state.world.rcs_off = !on;
                state.refresh_all();
                Ok(json!({}))
            })
        })),
        "carrier_texts" => Some(arg_or(body, "account", A.to_owned()).and_then(|account| {
            network.read(|state| Ok(json!(state.world.carrier_texts.contains(&account))))
        })),
        _ => None,
    }
}

fn set_carriage(network: &MockNetwork, body: &Value) -> Result<Value> {
    let at = place(body, "chat")?;
    let carriage: Option<Carriage> = arg_or(body, "carriage", None)?;
    let no_replies: Option<bool> = arg_or(body, "noReplies", None)?;
    let encrypted: Option<bool> = arg_or(body, "encrypted", None)?;
    let peer = network.peer_b();
    network.write(|state| {
        let (key, _) = peer.resolve(state, &at)?;
        let chat = state.chat_mut(&key)?;
        chat.carriage = carriage.or(chat.carriage);
        chat.one_way = no_replies.unwrap_or(chat.one_way);
        chat.encrypted = encrypted.unwrap_or(chat.encrypted);
        state.refresh(&key);
        Ok(json!({}))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crm_chat_core::SendOptions;
    use crm_chat_network::Network as _;

    async fn online(name: &str) -> (MockNetwork, std::path::PathBuf) {
        let root = std::env::temp_dir().join(format!(
            "crm-chat-mock-carriage-{name}-{}",
            std::process::id()
        ));
        let network = MockNetwork::posing_as(root.clone(), Network::GoogleMessages);
        network.restore().await.expect("restored");
        (network, root)
    }

    async fn say(network: &MockNetwork, text: &str) -> Result<crm_chat_core::Message> {
        network
            .send_message(A, "a:b", text, None, &SendOptions::default())
            .await
    }

    async fn row(network: &MockNetwork) -> crm_chat_core::ChatPreview {
        let rows = network.chat_previews(A).await.expect("rows");
        rows.into_iter().find(|row| row.id == "a:b").expect("b")
    }

    #[tokio::test]
    async fn a_chat_by_the_carrier_is_closed_until_a_allows_it() {
        let (network, root) = online("off").await;
        assert_eq!(row(&network).await.carriage, Some(Carriage::Rcs));
        assert_eq!(row(&network).await.closed, None);
        let first = say(&network, "One").await;
        let first = first.expect("by RCS");
        assert_eq!(first.carriage, Some(Carriage::Rcs));
        set_carriage(&network, &json!({"carriage": "Sms"})).expect("set");
        assert_eq!(row(&network).await.closed, Some(Closed::CarrierOff));
        let refused = say(&network, "Two").await;
        assert_eq!(refused.expect_err("off").to_string(), CARRIER_OFF);
        let own = network.carrier_text().expect("carrierTexts");
        assert!(!own.carrier_texts(A).await.expect("off"));
        own.set_carrier_texts(A, true).await.expect("allowed");
        assert_eq!(row(&network).await.closed, None);
        let sent = say(&network, "Two").await;
        assert_eq!(sent.expect("sent").carriage, Some(Carriage::Sms));
        // The earlier one went the way it went.
        let seen = network
            .read(|state| state.visible_messages("b", None, Who::device(A)))
            .expect("the messages");
        assert_eq!(seen[0].carriage, Some(Carriage::Rcs));
        assert_eq!(seen[1].carriage, Some(Carriage::Sms));
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn a_sender_that_takes_no_answers_gets_none_whatever_a_allowed() {
        let (network, root) = online("noreplies").await;
        network.set_carrier_texts(A, true).await.expect("allowed");
        let sent = say(&network, "One").await.expect("sent");
        set_carriage(&network, &json!({"carriage": "Sms", "noReplies": true})).expect("set");
        assert_eq!(row(&network).await.closed, Some(Closed::NoReplies));
        let refused = say(&network, "Two").await;
        assert_eq!(refused.expect_err("closed").to_string(), NO_REPLIES);
        // Nor a reaction, which would go as one.
        let reacted = network.react(A, "a:b", &sent.id, "👍", true).await;
        assert_eq!(reacted.expect_err("closed").to_string(), NO_REPLIES);
        let _ = std::fs::remove_dir_all(root);
    }
}
