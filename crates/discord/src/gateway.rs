//! Discord Gateway v9 WebSocket client with `zlib-stream` decompression,
//! heartbeating, `READY` hydration, automatic `RESUME`/reconnect, lazy forum
//! subscriptions (`op: 37`), and typed [`LiveEvent`] dispatch.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use flate2::{Decompress, FlushDecompress, Status};
use futures_util::{SinkExt, StreamExt};
use http::header::{HeaderName, HeaderValue};
use rand::Rng;
use tokio::sync::{broadcast, mpsc, oneshot, RwLock};
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use tokio_tungstenite::tungstenite::protocol::CloseFrame;
use tokio_tungstenite::tungstenite::Message as WsMessage;
use twilight_model::channel::Message as WireMessage;

use crate::error::{Error, Result};
use crate::model::{
    emoji_parts, media_from_wire, message_from_wire, ClientStateCache, ConnectionState, LiveEvent,
};
use crate::polls::PollVoteEvent;
use crate::properties::{accept_language, WebIdentity};
use crate::proto::gateway::{
    capabilities, opcode, required_action, AuthSessionChangeEvent, ClientState, GuildSubscription,
    GuildSubscriptionsBulkPayload, HelloPayload, IdentifyPayload, IdentifyPresence,
    IdentifyProperties, IncomingGatewayFrame, MessageAckEvent, MessageDeleteBulkEvent,
    MessageDeleteEvent, MessageUpdateEvent, OutgoingGatewayFrame, Qos, QosHeartbeatPayload,
    ReactionUpdateEvent, ReadyGuild, ReadyPayload, RequiredActionEvent, ResumePayload,
    TypingStartEvent, UserGuildSettingsEntry, WireGuildChannel, WirePrivateChannel,
    WireRelationship,
};
use crate::rest::RestClient;
use crate::session::SessionStore;
use crate::tls;

pub const DEFAULT_GATEWAY_URL: &str = "wss://gateway.discord.gg";
const GATEWAY_QUERY: &str = "?v=9&encoding=json&compress=zlib-stream";
/// How long a connection may take to say goodbye before it is cut.
const GOODBYE: Duration = Duration::from_millis(1_500);
const ZLIB_SUFFIX: [u8; 4] = [0x00, 0x00, 0xff, 0xff];

/// Commands sent from [`crate::Client`] to the background Gateway task.
#[derive(Debug)]
pub enum GatewayCommand {
    /// Subscribes lazily to a Forum (server) and optional Topic range (`op: 37`).
    SubscribeForum {
        forum_id: String,
        topic_id: Option<String>,
    },
    /// Says how the account is shown (`op: 3`).
    Presence(IdentifyPresence),
    /// Drops the connection without a word, as a lost network does, and
    /// connects again (resuming), as after any other drop. For tests.
    DropConnection,
    /// Asks Discord anew whether it still wants the person to do something:
    /// a fresh connection, whose `READY` says.
    Look,
    /// Whether the account stays hidden changed ([`SessionStore::hidden`]).
    HiddenChanged,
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
    /// Says goodbye and ends the task, within [`GOODBYE`]. Cut without a
    /// word, Discord keeps the session to be resumed, and shows the account
    /// as online for more than a minute.
    pub fn shutdown(&self) {
        let _ = self.commands.send(GatewayCommand::Shutdown);
        let task = self.task.abort_handle();
        match tokio::runtime::Handle::try_current() {
            Ok(runtime) => drop(runtime.spawn(async move {
                tokio::time::sleep(GOODBYE).await;
                task.abort();
            })),
            Err(_) => task.abort(),
        }
    }

    /// [`Self::shutdown`], waited for.
    pub async fn left(&self) {
        self.shutdown();
        while !self.task.is_finished() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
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
                .decompress(
                    &self.buffer[consumed..],
                    &mut scratch,
                    FlushDecompress::Sync,
                )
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
    rest: RestClient,
    store: SessionStore,
    state: Arc<RwLock<ClientStateCache>>,
    ready_timeout: Duration,
) -> Result<GatewayHandle> {
    spawn_gateway_at(DEFAULT_GATEWAY_URL, rest, store, state, ready_timeout).await
}

/// [`spawn_gateway`] at another address: a test's own server.
pub(crate) async fn spawn_gateway_at(
    base: &str,
    rest: RestClient,
    store: SessionStore,
    state: Arc<RwLock<ClientStateCache>>,
    ready_timeout: Duration,
) -> Result<GatewayHandle> {
    let base = base.to_owned();
    let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
    let (event_tx, _) = broadcast::channel(512);
    let (ready_tx, ready_rx) = oneshot::channel::<Result<()>>();

    let task_events = event_tx.clone();
    let task = tokio::spawn(async move {
        run_gateway_loop(
            &base,
            rest,
            store,
            state,
            cmd_rx,
            task_events,
            Some(ready_tx),
        )
        .await;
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

/// While Discord wants the person first, a connection that is gone stays
/// so until the app looks again. False: the client ended meanwhile.
async fn until_a_look(
    rest: &RestClient,
    cmd_rx: &mut mpsc::UnboundedReceiver<GatewayCommand>,
    event_tx: &broadcast::Sender<LiveEvent>,
) -> bool {
    if rest.asks().borrow().is_none() {
        return true;
    }
    let _ = event_tx.send(LiveEvent::Connection {
        state: ConnectionState::Disconnected,
    });
    loop {
        match cmd_rx.recv().await {
            Some(GatewayCommand::Look) => return true,
            Some(GatewayCommand::Shutdown) | None => return false,
            Some(_) => {}
        }
    }
}

/// The longest `backoff_secs` gets: with the network back, the account is
/// connected again within half a minute.
const LONGEST_BACKOFF: u64 = 15;

/// How long to wait before connecting again: `backoff_secs` and up to as
/// much again, by `spread` (0 to 1), so that a client is not back at a round
/// second and many do not come back together after an outage.
fn reconnect_wait(backoff_secs: u64, spread: f64) -> Duration {
    Duration::from_secs(backoff_secs).mul_f64(1.0 + spread)
}

async fn run_gateway_loop(
    base: &str,
    rest: RestClient,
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

        let base_url = resume_url.as_deref().unwrap_or(base).trim_end_matches('/');
        let full_url = format!("{base_url}/{GATEWAY_QUERY}");

        let identity = rest.identity().await;
        let locale = rest
            .session_snapshot()
            .await
            .map(|s| s.locale)
            .unwrap_or_else(|| "en-US".to_owned());
        let connected = match rest.reachable() {
            Ok(()) => connect_gateway_ws(&full_url, &identity, &locale).await,
            Err(away) => Err(away),
        };
        let ws = match connected {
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
                if rest.asks().borrow().is_some() {
                    if !until_a_look(&rest, &mut cmd_rx, &event_tx).await {
                        return;
                    }
                    continue;
                }
                tokio::time::sleep(reconnect_wait(backoff_secs, rand::random())).await;
                backoff_secs = (backoff_secs * 2).min(LONGEST_BACKOFF);
                continue;
            }
        };

        let outcome = run_single_connection(
            ws,
            &rest,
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
            ConnectionOutcome::Look => {
                // Only a new connection's READY says what is required.
                session_id = None;
                seq = None;
                resume_url = None;
            }
            ConnectionOutcome::Reconnect { .. } if rest.asks().borrow().is_some() => {
                if !until_a_look(&rest, &mut cmd_rx, &event_tx).await {
                    return;
                }
                session_id = None;
                seq = None;
                resume_url = None;
            }
            ConnectionOutcome::Reconnect { can_resume } => {
                if !can_resume {
                    session_id = None;
                    seq = None;
                    resume_url = None;
                }
                tokio::time::sleep(reconnect_wait(backoff_secs, rand::random())).await;
                backoff_secs = (backoff_secs * 2).min(LONGEST_BACKOFF);
            }
        }
    }
}

/// Closes for good: with this code Discord ends the session and shows the
/// account as offline at once. Its answer is waited for, so that what still
/// comes in does not cut the goodbye off.
async fn say_goodbye(mut ws: tls::WsStream) {
    let frame = CloseFrame {
        code: CloseCode::Normal,
        reason: "".into(),
    };
    let _ = tokio::time::timeout(GOODBYE / 2, async {
        if ws.close(Some(frame)).await.is_ok() {
            while let Some(Ok(_)) = ws.next().await {}
        }
    })
    .await;
}

enum ConnectionOutcome {
    Shutdown,
    Reconnect {
        can_resume: bool,
    },
    /// Connects anew at once ([`GatewayCommand::Look`]).
    Look,
    Fatal(Error),
}

#[allow(clippy::too_many_arguments)]
async fn run_single_connection(
    mut ws: tls::WsStream,
    rest: &RestClient,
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
    // Discord takes a presence only after IDENTIFY or RESUME.
    let mut greeted = false;

    loop {
        let hb_sleep = async {
            match next_heartbeat {
                Some(t) => tokio::time::sleep_until(t).await,
                None => std::future::pending::<()>().await,
            }
        };

        tokio::select! {
            // A goodbye is not to wait behind what Discord sends.
            biased;
            _ = hb_sleep => {
                if waiting_ack {
                    // Zombie connection; reconnect and resume.
                    let _ = ws.close(None).await;
                    return ConnectionOutcome::Reconnect { can_resume: true };
                }
                if send_ws_json(&mut ws, &qos_heartbeat(*seq)).await.is_err() {
                    return ConnectionOutcome::Reconnect { can_resume: true };
                }
                waiting_ack = true;
                next_heartbeat = Some(Instant::now() + heartbeat_interval);
            }
            cmd = cmd_rx.recv() => {
                match cmd {
                    Some(GatewayCommand::Shutdown) | None => {
                        say_goodbye(ws).await;
                        return ConnectionOutcome::Shutdown;
                    }
                    Some(GatewayCommand::Look) => {
                        let _ = ws.close(None).await;
                        return ConnectionOutcome::Look;
                    }
                    Some(GatewayCommand::HiddenChanged) => {
                        // Hidden at once. Shown again as the person's own
                        // settings say, which only a new connection does.
                        if greeted && store.hidden() {
                            let frame = OutgoingGatewayFrame {
                                op: opcode::PRESENCE_UPDATE,
                                d: IdentifyPresence::invisible(),
                            };
                            if send_ws_json(&mut ws, &frame).await.is_ok() {
                                continue;
                            }
                        }
                        let _ = ws.close(None).await;
                        return ConnectionOutcome::Look;
                    }
                    Some(GatewayCommand::DropConnection) => {
                        drop(ws);
                        let _ = event_tx.send(LiveEvent::Connection {
                            state: ConnectionState::Disconnected,
                        });
                        return ConnectionOutcome::Reconnect { can_resume: true };
                    }
                    Some(GatewayCommand::Presence(presence)) => {
                        // A hidden account stays so; the next connection
                        // after it shows itself has the new status.
                        if store.hidden() {
                            continue;
                        }
                        let frame = OutgoingGatewayFrame {
                            op: opcode::PRESENCE_UPDATE,
                            d: presence,
                        };
                        if send_ws_json(&mut ws, &frame).await.is_err() {
                            return ConnectionOutcome::Reconnect { can_resume: true };
                        }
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
                            let token = rest
                                .session_snapshot()
                                .await
                                .map(|s| s.token)
                                .unwrap_or_default();
                            let resume = OutgoingGatewayFrame {
                                op: opcode::RESUME,
                                d: ResumePayload {
                                    token,
                                    session_id: sid.clone(),
                                    seq: last_seq,
                                },
                            };
                            send_ws_json(&mut ws, &resume).await
                        } else {
                            match identify_payload(rest, store.hidden()).await {
                                Some(d) => {
                                    let identify = OutgoingGatewayFrame {
                                        op: opcode::IDENTIFY,
                                        d,
                                    };
                                    send_ws_json(&mut ws, &identify).await
                                }
                                None => Err(Error::Unauthorized(
                                    "no session token loaded".to_owned(),
                                )),
                            }
                        };
                        greeted = true;
                        if let Err(err) = auth_result {
                            if initial_ready.is_some() {
                                return ConnectionOutcome::Fatal(err);
                            }
                            return ConnectionOutcome::Reconnect { can_resume: false };
                        }
                    }
                    opcode::HEARTBEAT => {
                        let _ = send_ws_json(&mut ws, &qos_heartbeat(*seq)).await;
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
                            rest,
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
    rest: &RestClient,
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
                    *resume_url = Some(url);
                }
                // The token READY hands over (AUTH_TOKEN_REFRESH) replaces the
                // old one at once, for REST too, and is saved before anything
                // else can use the old one: the web client does the same
                // (`UPDATE_TOKEN`).
                rest.update_session(|session| apply_ready(session, &ready))
                    .await;
                let _ = rest.keep_session(store).await;

                {
                    let mut cache = state.write().await;
                    cache.apply_ready(&ready);
                }
                rest.connected_anew();
                rest.set_asks(required_action(&ready.required_action));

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
        "USER_REQUIRED_ACTION_UPDATE" => {
            if let Ok(update) = serde_json::from_value::<RequiredActionEvent>(data) {
                rest.set_asks(required_action(&update.required_action));
            }
        }
        "RELATIONSHIP_ADD" | "RELATIONSHIP_UPDATE" => {
            if let Ok(relationship) = serde_json::from_value::<WireRelationship>(data) {
                let mut state = state.write().await;
                state.learn_user(&relationship.user);
                // An update need not repeat the type: only a named one counts.
                if relationship.kind != 0 {
                    state
                        .relationships
                        .insert(relationship.id.clone(), relationship.kind);
                    if relationship.is_friend() {
                        state.friends.insert(relationship.id);
                    } else {
                        state.friends.remove(&relationship.id);
                    }
                }
            }
        }
        "USER_NOTE_UPDATE" => {
            if let (Some(user), Some(note)) = (data["id"].as_str(), data["note"].as_str()) {
                let _ = event_tx.send(LiveEvent::Note {
                    user_id: user.to_owned(),
                    text: note.to_owned(),
                });
            }
        }
        "RELATIONSHIP_REMOVE" => {
            if let Ok(relationship) = serde_json::from_value::<WireRelationship>(data) {
                let mut state = state.write().await;
                state.relationships.remove(&relationship.id);
                state.friends.remove(&relationship.id);
            }
        }
        "AUTH_SESSION_CHANGE" => {
            if let Ok(change) = serde_json::from_value::<AuthSessionChangeEvent>(data) {
                rest.update_session(|session| {
                    if change.auth_session_id_hash.is_some() {
                        session.auth_session_id_hash = change.auth_session_id_hash.clone();
                    }
                })
                .await;
                let _ = rest.keep_session(store).await;
            }
        }
        "RESUMED" => {
            rest.connected_anew();
            let _ = event_tx.send(LiveEvent::Connection {
                state: ConnectionState::Ready,
            });
        }
        "INTERACTION_SUCCESS"
        | "INTERACTION_FAILURE"
        | "INTERACTION_MODAL_CREATE"
        | "INTERACTION_IFRAME_MODAL_CREATE" => {
            if let Some(ended) = crate::bots::heard(event_name, &data) {
                let _ = event_tx.send(ended);
            }
        }
        "MESSAGE_CREATE" => {
            // The names people chose, which the message's type leaves out.
            let mentioned = data["mentions"].as_array().cloned().unwrap_or_default();
            if let Ok(wire) = serde_json::from_value::<WireMessage>(data) {
                let mut cache = state.write().await;
                for person in &mentioned {
                    cache.learn_user(person);
                }
                let self_id = cache
                    .account
                    .as_ref()
                    .map(|a| a.id.clone())
                    .unwrap_or_default();
                let raw_channel = wire.channel_id.get().to_string();
                let forum_override = cache.topic_to_forum.get(&raw_channel).cloned();
                let msg = message_from_wire(&wire, &self_id, forum_override.as_deref());
                let pings = cache.pings_me(&wire, &msg);
                let after = cache.on_message(&msg, pings);
                let _ = event_tx.send(LiveEvent::Message {
                    chat_id: msg.chat_id.clone(),
                    topic_id: msg.topic_id.clone(),
                    message: Box::new(msg),
                    after,
                });
            }
        }
        "MESSAGE_UPDATE" => {
            // All of the message, or only what changed (a link's preview).
            let whole = data
                .get("attachments")
                .and_then(|_| serde_json::from_value::<WireMessage>(data.clone()).ok());
            if let Ok(ev) = serde_json::from_value::<MessageUpdateEvent>(data) {
                let cache = state.read().await;
                let (chat_id, topic_id) =
                    cache.resolve_route(&ev.channel_id, ev.guild_id.as_deref());
                let message = whole.map(|wire| {
                    let self_id = cache.account.as_ref().map(|a| a.id.as_str());
                    let forum = cache.topic_to_forum.get(&ev.channel_id);
                    Box::new(message_from_wire(
                        &wire,
                        self_id.unwrap_or_default(),
                        forum.map(String::as_str),
                    ))
                });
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
                    poll: ev.poll,
                    message,
                    embeds: ev.embeds,
                });
            }
        }
        "MESSAGE_DELETE" => {
            if let Ok(ev) = serde_json::from_value::<MessageDeleteEvent>(data) {
                let mut cache = state.write().await;
                cache.end_deleted(&ev.channel_id, std::slice::from_ref(&ev.id));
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
                let mut cache = state.write().await;
                cache.end_deleted(&ev.channel_id, &ev.ids);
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
        "MESSAGE_POLL_VOTE_ADD" | "MESSAGE_POLL_VOTE_REMOVE" => {
            if let Ok(ev) = serde_json::from_value::<PollVoteEvent>(data) {
                let cache = state.read().await;
                let (chat_id, topic_id) =
                    cache.resolve_route(&ev.channel_id, ev.guild_id.as_deref());
                let _ = event_tx.send(LiveEvent::PollVote {
                    chat_id,
                    topic_id,
                    message_id: ev.message_id,
                    user_id: ev.user_id,
                    answer_id: ev.answer_id,
                    added: event_name == "MESSAGE_POLL_VOTE_ADD",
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
        "READY_SUPPLEMENTAL" => state.write().await.hear_presences(&data),
        "PRESENCE_UPDATE" => {
            let mut cache = state.write().await;
            if let Some(user) = cache.hear_presence(&data) {
                for chat_id in cache.dms_with(&user) {
                    let _ = event_tx.send(LiveEvent::There { chat_id });
                }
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
        "CHANNEL_RECIPIENT_ADD" | "CHANNEL_RECIPIENT_REMOVE" => {
            let user = data.get("user").cloned().unwrap_or_default();
            if let (Some(channel), Ok(user)) = (
                data.get("channel_id").and_then(|id| id.as_str()),
                serde_json::from_value::<twilight_model::user::User>(user),
            ) {
                let here = event_name == "CHANNEL_RECIPIENT_ADD";
                state.write().await.recipient(channel, &user, here);
            }
        }
        // Left, removed from, or ended: the DM or group DM goes; a server's
        // channel goes with its threads.
        "CHANNEL_DELETE" | "THREAD_DELETE" => {
            if let (Some(server), Some(channel)) = (data["guild_id"].as_str(), data["id"].as_str())
            {
                let gone = state.write().await.forget_channel(server, channel);
                for topic_id in gone {
                    let _ = event_tx.send(LiveEvent::TopicGone {
                        chat_id: server.to_owned(),
                        topic_id,
                    });
                }
                return;
            }
            if let Ok(ch) = serde_json::from_value::<WirePrivateChannel>(data) {
                if matches!(
                    ch.kind,
                    twilight_model::channel::ChannelType::Private
                        | twilight_model::channel::ChannelType::Group
                ) {
                    state.write().await.dialogs_and_groups.remove(&ch.id);
                    let _ = event_tx.send(LiveEvent::Row { chat_id: ch.id });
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
                state.write().await.upsert_guild_topic(&gch);
                if let Some(chat_id) = gch.guild_id {
                    let _ = event_tx.send(LiveEvent::Topic {
                        chat_id: chat_id.clone(),
                        topic_id: gch.id,
                    });
                    let _ = event_tx.send(LiveEvent::Rules { chat_id });
                }
            }
        }
        "USER_GUILD_SETTINGS_UPDATE" => {
            if let Ok(entry) = serde_json::from_value::<UserGuildSettingsEntry>(data) {
                let mut cache = state.write().await;
                let muted = |cache: &ClientStateCache, server: &str| -> HashSet<String> {
                    let topics = cache.forums.get(server).map(|forum| &forum.topics);
                    let topics = topics.into_iter().flatten().filter(|topic| topic.muted);
                    topics.map(|topic| topic.id.clone()).collect()
                };
                let server = entry.guild_id.clone();
                let before = server.as_ref().map(|server| muted(&cache, server));
                cache.quiet.hear(&entry);
                cache.quieten();
                // A server's row and its channels' that changed, or the DMs'
                // the settings name.
                if let Some((chat_id, before)) = server.zip(before) {
                    let after = muted(&cache, &chat_id);
                    let topic_ids = before.symmetric_difference(&after).cloned().collect();
                    let _ = event_tx.send(LiveEvent::TopicRows { chat_id, topic_ids });
                } else {
                    for channel in entry.channel_overrides {
                        let _ = event_tx.send(LiveEvent::Row {
                            chat_id: channel.channel_id,
                        });
                    }
                }
            }
        }
        // Joined on any device, or there again after an outage.
        "GUILD_CREATE" => {
            if let Ok(server) = serde_json::from_value::<ReadyGuild>(data) {
                state.write().await.hear_server(&server);
                let _ = event_tx.send(LiveEvent::Row { chat_id: server.id });
            }
        }
        // Another name, picture or owner.
        "GUILD_UPDATE" => {
            state.write().await.hear_server_details(&data);
            if let Some(server) = data["id"].as_str() {
                for event in [
                    LiveEvent::Row {
                        chat_id: server.to_owned(),
                    },
                    LiveEvent::Rules {
                        chat_id: server.to_owned(),
                    },
                ] {
                    let _ = event_tx.send(event);
                }
            }
        }
        // An outage takes no server off the list.
        "GUILD_DELETE" => {
            if data["unavailable"] != true {
                if let Some(server) = data["id"].as_str() {
                    state.write().await.forget_server(server);
                    let _ = event_tx.send(LiveEvent::Row {
                        chat_id: server.to_owned(),
                    });
                }
            }
        }
        "GUILD_ROLE_CREATE"
        | "GUILD_ROLE_UPDATE"
        | "GUILD_ROLE_DELETE"
        | "GUILD_MEMBER_UPDATE"
        | "GUILD_EMOJIS_UPDATE" => {
            let me = {
                let mut state = state.write().await;
                state.hear_server_change(event_name, &data);
                state.account.as_ref().map(|own| own.id.clone())
            };
            let ours = match event_name {
                "GUILD_EMOJIS_UPDATE" => false,
                "GUILD_MEMBER_UPDATE" => data["user"]["id"].as_str() == me.as_deref(),
                _ => true,
            };
            if let (true, Some(server)) = (ours, data["guild_id"].as_str()) {
                let _ = event_tx.send(LiveEvent::Rules {
                    chat_id: server.to_owned(),
                });
            }
        }
        _ => {}
    }
}

/// What READY changes in the saved session: the rotated token, the auth
/// session it belongs to, where to resume, and who the account is now.
pub(crate) fn apply_ready(session: &mut crate::Session, ready: &ReadyPayload) {
    if let Some(url) = ready.resume_gateway_url.clone() {
        session.resume_gateway_url = Some(url);
    }
    session.gateway_session_id = Some(ready.session_id.clone());
    if let Some(new_token) = ready.auth_token.clone().filter(|t| !t.is_empty()) {
        session.token = new_token;
    }
    if ready.auth_session_id_hash.is_some() {
        session.auth_session_id_hash = ready.auth_session_id_hash.clone();
    }
    session.user_id = ready.user.id.get().to_string();
    session.username = ready.user.name.clone();
    session.display_name = ready.user.global_name.clone();
    session.avatar_hash = ready.user.avatar.map(|h| h.to_string());
}

/// IDENTIFY as the web client sends it without a cache: its properties
/// with `is_fast_connect` and the installation id, the presence it starts
/// with, `compress: false`, and `client_state: {"guild_versions":{}}`. An
/// account that stays `hidden` starts invisible instead.
async fn identify_payload(rest: &RestClient, hidden: bool) -> Option<IdentifyPayload> {
    rest.update_session(|_| ()).await?;
    let client = rest.client_properties().await;
    let session = rest.session_snapshot().await?;
    Some(IdentifyPayload {
        token: session.token,
        capabilities: capabilities::DEFAULT_USER_CAPABILITIES,
        properties: IdentifyProperties {
            client,
            is_fast_connect: false,
            installation_id: session.installation_id,
        },
        presence: if hidden {
            IdentifyPresence::invisible()
        } else {
            IdentifyPresence::default()
        },
        compress: false,
        client_state: ClientState::default(),
    })
}

/// The heartbeat the web client sends (`op: 40`, its QoS state with it).
fn qos_heartbeat(seq: Option<u64>) -> OutgoingGatewayFrame<QosHeartbeatPayload> {
    OutgoingGatewayFrame {
        op: opcode::QOS_HEARTBEAT,
        d: QosHeartbeatPayload {
            seq,
            qos: Qos::background(),
        },
    }
}

/// The WebSocket upgrade as the browser on discord.com sends it.
pub(crate) fn gateway_request(
    url: &str,
    identity: &WebIdentity,
    locale: &str,
) -> Result<tokio_tungstenite::tungstenite::handshake::client::Request> {
    let mut req = url
        .into_client_request()
        .map_err(|err| Error::Gateway(format!("build gateway WS request: {err}")))?;
    let headers = req.headers_mut();
    for (name, value) in [
        ("origin", "https://discord.com"),
        ("user-agent", identity.user_agent.as_str()),
        ("accept-language", &accept_language(locale)),
        ("cache-control", "no-cache"),
        ("pragma", "no-cache"),
    ] {
        if let (Ok(name), Ok(value)) = (
            HeaderName::from_bytes(name.as_bytes()),
            HeaderValue::from_str(value),
        ) {
            headers.insert(name, value);
        }
    }
    Ok(req)
}

async fn connect_gateway_ws(
    url: &str,
    identity: &WebIdentity,
    locale: &str,
) -> Result<tls::WsStream> {
    let req = gateway_request(url, identity, locale)?;
    let ws = tls::connect_ws(req, &identity.user_agent)
        .await
        .map_err(|err| Error::Gateway(format!("connect gateway {url}: {err}")))?;
    Ok(ws)
}

async fn send_ws_json<T: serde::Serialize>(ws: &mut tls::WsStream, value: &T) -> Result<()> {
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

#[cfg(test)]
mod identity_tests {
    use super::*;
    use crate::Session;

    fn session(token: &str) -> Session {
        Session::new(token.into(), "1".into(), "me".into(), None, None, 698_700)
    }

    #[test]
    fn reconnect_waits_are_spread() {
        assert_eq!(reconnect_wait(1, 0.0), Duration::from_secs(1));
        assert_eq!(reconnect_wait(30, 0.5), Duration::from_secs(45));
        assert!(reconnect_wait(30, 0.999) < Duration::from_secs(60));
    }

    fn ready(token: Option<&str>) -> ReadyPayload {
        let mut raw = serde_json::json!({
            "v": 9,
            "session_id": "s1",
            "resume_gateway_url": "wss://gateway-us-east1-b.discord.gg",
            "auth_session_id_hash": "hash-1",
            "user": {"id": "1", "username": "me", "discriminator": "0", "global_name": null, "avatar": null},
        });
        if let Some(token) = token {
            raw["auth_token"] = token.into();
        }
        serde_json::from_value(raw).expect("ready")
    }

    #[tokio::test]
    async fn identify_is_the_web_clients() {
        let rest = RestClient::with_session(session("t")).expect("rest");
        let identify = identify_payload(&rest, false).await.expect("identify");
        let json = serde_json::to_value(&identify).expect("json");
        assert_eq!(
            json["client_state"],
            serde_json::json!({"guild_versions": {}})
        );
        assert_eq!(json["compress"], false);
        assert_eq!(json["properties"]["is_fast_connect"], false);
        assert_eq!(json["properties"]["browser"], "Chrome");
        assert_eq!(json["properties"]["client_app_state"], "unfocused");
        assert_eq!(
            json["properties"]["client_launch_id"],
            crate::properties::client_launch_id()
        );
        assert!(json["properties"]["client_heartbeat_session_id"].is_string());
        assert!(json["properties"].get("installation_id").is_none());
        // The heartbeat session it named is the one REST names next.
        let saved = rest.session_snapshot().await.expect("session");
        assert_eq!(
            json["properties"]["client_heartbeat_session_id"],
            saved.heartbeat_session.expect("kept").uuid
        );
    }

    #[test]
    fn the_heartbeat_carries_qos() {
        let json = serde_json::to_value(qos_heartbeat(Some(7))).expect("json");
        assert_eq!(
            json,
            serde_json::json!({"op": 40, "d": {"seq": 7, "qos": {"active": false, "ver": 32, "reasons": []}}})
        );
    }

    #[tokio::test]
    async fn a_token_ready_rotates_is_what_rest_sends_next() {
        let rest = RestClient::with_session(session("old")).expect("rest");
        let updated = rest
            .update_session(|s| apply_ready(s, &ready(Some("new"))))
            .await
            .expect("session");
        assert_eq!(updated.token, "new");
        assert_eq!(updated.auth_session_id_hash.as_deref(), Some("hash-1"));
        assert_eq!(rest.session_snapshot().await.expect("session").token, "new");
        // Without one, the token stays.
        let kept = rest
            .update_session(|s| apply_ready(s, &ready(None)))
            .await
            .expect("session");
        assert_eq!(kept.token, "new");
    }

    #[test]
    fn the_socket_opens_as_the_browser_would() {
        let identity = WebIdentity::default();
        let request = gateway_request(
            "wss://gateway.discord.gg/?v=9&encoding=json&compress=zlib-stream",
            &identity,
            "en-US",
        )
        .expect("request");
        let headers = request.headers();
        assert_eq!(headers["origin"], "https://discord.com");
        assert_eq!(headers["user-agent"], identity.user_agent.as_str());
        assert_eq!(headers["accept-language"], "en-US,en;q=0.9");
        assert_eq!(headers["cache-control"], "no-cache");
    }
}
