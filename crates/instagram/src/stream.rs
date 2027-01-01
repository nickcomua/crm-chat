//! The gateway's further services beside the changes (`live`): a stream of
//! `streamcontroller`, which the page subscribes to one thing over, and
//! what `mqttbypass` (`typing`) shares with it. Both carry Thrift.
//!
//! What is written and read here is as Instagram's own public page code has
//! it (`DGWRequestStreamClient`, 2026-12-23).

use std::time::Duration;

use serde_json::Value as Json;
use url::Url;

use crate::live::{Link, AUTH_TYPE};
use crate::meta::dgw::Frame;
use crate::meta::http::Http;
use crate::thrift::{Struct, Value};
use crate::Error;

pub(crate) const STREAM: u16 = 0;
/// How often the page pings the gateway.
pub(crate) const PING: Duration = Duration::from_secs(10);
/// How long the gateway may take to accept a stream.
const PATIENCE: Duration = Duration::from_secs(5);
/// A stream's status once it runs.
const STARTED: i64 = 2;

/// Who opens a socket.
#[derive(Debug, Clone)]
pub(crate) struct Who {
    pub app_id: String,
    pub user_id: String,
    pub device_id: String,
}

/// The address of one of the gateway's other services.
pub(crate) fn address(gateway: &Url, service: &str, who: &Who, last: (&str, &str)) -> Url {
    let mut url = gateway.join(service).expect("a service's name");
    url.query_pairs_mut()
        .append_pair("x-dgw-appid", &who.app_id)
        .append_pair("x-dgw-appversion", "0")
        .append_pair("x-dgw-authtype", AUTH_TYPE)
        .append_pair("x-dgw-version", "5")
        .append_pair("x-dgw-uuid", &who.user_id)
        .append_pair("x-dgw-tier", "prod")
        .append_pair("x-dgw-deviceid", &who.device_id)
        .append_pair(last.0, last.1);
    // As the page leaves it.
    Url::parse(&url.as_str().replace("%3A", ":")).unwrap_or(url)
}

pub(crate) fn data(seq: u16, ack_wanted: bool, message: &Struct) -> Frame {
    Frame::Data {
        stream: STREAM,
        seq,
        ack_wanted,
        payload: message.encode(),
    }
}

fn refused() -> Error {
    Error::LoggedOut("the gateway refused the login".into())
}

/// Reads until `wanted` is there; what comes before it is of no use.
pub(crate) async fn wait_for(
    link: &mut Link,
    wanted: impl Fn(&Frame) -> bool,
) -> Result<(), Error> {
    let wait = async {
        loop {
            let frames = link.receive().await?;
            let frames = frames.ok_or_else(|| Error::Http("the gateway hung up".into()))?;
            for frame in &frames {
                match frame {
                    Frame::Ping => link.send(&[Frame::Pong]).await?,
                    Frame::Other { kind: 4, .. } => return Err(refused()),
                    _ => {}
                }
            }
            if frames.iter().any(&wanted) {
                return Ok(());
            }
        }
    };
    let waited = tokio::time::timeout(PATIENCE, wait).await;
    waited.unwrap_or_else(|_| Err(Error::Http("the gateway does not answer".into())))
}

/// What came over a stream's socket.
pub(crate) enum Came {
    Frames(Vec<Frame>),
    /// Nothing for as long as the page waits before it pings.
    Quiet,
    Closed,
}

/// One stream of `streamcontroller`, over a socket of its own.
pub(crate) struct Stream {
    link: Link,
    amended: i64,
    /// The newest change the gateway said it took, by its number.
    taken: Option<i64>,
    /// The gateway said that it began.
    pub started: bool,
}

impl Stream {
    /// Subscribes to what `headers` name, with `body` as its request.
    pub async fn open(
        http: &Http,
        gateway: &Url,
        who: &Who,
        headers: &[(&str, &str)],
        body: &Json,
    ) -> Result<Self, Error> {
        let last = ("x-dgw-app-stream-group", "group1");
        let mut link =
            Link::connect(&address(gateway, "streamcontroller", who, last), http).await?;
        let common = [
            ("xrs-body", "true"),
            ("XRS-Accept-Ack", "RSAck"),
            ("XRSS-http_referer", "https://www.instagram.com/direct/"),
        ];
        let asked: serde_json::Map<String, Json> = headers
            .iter()
            .chain(&common)
            .map(|(name, value)| (format!("x-dgw-app-{name}"), Json::from(*value)))
            .collect();
        link.send(&[Frame::Open {
            stream: STREAM,
            payload: Json::from(asked).to_string().into_bytes(),
        }])
        .await?;
        wait_for(&mut link, |frame| matches!(frame, Frame::Open { .. })).await?;
        let body = Struct(vec![(1, Value::Bytes(body.to_string().into_bytes()))]);
        let request = Struct(vec![(2, Value::Struct(body))]);
        link.send(&[data(0, true, &request)]).await?;
        Ok(Self {
            link,
            amended: 0,
            taken: None,
            started: false,
        })
    }

    /// Changes what the stream was asked for.
    pub async fn amend(&mut self, change: &Json) -> Result<(), Error> {
        let amend = Struct(vec![
            (1, Value::Int(self.amended)),
            (2, Value::Bytes(change.to_string().into_bytes())),
        ]);
        self.amended += 1;
        let message = Struct(vec![(3, Value::Struct(amend))]);
        self.link.send(&[data(0, false, &message)]).await
    }

    /// Waits until the gateway took the last change, or `patience` is over;
    /// what comes meanwhile is of no use any more.
    pub async fn taken(&mut self, patience: Duration) -> bool {
        let wait = async {
            while self.taken < Some(self.amended - 1) {
                let came = self.receive().await.ok()?;
                self.take(came).await.ok()??;
            }
            Some(())
        };
        matches!(tokio::time::timeout(patience, wait).await, Ok(Some(())))
    }

    /// Waits for what comes next. Nothing is lost when this is given up.
    pub async fn receive(&mut self) -> Result<Came, Error> {
        match tokio::time::timeout(PING, self.link.receive()).await {
            Err(_) => Ok(Came::Quiet),
            Ok(frames) => Ok(frames?.map_or(Came::Closed, Came::Frames)),
        }
    }

    /// Answers what came, and takes the subscription's data out of it;
    /// `None` when the stream is over.
    pub async fn take(&mut self, came: Came) -> Result<Option<Vec<Vec<u8>>>, Error> {
        let frames = match came {
            Came::Closed => return Ok(None),
            Came::Quiet => {
                self.link.send(&[Frame::Ping]).await?;
                return Ok(Some(Vec::new()));
            }
            Came::Frames(frames) => frames,
        };
        let mut told = Vec::new();
        for frame in frames {
            match frame {
                Frame::Ping => self.link.send(&[Frame::Pong]).await?,
                Frame::Data {
                    stream,
                    seq,
                    ack_wanted,
                    payload,
                } => {
                    if ack_wanted {
                        self.link.send(&[Frame::Ack { stream, seq }]).await?;
                    }
                    let read = read(&payload)?;
                    self.started |= read.started;
                    self.taken = self.taken.max(read.taken);
                    told.extend(read.data);
                }
                Frame::Other { kind: 4, .. } => return Err(refused()),
                // The gateway ends the stream, or asks to come again.
                Frame::Other {
                    kind: 3 | 14 | 16, ..
                } => return Ok(None),
                _ => {}
            }
        }
        Ok(Some(told))
    }
}

/// What a message of a stream says.
#[derive(Debug, Default, PartialEq, Eq)]
struct Read {
    /// The stream began.
    started: bool,
    /// The change it answers.
    taken: Option<i64>,
    data: Vec<Vec<u8>>,
}

/// An error when it says that the stream ended.
fn read(payload: &[u8]) -> Result<Read, Error> {
    let message = Struct::decode(payload)?;
    let mut read = Read::default();
    for delta in message
        .inner(5)
        .map(|response| response.list(2))
        .unwrap_or_default()
    {
        let Value::Struct(delta) = delta else {
            continue;
        };
        if let Some(ended) = delta.inner(5) {
            let said = String::from_utf8_lossy(ended.bytes(2).unwrap_or_default());
            return Err(Error::Protocol(format!(
                "the stream ended: {} {said}",
                ended.int(1).unwrap_or_default()
            )));
        }
        read.started |= delta.int(1) == Some(STARTED);
        read.taken = read.taken.max(delta.inner(6).and_then(|ack| ack.int(1)));
        if let Some(data) = delta.inner(4).and_then(|data| data.bytes(1)) {
            read.data.push(data.to_vec());
        }
    }
    Ok(read)
}

/// A message of a stream with this in it, as the gateway sends it.
#[cfg(test)]
pub(crate) fn message(json: &str) -> Vec<u8> {
    let data = Struct(vec![(1, Value::Bytes(json.as_bytes().to_vec()))]);
    let delta = Struct(vec![(4, Value::Struct(data))]);
    let started = Struct(vec![(1, Value::Int(STARTED))]);
    let deltas = Value::List(vec![Value::Struct(started), Value::Struct(delta)]);
    let response = Struct(vec![(2, deltas)]);
    Struct(vec![(5, Value::Struct(response))]).encode()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_is_read_and_a_stream_that_ends_says_so() {
        let began = Read {
            started: true,
            taken: None,
            data: vec![b"{}".to_vec()],
        };
        assert_eq!(read(&message("{}")).unwrap(), began);
        let ended = Struct(vec![
            (1, Value::Int(50)),
            (2, Value::Bytes(b"gone".to_vec())),
        ]);
        let delta = Value::Struct(Struct(vec![(5, Value::Struct(ended))]));
        let response = Struct(vec![(2, Value::List(vec![delta]))]);
        let message = Struct(vec![(5, Value::Struct(response))]).encode();
        assert!(read(&message).is_err());
    }

    #[test]
    fn the_services_are_beside_the_changes() {
        let gateway = Url::parse(crate::live::GATEWAY).unwrap();
        let who = Who {
            app_id: "9".into(),
            user_id: "1001".into(),
            device_id: "dev".into(),
        };
        let last = ("x-dgw-app-stream-group", "group1");
        let url = address(&gateway, "streamcontroller", &who, last);
        assert_eq!(
            url.as_str(),
            "wss://gateway.instagram.com/ws/streamcontroller?x-dgw-appid=9&x-dgw-appversion=0&x-dgw-authtype=6:0&x-dgw-version=5&x-dgw-uuid=1001&x-dgw-tier=prod&x-dgw-deviceid=dev&x-dgw-app-stream-group=group1"
        );
    }
}
