//! The encrypted chats of one account: this client's own device on
//! Messenger's WhatsApp-protocol socket. It logs in with the crypto auth
//! token, keeps its one-time pre-keys stocked, decrypts what arrives, and
//! encrypts what it sends to every device of the other person and of this
//! account.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use prost::Message as _;
use tokio::sync::{mpsc, oneshot};
use wacore_binary::{Node, NodeContent};
use wacore_libsignal::protocol::{
    message_decrypt, message_encrypt, process_prekey_bundle, CiphertextMessage,
    CiphertextMessageType, DeviceId, IdentityKey, PreKeyBundle, PreKeyId, PreKeySignalMessage,
    ProtocolAddress, PublicKey, SignalMessage, SignedPreKeyId, UsePQRatchet,
};

use super::history::{History, Recent};
use super::payload::{self, line_of, Content, Outgoing, UploadedMedia};
use super::proto::wa_wa5;
use super::socket::{node_summary, Socket, SocketEvent};
use super::stanza::{Jid, Stanza};
use super::store::{DeviceState, DeviceStore, StoredKeyPair};
use crate::bootstrap::{CryptoAuthToken, PageConfig};
use crate::kept::Undo;
use crate::meta::graphql::GraphQl;
use crate::meta::http::Http;
use crate::types::{ChatId, ConnectionState, Event, HistoryCursor, HistoryPage, Message, ReplyTo};
use crate::Error;

/// Which chats get delivery receipts from this device.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ReceiptPolicy {
    /// Every chat, as Messenger's own clients do.
    #[default]
    All,
    /// Only messages from these people (their Facebook ids).
    Only(HashSet<String>),
    None,
}

impl ReceiptPolicy {
    fn allows(&self, user: &str) -> bool {
        match self {
            Self::All => true,
            Self::Only(users) => users.contains(user),
            Self::None => false,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct E2eeOptions {
    pub receipts: ReceiptPolicy,
}

/// How many one-time pre-keys the server should hold.
const PRE_KEY_STOCK: u32 = 30;
const IQ_TIMEOUT: Duration = Duration::from_secs(20);

/// The encrypted chats. Cheap to clone.
#[derive(Clone)]
pub struct E2ee {
    inner: Arc<Inner>,
}

struct Inner {
    socket: Socket,
    store: DeviceStore,
    me: String,
    device: u16,
    pending: Mutex<HashMap<String, oneshot::Sender<Node>>>,
    next_id: AtomicU64,
    id_prefix: String,
    events: mpsc::UnboundedSender<Event>,
    options: E2eeOptions,
    /// The messages this device has seen, kept in `dir`.
    history: Mutex<History>,
    /// The device each received message came from: receipts go there.
    senders: Mutex<HashMap<String, Jid>>,
}

fn attr(node: &Node, key: &str) -> Option<String> {
    node.attrs.get(key).map(|v| v.to_string())
}

fn children(node: &Node) -> &[Node] {
    match &node.content {
        Some(NodeContent::Nodes(nodes)) => nodes,
        _ => &[],
    }
}

fn child<'a>(node: &'a Node, tag: &str) -> Option<&'a Node> {
    children(node).iter().find(|c| c.tag == tag)
}

fn bytes(node: &Node) -> Option<&[u8]> {
    match &node.content {
        Some(NodeContent::Bytes(b)) => Some(b),
        _ => None,
    }
}

fn be_uint(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0u32, |acc, b| (acc << 8) | u32::from(*b))
}

fn address(jid: &Jid) -> ProtocolAddress {
    ProtocolAddress::new(
        &jid.user,
        DeviceId::from(u32::from(jid.device.unwrap_or(0))),
    )
}

fn signal_error(e: impl std::fmt::Display) -> Error {
    Error::Protocol(format!("signal: {e}"))
}

/// The login payload Messenger web sends (`MAWClientPayload`).
fn client_payload(
    user_id: &str,
    device: u32,
    cat: &str,
    user_agent: &str,
    revision: i64,
) -> Vec<u8> {
    wa_wa5::ClientPayload {
        username: user_id.parse().ok(),
        passive: Some(false),
        user_agent: Some(wa_wa5::ClientPayloadUserAgent {
            platform: Some(32),
            app_version: Some(wa_wa5::ClientPayloadUserAgentAppVersion {
                primary: Some(302),
                secondary: Some(0),
                tertiary: Some(revision as u32),
                ..Default::default()
            }),
            mcc: Some("000".to_owned()),
            mnc: Some("000".to_owned()),
            os_version: Some(String::new()),
            manufacturer: Some("Linux".to_owned()),
            device: Some("Chrome".to_owned()),
            os_build_number: Some(String::new()),
            release_channel: Some(0),
            locale_language_iso6391: Some("en".to_owned()),
            locale_country_iso31661_alpha2: Some("en".to_owned()),
        }),
        connect_type: Some(1),
        connect_reason: Some(1),
        device: Some(device),
        product: Some(1),
        fb_cat: Some(cat.as_bytes().to_vec()),
        fb_user_agent: Some(user_agent.as_bytes().to_vec()),
        pull: Some(true),
    }
    .encode_to_vec()
}

impl E2ee {
    /// Logs this account's encrypted-chat device in, registering the device
    /// first if this account has none yet (kept in `dir`).
    pub async fn connect(
        http: &Http,
        graphql: &GraphQl,
        page: &PageConfig,
        dir: &Path,
        events: mpsc::UnboundedSender<Event>,
        options: E2eeOptions,
    ) -> Result<Self, Error> {
        let mut state = match DeviceState::load(dir)? {
            Some(state) if state.user_id == page.user_id => state,
            _ => DeviceState::new(&page.user_id)?,
        };
        let cat = match &page.cat {
            Some(cat)
                if cat.expiration_time_in_seconds > crate::meta::cookies::unix_now() + 3600 =>
            {
                cat.clone()
            }
            _ => super::register::fetch_cat(graphql).await?,
        };
        if state.device.is_none() {
            let device =
                super::register::register(http, &state, &cat, &page.app_id, page.revision).await?;
            tracing::info!(device, "registered this client's encrypted-chat device");
            state.device = Some(device);
            state.save(dir)?;
        }
        let device = state.device.expect("registered above") as u16;
        let noise = state
            .noise
            .as_ref()
            .ok_or_else(|| Error::Session("the device has no noise key".to_owned()))?
            .pair()
            .map_err(signal_error)?;
        let headers = vec![
            ("Origin".to_owned(), "https://www.facebook.com".to_owned()),
            ("User-Agent".to_owned(), http.identity().user_agent.clone()),
            (
                "Accept-Language".to_owned(),
                http.identity().accept_language.clone(),
            ),
            ("Cache-Control".to_owned(), "no-cache".to_owned()),
            ("Pragma".to_owned(), "no-cache".to_owned()),
        ];
        let payload = client_payload(
            &page.user_id,
            u32::from(device),
            &cat.encrypted_serialized_cat,
            &http.identity().user_agent,
            page.revision,
        );
        let (socket, mut socket_events) = Socket::connect(&headers, noise, payload).await?;
        // The server answers the login with <success> or <failure>.
        let first = tokio::time::timeout(IQ_TIMEOUT, socket_events.recv())
            .await
            .map_err(|_| Error::Http("no answer to the encrypted-chat login".to_owned()))?;
        match first {
            Some(SocketEvent::Stanza(node)) if node.tag == "success" => {}
            Some(SocketEvent::Stanza(node)) if node.tag == "failure" => {
                let reason = attr(&node, "reason").unwrap_or_default();
                return Err(refused(&reason));
            }
            Some(SocketEvent::Stanza(node)) => {
                return Err(Error::Protocol(format!(
                    "unexpected answer to the login: {}",
                    node_summary(&node)
                )))
            }
            Some(SocketEvent::Closed(reason)) => return Err(Error::Http(reason)),
            None => return Err(Error::Http("the encrypted-chat socket closed".to_owned())),
        }
        let client = Self {
            inner: Arc::new(Inner {
                socket,
                store: DeviceStore::new(state, dir),
                me: page.user_id.clone(),
                device,
                pending: Mutex::new(HashMap::new()),
                next_id: AtomicU64::new(1),
                id_prefix: format!("{}.{}", rand::random::<u16>(), rand::random::<u16>()),
                events,
                options,
                history: Mutex::new(History::open(dir)?),
                senders: Mutex::new(HashMap::new()),
            }),
        };
        tokio::spawn(pump(client.clone(), socket_events));
        tokio::spawn(keep_alive(client.clone()));
        let half_open = Undo::new({
            let client = client.clone();
            move || client.close()
        });
        client.stock_pre_keys().await?;
        half_open.done();
        Ok(client)
    }

    pub fn device(&self) -> u16 {
        self.inner.device
    }

    pub fn close(&self) {
        self.inner.socket.close();
    }

    fn next_id(&self) -> String {
        format!(
            "{}-{}",
            self.inner.id_prefix,
            self.inner.next_id.fetch_add(1, Ordering::Relaxed)
        )
    }

    /// Sends an iq and waits for its answer.
    async fn iq(&self, xmlns: &str, kind: &str, content: Vec<Stanza>) -> Result<Node, Error> {
        let id = self.next_id();
        let (tx, rx) = oneshot::channel();
        self.inner
            .pending
            .lock()
            .expect("pending lock")
            .insert(id.clone(), tx);
        let mut stanza = Stanza::new("iq")
            .attr("id", id.as_str())
            .attr("to", Jid::server())
            .attr("type", kind)
            .attr("xmlns", xmlns);
        if !content.is_empty() {
            stanza = stanza.children(content);
        }
        self.inner.socket.send(stanza);
        let answer = tokio::time::timeout(IQ_TIMEOUT, rx)
            .await
            .map_err(|_| Error::Http(format!("no answer to the {xmlns} iq")))?
            .map_err(|_| Error::Http("the encrypted-chat socket closed".to_owned()))?;
        if attr(&answer, "type").as_deref() == Some("error") {
            let error = child(&answer, "error")
                .map(|e| {
                    format!(
                        "{} {}",
                        attr(e, "code").unwrap_or_default(),
                        attr(e, "text").unwrap_or_default()
                    )
                })
                .unwrap_or_default();
            return Err(Error::Protocol(format!("{xmlns} iq failed: {error}")));
        }
        Ok(answer)
    }

    /// Where this device's encrypted-chat pushes go: Web Push (`platform`
    /// `web`), as WhatsApp Web registers (`urn:xmpp:whatsapp:push`, keys in
    /// standard base64 with padding). Encrypted chats are notified this
    /// way only; the page's `/push/register/service_worker/` is for the
    /// rest (`crate::push`).
    pub async fn register_push(
        &self,
        address: &crm_chat_core::WebPushAddress,
    ) -> Result<(), Error> {
        use base64::Engine as _;
        let standard = |key: &str| {
            base64::engine::general_purpose::URL_SAFE_NO_PAD
                .decode(
                    key.trim_end_matches('=')
                        .replace('+', "-")
                        .replace('/', "_"),
                )
                .ok()
                .filter(|bytes| !bytes.is_empty())
                .map(|bytes| base64::engine::general_purpose::STANDARD.encode(bytes))
                .ok_or_else(|| Error::Protocol("the push address's keys are not base64url".into()))
        };
        let config = Stanza::new("config")
            .attr("platform", "web")
            .attr("endpoint", address.endpoint.as_str())
            .attr("auth", standard(&address.auth)?)
            .attr("p256dh", standard(&address.p256dh)?);
        self.iq("urn:xmpp:whatsapp:push", "set", vec![config])
            .await?;
        Ok(())
    }

    /// Uploads one-time pre-keys when the server holds too few.
    async fn stock_pre_keys(&self) -> Result<(), Error> {
        let answer = self
            .iq("encrypt", "get", vec![Stanza::new("count")])
            .await?;
        let count: u32 = child(&answer, "count")
            .and_then(|c| attr(c, "value"))
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        tracing::debug!(count, "pre-keys on the server");
        if count >= PRE_KEY_STOCK / 2 {
            return Ok(());
        }
        let (registration, identity, signed, keys) = self.inner.store.update(|s| {
            let keys = s.generate_pre_keys(PRE_KEY_STOCK);
            (
                s.registration_id,
                s.identity.clone(),
                s.signed_pre_key.clone(),
                keys,
            )
        })?;
        let identity = identity.ok_or_else(|| Error::Session("no identity key".to_owned()))?;
        let signed = signed.ok_or_else(|| Error::Session("no signed pre-key".to_owned()))?;
        let list = keys.iter().map(|(id, public)| {
            Stanza::new("key").children([
                Stanza::new("id").bytes(id.to_be_bytes()[1..].to_vec()),
                Stanza::new("value").bytes(public.clone()),
            ])
        });
        self.iq(
            "encrypt",
            "set",
            vec![
                Stanza::new("registration").bytes(registration.to_be_bytes().to_vec()),
                Stanza::new("type").bytes(vec![5]),
                Stanza::new("identity").bytes(identity.public.clone()),
                Stanza::new("list").children(list),
                Stanza::new("skey").children([
                    Stanza::new("id").bytes(signed.id.to_be_bytes()[1..].to_vec()),
                    Stanza::new("value").bytes(signed.key.public.clone()),
                    Stanza::new("signature").bytes(signed.signature.clone()),
                ]),
            ],
        )
        .await?;
        let last = keys.last().map(|(id, _)| *id).unwrap_or(0);
        self.inner.store.update(|s| s.uploaded_pre_key_id = last)?;
        tracing::info!(uploaded = keys.len(), "uploaded one-time pre-keys");
        Ok(())
    }

    /// The device numbers of these accounts (Messenger's `fbid:devices`
    /// query, in place of WhatsApp's usync).
    async fn devices(&self, users: &[&str]) -> Result<HashMap<String, Vec<u16>>, Error> {
        let list = users
            .iter()
            .map(|user| Stanza::new("user").attr("jid", Jid::user(user)));
        let answer = self
            .iq(
                "fbid:devices",
                "get",
                vec![Stanza::new("users").children(list)],
            )
            .await?;
        let mut out = HashMap::new();
        let users = child(&answer, "users").map(children).unwrap_or_default();
        for user in users {
            let Some(jid) = attr(user, "jid").and_then(|j| Jid::parse(&j)) else {
                continue;
            };
            let devices: Vec<u16> = child(user, "devices")
                .map(children)
                .unwrap_or_default()
                .iter()
                .filter(|d| d.tag == "device")
                .filter_map(|d| attr(d, "id")?.parse().ok())
                .collect();
            out.insert(jid.user, devices);
        }
        Ok(out)
    }

    /// Starts Signal sessions with the devices that have none.
    async fn ensure_sessions(&self, devices: &[Jid]) -> Result<(), Error> {
        let missing: Vec<&Jid> = devices
            .iter()
            .filter(|jid| {
                let address = address(jid);
                !self
                    .inner
                    .store
                    .with(|s| s.sessions.contains_key(address.as_str()))
            })
            .collect();
        if missing.is_empty() {
            return Ok(());
        }
        let users = missing
            .iter()
            .map(|jid| Stanza::new("user").attr("jid", (*jid).clone()));
        let answer = self
            .iq("encrypt", "get", vec![Stanza::new("key").children(users)])
            .await?;
        let list = child(&answer, "list").map(children).unwrap_or_default();
        for user in list {
            let Some(jid) = attr(user, "jid").and_then(|j| Jid::parse(&j)) else {
                continue;
            };
            match bundle(user, &jid) {
                Ok(bundle) => {
                    let mut sessions = self.inner.store.clone();
                    let mut identities = self.inner.store.clone();
                    process_prekey_bundle(
                        &address(&jid),
                        &mut sessions,
                        &mut identities,
                        &bundle,
                        &mut send_rng(),
                        UsePQRatchet::No,
                    )
                    .await
                    .map_err(signal_error)?;
                }
                Err(e) => tracing::warn!(%jid, "no pre-key bundle: {e}"),
            }
        }
        Ok(())
    }

    /// Sends `outgoing` to the other person of a dialog (`peer`, a Facebook
    /// id), as a reply to `reply_to` when given. Returns the sent message.
    pub async fn send(
        &self,
        peer: &str,
        outgoing: Outgoing<'_>,
        reply_to: Option<&ReplyTo>,
    ) -> Result<Message, Error> {
        let consumer = payload::consumer_bytes(&outgoing);
        let participant = reply_to
            .and_then(|r| r.sender_id.clone())
            .map(|s| format!("{s}@msgr"));
        let (application, tag) = payload::application_bytes(
            consumer,
            reply_to.map(|r| (r.message_id.as_str(), participant.as_deref().unwrap_or(""))),
        );
        let me = self.inner.me.clone();
        let devices = self.devices(&[peer, &me]).await?;
        let mut targets: Vec<(Jid, bool)> = Vec::new();
        for (user, own) in [(peer, false), (me.as_str(), true)] {
            for device in devices.get(user).into_iter().flatten() {
                if own && *device == self.inner.device {
                    continue;
                }
                targets.push((Jid::device(user, *device), own));
            }
        }
        if targets.iter().all(|(_, own)| *own) {
            return Err(Error::Protocol(format!(
                "{peer} has no encrypted-chat devices"
            )));
        }
        let jids: Vec<Jid> = targets.iter().map(|(j, _)| j.clone()).collect();
        self.ensure_sessions(&jids).await?;
        let dsm = format!("{peer}@msgr");
        let media_type = match &outgoing {
            Outgoing::Media(media) => Some(media_type_attr(media)),
            _ => None,
        };
        let mut participants = Vec::new();
        for (jid, own) in &targets {
            let plain = payload::transport_bytes(&application, own.then_some(dsm.as_str()));
            let mut sessions = self.inner.store.clone();
            let mut identities = self.inner.store.clone();
            let encrypted = match message_encrypt(
                &plain,
                &address(jid),
                &mut sessions,
                &mut identities,
            )
            .await
            {
                Ok(encrypted) => encrypted,
                Err(e) => {
                    tracing::warn!(%jid, "could not encrypt for a device: {e}");
                    continue;
                }
            };
            let kind = match encrypted.message_type() {
                CiphertextMessageType::PreKey => "pkmsg",
                _ => "msg",
            };
            let mut enc = Stanza::new("enc").attr("v", "3").attr("type", kind);
            if let Some(media_type) = media_type {
                enc = enc.attr("mediatype", media_type);
            }
            participants.push(
                Stanza::new("to")
                    .attr("jid", jid.clone())
                    .children([enc.bytes(encrypted.serialize().to_vec())]),
            );
        }
        let id = crate::ls::epoch_id().to_string();
        let StanzaKind {
            message_type,
            edit,
            hide,
        } = stanza_kind(&outgoing);
        let mut content = Vec::new();
        if hide {
            content.push(Stanza::new("meta").attr("decrypt-fail", "hide"));
        }
        content.push(
            Stanza::new("franking").children([Stanza::new("franking_tag").bytes(tag.to_vec())]),
        );
        content.push(Stanza::new("participants").children(participants));
        let mut stanza = Stanza::new("message")
            .attr("id", id.as_str())
            .attr("to", Jid::device(peer, 0))
            .attr("type", message_type);
        if let Some(edit) = edit {
            stanza = stanza.attr("edit", edit);
        }
        let stanza = stanza.children(content);
        let (tx, rx) = oneshot::channel();
        self.inner
            .pending
            .lock()
            .expect("pending lock")
            .insert(id.clone(), tx);
        self.inner.socket.send(stanza);
        let ack = tokio::time::timeout(IQ_TIMEOUT, rx)
            .await
            .map_err(|_| Error::Http("Messenger did not acknowledge the message".to_owned()))?
            .map_err(|_| Error::Http("the encrypted-chat socket closed".to_owned()))?;
        if let Some(error) = attr(&ack, "error") {
            return Err(Error::Protocol(format!(
                "Messenger refused the message: {error}"
            )));
        }
        let timestamp_ms = attr(&ack, "t")
            .and_then(|t| t.parse::<i64>().ok())
            .map_or_else(|| crate::meta::cookies::unix_now() * 1000, |t| t * 1000);
        let message = Message {
            id,
            chat_id: ChatId::encrypted_dialog(peer),
            sender_id: me,
            outgoing: true,
            timestamp_ms,
            text: match &outgoing {
                Outgoing::Text(text) => (*text).to_owned(),
                Outgoing::Media(media) => media.caption.clone(),
                Outgoing::Edit { text, .. } => (*text).to_owned(),
                _ => String::new(),
            },
            media: match &outgoing {
                Outgoing::Media(media) => vec![uploaded_media(media)],
                _ => Vec::new(),
            },
            reply_to: reply_to.cloned(),
            reactions: Vec::new(),
            edited: false,
            deleted: false,
            service: false,
            unreadable: false,
            shared: false,
            location: None,
            contacts: Vec::new(),
        };
        match outgoing {
            Outgoing::Reaction { target, emoji, .. } => {
                self.inner.history.lock().expect("history lock").react(
                    &message.chat_id,
                    target,
                    &message.sender_id,
                    emoji,
                );
            }
            Outgoing::Edit { target, text, .. } => {
                self.inner.history.lock().expect("history lock").change(
                    &message.chat_id,
                    target,
                    |message| {
                        message.text = text.to_owned();
                        message.edited = true;
                    },
                );
            }
            Outgoing::Revoke { target, .. } => {
                self.inner.history.lock().expect("history lock").change(
                    &message.chat_id,
                    target,
                    |message| message.deleted = true,
                );
            }
            Outgoing::Text(_) | Outgoing::Media(_) => self.remember(&message),
        }
        Ok(message)
    }

    /// Marks these messages of the dialog with `peer` (sent by `peer`)
    /// read: the dialog's read mark here moves to the newest of them, and
    /// `peer` gets a read receipt.
    pub fn mark_read(&self, peer: &str, message_ids: &[String]) {
        let Some((first, rest)) = message_ids.split_first() else {
            return;
        };
        self.inner
            .history
            .lock()
            .expect("history lock")
            .read_up_to(&ChatId::encrypted_dialog(peer), message_ids);
        let to = self
            .inner
            .senders
            .lock()
            .expect("senders lock")
            .get(first)
            .cloned()
            .unwrap_or_else(|| Jid::device(peer, 0));
        // When it was read, as Messenger's own clients say it: the other
        // side reads up to then.
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        let mut receipt = Stanza::new("receipt")
            .attr("id", first.as_str())
            .attr("to", to)
            .attr("type", "read")
            .attr("t", now.to_string());
        if !rest.is_empty() {
            receipt = receipt.children([Stanza::new("list").children(
                rest.iter()
                    .map(|id| Stanza::new("item").attr("id", id.as_str())),
            )]);
        }
        self.inner.socket.send(receipt);
    }

    /// Tells the server that this device is in use, or not.
    pub fn set_available(&self, available: bool) {
        self.inner.socket.send(Stanza::new("presence").attr(
            "type",
            if available {
                "available"
            } else {
                "unavailable"
            },
        ));
    }

    /// Tells `peer` that this account types in their dialog, or stopped.
    pub fn typing(&self, peer: &str, typing: bool) {
        self.inner.socket.send(typing_stanza(peer, typing));
    }

    fn remember(&self, message: &Message) {
        self.inner
            .history
            .lock()
            .expect("history lock")
            .insert(message.clone());
    }

    /// The encrypted chats this device has seen, with their newest message
    /// and unread count.
    pub fn recent(&self) -> Vec<Recent> {
        self.inner.history.lock().expect("history lock").recent()
    }

    /// Forgets what this device keeps of a chat the person deleted.
    pub fn forget(&self, chat: &ChatId) {
        self.inner
            .history
            .lock()
            .expect("history lock")
            .forget(chat);
    }

    /// The messages this device keeps, for the backup to add older ones.
    pub(crate) fn kept(&self) -> &Mutex<History> {
        &self.inner.history
    }

    /// This device's identity key.
    pub(crate) fn identity(&self) -> Option<StoredKeyPair> {
        self.inner.store.with(|state| state.identity.clone())
    }

    /// A page of what this device keeps of a chat, newest first. Older
    /// messages are in the encrypted backup (`backup`).
    pub fn history(
        &self,
        chat: &ChatId,
        before: Option<&HistoryCursor>,
        limit: usize,
    ) -> HistoryPage {
        self.inner
            .history
            .lock()
            .expect("history lock")
            .page(chat, before, limit)
    }

    pub fn message(&self, chat: &ChatId, id: &str) -> Option<Message> {
        self.inner
            .history
            .lock()
            .expect("history lock")
            .get(chat, id)
            .cloned()
    }

    fn emit(&self, event: Event) {
        let _ = self.inner.events.send(event);
    }

    fn ack(&self, node: &Node) {
        let (Some(id), Some(from)) = (attr(node, "id"), attr(node, "from")) else {
            return;
        };
        let Some(from) = Jid::parse(&from) else {
            return;
        };
        let mut ack = Stanza::new("ack")
            .attr("id", id.as_str())
            .attr("class", node.tag.as_ref())
            .attr("to", from);
        if let Some(participant) = attr(node, "participant").and_then(|p| Jid::parse(&p)) {
            ack = ack.attr("participant", participant);
        }
        if node.tag != "message" {
            if let Some(kind) = attr(node, "type") {
                ack = ack.attr("type", kind);
            }
        }
        self.inner.socket.send(ack);
    }

    async fn decrypt(&self, from: &Jid, enc: &Node) -> Result<Vec<u8>, Error> {
        let data = bytes(enc).ok_or_else(|| Error::Protocol("empty enc".to_owned()))?;
        let message = match attr(enc, "type").as_deref() {
            Some("pkmsg") => CiphertextMessage::PreKeySignalMessage(
                PreKeySignalMessage::try_from(data).map_err(signal_error)?,
            ),
            Some("msg") => CiphertextMessage::SignalMessage(
                SignalMessage::try_from(data).map_err(signal_error)?,
            ),
            other => {
                return Err(Error::Protocol(format!(
                    "unsupported encryption {other:?} (group messages are not read yet)"
                )))
            }
        };
        let mut sessions = self.inner.store.clone();
        let mut identities = self.inner.store.clone();
        let mut pre_keys = self.inner.store.clone();
        let signed = self.inner.store.clone();
        let result = message_decrypt(
            &message,
            &address(from),
            &mut sessions,
            &mut identities,
            &mut pre_keys,
            &signed,
            &mut send_rng(),
            UsePQRatchet::No,
        )
        .await
        .map_err(signal_error)?;
        if let Some(PreKeyId(id)) = result.consumed_prekey_id {
            let _ = self.inner.store.update(|s| {
                s.pre_keys.remove(&id);
            });
        }
        // Messenger pads inside the MessageTransport, not around it.
        Ok(result.plaintext)
    }

    async fn on_message(&self, node: Node) {
        let from = attr(&node, "from").and_then(|f| Jid::parse(&f));
        let id = attr(&node, "id").unwrap_or_default();
        let timestamp_ms = attr(&node, "t")
            .and_then(|t| t.parse::<i64>().ok())
            .map_or(0, |t| t * 1000);
        let Some(from) = from else {
            self.ack(&node);
            return;
        };
        let mut application = None;
        let mut dsm = None;
        for enc in children(&node).iter().filter(|c| c.tag == "enc") {
            match self.decrypt(&from, enc).await {
                Ok(plain) => match payload::parse_transport(&plain) {
                    Ok(transport) => {
                        dsm = transport.dsm_destination.or(dsm);
                        application = transport.application.or(application);
                    }
                    Err(e) => tracing::warn!(%id, "unreadable transport: {e}"),
                },
                Err(e) => tracing::warn!(%id, from = %from, "could not decrypt: {e}"),
            }
        }
        self.ack(&node);
        let Some(application) = application else {
            return;
        };
        let parsed = match payload::parse_application(&application) {
            Ok(parsed) => parsed,
            Err(e) => {
                tracing::warn!(%id, "unreadable message: {e}");
                return;
            }
        };
        let from_me = from.user == self.inner.me;
        let peer = match (&dsm, from_me) {
            (Some(destination), true) => Jid::parse(destination).map(|j| j.user),
            (_, false) => Some(from.user.clone()),
            (None, true) => None,
        };
        let Some(peer) = peer else {
            return;
        };
        let chat_id = ChatId::encrypted_dialog(&peer);
        // Receipts go to the sending device, as the web client sends them.
        if !from_me && self.inner.options.receipts.allows(&from.user) {
            self.inner.socket.send(
                Stanza::new("receipt")
                    .attr("id", id.as_str())
                    .attr("to", from.clone()),
            );
        }
        self.inner
            .senders
            .lock()
            .expect("senders lock")
            .insert(id.clone(), from.clone());
        let reply_to = parsed.reply_to.map(|(message_id, participant)| {
            let sender_id = participant.as_deref().and_then(Jid::parse).map(|j| j.user);
            let text = self
                .message(&chat_id, &message_id)
                .map(|m| m.text)
                .filter(|t| !t.is_empty());
            ReplyTo {
                message_id,
                sender_id,
                text,
            }
        });
        let sender_id = from.user.clone();
        match parsed.content {
            Content::Text(text) => self.new_message(Message {
                id,
                chat_id,
                sender_id,
                outgoing: from_me,
                timestamp_ms,
                text,
                media: Vec::new(),
                reply_to,
                reactions: Vec::new(),
                edited: false,
                deleted: false,
                service: false,
                unreadable: false,
                shared: false,
                location: None,
                contacts: Vec::new(),
            }),
            Content::Media { media, caption } => self.new_message(Message {
                id,
                chat_id,
                sender_id,
                outgoing: from_me,
                timestamp_ms,
                text: caption,
                media: vec![*media],
                reply_to,
                reactions: Vec::new(),
                edited: false,
                deleted: false,
                service: false,
                unreadable: false,
                shared: false,
                location: None,
                contacts: Vec::new(),
            }),
            Content::Location(location) => self.new_message(Message {
                id,
                chat_id,
                sender_id,
                outgoing: from_me,
                timestamp_ms,
                text: location.line(),
                media: Vec::new(),
                reply_to,
                reactions: Vec::new(),
                edited: false,
                deleted: false,
                service: false,
                unreadable: false,
                shared: false,
                location: Some(*location),
                contacts: Vec::new(),
            }),
            Content::Contacts(contacts) => self.new_message(Message {
                id,
                chat_id,
                sender_id,
                outgoing: from_me,
                timestamp_ms,
                text: line_of(&contacts),
                media: Vec::new(),
                reply_to,
                reactions: Vec::new(),
                edited: false,
                deleted: false,
                service: false,
                unreadable: false,
                shared: false,
                location: None,
                contacts,
            }),
            Content::Reaction { target, emoji } => {
                self.inner.history.lock().expect("history lock").react(
                    &chat_id,
                    &target,
                    &sender_id,
                    emoji.as_deref(),
                );
                self.emit(Event::Reaction {
                    chat_id,
                    message_id: target,
                    sender_id,
                    emoji,
                });
            }
            Content::Revoke { target } => {
                self.inner.history.lock().expect("history lock").change(
                    &chat_id,
                    &target,
                    |message| message.deleted = true,
                );
                self.emit(Event::Deleted {
                    chat_id,
                    message_id: target,
                });
            }
            Content::Edit { target, text } => {
                self.inner.history.lock().expect("history lock").change(
                    &chat_id,
                    &target,
                    |message| {
                        message.text = text.clone();
                        message.edited = true;
                    },
                );
                self.emit(Event::Edited {
                    chat_id,
                    message_id: target,
                    text,
                });
            }
            Content::Unsupported(what) => tracing::debug!(%id, "not shown: {what}"),
        }
    }

    fn new_message(&self, message: Message) {
        self.remember(&message);
        self.emit(Event::Message { message });
    }

    fn on_receipt(&self, node: &Node) {
        self.ack(node);
        let Some(from) = attr(node, "from").and_then(|f| Jid::parse(&f)) else {
            return;
        };
        if from.user == self.inner.me {
            // Another of the person's devices read the chat.
            let Some(read) = read_elsewhere(node) else {
                return;
            };
            let moved = {
                let mut history = self.inner.history.lock().expect("history lock");
                let chat = read
                    .peer
                    .map(|peer| ChatId::encrypted_dialog(&peer))
                    .or_else(|| read.ids.iter().find_map(|id| history.chat_of(id)));
                chat.filter(|chat| history.read_up_to(chat, &read.ids))
            };
            if let Some(chat_id) = moved {
                self.emit(Event::Read {
                    chat_id,
                    reader_id: from.user,
                    up_to_ms: read.at_ms,
                });
            }
            return;
        }
        if attr(node, "type").as_deref() == Some("read") {
            let chat_id = ChatId::encrypted_dialog(&from.user);
            let stamped = attr(node, "t")
                .and_then(|t| t.parse::<i64>().ok())
                .map_or(0, |t| t * 1000);
            // A receipt without its time: read up to the newest message it
            // names.
            let up_to_ms = if stamped > 0 {
                stamped
            } else {
                let history = self.inner.history.lock().expect("history lock");
                receipt_ids(node)
                    .iter()
                    .filter_map(|id| history.get(&chat_id, id))
                    .map(|message| message.timestamp_ms)
                    .max()
                    .unwrap_or(0)
            };
            self.emit(Event::Read {
                chat_id,
                reader_id: from.user,
                up_to_ms,
            });
        }
    }
}

/// What says to `peer` that this account types, or stopped.
fn typing_stanza(peer: &str, typing: bool) -> Stanza {
    Stanza::new("chatstate")
        .attr("to", Jid::user(peer))
        .children([Stanza::new(if typing { "composing" } else { "paused" })])
}

/// Who a `chatstate` is from, and whether they type.
fn types(node: &Node) -> Option<(String, bool)> {
    // An encrypted group names the group, and who types as `participant`:
    // this client has none.
    if attr(node, "participant").is_some() {
        return None;
    }
    let from = attr(node, "from").and_then(|from| Jid::parse(&from))?;
    let typing = child(node, "composing").is_some();
    (!from.user.is_empty()).then_some((from.user, typing))
}

/// A read receipt from another of the person's own devices: the messages it
/// read, and the dialog when the receipt names it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ReadElsewhere {
    /// The other person (`recipient`), when given.
    peer: Option<String>,
    ids: Vec<String>,
    /// When it was read (ms).
    at_ms: i64,
}

/// What a receipt from the person's own device says was read there. The
/// WhatsApp protocol, which the encrypted chats speak, sends a device's own
/// account a `read-self` receipt (`recipient` the other person, the read
/// ids in `id` and a `list` of `item`s) when it reads; a plain `read` from
/// the account's own device is taken alike. Others are not reads.
fn read_elsewhere(node: &Node) -> Option<ReadElsewhere> {
    let kind = attr(node, "type")?;
    if kind != "read-self" && kind != "read" {
        return None;
    }
    let ids = receipt_ids(node);
    if ids.is_empty() {
        return None;
    }
    Some(ReadElsewhere {
        peer: attr(node, "recipient")
            .and_then(|jid| Jid::parse(&jid))
            .map(|jid| jid.user)
            .filter(|user| !user.is_empty()),
        ids,
        at_ms: attr(node, "t")
            .and_then(|t| t.parse::<i64>().ok())
            .map_or(0, |t| t * 1000),
    })
}

/// The messages a receipt names: `id`, then each `item` of its `list`.
fn receipt_ids(node: &Node) -> Vec<String> {
    let listed = child(node, "list")
        .map(children)
        .unwrap_or_default()
        .iter()
        .filter(|item| item.tag == "item")
        .filter_map(|item| attr(item, "id"))
        .collect::<Vec<_>>();
    attr(node, "id").into_iter().chain(listed).collect()
}

/// A seeded RNG that may live across an await (the thread RNG may not).
fn send_rng() -> rand::rngs::StdRng {
    use rand::SeedableRng;
    rand::rngs::StdRng::from_seed(rand::random())
}

/// How the `<message>` stanza around an outgoing message says what it is.
#[derive(Debug, PartialEq, Eq)]
struct StanzaKind {
    message_type: &'static str,
    /// The `edit` attribute: `1` an edit, `7` the sender's unsend (the
    /// values WhatsApp's protocol gives them, which the encrypted chats
    /// share).
    edit: Option<&'static str>,
    /// `<meta decrypt-fail="hide">`: a device that cannot read it shows
    /// nothing rather than an unreadable message.
    hide: bool,
}

fn stanza_kind(outgoing: &Outgoing<'_>) -> StanzaKind {
    let (message_type, edit, hide) = match outgoing {
        Outgoing::Text(_) => ("text", None, false),
        Outgoing::Media(_) => ("media", None, false),
        Outgoing::Reaction { .. } => ("reaction", None, true),
        Outgoing::Edit { .. } => ("text", Some("1"), true),
        Outgoing::Revoke { .. } => ("text", Some("7"), true),
    };
    StanzaKind {
        message_type,
        edit,
        hide,
    }
}

fn media_type_attr(media: &UploadedMedia) -> &'static str {
    use crate::types::MediaKind;
    match media.kind {
        MediaKind::Photo => "image",
        MediaKind::Video | MediaKind::Animation => "video",
        MediaKind::Voice => "ptt",
        MediaKind::Audio => "audio",
        MediaKind::Document | MediaKind::Sticker => "document",
    }
}

fn uploaded_media(media: &UploadedMedia) -> crate::types::Media {
    crate::types::Media {
        kind: media.kind,
        source: crate::types::MediaSource::Encrypted(media.encrypted.clone()),
        mime: media.mime.clone(),
        name: media.name.clone(),
        size: media.size as i64,
        width: i64::from(media.width),
        height: i64::from(media.height),
        duration_ms: i64::from(media.seconds) * 1000,
        preview_url: None,
    }
}

/// A device's pre-key bundle from an `encrypt` iq answer.
fn bundle(user: &Node, jid: &Jid) -> Result<PreKeyBundle, Error> {
    let field = |node: &Node, tag: &str| -> Result<Vec<u8>, Error> {
        child(node, tag)
            .and_then(bytes)
            .map(<[u8]>::to_vec)
            .ok_or_else(|| Error::Protocol(format!("pre-key bundle without {tag}")))
    };
    if child(user, "error").is_some() {
        return Err(Error::Protocol("the server has no keys for it".to_owned()));
    }
    let registration = be_uint(&field(user, "registration")?);
    let identity = field(user, "identity")?;
    let skey = child(user, "skey").ok_or_else(|| Error::Protocol("no skey".to_owned()))?;
    let pre_key = match child(user, "key") {
        Some(key) => Some((
            PreKeyId(be_uint(&field(key, "id")?)),
            PublicKey::from_djb_public_key_bytes(&field(key, "value")?).map_err(signal_error)?,
        )),
        None => None,
    };
    PreKeyBundle::new(
        registration,
        DeviceId::from(u32::from(jid.device.unwrap_or(0))),
        pre_key,
        SignedPreKeyId(be_uint(&field(skey, "id")?)),
        PublicKey::from_djb_public_key_bytes(&field(skey, "value")?).map_err(signal_error)?,
        field(skey, "signature")?,
        IdentityKey::new(PublicKey::from_djb_public_key_bytes(&identity).map_err(signal_error)?),
    )
    .map_err(signal_error)
}

async fn keep_alive(client: E2ee) {
    let mut interval = tokio::time::interval(Duration::from_secs(25));
    interval.tick().await;
    loop {
        interval.tick().await;
        if client.inner.socket.is_closed() {
            break;
        }
        // The web client's keepalive: an empty `w:p` iq.
        let id = client.next_id();
        client.inner.socket.send(
            Stanza::new("iq")
                .attr("id", id.as_str())
                .attr("type", "get")
                .attr("xmlns", "w:p")
                .attr("to", Jid::server()),
        );
    }
}

async fn pump(client: E2ee, mut events: mpsc::UnboundedReceiver<SocketEvent>) {
    while let Some(event) = events.recv().await {
        let node = match event {
            SocketEvent::Stanza(node) => *node,
            SocketEvent::Closed(reason) => {
                client.emit(Event::Connection {
                    state: ConnectionState::Disconnected { reason },
                });
                break;
            }
        };
        tracing::debug!(stanza = %node_summary(&node), "e2ee in");
        match node.tag.as_ref() {
            "iq" => {
                let id = attr(&node, "id").unwrap_or_default();
                match attr(&node, "type").as_deref() {
                    Some("result") | Some("error") => {
                        if let Some(tx) = client
                            .inner
                            .pending
                            .lock()
                            .expect("pending lock")
                            .remove(&id)
                        {
                            let _ = tx.send(node);
                        }
                    }
                    Some("get") if attr(&node, "xmlns").as_deref() == Some("urn:xmpp:ping") => {
                        client.inner.socket.send(
                            Stanza::new("iq")
                                .attr("id", id.as_str())
                                .attr("type", "result")
                                .attr("to", Jid::server()),
                        );
                    }
                    _ => {}
                }
            }
            "ack" => {
                let id = attr(&node, "id").unwrap_or_default();
                if let Some(tx) = client
                    .inner
                    .pending
                    .lock()
                    .expect("pending lock")
                    .remove(&id)
                {
                    let _ = tx.send(node);
                }
            }
            "message" => client.on_message(node).await,
            "receipt" => client.on_receipt(&node),
            "chatstate" => {
                if let Some((from, typing)) =
                    types(&node).filter(|(from, _)| *from != client.inner.me)
                {
                    client.emit(Event::Typing {
                        chat_id: ChatId::encrypted_dialog(&from),
                        sender_id: from,
                        typing,
                    });
                }
            }
            "notification" => {
                client.ack(&node);
                if attr(&node, "type").as_deref() == Some("encrypt")
                    && child(&node, "count").is_some()
                {
                    let client = client.clone();
                    tokio::spawn(async move {
                        if let Err(e) = client.stock_pre_keys().await {
                            tracing::warn!("could not upload pre-keys: {e}");
                        }
                    });
                }
            }
            "stream:error" | "failure" => {
                let reason = node_summary(&node);
                client.emit(Event::Connection {
                    state: ConnectionState::Disconnected { reason },
                });
            }
            _ => {}
        }
    }
    // Wake everyone waiting for an answer.
    client.inner.pending.lock().expect("pending lock").clear();
}

/// What a refused login means, by the codes of the WhatsApp protocol: the
/// device or account is logged out (401, 403, 406), or this login failed and
/// another may not (an expired token, the server busy).
fn refused(reason: &str) -> Error {
    let text = format!("the encrypted-chat login failed (reason {reason})");
    match reason {
        "401" | "403" | "406" => Error::LoggedOut(text),
        // The server busy, or a token it no longer takes.
        _ => Error::Status {
            what: "the encrypted-chat login",
            status: reason.parse().unwrap_or_default(),
        },
    }
}

/// The CAT the page gave, if it is still valid for an hour.
pub fn usable_cat(cat: Option<&CryptoAuthToken>) -> Option<&CryptoAuthToken> {
    cat.filter(|c| c.expiration_time_in_seconds > crate::meta::cookies::unix_now() + 3600)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_and_unsends_are_marked_as_such_and_hidden_where_unreadable() {
        let (target, chat_jid) = ("1", "2@msgr");
        let kind = |outgoing| stanza_kind(&outgoing);
        assert_eq!(
            kind(Outgoing::Text("hi")),
            StanzaKind {
                message_type: "text",
                edit: None,
                hide: false
            }
        );
        assert_eq!(
            kind(Outgoing::Edit {
                target,
                chat_jid,
                text: "hello"
            }),
            StanzaKind {
                message_type: "text",
                edit: Some("1"),
                hide: true
            }
        );
        assert_eq!(
            kind(Outgoing::Revoke { target, chat_jid }),
            StanzaKind {
                message_type: "text",
                edit: Some("7"),
                hide: true
            }
        );
        assert_eq!(
            kind(Outgoing::Reaction {
                target,
                target_from_me: false,
                chat_jid,
                emoji: None
            })
            .message_type,
            "reaction"
        );
    }

    #[test]
    fn only_a_logged_out_device_is_logged_out() {
        for reason in ["401", "403", "406"] {
            assert!(matches!(refused(reason), Error::LoggedOut(_)));
        }
        // The server busy, or an expired token: another try may do.
        for reason in ["413", "500", "503", ""] {
            assert!(matches!(refused(reason), Error::Status { .. }));
        }
    }

    fn decoded(stanza: &Stanza) -> Node {
        let bytes = stanza.encode();
        wacore_binary::marshal::unmarshal_ref(&bytes[1..])
            .expect("decodes")
            .to_owned()
    }

    #[test]
    fn typing_names_its_person_both_ways() {
        let told = decoded(&typing_stanza("61500000000002", true));
        assert_eq!(attr(&told, "to").as_deref(), Some("61500000000002@msgr"));
        assert!(child(&told, "composing").is_some());
        let stopped = decoded(&typing_stanza("61500000000002", false));
        assert!(child(&stopped, "paused").is_some());

        let heard = |state: &'static str| {
            decoded(
                &Stanza::new("chatstate")
                    .attr("from", Jid::device("61500000000002", 1))
                    .children([Stanza::new(state)]),
            )
        };
        let bob = || "61500000000002".to_owned();
        assert_eq!(types(&heard("composing")), Some((bob(), true)));
        assert_eq!(types(&heard("paused")), Some((bob(), false)));
        assert_eq!(types(&told), None, "without a sender it is nobody's");
    }

    #[test]
    fn a_read_on_another_device_names_the_chat_and_messages() {
        let receipt = Stanza::new("receipt")
            .attr("from", Jid::device("100000000000001", 2))
            .attr("recipient", Jid::user("61500000000002"))
            .attr("type", "read-self")
            .attr("id", "m1")
            .attr("t", "1700000000")
            .children([Stanza::new("list").children([
                Stanza::new("item").attr("id", "m2"),
                Stanza::new("item").attr("id", "m3"),
            ])]);
        assert_eq!(
            read_elsewhere(&decoded(&receipt)),
            Some(ReadElsewhere {
                peer: Some("61500000000002".to_owned()),
                ids: vec!["m1".to_owned(), "m2".to_owned(), "m3".to_owned()],
                at_ms: 1_700_000_000_000,
            })
        );
        // Without the other person, the messages say which chat it is.
        let bare = Stanza::new("receipt")
            .attr("from", Jid::device("100000000000001", 2))
            .attr("type", "read")
            .attr("id", "m1");
        let read = read_elsewhere(&decoded(&bare)).expect("a read");
        assert_eq!((read.peer, read.ids), (None, vec!["m1".to_owned()]));
        // A delivery receipt from another device is no read.
        let delivered = Stanza::new("receipt")
            .attr("from", Jid::device("100000000000001", 2))
            .attr("id", "m1");
        assert_eq!(read_elsewhere(&decoded(&delivered)), None);
    }
}
