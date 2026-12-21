//! Socket Mode: Slack's events over a WebSocket this app opens.

use std::time::Duration;

use crm_chat_chrome_net::wreq::Upgraded;
use futures_util::{SinkExt, StreamExt};
use http::{HeaderMap, HeaderValue};
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::protocol::Role;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::WebSocketStream;

use crate::api::{unreachable, Failed};

/// Slack pings every few seconds; without anything for this long the
/// connection is dead.
const SILENCE: Duration = Duration::from_secs(90);
const OPENS_IN: Duration = Duration::from_secs(30);

/// What comes over the socket.
#[derive(Debug, PartialEq)]
pub enum Heard {
    /// The connection stands. `shared` is how many this Slack app has open:
    /// each event goes to one of them only.
    Hello { shared: u64 },
    /// An event, with the envelope to acknowledge.
    Event { envelope: String, event: Value },
    /// Slack wants this connection replaced by a new one.
    Renew,
    /// Socket Mode was switched off in the app's settings.
    Off,
    /// Nothing for this client.
    Other,
}

pub struct Socket(WebSocketStream<Upgraded>);

fn heard(text: &str) -> Heard {
    let Ok(mut said) = serde_json::from_str::<Value>(text) else {
        return Heard::Other;
    };
    match said["type"].as_str().unwrap_or_default() {
        "hello" => Heard::Hello {
            shared: said["num_connections"].as_u64().unwrap_or(1),
        },
        "disconnect" if said["reason"] == "link_disabled" => Heard::Off,
        "disconnect" => Heard::Renew,
        _ => match said["envelope_id"].as_str().map(str::to_owned) {
            Some(envelope) => Heard::Event {
                envelope,
                event: said["payload"]["event"].take(),
            },
            None => Heard::Other,
        },
    }
}

impl Socket {
    pub async fn open(url: &str) -> Result<Self, Failed> {
        let mut headers = HeaderMap::new();
        headers.insert(
            http::header::USER_AGENT,
            HeaderValue::from_static(concat!("crm-chat/", env!("CARGO_PKG_VERSION"))),
        );
        let client = crm_chat_chrome_net::websocket_client("");
        let opened = tokio::time::timeout(
            OPENS_IN,
            crm_chat_chrome_net::websocket(&client, url, headers),
        )
        .await
        .map_err(|_| Failed::Other("Slack does not answer".to_owned()))?
        .map_err(unreachable)?;
        Ok(Self(
            WebSocketStream::from_raw_socket(opened.stream, Role::Client, None).await,
        ))
    }

    pub async fn next(&mut self) -> Result<Heard, Failed> {
        loop {
            let frame = tokio::time::timeout(SILENCE, self.0.next())
                .await
                .map_err(|_| Failed::Other("Slack fell silent".to_owned()))?
                .ok_or_else(|| Failed::Other("Slack closed the connection".to_owned()))?
                .map_err(unreachable)?;
            match frame {
                Message::Text(text) => return Ok(heard(&text)),
                // The library has the pong ready; it goes out with this.
                Message::Ping(_) => self.0.flush().await.map_err(unreachable)?,
                Message::Close(_) => {
                    return Err(Failed::Other("Slack closed the connection".to_owned()))
                }
                _ => {}
            }
        }
    }

    /// Tells Slack an event has arrived; it sends it again otherwise.
    pub async fn acknowledge(&mut self, envelope: &str) -> Result<(), Failed> {
        let text = json!({ "envelope_id": envelope }).to_string();
        self.0
            .send(Message::Text(text.into()))
            .await
            .map_err(unreachable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_are_told_apart() {
        assert_eq!(
            heard(r#"{"type":"hello","num_connections":2,"connection_info":{"app_id":"A1"}}"#),
            Heard::Hello { shared: 2 }
        );
        assert_eq!(
            heard(r#"{"type":"disconnect","reason":"refresh_requested"}"#),
            Heard::Renew
        );
        assert_eq!(
            heard(r#"{"type":"disconnect","reason":"link_disabled"}"#),
            Heard::Off
        );
        assert_eq!(
            heard(
                r#"{"envelope_id":"e1","type":"events_api","payload":{"event":{"type":"message"}}}"#
            ),
            Heard::Event {
                envelope: "e1".into(),
                event: json!({ "type": "message" }),
            }
        );
        assert_eq!(heard("nonsense"), Heard::Other);
    }
}
