//! Registering this client's encrypted-chat device, as the web client does
//! once per browser: the device's Signal identity and signed pre-key go to
//! `reg-e2ee.facebook.com`, authorised by the account's crypto auth token
//! (CAT); the answer is the device's number.

use base64::Engine;
use crm_chat_chrome_net::wreq;
use serde::{Deserialize, Serialize};

use super::store::DeviceState;
use crate::bootstrap::CryptoAuthToken;
use crate::meta::graphql::{GraphQl, Operation};
use crate::meta::http::{Body, Fetch, Http};
use crate::Error;

const REGISTRATION: &str = "https://reg-e2ee.facebook.com/v2/fb_register_v2";

/// The web client's `MAWCatQuery`.
pub const CAT_QUERY: Operation = Operation {
    name: "MAWCatQuery",
    doc_id: "29559957360285299",
};

#[derive(Deserialize)]
struct CatData {
    secure_message_over_wa_cat_query: Option<CryptoAuthToken>,
}

#[derive(Serialize)]
struct NoVariables {}

/// A fresh crypto auth token.
pub async fn fetch_cat(graphql: &GraphQl) -> Result<CryptoAuthToken, Error> {
    let data: CatData = graphql.query(&CAT_QUERY, &NoVariables {}).await?;
    data.secure_message_over_wa_cat_query
        .ok_or_else(|| Error::Protocol("MAWCatQuery returned no token".to_owned()))
}

#[derive(Debug, Deserialize)]
struct RegistrationResponse {
    status: serde_json::Value,
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    wa_device_id: Option<u32>,
}

/// The web client's version string (`302.0.<server revision>`).
pub fn app_version(revision: i64) -> String {
    format!("302.0.{revision}")
}

/// Registers the device and returns its number.
pub async fn register(
    http: &Http,
    device: &DeviceState,
    cat: &CryptoAuthToken,
    app_id: &str,
    revision: i64,
) -> Result<u32, Error> {
    let b64 = |bytes: &[u8]| base64::engine::general_purpose::STANDARD.encode(bytes);
    let identity = device
        .identity
        .as_ref()
        .ok_or_else(|| Error::Session("the device has no identity key".to_owned()))?;
    let signed = device
        .signed_pre_key
        .as_ref()
        .ok_or_else(|| Error::Session("the device has no signed pre-key".to_owned()))?;
    let form = vec![
        ("fbid", device.user_id.clone()),
        ("fb_cat", cat.encrypted_serialized_cat.clone()),
        ("app_id", app_id.to_owned()),
        ("device_id", device.device_uuid.clone()),
        ("e_regid", b64(&device.registration_id.to_be_bytes())),
        ("e_keytype", b64(&[5])),
        ("e_ident", b64(&identity.public)),
        ("e_skey_id", b64(&signed.id.to_be_bytes()[1..])),
        ("e_skey_val", b64(&signed.key.public)),
        ("e_skey_sig", b64(&signed.signature)),
        (
            "debug_info",
            format!("appVersion:{}", app_version(revision)),
        ),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v))
    .collect();
    let response = http
        .send(
            wreq::Method::POST,
            url::Url::parse(REGISTRATION).expect("a fixed URL parses"),
            Fetch::CrossOrigin,
            &[],
            Some(Body::Form(form)),
        )
        .await?;
    let answer: RegistrationResponse = serde_json::from_slice(&response.body).map_err(|e| {
        Error::Protocol(format!(
            "device registration answered HTTP {}: {e}: {}",
            response.status,
            String::from_utf8_lossy(&response.body)
        ))
    })?;
    let ok = answer.status.as_i64() == Some(200) || answer.status.as_str() == Some("200");
    match (ok, answer.wa_device_id) {
        (true, Some(id)) => Ok(id),
        _ => Err(Error::Protocol(format!(
            "device registration failed: status {}, {}",
            answer.status,
            answer.message.unwrap_or_default()
        ))),
    }
}
