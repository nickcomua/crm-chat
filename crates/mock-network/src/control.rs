//! The test-only control port: HTTP/1.1 on `127.0.0.1`, JSON in and out.
//! The protocol is described in the crate documentation.

use std::net::SocketAddr;
use std::time::Duration;

use base64::Engine;
use crm_chat_core::{Activity, Contact, LivePoint, MediaKind, NewLocation, NewPoll};
use crm_chat_network::peer::{Conversation, Peer};
use crm_chat_network::{DialogKind, Error, Network, Result};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use crate::peer::{ChatChange, MediaSpec, MockPeer, Place};
use crate::samples;
use crate::world::{Setup, A};
use crate::MockNetwork;

/// Starts serving on `127.0.0.1:port` (0: any free port).
pub(crate) async fn serve(network: MockNetwork, port: u16) -> std::io::Result<SocketAddr> {
    let listener = TcpListener::bind(("127.0.0.1", port)).await?;
    let address = listener.local_addr()?;
    tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                tokio::time::sleep(Duration::from_millis(50)).await;
                continue;
            };
            let network = network.clone();
            tokio::spawn(async move {
                let _ = connection(network, stream).await;
            });
        }
    });
    Ok(address)
}

struct Request {
    method: String,
    path: String,
    body: Vec<u8>,
}

async fn read_request(stream: &mut TcpStream) -> std::io::Result<Option<Request>> {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 8192];
    let head_end = loop {
        let read = stream.read(&mut chunk).await?;
        if read == 0 {
            return Ok(None);
        }
        buffer.extend_from_slice(&chunk[..read]);
        if let Some(end) = buffer.windows(4).position(|w| w == b"\r\n\r\n") {
            break end + 4;
        }
        if buffer.len() > 64 * 1024 {
            return Ok(None);
        }
    };
    let head = String::from_utf8_lossy(&buffer[..head_end]).into_owned();
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or_default().split(' ');
    let method = first.next().unwrap_or_default().to_owned();
    let target = first.next().unwrap_or_default();
    let path = target.split('?').next().unwrap_or_default().to_owned();
    let length = lines
        .filter_map(|line| line.split_once(':'))
        .find(|(name, _)| name.trim().eq_ignore_ascii_case("content-length"))
        .and_then(|(_, value)| value.trim().parse::<usize>().ok())
        .unwrap_or(0);
    let mut body = buffer[head_end..].to_vec();
    while body.len() < length {
        let read = stream.read(&mut chunk).await?;
        if read == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..read]);
    }
    body.truncate(length);
    Ok(Some(Request { method, path, body }))
}

async fn respond(
    stream: &mut TcpStream,
    status: &str,
    kind: &str,
    extra: &str,
    body: &[u8],
) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\n{extra}Connection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).await?;
    stream.write_all(body).await?;
    stream.shutdown().await
}

const LOGIN_PAGE: &str = "<!doctype html><title>Mock login</title><h1>Mock network</h1>\
<p>This is the mock network's login page.</p><a id=\"login\" href=\"/logged-in\">Log in as A</a>";
const LOGGED_IN: &str = "<!doctype html><title>Logged in</title><p>Logged in.</p>";

async fn connection(network: MockNetwork, mut stream: TcpStream) -> std::io::Result<()> {
    let Some(request) = read_request(&mut stream).await? else {
        return Ok(());
    };
    if request.method == "OPTIONS" {
        let allow = "Access-Control-Allow-Methods: GET, POST\r\nAccess-Control-Allow-Headers: content-type\r\n";
        return respond(&mut stream, "204 No Content", "text/plain", allow, b"").await;
    }
    match request.path.as_str() {
        "/login" => {
            return respond(
                &mut stream,
                "200 OK",
                "text/html",
                "",
                LOGIN_PAGE.as_bytes(),
            )
            .await
        }
        "/logged-in" => {
            let cookie = "Set-Cookie: mock_session=1; Path=/\r\n";
            return respond(
                &mut stream,
                "200 OK",
                "text/html",
                cookie,
                LOGGED_IN.as_bytes(),
            )
            .await;
        }
        "/" => {
            return respond(
                &mut stream,
                "200 OK",
                "text/plain",
                "",
                crate::PROTOCOL.as_bytes(),
            )
            .await
        }
        _ => {}
    }
    let body: Value = if request.body.is_empty() {
        json!({})
    } else {
        match serde_json::from_slice(&request.body) {
            Ok(body) => body,
            Err(error) => {
                let answer = json!({ "error": format!("The body is not JSON: {error}") });
                return respond(
                    &mut stream,
                    "400 Bad Request",
                    "application/json",
                    "",
                    answer.to_string().as_bytes(),
                )
                .await;
            }
        }
    };
    let (status, answer) = match route(&network, &request.path, body).await {
        Some(Ok(value)) => ("200 OK", json!({ "ok": value })),
        Some(Err(error)) => ("400 Bad Request", json!({ "error": error.text() })),
        None => (
            "404 Not Found",
            json!({ "error": format!("No such operation: {}", request.path) }),
        ),
    };
    let shutdown = request.path == "/world/shutdown";
    respond(
        &mut stream,
        status,
        "application/json",
        "",
        answer.to_string().as_bytes(),
    )
    .await?;
    if shutdown {
        network.inner.shutdown.notify_waiters();
        network.inner.shutdown.notify_one();
    }
    Ok(())
}

pub(crate) fn arg<T: DeserializeOwned>(body: &Value, name: &str) -> Result<T> {
    serde_json::from_value(body.get(name).cloned().unwrap_or(Value::Null))
        .map_err(|e| Error::new(format!("{name}: {e}")))
}

pub(crate) fn arg_or<T: DeserializeOwned>(body: &Value, name: &str, default: T) -> Result<T> {
    match body.get(name) {
        None | Some(Value::Null) => Ok(default),
        Some(_) => arg(body, name),
    }
}

fn whole<T: DeserializeOwned>(body: &Value) -> Result<T> {
    serde_json::from_value(body.clone()).map_err(|e| Error::new(e.to_string()))
}

/// The chat a body names (`chat`, default the direct chat).
pub(crate) fn place(body: &Value, name: &str) -> Result<Place> {
    arg_or(body, name, Place::Direct)
}

/// A place as a `Conversation`, where it is one.
fn conversation(place: &Place) -> Option<Conversation> {
    match place {
        Place::Direct => Some(Conversation::Direct),
        Place::Group(title) => Some(Conversation::Group(title.clone())),
        Place::Channel(title) => Some(Conversation::Channel(title.clone())),
        Place::Notes => Some(Conversation::Notes),
        _ => None,
    }
}

fn need_conversation(place: &Place) -> Result<Conversation> {
    conversation(place).ok_or_else(|| Error::new("This operation takes a chat, not a thread"))
}

async fn route(network: &MockNetwork, path: &str, body: Value) -> Option<Result<Value>> {
    let parts: Vec<&str> = path.trim_matches('/').split('/').collect();
    match parts.as_slice() {
        ["world", op] => Some(world(network, op, body).await),
        ["peer", who, op] => {
            let dialog = match body.get("dialog").and_then(Value::as_str) {
                Some("encrypted") => DialogKind::Encrypted,
                _ => DialogKind::Plain,
            };
            let peer = match *who {
                "b" => network.peer_b(),
                "elsewhere" | "a" => network.elsewhere(),
                "c" => network.third(),
                _ => return None,
            }
            .with_dialog(dialog);
            peer_op(network, &peer, op, body).await
        }
        _ => None,
    }
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct SettingsChange {
    poll_ms: Option<u64>,
    piece_ms: Option<u64>,
    connect_ms: Option<u64>,
    qr_seconds: Option<i64>,
    page: Option<usize>,
    code: Option<String>,
    password: Option<Option<String>>,
}

async fn world(network: &MockNetwork, op: &str, body: Value) -> Result<Value> {
    if let Some(answer) = crate::carriage::world_op(network, op, &body)
        .or_else(|| crate::groups::world_op(network, op, &body))
        .or_else(|| crate::service::world_op(network, op, &body))
        .or_else(|| crate::shown::world_op(network, op, &body))
        .or_else(|| crate::rooms::world_op(network, op, &body))
        .or_else(|| crate::communities::world_op(network, op, &body))
        .or_else(|| crate::quick::world_op(network, op, &body))
    {
        return answer;
    }
    if let Some(answer) = crate::phone_book::world_op(network, op, &body) {
        return answer;
    }
    if let Some(answer) = crate::sims::world_op(network, op, &body) {
        return answer;
    }
    if let Some(answer) = crate::settings::world_op(network, op, &body) {
        return answer;
    }
    if let Some(answer) = crate::speech::world_op(network, op, &body) {
        return answer;
    }
    let account: Option<String> = arg_or(&body, "account", None)?;
    Ok(match op {
        "reset" => {
            let setup: Setup = whole(&body)?;
            network.reset(&setup);
            json!({})
        }
        "state" => network.read(|state| {
            let sessions: Vec<Value> = state
                .rt
                .sessions
                .iter()
                .map(|(id, rt)| {
                    json!({ "account": id, "open": rt.open, "dropped": rt.dropped, "queued": rt.queue.len() })
                })
                .collect();
            json!({ "world": state.world, "running": sessions, "now": state.now() })
        }),
        "settings" => {
            let change: SettingsChange = whole(&body)?;
            network.write(|state| {
                let settings = &mut state.world.settings;
                if let Some(v) = change.poll_ms {
                    settings.poll_ms = v;
                }
                if let Some(v) = change.piece_ms {
                    settings.piece_ms = v;
                }
                if let Some(v) = change.connect_ms {
                    settings.connect_ms = v;
                }
                if let Some(v) = change.qr_seconds {
                    settings.qr_seconds = v;
                }
                if let Some(v) = change.page {
                    settings.page = v.max(1);
                }
                if let Some(v) = change.code {
                    settings.code = v;
                }
                if let Some(v) = change.password {
                    settings.password = v;
                }
                Ok(json!(settings))
            })?
        }
        "seed_history" => {
            let place = place(&body, "chat")?;
            let count: usize = arg(&body, "count")?;
            let peer = network.peer_b();
            network.write(|state| {
                let (key, _) = peer.resolve(state, &place)?;
                state.seed_history(&key, count)
            })?;
            json!({})
        }
        "own_account" => {
            network.write(|state| {
                state.own_account(whole(&body)?);
                Ok(())
            })?;
            json!({})
        }
        "seed_heavy" => {
            network.write(|state| state.seed_heavy(&whole(&body)?))?;
            json!({})
        }
        "traffic" => {
            network.write(|state| state.traffic(&whole(&body)?))?;
            json!({})
        }
        "clock" => {
            let set: Option<i64> = arg_or(&body, "set", None)?;
            let advance: Option<i64> = arg_or(&body, "advance", None)?;
            network.write(|state| {
                if let Some(set) = set {
                    let real = i64::from(state.now()) - state.world.clock_offset;
                    state.world.clock_offset = set - real;
                }
                if let Some(advance) = advance {
                    state.world.clock_offset += advance;
                }
                Ok(json!({ "now": state.now() }))
            })?
        }
        "offline" => {
            let user: String = arg_or(&body, "user", "b".to_owned())?;
            let offline: bool = arg_or(&body, "offline", true)?;
            let peer = match user.as_str() {
                "c" => network.third(),
                _ => network.peer_b(),
            };
            if offline {
                peer.go_offline().await?;
            } else {
                peer.go_online().await?;
            }
            json!({})
        }
        "lose_network" => {
            network.lose_network(account.as_deref());
            json!({})
        }
        "network_back" => {
            network.network_back(account.as_deref());
            json!({})
        }
        "require_action" => {
            let text = "The network wants you to confirm something on its own site. This account \
                        is paused until that is done.";
            let text: String = arg_or(&body, "text", text.to_owned())?;
            let page: String = arg_or(&body, "page", "https://example.org/check".to_owned())?;
            network.require_action(account.as_deref(), &text, &page);
            json!({})
        }
        "action_done" => {
            network.action_done(account.as_deref());
            json!({})
        }
        "push" => {
            let kind: String = arg_or(&body, "kind", "wake".to_owned())?;
            let chat: Option<Place> = arg_or(&body, "chat", None)?;
            let peer = network.peer_b();
            network.write(|state| {
                let key = match &chat {
                    Some(place) => Some(peer.resolve(state, place)?.0),
                    None => None,
                };
                let accounts: Vec<String> = state
                    .world
                    .sessions
                    .values()
                    .filter(|s| !s.logged_out)
                    .filter(|s| account.as_deref().is_none_or(|a| a == s.account))
                    .map(|s| s.account.clone())
                    .collect();
                for id in accounts {
                    let group = match &key {
                        Some(key) if kind != "wake" => state.group_now(&id, key),
                        _ => None,
                    };
                    state.push_to(&id, &kind, key.as_deref(), group);
                }
                Ok(json!({ "seq": state.rt.push_seq }))
            })?
        }
        "pushes" => {
            let after: u64 = arg_or(&body, "after", 0)?;
            let wait: u64 = arg_or(&body, "waitMs", 0)?;
            let deadline = tokio::time::Instant::now() + Duration::from_millis(wait);
            loop {
                let notified = network.inner.changed.notified();
                tokio::pin!(notified);
                notified.as_mut().enable();
                let pushes = network.pushes(after);
                if !pushes.is_empty() || tokio::time::Instant::now() >= deadline {
                    break json!(pushes);
                }
                let _ = tokio::time::timeout_at(deadline, notified).await;
            }
        }
        "file" => {
            let file_id: i32 = arg(&body, "fileId")?;
            network.read(|state| {
                let file = state
                    .world
                    .files
                    .get(&file_id)
                    .ok_or_else(|| Error::new(format!("No file {file_id}")))?;
                Ok::<_, Error>(json!({
                    "path": state.file_path(file_id)?.to_string_lossy(),
                    "name": file.name, "mime": file.mime, "size": file.size, "sha256": file.sha256,
                }))
            })?
        }
        "sample" => {
            let kind: MediaKind = arg(&body, "kind")?;
            let sample = samples::sample(kind);
            json!({
                "name": sample.name, "mime": sample.mime, "size": sample.bytes.len(),
                "sha256": samples::sha256(&sample.bytes), "duration": sample.duration,
                "data": base64::engine::general_purpose::STANDARD.encode(&sample.bytes),
            })
        }
        "link" => {
            let place = place(&body, "chat")?;
            let kind: String = arg_or(&body, "kind", "public".to_owned())?;
            let peer = network.peer_b();
            network.read(|state| {
                let (key, _) = peer.resolve(state, &place)?;
                let chat = state.chat(&key)?;
                let at = crate::manners::channels_at(state.pose);
                let newest = chat
                    .messages
                    .iter()
                    .rev()
                    .find(|m| !m.deleted && m.thread.is_none() && m.scheduled.is_none())
                    .map_or(0, |m| m.id);
                Ok::<_, Error>(json!(match kind.as_str() {
                    "post" => format!("https://{at}{}/{newest}", chat.username),
                    "invite" => network.invite_to(&key),
                    "broken" => network.invite_to("broken-link"),
                    _ => format!("https://{at}{}", chat.username),
                }))
            })?
        }
        // The network says no to A's next `times` sends.
        "refuse_send" => {
            let times: usize = arg_or(&body, "times", 1)?;
            let error: String = arg_or(&body, "error", "The network said no".to_owned())?;
            let at_once: bool = arg_or(&body, "atOnce", false)?;
            network.write(|state| {
                state.rt.refuses_at_once = at_once;
                state.rt.refusals = std::iter::repeat_n(error, times).collect();
                Ok(())
            })?;
            json!({})
        }
        // A's next `times` sends take `seconds` to reach the network.
        "slow_send" => {
            let times: usize = arg_or(&body, "times", 1)?;
            let seconds: f64 = arg(&body, "seconds")?;
            let slow = Duration::try_from_secs_f64(seconds)
                .map_err(|error| Error::new(error.to_string()))?;
            network.write(|state| {
                state.rt.slow_sends = std::iter::repeat_n(slow, times).collect();
                Ok(())
            })?;
            json!({})
        }
        // The same for A's next edit, deletion, pin, reaction, own bio, setting
        // or search for people.
        "refuse" => {
            let what: String = arg(&body, "what")?;
            if ![
                "edit", "delete", "pin", "react", "bio", "speech", "device", "details", "privacy",
                "password", "email", "proxy", "storage", "button", "task", "media", "search",
                "report_spam", "archive", "people",
            ]
            .contains(&what.as_str()) {
                return Err(Error::new(format!("Cannot refuse {what:?}")));
            }
            let error: String = arg_or(&body, "error", "The network said no".to_owned())?;
            network.write(|state| {
                state.rt.refused.push_back((what, error));
                Ok(())
            })?;
            json!({})
        }
        // Each file's first `times` requests go wrong; 0: none any more.
        "file_fault" => {
            let times: usize = arg(&body, "times")?;
            let broken: bool = arg_or(&body, "broken", false)?;
            let error: String = arg_or(&body, "error", "The network said no".to_owned())?;
            network.write(|state| {
                state.rt.file_fault = (times > 0).then(|| crate::world::FileFault {
                    times,
                    error: (!broken).then_some(error),
                    asked: std::collections::HashMap::new(),
                });
                Ok(())
            })?;
            json!({})
        }
        "protect" => {
            let place = place(&body, "chat")?;
            let on: bool = arg_or(&body, "on", true)?;
            network.peer_b().protect(&place, on)?;
            json!({})
        }
        "add_pack" => {
            let pack: String = arg_or(&body, "pack", "test_pack".to_owned())?;
            network.write(|state| {
                if !state.world.packs.iter().any(|known| known.id == pack) {
                    return Err(Error::new(format!("No sticker pack {pack}")));
                }
                state.world.installed.insert(pack);
                Ok(())
            })?;
            json!({})
        }
        "membership" => {
            let place = place(&body, "chat")?;
            let user: String = arg_or(&body, "user", A.to_owned())?;
            let member: bool = arg_or(&body, "member", true)?;
            let peer = network.peer_b();
            network.write(|state| {
                let (key, _) = peer.resolve(state, &place)?;
                let chat = state.chat_mut(&key)?;
                let was = chat.members.contains(&user);
                chat.members.retain(|m| *m != user);
                if member {
                    chat.members.push(user.clone());
                    chat.users.entry(user.clone()).or_default();
                }
                if user == A && was && !member {
                    // A left (or was removed): the chat leaves A's list.
                    state.unlist_for_a(&key);
                }
                state.refresh(&key);
                Ok(json!({}))
            })?
        }
        "login" => network.read(|state| {
            json!({
                "logins": state.world.logins,
                "code": state.world.settings.code,
                "password": state.world.settings.password,
                "sessions": state.world.sessions.keys().collect::<Vec<_>>(),
            })
        }),
        "approve_qr" => {
            let link: Option<String> = arg_or(&body, "link", None)?;
            network.elsewhere().approve_qr(link.as_deref())?;
            json!({})
        }
        "login_page_done" => {
            let emoji: Option<String> = arg_or(&body, "emoji", None)?;
            network.write(|state| state.login_page_done(emoji.as_deref()))?;
            json!({})
        }
        "tap_emoji" => {
            let right: bool = arg_or(&body, "right", true)?;
            network.write(|state| state.tap_emoji(right))?;
            json!({})
        }
        "end_session" => {
            network.elsewhere().end_session(account.as_deref())?;
            json!({})
        }
        "notices" => {
            let id = account.unwrap_or_else(|| A.to_owned());
            json!(network.notices(&id).await?)
        }
        "capabilities" => json!(network.capabilities().names().collect::<Vec<_>>()),
        "save" | "shutdown" => {
            network.read(|state| state.save());
            json!({})
        }
        _ => return Err(Error::new(format!("No such world operation: {op}"))),
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Album {
    #[serde(default)]
    count: Option<usize>,
    #[serde(default)]
    items: Vec<MediaSpec>,
}

async fn peer_op(
    network: &MockNetwork,
    peer: &MockPeer,
    op: &str,
    body: Value,
) -> Option<Result<Value>> {
    let _ = network;
    if let Some(answer) = crate::people::peer_op(peer, op, &body) {
        return Some(answer);
    }
    if let Some(answer) = crate::bio::peer_op(peer, op, &body) {
        return Some(answer);
    }
    if let Some(answer) = crate::extras::peer_op(peer, op, &body) {
        return Some(answer);
    }
    if let Some(answer) = crate::stories::peer_op(peer, op, &body) {
        return Some(answer);
    }
    Some(peer_op_inner(peer, op, body).await)
}

async fn peer_op_inner(peer: &MockPeer, op: &str, body: Value) -> Result<Value> {
    let chat = place(&body, "chat")?;
    let text = || arg::<String>(&body, "text");
    Ok(match op {
        "send" => {
            let silent: bool = arg_or(&body, "silent", false)?;
            json!({ "id": peer.send_text(&chat, &text()?, silent)? })
        }
        "send_hidden_forward" => {
            json!({ "id": peer.send_hidden_forward(&chat, &text()?)? })
        }
        "send_mentioning_a" => {
            json!({ "id": peer.send_text(&chat, &format!("@a {}", text()?), false)? })
        }
        "send_media" => {
            let spec: MediaSpec = whole(&body)?;
            let (id, sha256) = peer.send_spec(&chat, &spec)?;
            json!({ "id": id, "sha256": sha256 })
        }
        "send_album" => {
            let album: Album = whole(&body)?;
            let items = if album.items.is_empty() {
                (0..album.count.unwrap_or(3))
                    .map(|_| MediaSpec {
                        kind: Some(MediaKind::Photo),
                        ..MediaSpec::default()
                    })
                    .collect()
            } else {
                album.items
            };
            json!({ "ids": peer.send_album_specs(&chat, &items)? })
        }
        "send_sticker" => {
            let pack: String = arg(&body, "pack")?;
            json!({ "id": peer.send_sticker(&need_conversation(&chat)?, &pack).await? })
        }
        "send_poll" => {
            let poll: NewPoll = arg(&body, "poll")?;
            json!({ "id": peer.send_poll(&need_conversation(&chat)?, &poll).await? })
        }
        "send_location" => {
            json!({ "id": peer.send_location(&chat, &arg::<NewLocation>(&body, "location")?)? })
        }
        "send_contact" => {
            json!({ "id": peer.send_contact(&chat, &arg::<Contact>(&body, "contact")?)? })
        }
        "start_live" => {
            let point: LivePoint = arg(&body, "point")?;
            json!({ "id": peer.start_live(&chat, &point, arg(&body, "seconds")?)? })
        }
        "move_live" => {
            peer.change_live(&chat, Some(&arg::<LivePoint>(&body, "point")?))?;
            json!({})
        }
        "stop_live" => {
            peer.change_live(&chat, None)?;
            json!({})
        }
        "vote" => {
            let question: String = arg(&body, "question")?;
            let option: String = arg(&body, "option")?;
            peer.vote(&need_conversation(&chat)?, &question, &option)
                .await?;
            json!({})
        }
        "retract_vote" => {
            peer.retract_vote(&chat, &arg::<String>(&body, "question")?)?;
            json!({})
        }
        "close_poll" => {
            peer.close_poll(&chat, &arg::<String>(&body, "question")?)?;
            json!({})
        }
        "forward" => {
            let from = place(&body, "from")?;
            let to = place(&body, "to")?;
            let id = peer
                .forward(
                    &need_conversation(&from)?,
                    &text()?,
                    &need_conversation(&to)?,
                )
                .await?;
            json!({ "id": id })
        }
        "reply" => {
            let to: String = arg(&body, "to")?;
            let quote: Option<String> = arg_or(&body, "quote", None)?;
            json!({ "id": peer.reply_to_part(&chat, &to, quote, &text()?)? })
        }
        "edit" => {
            let new_text: String = arg(&body, "newText")?;
            peer.edit(&need_conversation(&chat)?, &text()?, &new_text)
                .await?;
            json!({})
        }
        "delete" => {
            let everyone: bool = arg_or(&body, "forEveryone", true)?;
            let text: String = arg_or(&body, "text", String::new())?;
            peer.delete(&need_conversation(&chat)?, &text, everyone)
                .await?;
            json!({})
        }
        "react" => {
            let emoji: String = arg(&body, "emoji")?;
            let add: bool = arg_or(&body, "add", true)?;
            peer.react(&need_conversation(&chat)?, &text()?, &emoji, add)
                .await?;
            json!({})
        }
        "pin" => {
            let pinned: bool = arg_or(&body, "pinned", true)?;
            peer.pin(&need_conversation(&chat)?, &text()?, pinned)
                .await?;
            json!({})
        }
        "open_content" => {
            let text: String = arg_or(&body, "text", String::new())?;
            peer.open_content(&need_conversation(&chat)?, &text).await?;
            json!({})
        }
        "read" => {
            peer.read(&need_conversation(&chat)?).await?;
            json!({})
        }
        "typing" => {
            let activity: Activity = arg_or(&body, "activity", Activity::Typing)?;
            peer.typing(&need_conversation(&chat)?, activity).await?;
            json!({})
        }
        "go_offline" => {
            peer.go_offline().await?;
            json!({})
        }
        "go_online" => {
            peer.go_online().await?;
            json!({})
        }
        "push_to_a" => {
            peer.push_to_a().await?;
            json!({})
        }
        "view" => peer.view_json(&chat)?,
        "chats" => peer.chat_list(),
        "change_chat" => {
            let change: ChatChange = whole(&body)?;
            peer.change_chat(&chat, &change)?;
            json!({})
        }
        "set_timer" => {
            peer.set_timer(&chat, arg(&body, "seconds")?)?;
            json!({})
        }
        "approve_qr" => {
            let link: Option<String> = arg_or(&body, "link", None)?;
            peer.approve_qr(link.as_deref())?;
            json!({})
        }
        "end_session" => {
            let account: Option<String> = arg_or(&body, "account", None)?;
            peer.end_session(account.as_deref())?;
            json!({})
        }
        _ => return Err(Error::new(format!("No such peer operation: {op}"))),
    })
}

/// POSTs a push's payload to a local endpoint (a test's receiver).
pub(crate) async fn http_post(endpoint: &str, payload: &str) -> std::io::Result<()> {
    let rest = endpoint
        .strip_prefix("http://")
        .ok_or_else(|| std::io::Error::other("not http"))?;
    let (host, path) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, "/"),
    };
    let mut stream = tokio::time::timeout(Duration::from_secs(5), TcpStream::connect(host))
        .await
        .map_err(|_| std::io::Error::other("timed out"))??;
    let request = format!(
        "POST {path} HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
        payload.len()
    );
    stream.write_all(request.as_bytes()).await?;
    let mut sink = Vec::new();
    let _ = tokio::time::timeout(Duration::from_secs(5), stream.read_to_end(&mut sink)).await;
    Ok(())
}
