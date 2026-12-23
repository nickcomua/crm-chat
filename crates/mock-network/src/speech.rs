//! The mock's own speech recogniser (`speechToText`): every voice and round
//! video message says what the control port last set, and A may ask for a
//! number of them, as Telegram allows an account without Premium.
//!
//! | op (`/world/…`) | body | answers |
//! |---|---|---|
//! | `speech` | `{text?, left?: number\|null, longest?: number\|null}` | `{asked}`: what recordings say from now on and what A may have recognised; how many A had recognised |

use async_trait::async_trait;
use crm_chat_core::{MediaKind, SpeechAllowance, Transcript};
use crm_chat_network::{Error, Result, SpeechToText};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::control::arg_or;
use crate::MockNetwork;

/// What the network's recogniser hears, and for whom.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Speech {
    pub text: String,
    pub allowance: SpeechAllowance,
    /// How many messages A had recognised.
    pub asked: u32,
}

impl Default for Speech {
    fn default() -> Self {
        Self {
            text: "What the network heard".into(),
            allowance: SpeechAllowance::default(),
            asked: 0,
        }
    }
}

#[async_trait]
impl SpeechToText for MockNetwork {
    async fn transcribe(&self, id: &str, chat_id: &str, message_id: &str) -> Result<Transcript> {
        let (key, _) = self.chat(id, chat_id)?;
        let message = crate::world::mid(message_id)?;
        self.write(|state| {
            state.refuse("speech")?;
            let media = state
                .chat(&key)?
                .msg(message)
                .ok_or_else(|| Error::new("No such message"))?
                .media
                .as_ref();
            let seconds = media
                .filter(|media| matches!(media.kind, MediaKind::Voice | MediaKind::VideoNote))
                .map(|media| media.duration)
                .ok_or_else(|| Error::new("There is no speech in this message"))?;
            let speech = &mut state.world.speech;
            let longest = speech.allowance.longest;
            if longest.is_some_and(|most| i64::from(seconds) > i64::from(most)) {
                return Err(Error::new("This voice message is too long"));
            }
            match &mut speech.allowance.left {
                Some(0) => return Err(Error::new("No free transcriptions are left this week")),
                Some(left) => *left -= 1,
                None => {}
            }
            speech.asked += 1;
            Ok(Transcript {
                text: speech.text.clone(),
                ..Transcript::default()
            })
        })
    }

    async fn speech_allowance(&self, id: &str) -> Result<SpeechAllowance> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            Ok(state.world.speech.allowance.clone())
        })
    }
}

/// The world's operation of the module's table; `None` for any other.
pub(crate) fn world_op(network: &MockNetwork, op: &str, body: &Value) -> Option<Result<Value>> {
    (op == "speech").then(|| {
        network.write(|state| {
            let speech = &mut state.world.speech;
            speech.text = arg_or(body, "text", speech.text.clone())?;
            // A null takes the limit away; a missing one leaves it.
            if body.get("left").is_some() {
                speech.allowance.left = arg_or(body, "left", None)?;
            }
            if body.get("longest").is_some() {
                speech.allowance.longest = arg_or(body, "longest", None)?;
            }
            Ok(json!({ "asked": speech.asked }))
        })
    })
}
