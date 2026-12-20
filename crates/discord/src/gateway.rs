//! Discord Gateway v9 WebSocket client with `zlib-stream` decompression,
//! heartbeating, `READY` hydration, automatic `RESUME`/reconnect, lazy forum
//! subscriptions (`op: 37`), and typed [`LiveEvent`] dispatch.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use flate2::{Decompress, FlushDecompress, Status};
use futures_util::{SinkExt, StreamExt};
use http::header::{ORIGIN, USER_AGENT};
use rand::Rng;
use tokio::sync::{broadcast, mpsc, oneshot, RwLock};
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message as WsMessage;
use twilight_model::channel::Message as WireMessage;

use crate::error::{Error, Result};
use crate::model::{
    emoji_parts, media_from_wire, message_from_wire, ClientStateCache, ConnectionState, LiveEvent,
};
use crate::properties::{ClientProperties, WEB_USER_AGENT};
use crate::proto::gateway::{
    capabilities, opcode, ClientState, GuildSubscription, GuildSubscriptionsBulkPayload,
    HelloPayload, IdentifyPayload, IdentifyPresence, IncomingGatewayFrame, MessageAckEvent,
    MessageDeleteBulkEvent, MessageDeleteEvent, MessageUpdateEvent, OutgoingGatewayFrame,
    ReactionUpdateEvent, ReadyPayload, ResumePayload, TypingStartEvent, WireGuildChannel,
    WirePrivateChannel,
};
use crate::session::{Session, SessionStore};
use crate::tls;

pub const DEFAULT_GATEWAY_URL: &str = "wss://gateway.discord.gg";
const GATEWAY_QUERY: &str = "?v=9&encoding=json&compress=zlib-stream";
const ZLIB_SUFFIX: [u8; 4] = [0x00, 0x00, 0xff, 0xff];

/// Commands sent from [`crate::Client`] to the background Gateway task.
#[derive(Debug)]
pub enum GatewayCommand {
    /// Subscribes lazily to a Forum (server) and optional Topic range (`op: 37`).
    SubscribeForum {
        forum_id: String,
        topic_id: Option<String>,
    },
    /// Drops the connection without a word, as a lost network does, and
    /// connects again (resuming), as after any other drop. For tests.
    DropConnection,
    /// Cleanly closes the Gateway connection and stops the task.
    Shutdown,
}

/// Handle to a running Gateway background task.
pub struct GatewayHandle {
    pub commands: mpsc::UnboundedSender<GatewayCommand>,
    pub events: broadcast::Sender<LiveEvent>,
    task: tokio::task::JoinHandle<()>,
}

impl GatewayHandle {
    pub fn shutdown(&self) {
        let _ = self.commands.send(GatewayCommand::Shutdown);
        self.task.abort();
    }
}

/// The connection ends with its handle, also when the caller gives up before
/// `READY` (an account removed while it connects).
impl Drop for GatewayHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Stateful `zlib-stream` decompressor shared across Gateway binary WebSocket frames.
pub struct ZlibStreamDecoder {
    decompress: Decompress,
    buffer: Vec<u8>,
}

impl Default for ZlibStreamDecoder {
    fn default() -> Self {
        Self::new()
    }
}

impl ZlibStreamDecoder {
    pub fn new() -> Self {
        Self {
            decompress: Decompress::new(true),
            buffer: Vec::new(),
        }
    }

    /// Resets the decompression context when opening a fresh WebSocket connection.
    pub fn reset(&mut self) {
        self.decompress.reset(true);
        self.buffer.clear();
    }

    /// Appends a binary WebSocket chunk; returns the completed UTF-8 JSON payload
    /// once Discord's `0x00 0x00 0xff 0xff` Z_SYNC_FLUSH trailer arrives.
    pub fn push_chunk(&mut self, chunk: &[u8]) -> Result<Option<Vec<u8>>> {
        self.buffer.extend_from_slice(chunk);
        if self.buffer.len() < 4 || self.buffer[self.buffer.len() - 4..] != ZLIB_SUFFIX {
            return Ok(None);
        }

        let mut output = Vec::with_capacity(self.buffer.len() * 3);
        let mut consumed = 0usize;
        let mut scratch = [0u8; 16 * 1024];

        loop {
            let before_in = self.decompress.total_in();
            let before_out = self.decompress.total_out();
            let status = self
                .decompress
                .decompress(&self.buffer[consumed..], &mut scratch, FlushDecompress::Sync)
                .map_err(|err| Error::Gateway(format!("zlib-stream decompress error: {err}")))?;
            let read_now = (self.decompress.total_in() - before_in) as usize;
            let wrote_now = (self.decompress.total_out() - before_out) as usize;
            consumed += read_now;
            output.extend_from_slice(&scratch[..wrote_now]);
            if status == Status::StreamEnd
                || (consumed == self.buffer.len() && wrote_now < scratch.len())
                || (read_now == 0 && wrote_now == 0)
            {
                break;
            }
        }

        self.buffer.clear();
        Ok(Some(output))
    }
}

/// Spawns the Gateway v9 background task and resolves once the initial `READY`
/// payload has hydrated `state` (or returns an error if initial connect/auth fails).
pub async fn spawn_gateway(
    session: Session,
    store: SessionStore,
    state: Arc<RwLock<ClientStateCache>>,
    ready_timeout: Duration,
) -> Result<GatewayHandle> {
    let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
    let (event_tx, _) = broadcast::channel(512);
    let (ready_tx, ready_rx) = oneshot::channel::<Result<()>>();

    let task_events = event_tx.clone();
    let task = tokio::spawn(async move {
        run_gateway_loop(session, store, state, cmd_rx, task_events, Some(ready_tx)).await;
    });

    let handle = GatewayHandle {
        commands: cmd_tx,
        events: event_tx,
        task,
    };

    match tokio::time::timeout(ready_timeout, ready_rx).await {
        Ok(Ok(Ok(()))) => Ok(handle),
        Ok(Ok(Err(err))) => Err(err),
        Ok(Err(_)) => Err(Error::Gateway(
            "gateway task exited before receiving READY".to_owned(),
        )),
        Err(_) => Err(Error::Gateway(
            "timed out waiting for Discord Gateway READY".to_owned(),
        )),
    }
}

async fn run_gateway_loop(
    mut session: Session,
    store: SessionStore,
    state: Arc<RwLock<ClientStateCache>>,
    mut cmd_rx: mpsc::UnboundedReceiver<GatewayCommand>,
    event_tx: broadcast::Sender<LiveEvent>,
    mut initial_ready: Option<oneshot::Sender<Result<()>>>,
) {
    let mut seq: Option<u64> = None;
    let mut session_id: Option<String> = None;
    let mut resume_url: Option<String> = None;
    let mut backoff_secs = 1u64;

    loop {
        let _ = event_tx.send(LiveEvent::Connection {
            state: if initial_ready.is_some() {
                ConnectionState::Connecting
            } else {
                ConnectionState::Reconnecting
            },
        });

        let base_url = resume_url
            .as_deref()
            .unwrap_or(DEFAULT_GATEWAY_URL)
            .trim_end_matches('/');
        let full_url = format!("{base_url}/{GATEWAY_QUERY}");

        let ws = match connect_gateway_ws(&full_url).await {
            Ok(ws) => {
                backoff_secs = 1;
                ws
            }
            Err(err) => {
                if let Some(tx) = initial_ready.take() {
                    let _ = tx.send(Err(err));
                    return;
                }
                let _ = event_tx.send(LiveEvent::Connection {
                    state: ConnectionState::Disconnected,
                });
                tokio::time::sleep(Duration::from_secs(backoff_secs)).await;
                backoff_secs = (backoff_secs * 2).min(30);
                continue;
            }
        };

        let outcome = run_single_connection(
            ws,
            &mut session,
            &store,
            &state,
            &mut cmd_rx,
            &event_tx,
            &mut initial_ready,
            &mut seq,
            &mut session_id,
            &mut resume_url,
        )
        .await;

        match outcome {
            ConnectionOutcome::Shutdown => {
                let _ = event_tx.send(LiveEvent::Connection {
                    state: ConnectionState::Disconnected,
                });
                return;
            }
            ConnectionOutcome::Fatal(err) => {
                let state = if matches!(err, Error::Unauthorized(_)) {
                    ConnectionState::LoggedOut
                } else {
                    ConnectionState::Disconnected
                };
                if let Some(tx) = initial_ready.take() {
                    let _ = tx.send(Err(err));
                }
                let _ = event_tx.send(LiveEvent::Connection { state });
                return;
            }
            ConnectionOutcome::Reconnect { can_resume } => {
                if !can_resume {
                    session_id = None;
                    seq = None;
                    resume_url = None;
                }
                tokio::time::sleep(Duration::from_secs(backoff_secs)).await;
                backoff_secs = (backoff_secs * 2).min(30);
            }
        }
    }
}

enum ConnectionOutcome {
    Shutdown,
    Reconnect { can_resume: bool },
    Fatal(Error),
}

#[allow(clippy::too_many_arguments)]
async fn run_single_connection(
    mut ws: tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    session: &mut Session,
    store: &SessionStore,
    state: &Arc<RwLock<ClientStateCache>>,
    cmd_rx: &mut mpsc::UnboundedReceiver<GatewayCommand>,
    event_tx: &broadcast::Sender<LiveEvent>,
    initial_ready: &mut Option<oneshot::Sender<Result<()>>>,
    seq: &mut Option<u64>,
    session_id: &mut Option<String>,
    resume_url: &mut Option<String>,
) -> ConnectionOutcome {
    let mut decoder = ZlibStreamDecoder::new();
    let mut heartbeat_interval = Duration::from_millis(41_250);
    let mut next_heartbeat: Option<Instant> = None;
    let mut waiting_ack = false;

    loop {
        let hb_sleep = async {
            match next_heartbeat {
                Some(t) => tokio::time::sleep_until(t).await,
                None => std::future::pending::<()>().await,
            }
        };

        tokio::select! {
            _ = hb_sleep => {
                if waiting_ack {
                    // Zombie connection; reconnect and resume.
                    let _ = ws.close(None).await;
                    return ConnectionOutcome::Reconnect { can_resume: true };
                }
                let hb = OutgoingGatewayFrame {
                    op: opcode::HEARTBEAT,
                    d: *seq,
                };
                if send_ws_json(&mut ws, &hb).await.is_err() {
                    return ConnectionOutcome::Reconnect { can_resume: true };
                }
                waiting_ack = true;
                next_heartbeat = Some(Instant::now() + heartbeat_interval);
            }
            cmd = cmd_rx.recv() => {
                match cmd {
                    Some(GatewayCommand::Shutdown) | None => {
                        let _ = ws.close(None).await;
                        return ConnectionOutcome::Shutdown;
                    }
                    Some(GatewayCommand::DropConnection) => {
                        drop(ws);
                        let _ = event_tx.send(LiveEvent::Connection {
                            state: ConnectionState::Disconnected,
                        });
                        return ConnectionOutcome::Reconnect { can_resume: true };
                    }
                    Some(GatewayCommand::SubscribeForum { forum_id, topic_id }) => {
                        let mut channels = BTreeMap::new();
                        if let Some(tid) = topic_id {
                            channels.insert(tid, vec![[0, 99]]);
                        }
                        let mut subscriptions = BTreeMap::new();
                        subscriptions.insert(
                            forum_id,
                            GuildSubscription {
                                typing: true,
                                threads: true,
                                activities: false,
                                members: Vec::new(),
                                member_updates: false,
                                channels,
                                thread_member_lists: Vec::new(),
                            },
                        );
                        let frame = OutgoingGatewayFrame {
                            op: opcode::GUILD_SUBSCRIPTIONS_BULK,
                            d: GuildSubscriptionsBulkPayload { subscriptions },
                        };
                        if send_ws_json(&mut ws, &frame).await.is_err() {
                            return ConnectionOutcome::Reconnect { can_resume: true };
                        }
                    }
                }
            }
            incoming = ws.next() => {
                let Some(frame_res) = incoming else {
                    return ConnectionOutcome::Reconnect { can_resume: true };
                };
                let frame = match frame_res {
                    Ok(f) => f,
                    Err(err) => {
                        if initial_ready.is_some() {
                            return ConnectionOutcome::Fatal(Error::Gateway(format!(
                                "WebSocket error before READY: {err}"
                            )));
                        }
                        return ConnectionOutcome::Reconnect { can_resume: true };
                    }
                };

                let payload_bytes = match frame {
                    WsMessage::Binary(bin) => match decoder.push_chunk(&bin) {
                        Ok(Some(bytes)) => bytes,
                        Ok(None) => continue,
                        Err(err) => {
                            if initial_ready.is_some() {
                                return ConnectionOutcome::Fatal(err);
                            }
                            return ConnectionOutcome::Reconnect { can_resume: true };
                        }
                    },
                    WsMessage::Text(text) => text.as_bytes().to_vec(),
                    WsMessage::Close(close) => {
                        let code = close.as_ref().map(|c| u16::from(c.code));
                        let reason = close
                            .as_ref()
                            .map(|c| c.reason.to_string())
                            .unwrap_or_default();
                        // 4004: the token was refused, the login is over.
                        if code == Some(4004) {
                            return ConnectionOutcome::Fatal(Error::Unauthorized(format!(
                                "Gateway closed with code {code:?}: {reason}"
                            )));
                        }
                        // Shards and intents: a fault of this client, not of
                        // the login.
                        if matches!(code, Some(4010..=4014)) {
                            return ConnectionOutcome::Fatal(Error::Gateway(format!(
                                "Gateway closed with code {code:?}: {reason}"
                            )));
                        }
                        let can_resume = !matches!(code, Some(4007 | 4009));
                        return ConnectionOutcome::Reconnect { can_resume };
                    }
                    WsMessage::Ping(_) | WsMessage::Pong(_) => continue,
                    _ => continue,
                };

                let envelope: IncomingGatewayFrame = match serde_json::from_slice(&payload_bytes) {
                    Ok(env) => env,
                    Err(_) => continue,
                };

                if let Some(s) = envelope.s {
                    *seq = Some(s);
                }

                match envelope.op {
                    opcode::HELLO => {
                        let Some(d) = envelope.d else { continue };
                        let Ok(hello) = serde_json::from_value::<HelloPayload>(d) else { continue };
                        heartbeat_interval = Duration::from_millis(hello.heartbeat_interval.max(5_000));
                        let jitter: f64 = rand::thread_rng().gen_range(0.15..0.85);
                        next_heartbeat = Some(
                            Instant::now()
                                + Duration::from_millis(
                                    (hello.heartbeat_interval as f64 * jitter) as u64,
                                ),
                        );
                        waiting_ack = false;

                        let auth_result = if let (Some(sid), Some(last_seq)) =
                            (session_id.as_ref(), *seq)
                        {
                            let resume = OutgoingGatewayFrame {
                                op: opcode::RESUME,
                                d: ResumePayload {
                                    token: session.token.clone(),
                                    session_id: sid.clone(),
                                    seq: last_seq,
                                },
                            };
                            send_ws_json(&mut ws, &resume).await
                        } else {
                            let identify = OutgoingGatewayFrame {
                                op: opcode::IDENTIFY,
                                d: IdentifyPayload {
                                    token: session.token.clone(),
                                    capabilities: capabilities::DEFAULT_USER_CAPABILITIES,
                                    properties: ClientProperties::web(
                                        session.client_build_number,
                                        &session.locale,
                                    ),
                                    presence: IdentifyPresence::default(),
                                    compress: false,
                                    client_state: ClientState::default(),
                                },
                            };
                            send_ws_json(&mut ws, &identify).await
                        };
                        if let Err(err) = auth_result {
                            if initial_ready.is_some() {
                                return ConnectionOutcome::Fatal(err);
                            }
                            return ConnectionOutcome::Reconnect { can_resume: false };
                        }
                    }
                    opcode::HEARTBEAT => {
                        let hb = OutgoingGatewayFrame {
                            op: opcode::HEARTBEAT,
                            d: *seq,
                        };
                        let _ = send_ws_json(&mut ws, &hb).await;
                    }
                    opcode::HEARTBEAT_ACK => {
                        waiting_ack = false;
                    }
                    opcode::RECONNECT => {
                        let _ = ws.close(None).await;
                        return ConnectionOutcome::Reconnect { can_resume: true };
                    }
                    opcode::INVALID_SESSION => {
                        let resumable = envelope
                            .d
                            .as_ref()
                            .and_then(serde_json::Value::as_bool)
                            .unwrap_or(false);
                        let _ = ws.close(None).await;
                        return ConnectionOutcome::Reconnect {
                            can_resume: resumable,
                        };
                    }
                    opcode::DISPATCH => {
                        let Some(event_name) = envelope.t.as_deref() else { continue };
                        let Some(data) = envelope.d else { continue };
                        handle_dispatch(
                            event_name,
                            data,
                            session,
                            store,
                            state,
                            event_tx,
                            initial_ready,
                            session_id,
                            resume_url,
                        )
                        .await;
                    }
                    _ => {}
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn handle_dispatch(
    event_name: &str,
    data: serde_json::Value,
    session: &mut Session,
    store: &SessionStore,
    state: &Arc<RwLock<ClientStateCache>>,
    event_tx: &broadcast::Sender<LiveEvent>,
    initial_ready: &mut Option<oneshot::Sender<Result<()>>>,
    session_id: &mut Option<String>,
    resume_url: &mut Option<String>,
) {
    match event_name {
        "READY" => match serde_json::from_value::<ReadyPayload>(data) {
            Ok(ready) => {
                *session_id = Some(ready.session_id.clone());
                if let Some(url) = ready.resume_gateway_url.clone() {
                    *resume_url = Some(url.clone());
                    session.resume_gateway_url = Some(url);
                }
                session.gateway_session_id = Some(ready.session_id.clone());
                if let Some(new_token) = ready.auth_token.clone() {
                    session.token = new_token;
                }
                session.user_id = ready.user.id.get().to_string();
                session.username = ready.user.name.clone();
                session.display_name = ready.user.global_name.clone();
                session.avatar_hash = ready.user.avatar.map(|h| h.to_string());
                let _ = store.save(session).await;

                {
                    let mut cache = state.write().await;
                    cache.apply_ready(&ready);
                }

                let _ = event_tx.send(LiveEvent::Connection {
                    state: ConnectionState::Ready,
                });
                if let Some(tx) = initial_ready.take() {
                    let _ = tx.send(Ok(()));
                }
            }
            Err(err) => {
                if let Some(tx) = initial_ready.take() {
                    let _ = tx.send(Err(Error::Protocol(format!(
                        "failed to deserialize Gateway READY: {err}"
                    ))));
                }
            }
        },
        "RESUMED" => {
            let _ = event_tx.send(LiveEvent::Connection {
                state: ConnectionState::Ready,
            });
        }
        "MESSAGE_CREATE" => {
            if let Ok(wire) = serde_json::from_value::<WireMessage>(data) {
                let mut cache = state.write().await;
                let self_id = cache
                    .account
                    .as_ref()
                    .map(|a| a.id.clone())
                    .unwrap_or_else(|| session.user_id.clone());
                let raw_channel = wire.channel_id.get().to_string();
                let forum_override = cache.topic_to_forum.get(&raw_channel).cloned();
                let msg = message_from_wire(&wire, &self_id, forum_override.as_deref());
                cache.on_message(&msg);
                let _ = event_tx.send(LiveEvent::Message {
                    chat_id: msg.chat_id.clone(),
                    topic_id: msg.topic_id.clone(),
                    message: Box::new(msg),
                });
            }
        }
        "MESSAGE_UPDATE" => {
            if let Ok(ev) = serde_json::from_value::<MessageUpdateEvent>(data) {
                let cache = state.read().await;
                let (chat_id, topic_id) =
                    cache.resolve_route(&ev.channel_id, ev.guild_id.as_deref());
                let media = ev.attachments.map(|atts| {
                    atts.iter()
                        .map(|a| media_from_wire(a, a.waveform.is_some()))
                        .collect()
                });
                let _ = event_tx.send(LiveEvent::Edited {
                    chat_id,
                    topic_id,
                    message_id: ev.id,
                    text: ev.content,
                    edited_date: ev.edited_timestamp.map(|ts| ts.as_secs()),
                    media,
                });
            }
        }
        "MESSAGE_DELETE" => {
            if let Ok(ev) = serde_json::from_value::<MessageDeleteEvent>(data) {
                let cache = state.read().await;
                let (chat_id, topic_id) =
                    cache.resolve_route(&ev.channel_id, ev.guild_id.as_deref());
                let _ = event_tx.send(LiveEvent::Deleted {
                    chat_id,
                    topic_id,
                    message_ids: vec![ev.id],
                });
            }
        }
        "MESSAGE_DELETE_BULK" => {
            if let Ok(ev) = serde_json::from_value::<MessageDeleteBulkEvent>(data) {
                let cache = state.read().await;
                let (chat_id, topic_id) =
                    cache.resolve_route(&ev.channel_id, ev.guild_id.as_deref());
                let _ = event_tx.send(LiveEvent::Deleted {
                    chat_id,
                    topic_id,
                    message_ids: ev.ids,
                });
            }
        }
        "MESSAGE_REACTION_ADD" => {
            if let Ok(ev) = serde_json::from_value::<ReactionUpdateEvent>(data) {
                let cache = state.read().await;
                let (chat_id, topic_id) =
                    cache.resolve_route(&ev.channel_id, ev.guild_id.as_deref());
                let (emoji, custom_id) = emoji_parts(&ev.emoji);
                let _ = event_tx.send(LiveEvent::ReactionAdded {
                    chat_id,
                    topic_id,
                    message_id: ev.message_id,
                    user_id: ev.user_id,
                    emoji,
                    custom_id,
                });
            }
        }
        "MESSAGE_REACTION_REMOVE" => {
            if let Ok(ev) = serde_json::from_value::<ReactionUpdateEvent>(data) {
                let cache = state.read().await;
                let (chat_id, topic_id) =
                    cache.resolve_route(&ev.channel_id, ev.guild_id.as_deref());
                let (emoji, custom_id) = emoji_parts(&ev.emoji);
                let _ = event_tx.send(LiveEvent::ReactionRemoved {
                    chat_id,
                    topic_id,
                    message_id: ev.message_id,
                    user_id: ev.user_id,
                    emoji,
                    custom_id,
                });
            }
        }
        "MESSAGE_ACK" => {
            if let Ok(ev) = serde_json::from_value::<MessageAckEvent>(data) {
                let mut cache = state.write().await;
                let (chat_id, topic_id) = cache.on_ack(&ev);
                let _ = event_tx.send(LiveEvent::Read {
                    chat_id,
                    topic_id,
                    last_read_message_id: ev.message_id,
                    mention_count: ev.mention_count.unwrap_or(0),
                });
            }
        }
        "TYPING_START" => {
            if let Ok(ev) = serde_json::from_value::<TypingStartEvent>(data) {
                let cache = state.read().await;
                let (chat_id, topic_id) =
                    cache.resolve_route(&ev.channel_id, ev.guild_id.as_deref());
                let user_name = cache
                    .users
                    .get(&ev.user_id)
                    .map(|u| u.name.clone())
                    .unwrap_or_default();
                let _ = event_tx.send(LiveEvent::Typing {
                    chat_id,
                    topic_id,
                    user_id: ev.user_id,
                    user_name,
                    timestamp: ev.timestamp,
                });
            }
        }
        // Left, removed from, or ended: the DM or group DM goes.
        "CHANNEL_DELETE" => {
            if let Ok(ch) = serde_json::from_value::<WirePrivateChannel>(data) {
                if matches!(
                    ch.kind,
                    twilight_model::channel::ChannelType::Private
                        | twilight_model::channel::ChannelType::Group
                ) {
                    state.write().await.dialogs_and_groups.remove(&ch.id);
                }
            }
        }
        "CHANNEL_CREATE" | "CHANNEL_UPDATE" | "THREAD_CREATE" | "THREAD_UPDATE" => {
            if let Ok(ch) = serde_json::from_value::<WirePrivateChannel>(data.clone()) {
                if matches!(
                    ch.kind,
                    twilight_model::channel::ChannelType::Private
                        | twilight_model::channel::ChannelType::Group
                ) {
                    let mut cache = state.write().await;
                    cache.merge_private_channels(&[ch]);
                    return;
                }
            }
            if let Ok(gch) = serde_json::from_value::<WireGuildChannel>(data) {
                let mut cache = state.write().await;
                cache.upsert_guild_topic(&gch);
            }
        }
        _ => {}
    }
}

async fn connect_gateway_ws(
    url: &str,
) -> Result<
    tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
> {
    let mut req = url
        .into_client_request()
        .map_err(|err| Error::Gateway(format!("build gateway WS request: {err}")))?;
    let headers = req.headers_mut();
    headers.insert(ORIGIN, "https://discord.com".parse().expect("origin"));
    headers.insert(USER_AGENT, WEB_USER_AGENT.parse().expect("ua"));

    let (ws, _resp) =
        tokio_tungstenite::connect_async_tls_with_config(req, None, false, Some(tls::ws_connector()))
            .await
            .map_err(|err| Error::Gateway(format!("connect gateway {url}: {err}")))?;
    Ok(ws)
}

async fn send_ws_json<T: serde::Serialize>(
    ws: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    value: &T,
) -> Result<()> {
    let text = serde_json::to_string(value)
        .map_err(|err| Error::Gateway(format!("encode gateway frame: {err}")))?;
    ws.send(WsMessage::Text(text.into()))
        .await
        .map_err(|err| Error::Gateway(format!("send gateway frame: {err}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{Compress, Compression, FlushCompress};

    #[test]
    fn decompresses_multi_frame_zlib_stream() {
        let mut comp = Compress::new(Compression::default(), true);
        let mut decoder = ZlibStreamDecoder::new();

        let messages = [
            br#"{"op":10,"d":{"heartbeat_interval":41250}}"#.as_slice(),
            br#"{"op":0,"s":1,"t":"READY","d":{"session_id":"abc"}}"#.as_slice(),
        ];

        for msg in messages {
            let mut compressed = vec![0u8; msg.len() + 64];
            let before = comp.total_out();
            comp.compress(msg, &mut compressed, FlushCompress::Sync)
                .unwrap();
            let written = (comp.total_out() - before) as usize;
            compressed.truncate(written);
            assert!(compressed.ends_with(&ZLIB_SUFFIX));

            // Split across two WebSocket chunks to verify buffering until ZLIB_SUFFIX.
            let mid = compressed.len() / 2;
            assert!(decoder.push_chunk(&compressed[..mid]).unwrap().is_none());
            let inflated = decoder
                .push_chunk(&compressed[mid..])
                .unwrap()
                .expect("completed frame");
            assert_eq!(inflated, msg);
        }

        // Regression test: highly compressible payload (>32 KiB uncompressed, <1 KiB compressed)
        // followed by a small frame must drain the entire inflate output buffer cleanly.
        let big_payload = format!(
            r#"{{"op":0,"s":2,"t":"READY_SUPPLEMENTAL","d":{{"pad":"{}"}}}}"#,
            "a".repeat(40_000)
        );
        let follow_up = br#"{"op":11}"#;
        for msg in [big_payload.as_bytes(), follow_up.as_slice()] {
            let mut compressed = vec![0u8; msg.len() + 64];
            let before = comp.total_out();
            comp.compress(msg, &mut compressed, FlushCompress::Sync)
                .unwrap();
            let written = (comp.total_out() - before) as usize;
            compressed.truncate(written);
            let inflated = decoder
                .push_chunk(&compressed)
                .unwrap()
                .expect("completed frame");
            assert_eq!(inflated, msg);
        }
    }
}
