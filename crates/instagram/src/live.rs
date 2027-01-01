//! Live updates: Direct's "slide" sync over the gateway's `lightspeed`
//! service, as www.instagram.com's `WmiLsSubscription` runs it.
//!
//! The page opens one stream on `wss://gateway.instagram.com/ws/lightspeed`
//! and sends a resume request (type 2) for database 223 from the inbox's
//! `iris_inactive_subscription_uq_seq_id`. Its `sync_params` name the
//! GraphQL query the server runs for each change (`IGDSlideDeltaProcessorQuery`).
//! The server answers on that stream with JSON `{request_id, error_code,
//! payload}`, where `payload` is a base64 `LSResponse` protobuf:
//!
//! ```text
//! LSResponse     { 2: repeated Operation }
//! Operation      { 1: subscribe {2: subscribed seq, 3: latest seq}
//!                  2: resnapshot {2: message, 3: type}
//!                  3: delta {2: JSON text}
//!                  4: noop, 5: failure {2: message} }
//! ```
//!
//! A delta's JSON is a list of `{data: {slide_delta_processor: [mutation]}}`;
//! each mutation has a `__typename` (`SlideUQPPNewMessage`, …) and its
//! `uq_seq_id`, the next point to resume from.

use serde::{Deserialize, Serialize};
use url::Url;

use crate::meta::dgw::{Frame, Socket};
use crate::meta::http::Http;
use crate::Error;

/// The sync database of Instagram Direct on the web.
pub const DATABASE: i64 = 223;
/// The protocol version the page sends.
const VERSION: i64 = -3;
/// The gateway's endpoint and service.
pub const GATEWAY: &str = "wss://gateway.instagram.com/ws/lightspeed";
/// `DGWAuth.INSTAGRAM`.
pub const AUTH_TYPE: &str = "6:0";

#[derive(Serialize)]
struct Envelope<'a> {
    app_id: &'a str,
    device_id: &'a str,
    payload: String,
    request_id: u64,
    #[serde(rename = "type")]
    kind: u8,
}

#[derive(Serialize)]
struct ResumePayload {
    database: i64,
    epoch_id: i64,
    failure_count: u32,
    last_applied_cursor: String,
    sync_params: String,
    version: i64,
}

#[derive(Serialize)]
struct SyncParams<'a> {
    user_agent: &'a str,
    snapshot_at_ms: i64,
    prevalidated_graphql_doc_id: &'a str,
    graphql_variables: String,
}

/// The resume request the page sends: sync from `seq_id`, run `doc_id` for
/// each change.
pub fn resume_request(
    app_id: &str,
    device_id: &str,
    request_id: u64,
    seq_id: i64,
    snapshot_at_ms: i64,
    doc_id: &str,
    failure_count: u32,
) -> Vec<u8> {
    let variables = serde_json::json!({
        "__relay_internal__pv__IGDStoryReplyGroupingEnabledrelayprovider": false
    });
    let sync_params = serde_json::to_string(&SyncParams {
        user_agent: "WMI Web",
        snapshot_at_ms,
        prevalidated_graphql_doc_id: doc_id,
        graphql_variables: variables.to_string(),
    })
    .expect("sync params serialize");
    let payload = serde_json::to_string(&ResumePayload {
        database: DATABASE,
        epoch_id: 0,
        failure_count,
        last_applied_cursor: serde_json::json!({ "seq_id": seq_id }).to_string(),
        sync_params,
        version: VERSION,
    })
    .expect("a resume payload serializes");
    serde_json::to_vec(&Envelope {
        app_id,
        device_id,
        payload,
        request_id,
        kind: 2,
    })
    .expect("a request serializes")
}

/// A server message on the stream.
#[derive(Debug, Deserialize)]
pub struct Response {
    #[serde(default)]
    pub request_id: Option<u64>,
    #[serde(default)]
    pub error_code: Option<i64>,
    #[serde(default)]
    pub error_message: Option<String>,
    /// A base64 `LSResponse`.
    #[serde(default)]
    pub payload: Option<String>,
}

/// One operation of an `LSResponse`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Operation {
    Subscribed {
        subscribed: Option<i64>,
        latest: Option<i64>,
    },
    /// The server cannot continue from our point: load the inbox again.
    Resnapshot {
        message: String,
        kind: i64,
    },
    /// A delta's JSON.
    Delta(String),
    Noop,
    Failure(String),
}

/// Reads one protobuf varint.
fn varint(bytes: &mut &[u8]) -> Result<u64, Error> {
    let mut value = 0u64;
    for shift in (0..64).step_by(7) {
        let (&byte, rest) = bytes
            .split_first()
            .ok_or_else(|| Error::Protocol("truncated varint".into()))?;
        *bytes = rest;
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Ok(value);
        }
    }
    Err(Error::Protocol("varint too long".into()))
}

/// A protobuf field's value: a varint, or length-delimited bytes.
enum Value<'a> {
    Int(u64),
    Bytes(&'a [u8]),
}

/// The fields of one protobuf message, in order.
fn fields(mut bytes: &[u8]) -> Result<Vec<(u64, Value<'_>)>, Error> {
    let mut out = Vec::new();
    while !bytes.is_empty() {
        let key = varint(&mut bytes)?;
        let value = match key & 7 {
            0 => Value::Int(varint(&mut bytes)?),
            2 => {
                let length = varint(&mut bytes)? as usize;
                if bytes.len() < length {
                    return Err(Error::Protocol("truncated protobuf field".into()));
                }
                let (value, rest) = bytes.split_at(length);
                bytes = rest;
                Value::Bytes(value)
            }
            1 => {
                if bytes.len() < 8 {
                    return Err(Error::Protocol("truncated protobuf field".into()));
                }
                let (value, rest) = bytes.split_at(8);
                bytes = rest;
                Value::Int(u64::from_le_bytes(value.try_into().expect("8 bytes")))
            }
            5 => {
                if bytes.len() < 4 {
                    return Err(Error::Protocol("truncated protobuf field".into()));
                }
                let (value, rest) = bytes.split_at(4);
                bytes = rest;
                Value::Int(u64::from(u32::from_le_bytes(
                    value.try_into().expect("4 bytes"),
                )))
            }
            kind => return Err(Error::Protocol(format!("protobuf wire type {kind}"))),
        };
        out.push((key >> 3, value));
    }
    Ok(out)
}

fn int(fields: &[(u64, Value<'_>)], number: u64) -> Option<i64> {
    fields.iter().find_map(|(n, v)| match v {
        Value::Int(i) if *n == number => Some(*i as i64),
        _ => None,
    })
}

fn text(fields: &[(u64, Value<'_>)], number: u64) -> String {
    fields
        .iter()
        .find_map(|(n, v)| match v {
            Value::Bytes(b) if *n == number => Some(String::from_utf8_lossy(b).into_owned()),
            _ => None,
        })
        .unwrap_or_default()
}

/// The operations of a base64 `LSResponse`.
pub fn decode(payload: &str) -> Result<Vec<Operation>, Error> {
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(payload.trim())
        .map_err(|e| Error::Protocol(format!("LSResponse base64: {e}")))?;
    let mut operations = Vec::new();
    for (number, value) in fields(&bytes)? {
        let (2, Value::Bytes(operation)) = (number, value) else {
            continue;
        };
        let Some((kind, Value::Bytes(body))) = fields(operation)?.into_iter().next() else {
            continue;
        };
        let body = fields(body)?;
        operations.push(match kind {
            1 => Operation::Subscribed {
                subscribed: int(&body, 2),
                latest: int(&body, 3),
            },
            2 => Operation::Resnapshot {
                message: text(&body, 2),
                kind: int(&body, 3).unwrap_or(0),
            },
            3 => Operation::Delta(text(&body, 2)),
            5 => Operation::Failure(text(&body, 2)),
            _ => Operation::Noop,
        });
    }
    Ok(operations)
}

/// Who opens the socket and from where.
#[derive(Debug, Clone)]
pub struct Params {
    pub app_id: String,
    /// The account's `17841…` id (`x-dgw-uuid`).
    pub igid: String,
    /// The page's `IGDMqttWebDeviceID`.
    pub device_id: String,
    pub region: Option<String>,
    /// The inbox's `iris_inactive_subscription_uq_seq_id`.
    pub seq_id: i64,
    /// When the inbox was loaded, in milliseconds.
    pub snapshot_at_ms: i64,
    pub doc_id: String,
}

/// The gateway URL, as `DGWClient` builds it.
pub fn url(gateway: &Url, params: &Params) -> Url {
    let mut url = gateway.clone();
    {
        let mut query = url.query_pairs_mut();
        query
            .append_pair("x-dgw-appid", &params.app_id)
            .append_pair("x-dgw-appversion", "0")
            .append_pair("x-dgw-authtype", AUTH_TYPE)
            .append_pair("x-dgw-version", "5")
            .append_pair("x-dgw-uuid", &params.igid)
            .append_pair("x-dgw-tier", "prod")
            .append_pair("x-dgw-loggingid", &uuid::Uuid::new_v4().to_string());
        if let Some(region) = &params.region {
            query.append_pair("x-dgw-regionhint", region);
        }
        query.append_pair("x-dgw-deviceid", &params.device_id);
    }
    // The page leaves `:` in `authtype` unescaped.
    Url::parse(&url.as_str().replace("%3A", ":")).unwrap_or(url)
}

/// One live session: a gateway socket with the sync stream open.
pub struct Live {
    socket: Link,
    params: Params,
    request_id: u64,
    seq: u16,
    subscribed: bool,
    /// The newest change there was when the server took the subscription,
    /// until this session has it.
    behind: Option<i64>,
}

/// What a session runs over: the gateway, or a test's plain socket.
pub(crate) enum Link {
    Gateway(Socket),
    #[cfg(test)]
    Plain(crate::fake::Plain),
}

impl Link {
    pub(crate) async fn connect(url: &Url, http: &Http) -> Result<Self, Error> {
        http.reachable()?;
        #[cfg(test)]
        if url.scheme() == "ws" {
            return crate::fake::Plain::connect(url).await.map(Self::Plain);
        }
        Socket::connect(url, http).await.map(Self::Gateway)
    }

    pub(crate) async fn send(&mut self, frames: &[Frame]) -> Result<(), Error> {
        match self {
            Self::Gateway(socket) => socket.send(frames).await,
            #[cfg(test)]
            Self::Plain(socket) => socket.send(frames).await,
        }
    }

    pub(crate) async fn receive(&mut self) -> Result<Option<Vec<Frame>>, Error> {
        match self {
            Self::Gateway(socket) => socket.receive().await,
            #[cfg(test)]
            Self::Plain(socket) => socket.receive().await,
        }
    }

    pub(crate) async fn close(self) {
        match self {
            Self::Gateway(socket) => socket.close().await,
            #[cfg(test)]
            Self::Plain(socket) => drop(socket),
        }
    }
}

/// What the session read.
#[derive(Debug)]
pub enum Update {
    /// The server accepted the subscription, and there is nothing newer
    /// than the point it started from.
    Subscribed,
    /// What came between that point and the subscription is all here.
    Caught,
    /// A change, as the delta query returns it.
    Mutation(serde_json::Value),
    /// The server lost our point: reload the inbox and start again.
    Resnapshot,
}

const STREAM: u16 = 0;

impl Live {
    pub async fn connect(http: &Http, gateway: &Url, params: Params) -> Result<Self, Error> {
        let socket = Link::connect(&url(gateway, &params), http).await?;
        let mut live = Self {
            socket,
            params,
            // `LSPlatformRequestId` starts at 4.
            request_id: 4,
            seq: 0,
            subscribed: false,
            behind: None,
        };
        let request = resume_request(
            &live.params.app_id,
            &live.params.device_id,
            live.request_id,
            live.params.seq_id,
            live.params.snapshot_at_ms,
            &live.params.doc_id,
            0,
        );
        let data = live.data(request);
        live.socket
            .send(&[
                Frame::Open {
                    stream: STREAM,
                    payload: b"{}".to_vec(),
                },
                data,
            ])
            .await?;
        Ok(live)
    }

    fn data(&mut self, payload: Vec<u8>) -> Frame {
        let seq = self.seq;
        self.seq = (self.seq + 1) % 128;
        Frame::Data {
            stream: STREAM,
            seq,
            ack_wanted: true,
            payload,
        }
    }

    /// The point the next session resumes from.
    pub fn seq_id(&self) -> i64 {
        self.params.seq_id
    }

    /// The next updates; `None` once the gateway closed. Pings the server
    /// every ten seconds, as the page does.
    pub async fn next(&mut self) -> Result<Option<Vec<Update>>, Error> {
        loop {
            let frames = match tokio::time::timeout(
                std::time::Duration::from_secs(10),
                self.socket.receive(),
            )
            .await
            {
                Err(_) => {
                    self.socket.send(&[Frame::Ping]).await?;
                    continue;
                }
                Ok(frames) => match frames? {
                    Some(frames) => frames,
                    None => return Ok(None),
                },
            };
            let mut updates = Vec::new();
            for frame in frames {
                match frame {
                    Frame::Ping => self.socket.send(&[Frame::Pong]).await?,
                    Frame::Data {
                        stream,
                        seq,
                        ack_wanted,
                        payload,
                    } => {
                        if ack_wanted {
                            self.socket.send(&[Frame::Ack { stream, seq }]).await?;
                        }
                        updates.extend(self.read(&payload)?);
                    }
                    Frame::Other { kind: 4, .. } => {
                        return Err(Error::LoggedOut("the gateway refused the login".into()));
                    }
                    _ => {}
                }
            }
            if !updates.is_empty() {
                return Ok(Some(updates));
            }
        }
    }

    fn read(&mut self, payload: &[u8]) -> Result<Vec<Update>, Error> {
        let response: Response = serde_json::from_slice(payload)
            .map_err(|e| Error::Protocol(format!("gateway message: {e}")))?;
        if let Some(code) = response.error_code.filter(|c| *c != 0) {
            return Err(Error::Protocol(format!(
                "the sync request failed: {code} {}",
                response.error_message.unwrap_or_default()
            )));
        }
        let mut updates = Vec::new();
        for operation in decode(response.payload.as_deref().unwrap_or(""))? {
            match operation {
                Operation::Subscribed { latest, .. } => {
                    if !self.subscribed {
                        self.subscribed = true;
                        self.behind = latest.filter(|latest| *latest > self.params.seq_id);
                        if self.behind.is_none() {
                            updates.push(Update::Subscribed);
                        }
                    }
                }
                Operation::Resnapshot { .. } => updates.push(Update::Resnapshot),
                Operation::Delta(delta) => {
                    for mutation in mutations(&delta)? {
                        if let Some(seq) = mutation
                            .get("uq_seq_id")
                            .and_then(|s| {
                                s.as_str()
                                    .map(str::to_owned)
                                    .or_else(|| s.as_i64().map(|i| i.to_string()))
                            })
                            .and_then(|s| s.parse::<i64>().ok())
                        {
                            if seq <= self.params.seq_id {
                                continue;
                            }
                            self.params.seq_id = seq;
                        }
                        updates.push(Update::Mutation(mutation));
                    }
                    if self.behind.is_some_and(|at| self.params.seq_id >= at) {
                        self.behind = None;
                        updates.push(Update::Caught);
                    }
                }
                Operation::Failure(message) => {
                    return Err(Error::Protocol(format!("sync failure: {message}")));
                }
                Operation::Noop => {}
            }
        }
        Ok(updates)
    }

    pub async fn close(self) {
        self.socket.close().await;
    }
}

/// The mutations of a delta's JSON.
pub fn mutations(delta: &str) -> Result<Vec<serde_json::Value>, Error> {
    #[derive(Deserialize)]
    struct Item {
        data: Option<Data>,
    }
    #[derive(Deserialize)]
    struct Data {
        #[serde(default)]
        slide_delta_processor: Vec<serde_json::Value>,
    }
    let items: Option<Vec<Item>> =
        serde_json::from_str(delta).map_err(|e| Error::Protocol(format!("delta JSON: {e}")))?;
    Ok(items
        .unwrap_or_default()
        .into_iter()
        .filter_map(|i| i.data)
        .flat_map(|d| d.slide_delta_processor)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;

    fn field(number: u64, body: &[u8]) -> Vec<u8> {
        let mut out = vec![(number << 3 | 2) as u8, body.len() as u8];
        out.extend_from_slice(body);
        out
    }

    #[test]
    fn decodes_operations() {
        let delta = r#"[{"data":{"slide_delta_processor":[{"__typename":"SlideUQPPNewMessage","uq_seq_id":"70"}]}}]"#;
        let subscribe = field(1, &[2 << 3, 68, 3 << 3, 70]);
        let mut response = field(2, &subscribe);
        response.extend(field(2, &field(3, &field(2, delta.as_bytes()))));
        response.extend(field(2, &field(4, &[])));
        let payload = base64::engine::general_purpose::STANDARD.encode(&response);
        let operations = decode(&payload).unwrap();
        assert_eq!(
            operations,
            vec![
                Operation::Subscribed {
                    subscribed: Some(68),
                    latest: Some(70)
                },
                Operation::Delta(delta.to_owned()),
                Operation::Noop,
            ]
        );
        let Operation::Delta(delta) = &operations[1] else {
            unreachable!()
        };
        let found = mutations(delta).unwrap();
        assert_eq!(found[0]["__typename"], "SlideUQPPNewMessage");
    }

    #[test]
    fn builds_the_resume_request_like_the_page() {
        let bytes = resume_request("1", "dev", 4, 68, 5, "9", 0);
        let text = String::from_utf8(bytes).unwrap();
        assert!(text.starts_with(r#"{"app_id":"1","device_id":"dev","payload":"{\"database\":223,\"epoch_id\":0,\"failure_count\":0,\"last_applied_cursor\":\"{\\\"seq_id\\\":68}\""#));
        assert!(text.contains(r#"prevalidated_graphql_doc_id\\\":\\\"9\\\""#));
        assert!(text.ends_with(r#"\"version\":-3}","request_id":4,"type":2}"#));
    }
}
