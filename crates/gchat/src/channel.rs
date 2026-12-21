//! The channel events arrive on: one long answer after another
//! (Google's "WebChannel", version 8).

use futures::StreamExt;
use serde_json::Value;
use std::time::Duration;

use crate::pblite::{Pblite, Pieces};
use crate::web::{unreachable, Ask, Failed, Web};
use crate::wire;

/// Google says something at least this often.
const SILENCE: Duration = Duration::from_secs(60);

/// Where one channel is.
pub struct Channel {
    sid: String,
    /// The next request's number.
    request: u64,
    /// The last array taken.
    taken: i64,
    /// How many of our own events went out.
    said: u64,
}

fn once() -> String {
    crm_chat_account_kit::files::random_hex(6)
}

impl Channel {
    pub async fn register(web: &Web) -> Result<Self, Failed> {
        let url = web.page(
            "/u/0/webchannel/register",
            &[("ignore_compass_cookie", "1")],
        )?;
        let answer = web
            .send(Ask::get(url).header("content-type", "application/x-protobuf"))
            .await?;
        if !answer.status().is_success() {
            return Err(Failed::Other(format!(
                "Google Chat did not open its channel ({})",
                answer.status().as_u16()
            )));
        }
        let number = u64::from_str_radix(&crm_chat_account_kit::files::random_hex(4), 16);
        Ok(Self {
            sid: String::new(),
            request: number.unwrap_or(1) % 90_000 + 10_000,
            taken: 0,
            said: 0,
        })
    }

    /// One long answer, its events handed to `heard` as they come. Answers
    /// when Google ends it, as it does now and then; the next call goes on.
    /// `open` is called once the channel has a session.
    pub async fn listen(
        &mut self,
        web: &Web,
        open: &mut (dyn FnMut() + Send),
        heard: &(impl AsyncHeard + ?Sized),
    ) -> Result<(), Failed> {
        let request = self.request.to_string();
        let taken = self.taken.to_string();
        let once = once();
        let mut query = vec![("VER", "8")];
        if self.sid.is_empty() {
            self.request += 1;
            query.extend([
                ("RID", request.as_str()),
                ("CVER", "22"),
                ("$req", "count=1&ofs=0&req0_data=%5B%5D"),
                ("SID", "null"),
            ]);
        } else {
            query.extend([
                ("RID", "rpc"),
                ("SID", self.sid.as_str()),
                ("AID", taken.as_str()),
                ("CI", "0"),
                ("TYPE", "xmlhttp"),
            ]);
        }
        query.extend([("t", "1"), ("zx", once.as_str())]);
        let mut ask = Ask::get(web.page("/u/0/webchannel/events", &query)?);
        ask.wait = None;
        let answer = web.send(ask).await?;
        match answer.status().as_u16() {
            200 => {}
            // The session is gone: "Unknown SID".
            400 | 404 | 410 => return Err(Failed::Channel),
            status => {
                return Err(Failed::Other(format!(
                    "Google Chat's channel answered with an error ({status})"
                )))
            }
        }
        let opened = answer
            .headers()
            .get("x-http-initial-response")
            .and_then(|value| session_in(value.to_str().ok()?));
        if let Some(sid) = opened.filter(|sid| *sid != self.sid) {
            self.sid = sid;
            self.taken = 0;
            self.said = 0;
            self.ping(web).await?;
            open();
        } else if self.sid.is_empty() {
            return Err(Failed::Channel);
        }
        let mut stream = answer.bytes_stream();
        let mut pieces = Pieces::default();
        loop {
            let bytes = match tokio::time::timeout(SILENCE, stream.next()).await {
                Err(_) => return Err(Failed::Other("Google Chat went silent".to_owned())),
                Ok(None) => return Ok(()),
                Ok(Some(bytes)) => bytes.map_err(unreachable)?,
            };
            for piece in pieces.feed(&bytes) {
                for array in piece.as_array().into_iter().flatten() {
                    if let Some(event) = events(&array[1]) {
                        heard.heard(event).await;
                    }
                    self.taken = array[0].as_i64().unwrap_or(self.taken);
                }
            }
        }
    }

    /// Tells Google that someone is here, so that events come.
    async fn ping(&mut self, web: &Web) -> Result<(), Failed> {
        let say = wire::Say {
            ping: Some(wire::Ping {
                state: 1,
                focus: 1,
                interactive: 1,
                notifications: true,
            }),
        };
        self.say(web, &say).await
    }

    async fn say(&mut self, web: &Web, say: &wire::Say) -> Result<(), Failed> {
        let url = web.page(
            "/u/0/webchannel/events",
            &[
                ("VER", "8"),
                ("RID", &self.request.to_string()),
                ("t", "1"),
                ("SID", &self.sid),
                ("AID", &self.taken.to_string()),
            ],
        )?;
        self.request += 1;
        let body = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("count", "1")
            .append_pair("ofs", &self.said.to_string())
            .append_pair("req0_data", &say.write().to_string())
            .finish();
        self.said += 1;
        let ask = Ask::post(url, body.into_bytes())
            .header("content-type", "application/x-www-form-urlencoded");
        match web.send(ask).await?.status() {
            status if status.is_success() => Ok(()),
            _ => Err(Failed::Channel),
        }
    }
}

/// Who takes the events.
#[crm_chat_account_kit::async_trait]
pub trait AsyncHeard: Sync {
    async fn heard(&self, event: wire::Event);
}

/// `[[0,["c","<session>","",8,12]]]`.
fn session_in(text: &str) -> Option<String> {
    let value: Value = serde_json::from_str(text).ok()?;
    let sid = value.get(0)?.get(1)?.get(1)?.as_str()?;
    (!sid.is_empty()).then(|| sid.to_owned())
}

/// The events of one array; `["noop"]` only keeps the connection alive.
fn events(array: &Value) -> Option<wire::Event> {
    let first = array.get(0)?;
    let mut heard = wire::Heard::default();
    if first.is_array() {
        heard.read(first);
    }
    heard.event
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_session_is_read_from_the_header() {
        let header = r#"[[0,["c","abc_123","",8,12]]]"#;
        assert_eq!(session_in(header).as_deref(), Some("abc_123"));
        assert_eq!(session_in("[]"), None);
    }

    #[test]
    fn events_are_told_from_keepalives() {
        assert_eq!(events(&json!(["noop"])), None);
        let typing = json!([[[[null, null, ["dmid"]], null, 29, [
            {"26": [1, ["42"], [[null, null, ["dmid"]]]], "12": 29}
        ]]]]);
        let event = events(&typing).unwrap();
        assert_eq!(event.group.unwrap().name().as_deref(), Some("dm-dmid"));
        let typing = event.body.unwrap().typing.unwrap();
        assert_eq!((typing.state, typing.who.unwrap().id.as_str()), (1, "42"));
    }
}
