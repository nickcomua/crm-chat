//! The whole restore against a stand-in for Messenger on this machine,
//! over the same HTTP the app uses. Every key, id and message is made up.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use curve25519_dalek::scalar::Scalar;
use prost::Message as _;
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use wacore_libsignal::protocol::{KeyPair, PublicKey};

use super::archive::{sealing, BackupMessage, Metadata};
use super::crypto::sealing::seal;
use super::enrol;
use super::epochs::made_up::Chain;
use super::minos::sealing as minos;
use super::opaque::server::{Answer, Record};
use super::requests::{base64, from_base64, EpochEdge, Service, Stanza, SyncEpoch};
use super::restore::{Backup, Method, Standing};
use super::secret::RecoveryCode;
use super::vault::made_up as vault;
use super::{BackupError, Secret};
use crate::e2ee::history::{History, Reach};
use crate::e2ee::payload::{application_bytes, consumer_bytes, Outgoing};
use crate::e2ee::proto::wa_common::{MessageKey, MessageText};
use crate::e2ee::proto::wa_consumer_application as ca;
use crate::e2ee::store::StoredKeyPair;
use crate::meta::graphql::{GraphQl, PageTokens};
use crate::meta::http::Http;
use crate::types::{ChatId, HistoryCursor, Message};
use crate::{BrowserIdentity, CookieJar};

const ME: &str = "9";
const PEER: &str = "77";
const BACKUP: &str = "3000";
const PIN_ID: &str = "4000";
const DEVICE: &str = "6000";
const CODE: &str = "20ACDEFHJKLMNPQRSTUVWXYZ0123456789ACDEFH";
const PIN: &str = "123456";
/// 2024-01-01: the first made-up message; each is a minute after the last.
const START: i64 = 1_704_067_200_000;

/// What a made-up person does.
pub enum What<'a> {
    Text(&'a str),
    /// An empty emoji takes it back.
    React {
        target: &'a str,
        emoji: &'a str,
    },
    Edit {
        target: &'a str,
        text: &'a str,
    },
    Unsend {
        target: &'a str,
    },
}

/// It, as the backup keeps it.
pub fn said(sender: &str, id: &str, at: i64, what: What<'_>) -> BackupMessage {
    use ca::consumer_application_application_data::ApplicationContent;
    use ca::consumer_application_payload::Payload;
    let key = |target: &str| {
        Some(MessageKey {
            id: Some(target.to_owned()),
            ..MessageKey::default()
        })
    };
    let payload = |payload: Payload| {
        ca::ConsumerApplication {
            payload: Some(ca::ConsumerApplicationPayload {
                payload: Some(payload),
            }),
            metadata: None,
        }
        .encode_to_vec()
    };
    let consumer = match what {
        What::Text(text) => consumer_bytes(&Outgoing::Text(text)),
        What::React { target, emoji } => consumer_bytes(&Outgoing::Reaction {
            target,
            target_from_me: false,
            chat_jid: "77@msgr",
            emoji: Some(emoji),
        }),
        What::Edit { target, text } => {
            let edit = ca::ConsumerApplicationEditMessage {
                key: key(target),
                message: Some(MessageText {
                    text: Some(text.to_owned()),
                    ..MessageText::default()
                }),
                timestamp_ms: Some(at),
            };
            payload(Payload::Content(ca::ConsumerApplicationContent {
                content: Some(ca::consumer_application_content::Content::EditMessage(edit)),
            }))
        }
        What::Unsend { target } => {
            let revoke = ca::ConsumerApplicationRevokeMessage { key: key(target) };
            let content = Some(ApplicationContent::Revoke(revoke));
            payload(Payload::ApplicationData(
                ca::ConsumerApplicationApplicationData {
                    application_content: content,
                },
            ))
        }
    };
    BackupMessage {
        metadata: Some(Metadata {
            sender_id: Some(sender.to_owned()),
            message_id: Some(id.to_owned()),
            timestamp_ms: Some(at),
        }),
        encrypted_transport_message: Some(application_bytes(consumer, None).0),
        ..BackupMessage::default()
    }
}

/// When and as what message `n` was sent.
fn at(n: i64) -> i64 {
    START + n * 60_000 + 250
}

fn id(n: i64) -> String {
    (u64::try_from(at(n)).expect("a time") << 22 | 5).to_string()
}

/// Messenger, as far as a restore needs it.
struct Server {
    /// Each request's operation, in order.
    calls: Vec<String>,
    /// Every request's whole form.
    sent: String,
    chain: Chain,
    /// The virtual device's storage key.
    storage: KeyPair,
    identity: Vec<u8>,
    ocmf: Scalar,
    pin: Record,
    attempts: Option<u32>,
    login: Option<Answer>,
    /// Operations whose answer is lost, after they were carried out.
    loses: Vec<&'static str>,
    /// Answers given in place of an operation's own.
    instead: HashMap<&'static str, Value>,
    /// The enrolled device's storage key.
    device: Option<PublicKey>,
    /// Newest first, with their times.
    messages: Vec<(i64, Value)>,
    /// The keys of format 1.1.
    keys: Vec<Value>,
    /// Goes into each page.
    page: Value,
}

impl Server {
    fn new() -> Self {
        let chain = Chain::new(4);
        let sender = minos::Sender::new(minos::TODAY);
        let (id_, epoch) = &chain.epochs[3];
        let keys = vec![minos::key_json(&sender.key("800", id_, epoch))];
        let mut server = Self {
            calls: Vec::new(),
            sent: String::new(),
            storage: KeyPair::generate(&mut rand::rng()),
            identity: Vec::new(),
            ocmf: Scalar::from(987_654_321_u64),
            pin: Record::new(PIN.as_bytes()),
            attempts: Some(10),
            login: None,
            loses: Vec::new(),
            instead: HashMap::new(),
            device: None,
            messages: Vec::new(),
            keys,
            page: json!({}),
            chain,
        };
        // A hundred messages: the older in format 1.0, over three epochs,
        // the newest twenty in format 1.1.
        for n in 0..100 {
            let who = if n % 3 == 0 { ME } else { PEER };
            let text = format!("message {n}");
            let message = said(who, &id(n), at(n), What::Text(&text));
            let stanzas = if n < 80 {
                let epoch = usize::try_from(n / 27).expect("small");
                let version = usize::try_from(n % 5).expect("small");
                json!({ "top_level_protobuf":
                    server.stanza(epoch, sealing::VERSIONS[version], &message) })
            } else {
                let stanza = sender.stanza("800", &message, &id(n), (ME, PEER));
                json!({ "top_level_protobuf_v2": minos::stanza_json(&stanza) })
            };
            server.put(n, stanzas);
        }
        server
    }

    fn stanza(&self, epoch: usize, version: &str, message: &BackupMessage) -> Value {
        let stanza = sealing::stanza(&self.chain.epochs[epoch], PEER, version, message);
        stanza_json(&stanza)
    }

    /// Message `n` is now `stanzas`.
    fn put(&mut self, n: i64, stanzas: Value) {
        let entry = json!({ "otid": id(n), "attachment_data": [], "protobuf_stanzas": stanzas });
        self.messages.retain(|(time, _)| *time != at(n));
        self.messages.push((at(n), entry));
        self.messages
            .sort_by_key(|(time, _)| std::cmp::Reverse(*time));
    }

    fn count(&self, operation: &str) -> usize {
        self.calls.iter().filter(|call| *call == operation).count()
    }

    fn answer(&mut self, operation: &str, variables: &Value) -> Value {
        match operation {
            "useMWEncryptedBackupsFetchBackupIdsV2Query" => json!({ "xfb_backup": {
                "id": BACKUP,
                "encryption_management_delegator_id": null,
                "virtual_devices": [
                    { "device_type": "RECOVERY_CODE", "client_generated_id": "1" },
                    { "device_type": "HSM", "client_generated_id": PIN_ID },
                ],
            } }),
            "VestaServerGraphQLLoginProviderInitQuery" => {
                check_vault(&variables["request"]);
                json!({ "fbid_based_auth_layer_vesta_login_init": self.init() })
            }
            "VestaServerGraphQLLoginProviderBeginLoginMutation" => {
                check_vault(&variables["input"]);
                self.attempts = self.attempts.map(|left| left - 1);
                let first = field(&variables["input"], "base64url_encoded_opaque_l1");
                let answer = self.pin.answer(&first);
                let (message, signature) = (&answer.message, vault::sign(&answer.message));
                let answered = json!({ "fbid_based_auth_layer_vesta_begin_login": {
                    "base64url_encoded_opaque_l2": base64(message),
                    "base64url_encoded_opaque_l2_sig": base64(&signature),
                } });
                self.login = Some(answer);
                answered
            }
            "VestaServerGraphQLLoginProviderFinishLoginMutation" => {
                check_vault(&variables["input"]);
                let login = self.login.take().expect("a login was begun");
                let proof = field(&variables["input"], "base64url_encoded_opaque_l3");
                assert_eq!(proof, login.expects, "the client knows the PIN");
                self.attempts = Some(10);
                let (session, export) = (&login.session_key, &login.export_key);
                let payload = vault::payload(session, export, CODE.as_bytes());
                json!({ "fbid_based_auth_layer_vesta_finish_login_v2": {
                    "__typename": "XFBVestaLoginSuccess",
                    "base64url_encoded_login_payload": base64(&payload),
                    "login_success": true,
                    "attempts_remaining": 10,
                    // To be ignored: it asks to write to the vault.
                    "trigger_post_login_register": true,
                } })
            }
            "EBAddDeviceGraphQLEBFetchVirtualDeviceInfoQuery" => {
                assert_eq!(variables["request_uuid"], ME);
                let known = self.virtual_device();
                let asked = field(variables, "virtual_device_id");
                let code = RecoveryCode::parse(CODE.as_bytes()).expect("a code");
                let answer = if asked == code.virtual_device(ME).id {
                    json!({ "ok": true, "error": null, "data": known })
                } else {
                    json!({ "ok": false, "error": { "code": "NOT_FOUND" }, "data": null })
                };
                json!({ "fetch_virtual_device_info_for_device_addition_v2": answer })
            }
            "EBAddDeviceMutation" => {
                let info = &variables["input"]["device_info"];
                assert_eq!(variables["input"]["request_uuid"], info["trace_id"]);
                assert_eq!(
                    (&info["backup_id"], &info["device_registration_id"]),
                    (&json!(BACKUP), &json!("registration"))
                );
                let (epoch_id, epoch) = &self.chain.epochs[2];
                assert_eq!(info["base_epoch_id"], *epoch_id);
                enrol::check(info, epoch, &self.identity, self.ocmf);
                let key = field(info, "epoch_storage_pubkey");
                self.device =
                    Some(PublicKey::from_djb_public_key_bytes(&key).expect("a public key"));
                json!({ "xfb_eb_add_device": { "device_id": DEVICE, "code": null } })
            }
            "EBMessageRangeQueryForThreadsQuery" => self.page(variables),
            other => panic!("an operation a restore has no business with: {other}"),
        }
    }

    fn init(&self) -> Value {
        let init = vault::init();
        json!({
            "base64url_encoded_island_rsa_pub": base64(&init.base64url_encoded_island_rsa_pub),
            "base64url_encoded_island_rsa_pub_signature":
                base64(&init.base64url_encoded_island_rsa_pub_signature),
            "base64url_encoded_island_ed25519_pub":
                base64(&init.base64url_encoded_island_ed25519_pub),
            "base64url_encoded_island_ed25519_pub_signature":
                base64(&init.base64url_encoded_island_ed25519_pub_signature),
            "is_registered": true,
            "attempts_remaining": self.attempts,
        })
    }

    /// The recovery code's device: it knows the second of the epochs, and
    /// is told of the first three.
    fn virtual_device(&self) -> Value {
        let code = RecoveryCode::parse(CODE.as_bytes()).expect("a code");
        let key = code.virtual_device(ME).key;
        let secret = |name: &str, value: &[u8]| {
            let aad = format!("virtual_device:{name}");
            base64(&seal(
                key.as_slice(),
                base64(value).as_bytes(),
                aad.as_bytes(),
            ))
        };
        let (epoch_id, epoch) = &self.chain.epochs[1];
        let listed = self.chain.listed(0..3, &self.storage.public_key);
        json!({
            "encrypted_secret_values": {
                "encrypted_epoch_anon_id": secret("epoch_anon_id", epoch.number.as_bytes()),
                "encrypted_epoch_root_key": secret("epoch_root_key", &epoch.root_key),
                "encrypted_epoch_storage_private_key": secret(
                    "epoch_storage_private_key",
                    self.storage.private_key.serialize().as_slice(),
                ),
                "encrypted_mailbox_root_key_blob": secret("mailbox_root_key", b"mailbox root key"),
                "encrypted_ocmf_client_state": secret("ocmf_client_state", self.ocmf.as_bytes()),
            },
            "epoch_id": epoch_id,
            "epoch_storage_public_key":
                base64(self.storage.public_key.public_key_bytes().as_slice()),
            "last_epoch_id": self.chain.epochs[2].0,
            "sync_epochs": listed.iter().map(epoch_json).collect::<Vec<_>>(),
        })
    }

    fn page(&self, variables: &Value) -> Value {
        assert_eq!(variables["app_id"], "2220");
        let request = variables["restore_payload_strings"][0]
            .as_str()
            .expect("a request");
        let request: Value = serde_json::from_str(request).expect("JSON");
        let success = &request["success"];
        let device = &success["device_context"];
        assert_eq!(device["device_id"], DEVICE);
        assert_eq!(
            field(&device["raw_tokens"], "mailbox_root_key"),
            b"mailbox root key"
        );
        assert_eq!(request["restore_context"]["act_thread_id"], PEER);
        assert_eq!(
            (&success["server_thread_key"], &success["direction"]),
            (&json!(77), &json!(1))
        );
        let before: i64 = success["reference_timestamp"]
            .as_str()
            .and_then(|at| at.parse().ok())
            .expect("a time");
        let count = success["query_num_messages"].as_u64().expect("a number");
        let older = self.messages.iter().filter(|(time, _)| *time < before);
        let page: Vec<_> = older
            .clone()
            .take(usize::try_from(count).expect("small"))
            .collect();
        let more = older.count() > page.len();
        let known = device["locally_available_epochs"]
            .as_array()
            .expect("a list");
        let edges: Vec<Value> = match &self.device {
            Some(key) if !known.contains(&json!(self.chain.epochs[3].0)) => {
                vec![edge_json(&self.chain.edge(2, 3, key))]
            }
            _ => Vec::new(),
        };
        let mut answer = json!({
            "backup_id": BACKUP,
            "encrypted_messages": page.iter().map(|(_, entry)| entry).collect::<Vec<_>>(),
            "message_range_info": {
                "has_more_before": more,
                "has_more_after": false,
                "next_message_timestamp_ms_before": page.last().map(|(time, _)| time.to_string()),
                "next_message_timestamp_ms_after": null,
            },
            "epoch_derivation_set": { "epoch_edges": edges },
            "minos_decryption_keys": self.keys,
            "exception_string": null,
            "thread_not_found": false,
            "should_delete_mailbox": false,
        });
        for (name, value) in self.page.as_object().expect("an object") {
            answer[name] = value.clone();
        }
        json!({ "viewer": { "encrypted_backup": { "mailbox": {
            "messages_from_selected_threads": [answer],
        } } } })
    }
}

fn check_vault(input: &Value) {
    assert_eq!(input["fbid"], PIN_ID);
    assert_eq!(input["product_use_case"], "MSGR_ENC_BACKUP");
    assert_eq!(input["vesta_client_api_version"], 6);
}

fn field(value: &Value, name: &str) -> Vec<u8> {
    value[name].as_str().and_then(from_base64).expect("base64")
}

fn stanza_json(stanza: &Stanza) -> Value {
    json!({
        "encrypted_protobuf_stanza": base64(&stanza.encrypted_protobuf_stanza),
        "encryption_version": stanza.encryption_version,
        "epoch_id": stanza.epoch_id,
        "epoch_anon_id": stanza.epoch_anon_id,
        "protobuf_timestamp_ms": stanza.protobuf_timestamp_ms.map(|at| at.to_string()),
    })
}

fn epoch_json(epoch: &SyncEpoch) -> Value {
    json!({
        "epoch_id": epoch.epoch_id,
        "backup_id": BACKUP,
        "epoch_anon_id": epoch.epoch_anon_id,
        "epoch_auth_public_key": base64(&epoch.epoch_auth_public_key),
        "encrypted_epoch_key": base64(&epoch.encrypted_epoch_key),
        "next_epoch_id": epoch.next_epoch_id,
        "prev_epoch_id": epoch.prev_epoch_id,
        "epoch_data_v2": epoch.epoch_data_v2.as_ref().map(|data| json!({
            "epoch_anon_id": base64(&data.epoch_anon_id),
            "epoch_root_key": base64(&data.epoch_root_key),
        })),
    })
}

fn edge_json(edge: &EpochEdge) -> Value {
    let name = |epoch: &super::requests::EpochRef| json!({ "epoch_id": epoch.epoch_id, "epoch_anon_id": base64(&epoch.epoch_anon_id) });
    json!({
        "from_epoch": name(&edge.from_epoch),
        "to_epoch": name(&edge.to_epoch),
        "backward_edge": null,
        "forward_edge": edge.forward_edge.as_ref().map(|forward| json!({
            "auth_public_key": base64(&forward.auth_public_key),
            "encrypted_entropy": base64(&forward.encrypted_entropy),
            "epoch_storage_public_key": base64(&forward.epoch_storage_public_key),
            "psk_fingerprint": forward.psk_fingerprint,
        })),
        "from_epoch_fingerprint": edge.from_epoch_fingerprint,
        "to_epoch_fingerprint": edge.to_epoch_fingerprint,
    })
}

/// Reads one request: its form.
async fn request(stream: &mut TcpStream) -> Option<String> {
    let mut bytes = Vec::new();
    loop {
        if stream.read_buf(&mut bytes).await.ok()? == 0 {
            return None;
        }
        let Some(end) = bytes.windows(4).position(|w| w == b"\r\n\r\n") else {
            continue;
        };
        let head = String::from_utf8_lossy(&bytes[..end]).to_lowercase();
        assert!(head.starts_with("post /api/graphql/ "), "{head}");
        let length = head
            .lines()
            .find_map(|line| line.strip_prefix("content-length: "));
        let length: usize = length
            .and_then(|n| n.trim().parse().ok())
            .expect("a length");
        while bytes.len() < end + 4 + length {
            if stream.read_buf(&mut bytes).await.ok()? == 0 {
                return None;
            }
        }
        return Some(String::from_utf8_lossy(&bytes[end + 4..]).into_owned());
    }
}

async fn serve(listener: TcpListener, server: Arc<Mutex<Server>>) {
    while let Ok((mut stream, _)) = listener.accept().await {
        let Some(form) = request(&mut stream).await else {
            continue;
        };
        let fields: HashMap<String, String> = url::form_urlencoded::parse(form.as_bytes())
            .into_owned()
            .collect();
        let operation = fields["fb_api_req_friendly_name"].as_str();
        let variables = serde_json::from_str(&fields["variables"]).expect("JSON");
        let body = {
            let mut server = server.lock().expect("the server");
            server.calls.push(operation.to_owned());
            server.sent.push_str(&format!("{fields:?}"));
            let answer = server.answer(operation, &variables);
            if server.loses.contains(&operation) {
                None
            } else if let Some(instead) = server.instead.get(operation) {
                Some(instead.to_string())
            } else {
                Some(json!({ "data": answer }).to_string())
            }
        };
        // A lost answer: the connection just ends.
        if let Some(body) = body {
            let head = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes()).await;
            let _ = stream.write_all(body.as_bytes()).await;
        }
    }
}

/// An account with its backup, and Messenger beside it.
struct World {
    dir: PathBuf,
    server: Arc<Mutex<Server>>,
    graphql: GraphQl,
    backup: Backup,
    identity: StoredKeyPair,
    history: Mutex<History>,
    chat: ChatId,
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl World {
    async fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("crm-chat-backup-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("a folder");
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("binds");
        let address = listener.local_addr().expect("an address");
        let identity = StoredKeyPair::generate();
        let mut server = Server::new();
        server.identity.clone_from(&identity.public);
        let server = Arc::new(Mutex::new(server));
        tokio::spawn(serve(listener, server.clone()));
        let origin = url::Url::parse(&format!("http://{address}/")).expect("a URL");
        let http = Http::new(CookieJar::default(), BrowserIdentity::default(), origin);
        let tokens = PageTokens {
            user_id: ME.to_owned(),
            dtsg: "dtsg".to_owned(),
            lsd: "lsd".to_owned(),
            revision: 1,
            haste_session: String::new(),
            hsi: String::new(),
            spin_t: 1,
        };
        Self {
            history: Mutex::new(History::open(&dir).expect("opens")),
            graphql: GraphQl::new(http.expect("an HTTP client"), tokens),
            backup: Backup::with_roots(&dir, vault::ROOTS),
            chat: ChatId::encrypted_dialog(PEER),
            dir,
            server,
            identity,
        }
    }

    fn service(&self) -> Service<'_> {
        Service {
            graphql: &self.graphql,
            app_id: "2220",
            registration_id: Some("registration"),
        }
    }

    async fn restore(&self, method: Method) -> Result<(), BackupError> {
        self.backup
            .restore(&self.service(), &self.identity, method)
            .await
    }

    async fn pin(&self, pin: &str) -> Result<(), BackupError> {
        self.restore(Method::Pin(Secret::from(pin.to_owned())))
            .await
    }

    async fn code(&self, code: &str) -> Result<(), BackupError> {
        self.restore(Method::Code(Secret::from(code.to_owned())))
            .await
    }

    async fn older(&self, before: Option<&HistoryCursor>) -> Result<Vec<Message>, BackupError> {
        self.backup
            .older(&self.service(), &self.history, &self.chat, before)
            .await?;
        let history = self.history.lock().expect("the history");
        Ok(history.page(&self.chat, before, 100).messages)
    }

    fn change(&self, change: impl FnOnce(&mut Server)) {
        change(&mut self.server.lock().expect("the server"));
    }

    fn count(&self, operation: &str) -> usize {
        self.server.lock().expect("the server").count(operation)
    }

    fn saved(&self) -> Option<String> {
        std::fs::read_to_string(self.dir.join("backup.json")).ok()
    }
}

fn cursor(message: &Message) -> HistoryCursor {
    HistoryCursor {
        timestamp_ms: message.timestamp_ms,
        message_id: message.id.clone(),
    }
}

const BEGIN: &str = "VestaServerGraphQLLoginProviderBeginLoginMutation";
const FINISH: &str = "VestaServerGraphQLLoginProviderFinishLoginMutation";
const INIT: &str = "VestaServerGraphQLLoginProviderInitQuery";
const ADD: &str = "EBAddDeviceMutation";
const PAGE: &str = "EBMessageRangeQueryForThreadsQuery";

#[tokio::test]
async fn a_recovery_code_brings_the_whole_chat_back() {
    let world = World::new().await;
    assert_eq!(world.backup.standing(), Standing::None);
    assert_eq!(
        world.older(None).await,
        Ok(Vec::new()),
        "asks nobody before"
    );
    assert_eq!(world.count(PAGE), 0);
    let typed = CODE.to_lowercase();
    assert_eq!(
        world
            .code(&format!("{} {}", &typed[..20], &typed[20..]))
            .await,
        Ok(())
    );
    assert_eq!(world.backup.standing(), Standing::Ready);
    assert_eq!(
        world.count(INIT) + world.count(BEGIN),
        0,
        "the PIN's vault is not asked"
    );

    // Scrolling up, a page at a time.
    let mut all = world.older(None).await.expect("a page");
    assert_eq!(all.len(), 40);
    while let Some(last) = all.last() {
        let page = world.older(Some(&cursor(last))).await.expect("a page");
        if page.is_empty() {
            break;
        }
        all.extend(page);
    }
    assert_eq!(all.len(), 100);
    for (message, n) in all.iter().zip((0..100).rev()) {
        assert_eq!((&message.id, message.timestamp_ms), (&id(n), at(n)));
        assert_eq!(message.text, format!("message {n}"));
        assert_eq!(message.outgoing, n % 3 == 0);
    }
    assert_eq!(world.count(PAGE), 3);
    // All of it is here now, also for the next start.
    let history = History::open(&world.dir).expect("opens");
    let reach = history.reach(&world.chat, DEVICE);
    assert!(matches!(reach, Reach { done: true, .. }));
    assert_eq!(history.page(&world.chat, None, 200).messages, all);
    assert_eq!(world.count(ADD), 1);
}

#[tokio::test]
async fn the_pin_opens_the_backup_with_one_attempt() {
    let world = World::new().await;
    let status = world
        .backup
        .check(&world.service())
        .await
        .expect("a status");
    assert_eq!((status.pin, status.attempts), (true, Some(10)));
    assert_eq!(status.pin_refusal(), None);
    assert_eq!(world.count(BEGIN), 0, "looking uses no attempt");
    assert_eq!(world.pin(PIN).await, Ok(()));
    assert_eq!((world.count(BEGIN), world.count(FINISH)), (1, 1));
    assert_eq!(world.older(None).await.expect("a page").len(), 40);

    // Neither secret is on the disk, and neither was sent.
    let saved = world.saved().expect("keys");
    let sent = world.server.lock().expect("the server").sent.clone();
    for text in [&saved, &sent] {
        assert!(!text.contains(PIN) && !text.contains(CODE) && !text.contains(&CODE[2..36]));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let file = std::fs::metadata(world.dir.join("backup.json")).expect("a file");
        assert_eq!(file.permissions().mode() & 0o777, 0o600);
    }
}

#[tokio::test]
async fn a_wrong_pin_costs_one_attempt_and_is_not_tried_again() {
    let world = World::new().await;
    assert_eq!(
        world.pin("654321").await,
        Err(BackupError::WrongPin(Some(9)))
    );
    assert_eq!((world.count(BEGIN), world.count(FINISH)), (1, 0));
    assert_eq!(world.backup.standing(), Standing::None);
    let calls = world.server.lock().expect("the server").calls.len();
    for (wrong, expected) in [
        ("12345", BackupError::PinShape),
        ("", BackupError::PinShape),
    ] {
        assert_eq!(world.pin(wrong).await, Err(expected));
    }
    assert_eq!(world.code("abc").await, Err(BackupError::CodeShape));
    assert_eq!(
        world.server.lock().expect("the server").calls.len(),
        calls,
        "nothing sent"
    );
}

#[tokio::test]
async fn the_pin_is_not_sent_when_few_attempts_are_left() {
    let world = World::new().await;
    for (attempts, expected) in [
        (Some(3), BackupError::FewAttempts(3)),
        (Some(1), BackupError::FewAttempts(1)),
        (Some(0), BackupError::FewAttempts(0)),
        (None, BackupError::AttemptsUnknown),
    ] {
        world.change(|server| server.attempts = attempts);
        let status = world
            .backup
            .check(&world.service())
            .await
            .expect("a status");
        assert_eq!(status.pin_refusal(), Some(expected.clone()));
        assert_eq!(world.pin(PIN).await, Err(expected));
    }
    assert_eq!(world.count(BEGIN), 0);
    world.change(|server| server.attempts = Some(4));
    assert_eq!(world.pin(PIN).await, Ok(()));
}

#[tokio::test]
async fn a_dropped_connection_is_not_followed_by_another_attempt() {
    for lost in [BEGIN, FINISH] {
        let world = World::new().await;
        world.change(|server| server.loses = vec![lost]);
        assert_eq!(
            world.pin(PIN).await,
            Err(BackupError::PinInterrupted),
            "{lost}"
        );
        assert_eq!(world.count(BEGIN), 1, "{lost}");
        assert!(world.count(FINISH) <= 1, "{lost}");
        assert_eq!(world.count(ADD), 0);
        assert_eq!(world.backup.standing(), Standing::None);
    }
}

#[tokio::test]
async fn an_unverified_vault_gets_nothing_of_the_pin() {
    let world = World::new().await;
    // With the real roots the made-up vault is a stranger.
    let backup = Backup::new(&world.dir);
    let method = Method::Pin(Secret::from(PIN.to_owned()));
    let refused = backup
        .restore(&world.service(), &world.identity, method)
        .await;
    assert_eq!(refused, Err(BackupError::VaultUnverified));
    assert_eq!(world.count(BEGIN), 0);

    // A vault that does not sign its answer, and one that ends the login.
    let unsigned = json!({ "data": { "fbid_based_auth_layer_vesta_begin_login": {
        "base64url_encoded_opaque_l2": "AAAA", "base64url_encoded_opaque_l2_sig": "AAAA" } } });
    world.change(|server| drop(server.instead.insert(BEGIN, unsigned)));
    assert_eq!(world.pin(PIN).await, Err(BackupError::AnswerUnverified));
    assert_eq!((world.count(BEGIN), world.count(FINISH)), (1, 0));
    let ended = json!({ "data": { "fbid_based_auth_layer_vesta_finish_login_v2": {
        "__typename": "XFBVestaError", "vesta_error_code": "LOCKED" } } });
    world.change(|server| {
        server.instead.clear();
        server.instead.insert(FINISH, ended);
    });
    assert_eq!(world.pin(PIN).await, Err(BackupError::PinInterrupted));
    assert_eq!(world.count(ADD), 0);
}

#[tokio::test]
async fn a_lost_answer_is_asked_for_again_only_by_the_person() {
    let world = World::new().await;
    assert_eq!(
        world.restore(Method::Finish).await,
        Err(BackupError::NothingToFinish)
    );
    world.change(|server| server.loses = vec![ADD]);
    assert_eq!(world.code(CODE).await, Err(BackupError::Unfinished));
    assert_eq!(
        (world.count(ADD), world.backup.standing()),
        (1, Standing::Unfinished)
    );
    assert_eq!(world.older(None).await, Ok(Vec::new()), "not ready yet");
    let first = device_key(&world);
    world.change(|server| server.loses.clear());
    assert_eq!(world.restore(Method::Finish).await, Ok(()));
    assert_eq!(
        (world.count(ADD), world.backup.standing()),
        (2, Standing::Ready)
    );
    assert_eq!(device_key(&world), first, "the same device");
    // Once ready, another press adds nothing.
    assert_eq!(world.code(CODE).await, Ok(()));
    assert_eq!(world.count(ADD), 2);
}

fn device_key(world: &World) -> Value {
    let saved: Value = serde_json::from_str(&world.saved().expect("keys")).expect("JSON");
    saved["device"]["deviceKey"].clone()
}

#[tokio::test]
async fn refusals_leave_nothing_behind() {
    let world = World::new().await;
    let other = CODE.replace('A', "C");
    assert_eq!(world.code(&other).await, Err(BackupError::CodeRefused));
    let refused = json!({ "data": { "xfb_eb_add_device": {
        "device_id": null, "code": "INVALID_EPOCH", "message": "secret" } } });
    world.change(|server| drop(server.instead.insert(ADD, refused)));
    assert_eq!(world.code(CODE).await, Err(BackupError::DeviceRefused));
    assert_eq!(
        (world.saved(), world.backup.standing()),
        (None, Standing::None)
    );
    let find = "useMWEncryptedBackupsFetchBackupIdsV2Query";
    for (answer, expected) in [
        (
            json!({ "data": { "xfb_backup": null } }),
            BackupError::NoBackup,
        ),
        (
            json!({ "data": { "xfb_backup": { "id": "1" } } }),
            BackupError::NoPin,
        ),
        (json!({ "error": 1_357_001 }), BackupError::LoggedOut),
    ] {
        world.change(|server| drop(server.instead.insert(find, answer)));
        assert_eq!(world.pin(PIN).await, Err(expected));
    }
    assert_eq!(world.count(BEGIN), 0);
}

#[tokio::test]
async fn an_account_removed_meanwhile_stays_removed() {
    let world = World::new().await;
    std::fs::remove_dir_all(&world.dir).expect("removed");
    assert_eq!(world.code(CODE).await, Err(BackupError::Storage));
    assert_eq!(world.count(ADD), 0);
    assert!(!world.dir.exists());
}

/// A message as the encrypted chats' own device keeps it.
fn live(id: &str, timestamp_ms: i64, text: &str) -> Message {
    Message {
        id: id.to_owned(),
        chat_id: ChatId::encrypted_dialog(PEER),
        sender_id: PEER.to_owned(),
        outgoing: false,
        timestamp_ms,
        text: text.to_owned(),
        media: Vec::new(),
        reply_to: None,
        reactions: Vec::new(),
        edited: false,
        deleted: false,
        service: false,
        unreadable: false,
        shared: false,
        location: None,
        contacts: Vec::new(),
    }
}

#[tokio::test]
async fn restored_messages_go_before_the_ones_here() {
    let world = World::new().await;
    // This device joined at message 90, and has it with whole seconds; one
    // more was sent in that second, just before.
    let second = at(90) - 250;
    let oldest = live(&id(90), second, "message 90");
    world
        .history
        .lock()
        .expect("the history")
        .insert(oldest.clone());
    let close = (u64::try_from(second + 100).expect("a time") << 22).to_string();
    let message = said(PEER, &close, second + 100, What::Text("just before"));
    world.change(|server| {
        let stanza = server.stanza(1, "", &message);
        let entry = json!({ "otid": close, "protobuf_stanzas": { "top_level_protobuf": stanza } });
        server.messages.push((second + 100, entry));
        server
            .messages
            .sort_by_key(|(time, _)| std::cmp::Reverse(*time));
    });
    assert_eq!(world.code(CODE).await, Ok(()));
    assert_eq!(
        world.older(None).await.expect("here").len(),
        1,
        "nothing is asked for yet"
    );
    assert_eq!(world.count(PAGE), 0);
    let page = world.older(Some(&cursor(&oldest))).await.expect("a page");
    assert_eq!(page[0].text, "just before");
    assert_eq!(page[1].text, "message 89");
    let all = world
        .history
        .lock()
        .expect("the history")
        .page(&world.chat, None, 200);
    assert_eq!(all.messages.iter().filter(|m| m.id == id(90)).count(), 1);
    assert_eq!(all.messages[0].text, "message 90");
}

#[tokio::test]
async fn edits_reactions_and_unsent_messages_come_as_they_stand() {
    let world = World::new().await;
    world.change(|server| {
        server.messages.clear();
        let text = |n: i64| said(PEER, &id(n), at(n), What::Text("first"));
        let more = |what: What<'_>| said(PEER, &id(50), at(50), what);
        let [one, two, three] = [id(1), id(2), id(3)];
        let react = What::React {
            target: &one,
            emoji: "👍",
        };
        let edit = What::Edit {
            target: &two,
            text: "second",
        };
        for (n, addition) in [
            (1, more(react)),
            (2, more(edit)),
            (3, more(What::Unsend { target: &three })),
        ] {
            let (top, addition) = (
                server.stanza(0, "", &text(n)),
                server.stanza(2, "", &addition),
            );
            server.put(
                n,
                json!({
                    "top_level_protobuf": top,
                    "supplemental_protobufs": [addition, { "encrypted_protobuf_stanza": 5 }],
                }),
            );
        }
        // The oldest format, which is not read yet.
        server.put(4, Value::Null);
    });
    assert_eq!(world.code(CODE).await, Ok(()));
    let page = world.older(None).await.expect("a page");
    let ids: Vec<&str> = page.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(
        ids,
        [id(4), id(2), id(1)],
        "the unsent one is not brought back"
    );
    assert!(page[0].unreadable && page[0].text.contains("cannot be read here yet"));
    assert_eq!(page[0].timestamp_ms, at(4));
    assert_eq!((page[1].text.as_str(), page[1].edited), ("second", true));
    assert_eq!(page[2].reactions[0].emoji, "👍");
}

#[tokio::test]
async fn a_page_that_is_wrong_changes_nothing() {
    let world = World::new().await;
    assert_eq!(world.code(CODE).await, Ok(()));
    let late = (START * 2).to_string();
    for (page, expected) in [
        (
            json!({ "exception_string": "secret 100099" }),
            BackupError::Refused,
        ),
        (json!({ "message_range_info": null }), BackupError::Answer),
        (
            json!({ "message_range_info": {
                "has_more_before": true, "next_message_timestamp_ms_before": late } }),
            BackupError::Answer,
        ),
        (
            json!({ "epoch_derivation_set": { "epoch_edges": [{
                "from_epoch": { "epoch_id": "1", "epoch_anon_id": "MQ==" },
                "to_epoch": { "epoch_id": "2", "epoch_anon_id": "Mg==" } }] } }),
            BackupError::Answer,
        ),
    ] {
        world.change(|server| server.page = page);
        assert_eq!(world.older(None).await, Err(expected));
        assert!(world
            .history
            .lock()
            .expect("the history")
            .recent()
            .is_empty());
    }
    world.change(|server| server.page = json!({}));
    world.change(|server| server.loses = vec![PAGE]);
    let asked = world.count(PAGE);
    assert_eq!(world.older(None).await, Err(BackupError::Network));
    assert_eq!(world.count(PAGE), asked + 1);
    world.change(|server| server.loses.clear());
    assert_eq!(world.older(None).await.expect("a page").len(), 40);
    assert_eq!(world.backup.standing(), Standing::Ready);
}

#[tokio::test]
async fn scrolling_does_not_ask_again_and_again_for_a_page_that_failed() {
    let mut world = World::new().await;
    world.backup.pause = std::time::Duration::from_secs(60);
    assert_eq!(world.code(CODE).await, Ok(()));
    world.change(|server| server.loses = vec![PAGE]);
    for _ in 0..5 {
        assert_eq!(world.older(None).await, Err(BackupError::Network));
    }
    assert_eq!(world.count(PAGE), 1);
}

#[tokio::test]
async fn a_chat_the_backup_does_not_have_is_asked_for_once() {
    let world = World::new().await;
    assert_eq!(world.code(CODE).await, Ok(()));
    world.change(|server| {
        server.page = json!({ "thread_not_found": true, "encrypted_messages": [] })
    });
    assert_eq!(world.older(None).await, Ok(Vec::new()));
    assert_eq!(world.older(None).await, Ok(Vec::new()));
    assert_eq!(world.count(PAGE), 1);
}

#[tokio::test]
async fn a_backup_that_is_gone_is_forgotten() {
    for page in [
        json!({ "should_delete_mailbox": true }),
        json!({ "backup_id": "3001" }),
    ] {
        let world = World::new().await;
        assert_eq!(world.code(CODE).await, Ok(()));
        world.change(|server| server.page = page);
        assert_eq!(world.older(None).await, Err(BackupError::Gone));
        assert_eq!(
            (world.saved(), world.backup.standing()),
            (None, Standing::None)
        );
        assert_eq!(
            world.older(None).await,
            Ok(Vec::new()),
            "and not asked again"
        );
        assert_eq!(world.count(PAGE), 1);
    }
}

#[tokio::test]
async fn one_restore_runs_at_a_time() {
    let world = World::new().await;
    // Another client of the same account counts too.
    let other = Backup::with_roots(&world.dir, vault::ROOTS);
    let method = || Method::Code(Secret::from(CODE.to_owned()));
    let (service, identity) = (world.service(), &world.identity);
    let (first, second) = tokio::join!(
        world.backup.restore(&service, identity, method()),
        other.restore(&service, identity, method()),
    );
    assert_eq!((first, second), (Ok(()), Err(BackupError::Busy)));
    assert_eq!(world.count(ADD), 1);
}

#[test]
fn no_error_shows_anything_from_outside() {
    // Every text is this crate's own: it has numbers of attempts at most.
    for error in [BackupError::WrongPin(Some(2)), BackupError::FewAttempts(3)] {
        let digits: String = error
            .to_string()
            .chars()
            .filter(char::is_ascii_digit)
            .collect();
        assert_eq!(digits.len(), 1);
    }
}
