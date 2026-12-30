//! The backup service's GraphQL operations, and what they answer.
//!
//! This is the only file that sends anything to it, and [`Service::call`]
//! the only function: the switch ([`LIVE`]) is checked there, and nothing is
//! ever sent twice.
//!
//! Answers are read tolerantly: unknown fields are ignored, ids may be
//! strings or numbers, absent lists are empty. The persisted ids change over
//! time; all but the page query's were taken from another client (autumn
//! 2026), so they are uncertain.

use base64::alphabet;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use base64::Engine;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};
use serde_json::{json, Value};

use super::enrol::DeviceInfo;
use super::state::Device;
use super::{BackupError, LIVE};
use crate::diag::diag;
use crate::meta::graphql::{GraphQl, Operation};
use crate::Error;

/// Reads a backup; changes nothing.
const FIND: Operation = Operation {
    name: "useMWEncryptedBackupsFetchBackupIdsV2Query",
    doc_id: "25220416984279164",
};
/// Asks the vault about the PIN; changes nothing.
const VAULT_INIT: Operation = Operation {
    name: "VestaServerGraphQLLoginProviderInitQuery",
    doc_id: "28587565877599806",
};
/// Starts a PIN login: **uses an attempt**.
const VAULT_BEGIN: Operation = Operation {
    name: "VestaServerGraphQLLoginProviderBeginLoginMutation",
    doc_id: "28781838094734033",
};
/// Finishes a PIN login.
const VAULT_FINISH: Operation = Operation {
    name: "VestaServerGraphQLLoginProviderFinishLoginMutation",
    doc_id: "28557176640587196",
};
/// Reads what a recovery code opens; changes nothing.
const VIRTUAL_DEVICE: Operation = Operation {
    name: "EBAddDeviceGraphQLEBFetchVirtualDeviceInfoQuery",
    doc_id: "27078903168382564",
};
/// **Adds a device to the backup.**
const ADD_DEVICE: Operation = Operation {
    name: "EBAddDeviceMutation",
    doc_id: "26934669346130743",
};
/// Reads a page of a chat. The id is Messenger web's of December 2026.
const PAGE: Operation = Operation {
    name: "EBMessageRangeQueryForThreadsQuery",
    doc_id: "28919238594395137",
};

/// The last moment the page query can name.
const LAST_MOMENT: i64 = (1 << 48) - 1;

/// Facebook's error for a request without a login.
const PLEASE_LOG_IN: i64 = 1_357_001;

/// The backup service, as one logged-in account sees it.
pub struct Service<'a> {
    pub graphql: &'a GraphQl,
    pub app_id: &'a str,
    /// The page's `sessionId`, which a new device is registered under.
    pub registration_id: Option<&'a str>,
}

/// The switch: live only when it is on. The crate's own tests may speak to
/// their stand-in on this machine, and to nothing else.
fn may_send(origin: &url::Url) -> bool {
    LIVE || (cfg!(test) && origin.host_str() == Some("127.0.0.1"))
}

impl Service<'_> {
    /// Sends `operation` once and reads `field` of its data; `None` when it
    /// is null. `partial`: errors beside the data do not count.
    async fn call<T: DeserializeOwned>(
        &self,
        step: &str,
        operation: &Operation,
        field: &str,
        variables: &Value,
        partial: bool,
    ) -> Result<Option<T>, BackupError> {
        if !may_send(self.graphql.origin()) {
            return Err(BackupError::Off);
        }
        let done = match self.graphql.query_once(operation, variables).await {
            Ok(response) => read(response.status, &response.text(), field, partial),
            Err(Error::Http(_)) => Err((BackupError::Network, "no answer")),
            Err(Error::LoggedOut(_)) => Err((BackupError::LoggedOut, "asks to log in")),
            Err(_) => Err((BackupError::Answer, "could not be sent")),
        };
        done.map_err(|(error, kind)| {
            diag!("backup: {step}: {kind}");
            error
        })
    }

    pub async fn find(&self) -> Result<Option<Found>, BackupError> {
        let found = self
            .call::<Found>(
                "looking for a backup",
                &FIND,
                "xfb_backup",
                &json!({}),
                false,
            )
            .await?;
        Ok(found.filter(|found| !found.id.is_empty()))
    }

    pub async fn vault_init(&self, pin_id: &str) -> Result<Option<VaultInit>, BackupError> {
        let variables = json!({ "request": vault(pin_id) });
        let field = "fbid_based_auth_layer_vesta_login_init";
        self.call("the PIN's standing", &VAULT_INIT, field, &variables, false)
            .await
    }

    /// Uses one of the PIN's attempts.
    pub async fn vault_begin(
        &self,
        pin_id: &str,
        message: &[u8],
    ) -> Result<Option<VaultBegin>, BackupError> {
        let mut input = vault(pin_id);
        input["vesta_client_protocol_version"] = json!(1);
        input["base64url_encoded_opaque_l1"] = json!(url_base64(message));
        let field = "fbid_based_auth_layer_vesta_begin_login";
        let variables = json!({ "input": input });
        self.call(
            "the PIN's first message",
            &VAULT_BEGIN,
            field,
            &variables,
            false,
        )
        .await
    }

    pub async fn vault_finish(
        &self,
        pin_id: &str,
        message: &[u8],
    ) -> Result<Option<VaultFinish>, BackupError> {
        let mut input = vault(pin_id);
        input["vesta_client_protocol_version"] = json!(1);
        input["base64url_encoded_opaque_l3"] = json!(url_base64(message));
        let field = "fbid_based_auth_layer_vesta_finish_login_v2";
        let variables = json!({ "input": input });
        self.call(
            "the PIN's second message",
            &VAULT_FINISH,
            field,
            &variables,
            false,
        )
        .await
    }

    /// What the virtual device `id` of `owner`'s backup holds; `None` when
    /// the backup has no such device.
    pub async fn virtual_device(
        &self,
        owner: &str,
        id: &[u8],
    ) -> Result<Option<VirtualDeviceInfo>, BackupError> {
        let variables = json!({ "request_uuid": owner, "virtual_device_id": base64(id) });
        let step = "opening the backup";
        let field = "fetch_virtual_device_info_for_device_addition_v2";
        let answer: Option<VirtualDeviceAnswer> = self
            .call(step, &VIRTUAL_DEVICE, field, &variables, false)
            .await?;
        let answer = answer.unwrap_or_default();
        if let Some(error) = &answer.error {
            diag!("backup: {step}: {}", code(&error.code));
        }
        Ok(answer.data.filter(|_| answer.ok))
    }

    /// Adds the device to the backup and returns its id there. An error
    /// other than [`BackupError::DeviceRefused`] leaves open whether it was
    /// added.
    pub async fn add_device(&self, info: &DeviceInfo) -> Result<String, BackupError> {
        let variables = json!({ "input": {
            "device_info": info,
            "family_device_id": "",
            "ls_device_id": "",
            "request_uuid": info.trace_id,
        } });
        let step = "adding this device";
        let answer: Option<AddDevice> = self
            .call(step, &ADD_DEVICE, "xfb_eb_add_device", &variables, true)
            .await?;
        let answer = answer.unwrap_or_default();
        if !answer.code.is_empty() {
            diag!("backup: {step}: refused: {}", code(&answer.code));
            return Err(BackupError::DeviceRefused);
        }
        if answer.device_id.is_empty() {
            diag!("backup: {step}: no device in the answer");
            return Err(BackupError::Answer);
        }
        Ok(answer.device_id)
    }

    /// About `count` messages of `thread` (the other person's id) older
    /// than `before_ms`.
    pub async fn page(
        &self,
        device: &Device,
        thread: &str,
        before_ms: i64,
        count: usize,
    ) -> Result<Page, BackupError> {
        let thread_key: u64 = thread.parse().map_err(|_| BackupError::Answer)?;
        let request = json!({
            "restore_context": {
                "act_thread_id": thread,
                "site": "www",
                "source": -1,
                "tam_thread_subtype": 0,
            },
            "success": {
                "device_context": {
                    "device_id": device.id,
                    "locally_available_epochs": device.epochs.keys().collect::<Vec<_>>(),
                    "raw_tokens": {
                        "mailbox_root_key": base64(&device.mailbox_root_key),
                        "ocmf_client_state_blob": base64(&device.ocmf_client_state),
                    },
                },
                "direction": 1,
                "query_num_messages": count,
                "reference_timestamp": before_ms.clamp(0, LAST_MOMENT).to_string(),
                "server_thread_key": thread_key,
                "source": -1,
            },
        });
        let variables = json!({
            "app_id": self.app_id,
            "includeAttachmentData": true,
            "restore_payload_strings": [request.to_string()],
            "restore_type": "RANGE_QUERY_RESTORE",
        });
        let step = "older messages";
        let viewer: Option<Viewer> = self.call(step, &PAGE, "viewer", &variables, false).await?;
        let pages = viewer
            .and_then(|viewer| viewer.encrypted_backup)
            .and_then(|backup| backup.mailbox)
            .map(|mailbox| mailbox.messages_from_selected_threads)
            .unwrap_or_default();
        let [page] = <[Page; 1]>::try_from(pages).map_err(|_| {
            diag!("backup: {step}: no page in the answer");
            BackupError::Answer
        })?;
        Ok(page)
    }
}

fn vault(pin_id: &str) -> Value {
    json!({
        "fbid": pin_id,
        "product_use_case": "MSGR_ENC_BACKUP",
        "vesta_client_api_version": 6,
    })
}

/// Reads an answer, or says what is wrong with it: the error for the
/// person, and its kind for the log.
fn read<T: DeserializeOwned>(
    status: u16,
    text: &str,
    field: &str,
    partial: bool,
) -> Result<Option<T>, (BackupError, &'static str)> {
    match status {
        200 => {}
        300..=399 => return Err((BackupError::LoggedOut, "sent to another page")),
        401 | 403 => return Err((BackupError::Refused, "not allowed")),
        500.. => return Err((BackupError::Network, "the server failed")),
        _ => return Err((BackupError::Refused, "not accepted")),
    }
    let shape = (BackupError::Answer, "not the expected answer");
    let text = text.trim_start();
    let text = text.strip_prefix("for (;;);").unwrap_or(text);
    let first = text.lines().next().unwrap_or_default();
    let mut answer: Value = serde_json::from_str(first).map_err(|_| shape.clone())?;
    if let Some(error) = answer.get("error").filter(|error| !error.is_null()) {
        return Err(match error.as_i64() {
            Some(PLEASE_LOG_IN) => (BackupError::LoggedOut, "asks to log in"),
            _ => (BackupError::Refused, "refused"),
        });
    }
    let errors = answer
        .get("errors")
        .is_some_and(|errors| errors.as_array().is_none_or(|errors| !errors.is_empty()));
    let data = answer
        .get_mut("data")
        .and_then(|data| data.get_mut(field))
        .map(Value::take);
    let known = data.as_ref().is_some_and(|data| !data.is_null());
    if errors && !(partial && known) {
        return Err((BackupError::Refused, "refused by the query"));
    }
    match data {
        None => Err(shape),
        Some(Value::Null) => Ok(None),
        Some(data) => serde_json::from_value(data).map(Some).map_err(|_| shape),
    }
}

/// A server's error code for the log, when it is one: a word of capitals.
pub fn code(code: &str) -> &str {
    let word = !code.is_empty()
        && code.len() <= 60
        && code.bytes().all(|c| c.is_ascii_uppercase() || c == b'_');
    if word {
        code
    } else {
        "an unknown code"
    }
}

const LENIENT: GeneralPurpose = GeneralPurpose::new(
    &alphabet::STANDARD,
    GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

pub fn base64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn url_base64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

/// Base64 in either alphabet, with or without padding.
pub fn from_base64(text: &str) -> Option<Vec<u8>> {
    let text = text.replace('-', "+").replace('_', "/");
    LENIENT.decode(text).ok()
}

/// Null is the empty or zero value.
fn or_default<'de, D: Deserializer<'de>, T: Deserialize<'de> + Default>(
    deserializer: D,
) -> Result<T, D::Error> {
    Ok(Option::deserialize(deserializer)?.unwrap_or_default())
}

/// An id, which may come as a string or a number.
fn text<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    match Value::deserialize(deserializer)? {
        Value::Null => Ok(String::new()),
        Value::String(text) => Ok(text),
        Value::Number(number) => Ok(number.to_string()),
        _ => Err(serde::de::Error::custom("not an id")),
    }
}

/// A number, which may come as a string.
fn number<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<i64>, D::Error> {
    let number = match Value::deserialize(deserializer)? {
        Value::Null => return Ok(None),
        Value::String(text) if text.is_empty() => return Ok(None),
        Value::String(text) => text.parse().ok(),
        Value::Number(number) => number.as_i64(),
        _ => None,
    };
    number
        .map(Some)
        .ok_or_else(|| serde::de::Error::custom("not a number"))
}

fn bytes<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<u8>, D::Error> {
    let text: Option<String> = Option::deserialize(deserializer)?;
    from_base64(&text.unwrap_or_default()).ok_or_else(|| serde::de::Error::custom("not base64"))
}

/// The entries of a list that can be read; the others are left out.
fn readable<'de, D: Deserializer<'de>, T: DeserializeOwned>(
    deserializer: D,
) -> Result<Vec<T>, D::Error> {
    let values: Option<Vec<Value>> = Option::deserialize(deserializer)?;
    Ok(values
        .unwrap_or_default()
        .into_iter()
        .filter_map(|value| serde_json::from_value(value).ok())
        .collect())
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Found {
    #[serde(deserialize_with = "text")]
    pub id: String,
    #[serde(deserialize_with = "text")]
    encryption_management_delegator_id: String,
    #[serde(deserialize_with = "or_default")]
    virtual_devices: Vec<FoundDevice>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct FoundDevice {
    #[serde(deserialize_with = "or_default")]
    device_type: String,
    #[serde(deserialize_with = "text")]
    client_generated_id: String,
}

impl Found {
    /// Whom the recovery codes are bound to.
    pub fn owner<'a>(&'a self, user_id: &'a str) -> &'a str {
        match self.encryption_management_delegator_id.as_str() {
            "" => user_id,
            delegator => delegator,
        }
    }

    /// The PIN's id in the vault. Of several, the last one counts.
    pub fn pin_id(&self) -> Option<&str> {
        self.virtual_devices
            .iter()
            .rev()
            .find(|device| device.device_type == "HSM")
            .map(|device| device.client_generated_id.as_str())
            .filter(|id| !id.is_empty())
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct VaultInit {
    #[serde(deserialize_with = "bytes")]
    pub base64url_encoded_island_rsa_pub: Vec<u8>,
    #[serde(deserialize_with = "bytes")]
    pub base64url_encoded_island_rsa_pub_signature: Vec<u8>,
    #[serde(deserialize_with = "bytes")]
    pub base64url_encoded_island_ed25519_pub: Vec<u8>,
    #[serde(deserialize_with = "bytes")]
    pub base64url_encoded_island_ed25519_pub_signature: Vec<u8>,
    #[serde(deserialize_with = "or_default")]
    pub is_registered: bool,
    #[serde(deserialize_with = "number")]
    pub attempts_remaining: Option<i64>,
}

impl VaultInit {
    /// How many PIN attempts are left, when the vault says so.
    pub fn attempts(&self) -> Option<u32> {
        attempts(self.attempts_remaining)
    }
}

fn attempts(left: Option<i64>) -> Option<u32> {
    left.and_then(|left| u32::try_from(left).ok())
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct VaultBegin {
    #[serde(deserialize_with = "bytes")]
    pub base64url_encoded_opaque_l2: Vec<u8>,
    #[serde(deserialize_with = "bytes")]
    pub base64url_encoded_opaque_l2_sig: Vec<u8>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct VaultFinish {
    #[serde(deserialize_with = "bytes")]
    pub base64url_encoded_login_payload: Vec<u8>,
    #[serde(deserialize_with = "or_default")]
    pub login_success: bool,
    #[serde(deserialize_with = "or_default")]
    pub vesta_error_code: String,
    #[serde(deserialize_with = "number")]
    attempts_remaining: Option<i64>,
}

impl VaultFinish {
    pub fn attempts(&self) -> Option<u32> {
        attempts(self.attempts_remaining)
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct VirtualDeviceAnswer {
    #[serde(deserialize_with = "or_default")]
    ok: bool,
    error: Option<VirtualDeviceError>,
    data: Option<VirtualDeviceInfo>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct VirtualDeviceError {
    #[serde(deserialize_with = "text")]
    code: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct VirtualDeviceInfo {
    #[serde(deserialize_with = "or_default")]
    pub encrypted_secret_values: Secrets,
    /// The epoch whose keys the secrets hold.
    #[serde(deserialize_with = "text")]
    pub epoch_id: String,
    /// The newest epoch.
    #[serde(deserialize_with = "text")]
    pub last_epoch_id: String,
    #[serde(deserialize_with = "or_default")]
    pub sync_epochs: Vec<SyncEpoch>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Secrets {
    #[serde(deserialize_with = "bytes")]
    pub encrypted_epoch_anon_id: Vec<u8>,
    #[serde(deserialize_with = "bytes")]
    pub encrypted_epoch_root_key: Vec<u8>,
    #[serde(deserialize_with = "bytes")]
    pub encrypted_epoch_storage_private_key: Vec<u8>,
    #[serde(deserialize_with = "bytes")]
    pub encrypted_mailbox_root_key_blob: Vec<u8>,
    #[serde(deserialize_with = "bytes")]
    pub encrypted_ocmf_client_state: Vec<u8>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct SyncEpoch {
    #[serde(deserialize_with = "text")]
    pub epoch_id: String,
    /// The epoch's number, in decimal.
    #[serde(deserialize_with = "text")]
    pub epoch_anon_id: String,
    #[serde(deserialize_with = "bytes")]
    pub epoch_auth_public_key: Vec<u8>,
    /// This epoch's entropy, sealed to the virtual device.
    #[serde(deserialize_with = "bytes")]
    pub encrypted_epoch_key: Vec<u8>,
    #[serde(deserialize_with = "text")]
    pub next_epoch_id: String,
    #[serde(deserialize_with = "text")]
    pub prev_epoch_id: String,
    /// The previous epoch, under this one's key.
    pub epoch_data_v2: Option<EpochData>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct EpochData {
    #[serde(deserialize_with = "bytes")]
    pub epoch_anon_id: Vec<u8>,
    #[serde(deserialize_with = "bytes")]
    pub epoch_root_key: Vec<u8>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct AddDevice {
    #[serde(deserialize_with = "text")]
    device_id: String,
    #[serde(deserialize_with = "text")]
    code: String,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Viewer {
    encrypted_backup: Option<ViewerBackup>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct ViewerBackup {
    mailbox: Option<ViewerMailbox>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct ViewerMailbox {
    #[serde(deserialize_with = "or_default")]
    messages_from_selected_threads: Vec<Page>,
}

/// A page of a chat.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Page {
    #[serde(deserialize_with = "text")]
    pub backup_id: String,
    #[serde(deserialize_with = "archived")]
    pub encrypted_messages: Vec<Archived>,
    pub message_range_info: Option<RangeInfo>,
    #[serde(deserialize_with = "or_default")]
    pub epoch_derivation_set: EpochSet,
    #[serde(deserialize_with = "readable")]
    pub minos_decryption_keys: Vec<MessageKey>,
    pub exception_string: Option<Value>,
    #[serde(deserialize_with = "or_default")]
    pub thread_not_found: bool,
    #[serde(deserialize_with = "or_default")]
    pub should_delete_mailbox: bool,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct RangeInfo {
    pub has_more_before: Option<bool>,
    #[serde(deserialize_with = "number")]
    pub next_message_timestamp_ms_before: Option<i64>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct EpochSet {
    #[serde(deserialize_with = "or_default")]
    pub epoch_edges: Vec<EpochEdge>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct EpochRef {
    #[serde(deserialize_with = "text")]
    pub epoch_id: String,
    #[serde(deserialize_with = "bytes")]
    pub epoch_anon_id: Vec<u8>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct EpochEdge {
    pub from_epoch: EpochRef,
    pub to_epoch: EpochRef,
    #[serde(deserialize_with = "bytes")]
    pub backward_edge: Vec<u8>,
    pub forward_edge: Option<ForwardEdge>,
    #[serde(deserialize_with = "or_default")]
    pub from_epoch_fingerprint: String,
    #[serde(deserialize_with = "or_default")]
    pub to_epoch_fingerprint: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct ForwardEdge {
    #[serde(deserialize_with = "bytes")]
    pub auth_public_key: Vec<u8>,
    #[serde(deserialize_with = "bytes")]
    pub encrypted_entropy: Vec<u8>,
    #[serde(deserialize_with = "bytes")]
    pub epoch_storage_public_key: Vec<u8>,
    #[serde(deserialize_with = "or_default")]
    pub psk_fingerprint: String,
}

/// A message in the backup, with its edits and reactions.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Archived {
    #[serde(deserialize_with = "text")]
    pub otid: String,
    #[serde(deserialize_with = "readable")]
    pub attachment_data: Vec<Attachment>,
    pub protobuf_stanzas: Option<Stanzas>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Attachment {
    #[serde(deserialize_with = "text")]
    pub attachment_cdn_url: String,
    #[serde(deserialize_with = "text")]
    pub attachment_object_id: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Stanzas {
    pub top_level_protobuf: Option<Stanza>,
    #[serde(deserialize_with = "readable")]
    pub supplemental_protobufs: Vec<Stanza>,
    pub top_level_protobuf_unencrypted: Option<PlainStanza>,
    pub top_level_protobuf_v2: Option<MinosStanza>,
    #[serde(deserialize_with = "readable")]
    pub supplemental_protobufs_v2: Vec<MinosStanza>,
    #[serde(deserialize_with = "or_default")]
    pub message_tags: Vec<String>,
}

/// Format 1.0.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Stanza {
    #[serde(deserialize_with = "bytes")]
    pub encrypted_protobuf_stanza: Vec<u8>,
    #[serde(deserialize_with = "text")]
    pub encryption_version: String,
    #[serde(deserialize_with = "text")]
    pub epoch_id: String,
    /// The epoch's number, in decimal.
    #[serde(deserialize_with = "text")]
    pub epoch_anon_id: String,
    #[serde(deserialize_with = "number")]
    pub protobuf_timestamp_ms: Option<i64>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct PlainStanza {
    #[serde(deserialize_with = "bytes")]
    pub unencrypted_protobuf: Vec<u8>,
    #[serde(deserialize_with = "number")]
    pub protobuf_timestamp_ms: Option<i64>,
}

/// Format 1.1.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct MinosStanza {
    #[serde(deserialize_with = "text")]
    pub actor_token: String,
    #[serde(deserialize_with = "bytes")]
    pub encrypted_protobuf: Vec<u8>,
    #[serde(deserialize_with = "text")]
    pub mek_fbid: String,
    #[serde(deserialize_with = "bytes")]
    pub mek_id: Vec<u8>,
    #[serde(deserialize_with = "number")]
    pub protobuf_timestamp: Option<i64>,
    #[serde(deserialize_with = "bytes")]
    pub transport_sender_signing_pk: Vec<u8>,
    #[serde(deserialize_with = "bytes")]
    pub transport_sender_message_signature: Vec<u8>,
    #[serde(deserialize_with = "number")]
    pub message_encryption_version: Option<i64>,
    #[serde(deserialize_with = "number")]
    pub message_metadata_version: Option<i64>,
    /// Set on messages the server made itself, which nobody signed.
    pub server_origin_content_type: Option<Value>,
    #[serde(deserialize_with = "text")]
    pub supplemental_otid: String,
}

/// A message key of format 1.1, sealed to an epoch.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct MessageKey {
    #[serde(deserialize_with = "text")]
    pub id: String,
    pub keys: Option<MessageKeyParts>,
}

#[derive(Debug, Deserialize)]
pub struct MessageKeyParts {
    pub mek_info: MekInfo,
    pub recipient_info: MekRecipient,
    pub mek_creator_info: MekCreator,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct MekInfo {
    #[serde(deserialize_with = "bytes")]
    pub mek_id: Vec<u8>,
    #[serde(deserialize_with = "bytes")]
    pub roster_hash: Vec<u8>,
    #[serde(deserialize_with = "bytes")]
    pub encrypted_mek: Vec<u8>,
    #[serde(deserialize_with = "number")]
    pub mek_encryption_version: Option<i64>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct MekRecipient {
    #[serde(deserialize_with = "text")]
    pub epoch_fbid: String,
    #[serde(deserialize_with = "bytes")]
    pub epoch_anon_id: Vec<u8>,
    #[serde(deserialize_with = "bytes")]
    pub epoch_head: Vec<u8>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct MekCreator {
    pub minos_keys: Option<MinosCreator>,
    pub transport_keys: Option<TransportCreator>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct MinosCreator {
    #[serde(deserialize_with = "bytes")]
    pub sender_auth_pk: Vec<u8>,
    #[serde(deserialize_with = "bytes")]
    pub sender_epoch_head: Vec<u8>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct TransportCreator {
    #[serde(deserialize_with = "bytes")]
    pub ephm_hpke_pk: Vec<u8>,
    #[serde(deserialize_with = "bytes")]
    pub ephm_signature: Vec<u8>,
}

/// The page's messages. One that cannot be read at all keeps its id, so
/// that the chat can say it is there.
fn archived<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<Archived>, D::Error> {
    #[derive(Deserialize)]
    struct OnlyId {
        #[serde(default, deserialize_with = "text")]
        otid: String,
    }
    let values: Option<Vec<Value>> = Option::deserialize(deserializer)?;
    let read = |value: Value| {
        serde_json::from_value(value.clone()).ok().or_else(|| {
            let OnlyId { otid } = serde_json::from_value(value).ok()?;
            Some(Archived {
                otid,
                ..Archived::default()
            })
        })
    };
    Ok(values
        .unwrap_or_default()
        .into_iter()
        .filter_map(read)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_found(status: u16, text: &str, partial: bool) -> Result<Option<Found>, BackupError> {
        read(status, text, "xfb_backup", partial).map_err(|(error, _)| error)
    }

    #[test]
    fn nothing_may_be_sent_to_meta() {
        const { assert!(!LIVE, "turning the backup on needs the owner's agreement") };
        for origin in [
            "https://www.facebook.com/",
            "https://127.0.0.1.example.org/",
        ] {
            assert!(!may_send(&url::Url::parse(origin).expect("a URL")));
        }
    }

    #[test]
    fn reads_a_backup_and_its_pin() {
        let text = r#"for (;;);{"data":{"xfb_backup":{"id":71,"encryption_management_delegator_id":null,
            "new_field":{"a":[1]},"virtual_devices":[{"device_type":"HSM","client_generated_id":"1"},
            {"device_type":"HSM","client_generated_id":"2"},{"device_type":"RECOVERY_CODE"}]}}}"#
            .replace('\n', "");
        let found = read_found(200, &text, false)
            .expect("reads")
            .expect("is there");
        assert_eq!((found.id.as_str(), found.pin_id()), ("71", Some("2")));
        assert_eq!(found.owner("9"), "9");
        let delegated = r#"{"data":{"xfb_backup":{"id":"71","encryption_management_delegator_id":"8","virtual_devices":null}}}"#;
        let found = read_found(200, delegated, false)
            .expect("reads")
            .expect("is there");
        assert_eq!((found.owner("9"), found.pin_id()), ("8", None));
    }

    #[test]
    fn tells_errors_apart() {
        assert!(matches!(
            read_found(200, r#"{"data":{"xfb_backup":null}}"#, false),
            Ok(None)
        ));
        let beside = r#"{"data":{"xfb_backup":{"id":"1"}},"errors":[{"message":"secret 100099"}]}"#;
        assert!(matches!(read_found(200, beside, true), Ok(Some(_))));
        for (status, text, expected) in [
            (200, beside, BackupError::Refused),
            (
                200,
                r#"{"data":{"xfb_backup":null},"errors":[{}]}"#,
                BackupError::Refused,
            ),
            (
                200,
                r#"{"error":1357001,"errorSummary":"x"}"#,
                BackupError::LoggedOut,
            ),
            (200, r#"{"error":1357004}"#, BackupError::Refused),
            (200, r#"{"data":{}}"#, BackupError::Answer),
            (200, r#"{"data":{"xfb_backup":"x"}}"#, BackupError::Answer),
            (200, "<html>", BackupError::Answer),
            (302, "", BackupError::LoggedOut),
            (500, "", BackupError::Network),
            (400, "", BackupError::Refused),
        ] {
            assert_eq!(
                read_found(status, text, false).err(),
                Some(expected),
                "{status} {text}"
            );
        }
    }

    #[test]
    fn attempts_count_only_when_the_vault_says_them() {
        let attempts = |value: Value| {
            let init: VaultInit =
                serde_json::from_value(json!({ "attempts_remaining": value })).expect("reads");
            init.attempts()
        };
        assert_eq!(attempts(json!(7)), Some(7));
        assert_eq!(attempts(json!("7")), Some(7));
        assert_eq!(attempts(json!(null)), None);
        assert_eq!(attempts(json!(-1)), None);
    }

    #[test]
    fn a_message_that_cannot_be_read_keeps_its_id() {
        let page: Page = serde_json::from_value(json!({
            "encrypted_messages": [
                null,
                { "otid": "5", "protobuf_stanzas": { "top_level_protobuf": {
                    "encrypted_protobuf_stanza": "%%" } } },
                { "otid": "6", "echo_document": { "echo_document_string": "AAAA" } },
            ],
            "minos_decryption_keys": [{ "id": "1", "keys": {} }, { "id": "2", "keys": null }],
            "message_range_info": {
                "has_more_before": true, "next_message_timestamp_ms_before": "17" },
        }))
        .expect("reads");
        let ids: Vec<&str> = page
            .encrypted_messages
            .iter()
            .map(|m| m.otid.as_str())
            .collect();
        assert_eq!(ids, ["5", "6"]);
        assert!(page
            .encrypted_messages
            .iter()
            .all(|m| m.protobuf_stanzas.is_none()));
        assert_eq!(page.minos_decryption_keys.len(), 1);
        let range = page.message_range_info.expect("a range");
        assert_eq!(range.next_message_timestamp_ms_before, Some(17));
    }

    #[test]
    fn base64_comes_in_both_alphabets() {
        for text in ["-_8=", "-_8", "+/8=", "+/8"] {
            assert_eq!(
                from_base64(text).as_deref(),
                Some(&[0xfb, 0xff][..]),
                "{text}"
            );
        }
        assert_eq!(from_base64("%"), None);
    }

    #[test]
    fn the_log_takes_only_codes() {
        assert_eq!(code("INVALID_EPOCH"), "INVALID_EPOCH");
        for other in ["", "user 100099", "100099", "a"] {
            assert_eq!(code(other), "an unknown code");
        }
    }
}
