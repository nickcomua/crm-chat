//! A Web Push receiver on Mozilla's push service (autopush), as Sunup uses
//! it on the phone: one WebSocket, a `hello` that names the receiver
//! (`uaid`), a `register` per subscription (channel) answering its
//! endpoint, and `notification`s with the sealed body and its headers, each
//! acknowledged. A `{}` ping keeps the socket open. When the socket drops,
//! the receiver connects again with its `uaid` and channels, and the service
//! hands over what came meanwhile.
//!
//! ```ignore
//! let receiver = Receiver::connect().await?;
//! let keys = Keys::generate()?;
//! let channel = receiver.register().await?;
//! // give the network channel.endpoint, keys.p256dh(), keys.auth()
//! let push = receiver.next(Duration::from_secs(10)).await.expect("a push");
//! let text = crate::decrypt(&push.sealed(), &keys)?;
//! ```

use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::sync::{mpsc, oneshot, Mutex};
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::Message as Frame;

use crate::{frame_aesgcm, from_base64, Error, Result};

/// Mozilla's push service.
pub const MOZILLA: &str = "wss://push.services.mozilla.com/";

/// How often the socket is pinged.
const PING: Duration = Duration::from_secs(50);
/// How long a register may take.
const REGISTER: Duration = Duration::from_secs(20);

/// A subscription: the channel's id here, and the endpoint a sender posts
/// to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Channel {
    pub id: String,
    pub endpoint: String,
}

/// A push as the service handed it over.
#[derive(Debug, Clone)]
pub struct Push {
    /// The channel it came on.
    pub channel: String,
    pub version: String,
    /// The sealed body.
    pub data: Vec<u8>,
    /// The headers the service passes on: `encoding`, and for `aesgcm`
    /// `encryption` and `crypto_key`.
    pub headers: BTreeMap<String, String>,
    pub received_at: Instant,
}

impl Push {
    /// The push as [`crate::decrypt`] takes it: `aesgcm` framed with its
    /// headers, `aes128gcm` as it came.
    pub fn sealed(&self) -> Vec<u8> {
        if self.headers.get("encoding").map(String::as_str) == Some("aesgcm") {
            let header = |name: &str| self.headers.get(name).cloned().unwrap_or_default();
            frame_aesgcm(&header("encryption"), &header("crypto_key"), &self.data)
        } else {
            self.data.clone()
        }
    }

    /// The push's encoding: `aes128gcm` or `aesgcm`.
    pub fn encoding(&self) -> &str {
        self.headers
            .get("encoding")
            .map(String::as_str)
            .unwrap_or("aes128gcm")
    }
}

enum Command {
    Register(Option<String>, oneshot::Sender<Result<Channel>>),
    Unregister(String),
}

/// A connection to a push service that keeps itself open.
pub struct Receiver {
    commands: mpsc::UnboundedSender<Command>,
    pushes: Mutex<mpsc::UnboundedReceiver<Push>>,
    task: JoinHandle<()>,
}

impl Drop for Receiver {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Receiver {
    /// A receiver on Mozilla's push service.
    pub async fn connect() -> Result<Self> {
        Self::connect_to(MOZILLA).await
    }

    /// A receiver on the autopush service at `url` (`wss://…`).
    pub async fn connect_to(url: &str) -> Result<Self> {
        let mut session = Session {
            url: url.to_owned(),
            uaid: None,
            channels: Vec::new(),
        };
        let socket = session.open().await?;
        let (commands, command_rx) = mpsc::unbounded_channel();
        let (push_tx, pushes) = mpsc::unbounded_channel();
        let task = tokio::spawn(session.run(socket, command_rx, push_tx));
        Ok(Self {
            commands,
            pushes: Mutex::new(pushes),
            task,
        })
    }

    /// A new channel and its endpoint.
    pub async fn register(&self) -> Result<Channel> {
        self.register_for(None).await
    }

    /// A new channel that takes pushes only from the sender with the public
    /// key `key` (VAPID's, base64url), as a browser's
    /// `applicationServerKey` asks; from anyone without one.
    pub async fn register_for(&self, key: Option<&str>) -> Result<Channel> {
        let (reply, answer) = oneshot::channel();
        self.commands
            .send(Command::Register(key.map(str::to_owned), reply))
            .map_err(|_| Error::new("autopush: the receiver has stopped"))?;
        tokio::time::timeout(REGISTER, answer)
            .await
            .map_err(|_| Error::new("autopush: no answer to register"))?
            .map_err(|_| Error::new("autopush: the receiver has stopped"))?
    }

    /// Drops a channel: the service forgets its endpoint.
    pub fn unregister(&self, channel: &str) {
        let _ = self.commands.send(Command::Unregister(channel.to_owned()));
    }

    /// The next push, waiting up to `wait`.
    pub async fn next(&self, wait: Duration) -> Option<Push> {
        let mut pushes = self.pushes.lock().await;
        tokio::time::timeout(wait, pushes.recv())
            .await
            .ok()
            .flatten()
    }

    /// Every push already here, without waiting.
    pub async fn drain(&self) -> Vec<Push> {
        let mut pushes = self.pushes.lock().await;
        let mut out = Vec::new();
        while let Ok(push) = pushes.try_recv() {
            out.push(push);
        }
        out
    }
}

/// TLS is BoringSSL, as every connection of the app (`crm-chat-chrome-net`).
type Socket = tokio_tungstenite::WebSocketStream<crm_chat_chrome_net::wreq::Upgraded>;

struct Session {
    url: String,
    uaid: Option<String>,
    channels: Vec<String>,
}

impl Session {
    /// Connects and says hello; keeps the `uaid` the service gives.
    async fn open(&mut self) -> Result<Socket> {
        let client = crm_chat_chrome_net::websocket_client("");
        let upgraded = crm_chat_chrome_net::websocket(&client, &self.url, Default::default())
            .await
            .map_err(|error| Error::new(format!("autopush: cannot connect: {error}")))?;
        let mut socket = tokio_tungstenite::WebSocketStream::from_raw_socket(
            upgraded.stream,
            tokio_tungstenite::tungstenite::protocol::Role::Client,
            None,
        )
        .await;
        let mut hello = json!({"messageType": "hello", "use_webpush": true, "broadcasts": {}});
        if let Some(uaid) = &self.uaid {
            hello["uaid"] = json!(uaid);
            hello["channelIDs"] = json!(self.channels);
        }
        send(&mut socket, &hello).await?;
        let deadline = Instant::now() + REGISTER;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let frame = tokio::time::timeout(left, socket.next())
                .await
                .map_err(|_| Error::new("autopush: no hello"))?
                .ok_or_else(|| Error::new("autopush: closed before hello"))?
                .map_err(|error| Error::new(format!("autopush: {error}")))?;
            let Some(message) = parse(&frame) else {
                continue;
            };
            if message["messageType"] == "hello" {
                if let Some(uaid) = message["uaid"].as_str() {
                    self.uaid = Some(uaid.to_owned());
                }
                return Ok(socket);
            }
        }
    }

    async fn run(
        mut self,
        mut socket: Socket,
        mut commands: mpsc::UnboundedReceiver<Command>,
        pushes: mpsc::UnboundedSender<Push>,
    ) {
        let mut waiting: HashMap<String, oneshot::Sender<Result<Channel>>> = HashMap::new();
        let mut ping = tokio::time::interval(PING);
        ping.tick().await;
        loop {
            let broken = tokio::select! {
                command = commands.recv() => match command {
                    None => return,
                    Some(Command::Register(key, reply)) => {
                        let id = uuid();
                        let mut message = json!({"messageType": "register", "channelID": id});
                        if let Some(key) = key {
                            message["key"] = json!(key);
                        }
                        waiting.insert(id, reply);
                        send(&mut socket, &message).await.is_err()
                    }
                    Some(Command::Unregister(id)) => {
                        self.channels.retain(|known| known != &id);
                        let message = json!({"messageType": "unregister", "channelID": id});
                        send(&mut socket, &message).await.is_err()
                    }
                },
                _ = ping.tick() => socket.send(Frame::Text("{}".into())).await.is_err(),
                frame = socket.next() => match frame {
                    Some(Ok(frame)) => {
                        if let Some(message) = parse(&frame) {
                            self.take(&mut socket, message, &mut waiting, &pushes).await;
                        }
                        false
                    }
                    _ => true,
                },
            };
            if broken {
                socket = loop {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    if let Ok(socket) = self.open().await {
                        break socket;
                    }
                };
            }
        }
    }

    async fn take(
        &mut self,
        socket: &mut Socket,
        message: Value,
        waiting: &mut HashMap<String, oneshot::Sender<Result<Channel>>>,
        pushes: &mpsc::UnboundedSender<Push>,
    ) {
        match message["messageType"].as_str() {
            Some("register") => {
                let id = message["channelID"].as_str().unwrap_or_default().to_owned();
                let Some(reply) = waiting.remove(&id) else {
                    return;
                };
                let answer = match message["pushEndpoint"].as_str() {
                    Some(endpoint) if message["status"].as_u64().unwrap_or(200) == 200 => {
                        self.channels.push(id.clone());
                        Ok(Channel {
                            id,
                            endpoint: endpoint.to_owned(),
                        })
                    }
                    _ => Err(Error::new(format!("autopush: register refused: {message}"))),
                };
                let _ = reply.send(answer);
            }
            Some("notification") => {
                let channel = message["channelID"].as_str().unwrap_or_default().to_owned();
                let version = message["version"].as_str().unwrap_or_default().to_owned();
                let ack = json!({
                    "messageType": "ack",
                    "updates": [{"channelID": channel, "version": version, "code": 100}],
                });
                let _ = send(socket, &ack).await;
                let data = message["data"]
                    .as_str()
                    .map(from_base64)
                    .transpose()
                    .unwrap_or_default()
                    .unwrap_or_default();
                let headers = message["headers"]
                    .as_object()
                    .map(|headers| {
                        headers
                            .iter()
                            .filter_map(|(name, value)| {
                                Some((name.to_ascii_lowercase(), value.as_str()?.to_owned()))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let _ = pushes.send(Push {
                    channel,
                    version,
                    data,
                    headers,
                    received_at: Instant::now(),
                });
            }
            _ => {}
        }
    }
}

async fn send(socket: &mut Socket, message: &Value) -> Result<()> {
    socket
        .send(Frame::Text(message.to_string().into()))
        .await
        .map_err(|error| Error::new(format!("autopush: {error}")))
}

fn parse(frame: &Frame) -> Option<Value> {
    match frame {
        Frame::Text(text) => serde_json::from_str(text.as_str()).ok(),
        _ => None,
    }
}

/// A random version 4 UUID, as autopush wants channel ids.
fn uuid() -> String {
    let mut bytes = [0u8; 16];
    let _ = getrandom::fill(&mut bytes);
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex = bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

#[cfg(test)]
mod tests {
    use super::{uuid, Push};
    use std::collections::BTreeMap;
    use std::time::Instant;

    #[test]
    fn channel_ids_are_version_4_uuids() {
        let id = uuid();
        assert_eq!(id.len(), 36);
        assert_eq!(&id[14..15], "4");
        assert!(matches!(&id[19..20], "8" | "9" | "a" | "b"));
        assert_ne!(uuid(), id);
    }

    #[test]
    fn an_aesgcm_push_is_framed_with_its_headers() {
        let headers = BTreeMap::from([
            ("encoding".to_owned(), "aesgcm".to_owned()),
            ("encryption".to_owned(), "salt=abc".to_owned()),
            ("crypto_key".to_owned(), "dh=xyz".to_owned()),
        ]);
        let push = Push {
            channel: "c".into(),
            version: "v".into(),
            data: b"BODY".to_vec(),
            headers,
            received_at: Instant::now(),
        };
        assert_eq!(
            push.sealed(),
            b"aesgcm\nEncryption: salt=abc\nCrypto-Key: dh=xyz\nBODY".to_vec()
        );
        let plain = Push {
            headers: BTreeMap::from([("encoding".to_owned(), "aes128gcm".to_owned())]),
            ..push
        };
        assert_eq!(plain.sealed(), b"BODY".to_vec());
        assert_eq!(plain.encoding(), "aes128gcm");
    }
}
