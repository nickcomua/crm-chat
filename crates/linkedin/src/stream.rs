//! The long answer LinkedIn's events come in: lines of `data: {…}`.

use std::time::Duration;

use crm_chat_chrome_net::wreq::Response;
use futures::stream::{BoxStream, StreamExt};
use serde_json::Value;

use crate::web::{unreachable, Failed};

/// LinkedIn's own heartbeats come far more often.
const SILENCE: Duration = Duration::from_secs(180);
/// No event is as long.
const LONGEST: usize = 8 << 20;

/// What one event says.
#[derive(Debug, PartialEq)]
pub enum Heard {
    Connected,
    /// A chat as it is now; without it, some chat changed.
    Chat(Option<Value>),
    ChatGone(Value),
    Message(Value),
    Seen(Value),
    Reaction(Value),
    Typing(Value),
    Other,
}

const EVENT: &str = "com.linkedin.realtimefrontend.DecoratedEvent";
const CONNECTED: &str = "com.linkedin.realtimefrontend.ClientConnection";

fn heard(mut said: Value) -> Heard {
    if said[CONNECTED].is_object() {
        return Heard::Connected;
    }
    let event = &mut said[EVENT];
    // `urn:li-realtime:<topic>:<whose>`.
    let topic = event["topic"].as_str().unwrap_or_default();
    let topic = topic.split(':').nth(2).unwrap_or_default().to_owned();
    let mut take = |name: &str| -> Option<Value> {
        let key = format!("doDecorate{name}MessengerRealtimeDecoration");
        let found = event["payload"]["data"][key]["result"].take();
        found.is_object().then_some(found)
    };
    let found = match topic.as_str() {
        "conversationsTopic" => return Heard::Chat(take("Conversation")),
        "conversationDeletesTopic" => take("ConversationDelete").map(Heard::ChatGone),
        "messagesTopic" => take("Message").map(Heard::Message),
        "messageSeenReceiptsTopic" => take("SeenReceipt").map(Heard::Seen),
        "messageReactionSummariesTopic" => take("RealtimeReactionSummary").map(Heard::Reaction),
        "typingIndicatorsTopic" => take("TypingIndicator").map(Heard::Typing),
        _ => None,
    };
    found.unwrap_or(Heard::Other)
}

pub struct Stream {
    answer: BoxStream<'static, Result<Vec<u8>, Failed>>,
    held: Vec<u8>,
}

impl Stream {
    pub fn new(answer: Response) -> Self {
        Self {
            answer: answer
                .bytes_stream()
                .map(|piece| Ok(piece.map_err(unreachable)?.to_vec()))
                .boxed(),
            held: Vec::new(),
        }
    }

    /// The next event; `None` once LinkedIn ends the answer, which it does
    /// now and then. May be dropped halfway: nothing read is lost.
    pub async fn next(&mut self) -> Result<Option<Heard>, Failed> {
        loop {
            while let Some(end) = self.held.iter().position(|byte| *byte == b'\n') {
                let line: Vec<u8> = self.held.drain(..=end).collect();
                if let Some(data) = line.strip_prefix(b"data:") {
                    match serde_json::from_slice(data) {
                        Ok(said) => return Ok(Some(heard(said))),
                        Err(error) => tracing::debug!("an event was not read: {error}"),
                    }
                }
            }
            if self.held.len() > LONGEST {
                return Err(Failed::Other("LinkedIn sent an endless event".to_owned()));
            }
            let piece = tokio::time::timeout(SILENCE, self.answer.next())
                .await
                .map_err(|_| Failed::Other("LinkedIn fell silent".to_owned()))?;
            match piece {
                Some(piece) => self.held.extend_from_slice(&piece?),
                None => return Ok(None),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn events_are_told_apart() {
        assert_eq!(heard(json!({ CONNECTED: { "id": "x" } })), Heard::Connected);
        let event = |topic: &str, data: Value| {
            heard(json!({ EVENT: {
                "topic": format!("urn:li-realtime:{topic}:urn:li-realtime:myself"),
                "payload": { "data": data },
            }}))
        };
        assert_eq!(
            event(
                "messagesTopic",
                json!({ "doDecorateMessageMessengerRealtimeDecoration": { "result": { "a": 1 } } })
            ),
            Heard::Message(json!({ "a": 1 }))
        );
        assert_eq!(event("conversationsTopic", json!({})), Heard::Chat(None));
        assert_eq!(event("messagesTopic", json!({})), Heard::Other);
        assert_eq!(event("jobPostingPersonalTopic", json!({})), Heard::Other);
        assert_eq!(heard(json!({ "x": 1 })), Heard::Other);
    }
}
