//! Google's relay between this app and the phone, as Messages for web talks
//! to it.

use std::sync::Arc;
use std::time::Duration;

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use crm_chat_chrome_net::wreq::{Client, RequestBuilder, Response, StatusCode};
use crm_chat_core::WebPushAddress;
use crm_chat_network::browser::{
    chrome_user_agent, client_hints, ChromeBrand, Platform, CHROME_MAJOR,
};
use crm_chat_network::{Error, Result};
use crm_chat_web_session::{Ask, Browser};
use prost::Message;
use serde_json::{json, Value};

use crate::check::Proof;
use crate::crypto;
use crate::pblite::{self, message};
use crate::session::{now, Session, NETWORK};
use crate::wire;

/// The key Messages for web carries in its page: it names that web app to
/// Google's API and is the same for everyone. It is no one's secret.
pub(crate) const WEB_APP_KEY: &str = "AIzaSyCA4RsOZUFrm9whhtGosPlJLmVPnfSHKz8";
pub(crate) const SITE: &str = "https://messages.google.com";
const SERVICE: &str = "/$rpc/google.internal.communications.instantmessaging.v1.";
/// The web client's version when its page does not say.
const VERSION: (i32, i32, i32) = (2026, 9, 2);
const ANSWER_WAIT: Duration = Duration::from_secs(60);
const TRIES: u32 = 3;
/// How long the phone may find a pairing's messages, in microseconds.
const PAIRING_KEPT: i64 = 300_000_000;

/// What a renewal of the login says of the account's pushes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pushes {
    /// Nothing: they go where they went.
    Same,
    To(WebPushAddress),
    /// Nowhere.
    Off,
}

impl Pushes {
    /// The field of the renewal that says it.
    fn pblite(&self) -> (usize, Value) {
        let address = match self {
            Self::Same => return (9, json!([])),
            Self::To(address) => json!([
                "messages_web",
                address.endpoint,
                address.p256dh,
                address.auth
            ]),
            Self::Off => json!([]),
        };
        (23, message([(1, json!(3)), (102, address)]))
    }
}

/// How a request to the relay failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failed {
    /// The relay does not know this login, or not this token of it: Google's
    /// code, or HTTP's status where it gave none.
    Unknown(u16),
    /// The same of one request, with a login that Google has just renewed.
    Refused(u16),
    /// Google wants the result of the check its own page runs (code 49), and
    /// had none, or not one it takes. In words, for the person.
    Proof(String),
    /// Google does not let this account pair.
    NotAllowed,
    /// Anything else, in words.
    Other(String),
}

impl From<Failed> for Error {
    fn from(failed: Failed) -> Self {
        match failed {
            Failed::Unknown(_) => Error::new("This device is not paired with the phone any more"),
            Failed::Refused(code) => Error::new(format!("Google refused this (code {code}), though this device is still paired. Nothing was sent. Try again in a few minutes")),
            Failed::NotAllowed => Error::new(NOT_ALLOWED),
            Failed::Proof(why) | Failed::Other(why) => Error::new(why),
        }
    }
}

/// What an answer of another kind is called, before its status.
const ANSWERED: &str = "Google Messages answered with an error (";

impl Failed {
    /// Google's code: gRPC's, 49 for the check's result, or HTTP's status
    /// where it gave none.
    pub fn code(&self) -> Option<u16> {
        match self {
            Self::Proof(_) => Some(49),
            Self::NotAllowed => Some(7),
            Self::Unknown(code) | Self::Refused(code) => Some(*code),
            Self::Other(why) => why.strip_prefix(ANSWERED)?.strip_suffix(')')?.parse().ok(),
        }
    }
}

const PROOF: &str = "Google asked for the result of its own page's check (code 49)";
const NOT_ALLOWED: &str = "Google does not let this Google account use Messages on a computer. A work or school account, or a child's, may need its administrator or parent";

fn unreachable(error: impl std::fmt::Display) -> Failed {
    Failed::Other(format!("Google Messages could not be reached: {error}"))
}

/// Where the relay is; the tests have their own.
#[derive(Debug, Clone)]
pub struct Hosts {
    pub pairing: String,
    pub messaging: String,
    pub site: String,
    pub accounts: String,
}

impl Default for Hosts {
    fn default() -> Self {
        Self {
            pairing: "https://instantmessaging-pa.googleapis.com".to_owned(),
            messaging: "https://instantmessaging-pa.clients6.google.com".to_owned(),
            site: SITE.to_owned(),
            accounts: "https://accounts.google.com".to_owned(),
        }
    }
}

#[derive(Clone)]
pub struct Relay {
    http: Client,
    hosts: Hosts,
    user_agent: String,
    platform: Platform,
    version: wire::Version,
    /// The browser the Google account logged in with, and its cookies: the
    /// relay's calls go out as it.
    google: Arc<Browser>,
}

/// A phone, or another computer, the account has Google Messages on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Registration {
    pub id: String,
    /// 1 and 4 are phones.
    pub kind: i64,
    /// Unix microseconds.
    pub seen: i64,
    pub pairing: wire::PairingState,
}

/// What the relay answers a Google account that introduces itself.
#[derive(Debug, Clone, Default)]
pub struct SignedIn {
    pub browser: crate::session::Device,
    pub registrations: Vec<Registration>,
    pub token: Vec<u8>,
    pub token_life: i64,
}

/// What Messages for web is told as it opens.
#[derive(Debug, Clone, Default)]
pub struct Config {
    client: String,
    /// The Google accounts the browser is logged in to.
    pub accounts: Vec<String>,
}

/// A random UUID, as the web client names its requests.
pub fn new_id() -> String {
    uuid_of(crypto::random())
}

/// A version 4 UUID of these bytes.
pub fn uuid_of(mut bytes: [u8; 16]) -> String {
    bytes[6] = bytes[6] & 0x0f | 0x40;
    bytes[8] = bytes[8] & 0x3f | 0x80;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    [
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..],
    ]
    .join("-")
}

impl Relay {
    /// As the browser the Google account logged in with.
    pub fn new(hosts: Hosts, google: Arc<Browser>) -> Result<Self> {
        let platform = if cfg!(target_os = "windows") {
            Platform::Windows
        } else if cfg!(target_os = "macos") {
            Platform::MacOs
        } else {
            Platform::Linux
        };
        let http = crm_chat_chrome_net::client_builder(&chrome_user_agent(CHROME_MAJOR, platform))
            .connect_timeout(Duration::from_secs(20))
            .build()
            .map_err(|error| Error::new(format!("No connection can be made: {error}")))?;
        let user_agent = google.session().browser.user_agent.clone();
        let (year, month, day) = VERSION;
        Ok(Self {
            http,
            hosts,
            user_agent,
            platform,
            version: version(year, month, day),
            google,
        })
    }

    pub fn google(&self) -> &Arc<Browser> {
        &self.google
    }

    /// Takes over the web client's current version, when its page gives it,
    /// and answers what else that says.
    pub async fn learn_version(&mut self) -> Config {
        let config = self.config().await.unwrap_or_default();
        if let Some(found) = version_in(&config.client) {
            self.version = found;
        }
        config
    }

    async fn config(&self) -> Option<Config> {
        let url = format!("{}/web/config", self.hosts.site);
        let ask = Ask::get(url.parse().ok()?)
            .header("accept", "*/*")
            .header("referer", format!("{SITE}/"))
            .header("x-goog-api-key", WEB_APP_KEY)
            .wait(Some(Duration::from_secs(10)));
        let answer = self.google.send(ask).await.ok()?;
        if !answer.status().is_success() {
            return None;
        }
        let body = answer.bytes().await.ok()?;
        Some(match serde_json::from_slice::<Value>(&body) {
            Ok(value) => Config {
                client: pblite::read_text(pblite::at(&value, &[1])),
                accounts: addresses(&value),
            },
            Err(_) => Config {
                client: wire::Config::decode(&body[..]).ok()?.client,
                accounts: Vec::new(),
            },
        })
    }

    fn headers(&self, request: RequestBuilder) -> RequestBuilder {
        let mut request = request.header("user-agent", &self.user_agent);
        for (name, value) in client_hints(&self.user_agent, ChromeBrand::GoogleChrome) {
            request = request.header(name, value);
        }
        request
            .header("accept", "*/*")
            .header("sec-fetch-site", "cross-site")
            .header("sec-fetch-mode", "cors")
            .header("sec-fetch-dest", "empty")
            .header("referer", format!("{SITE}/"))
            .header("accept-language", "en-US,en;q=0.9")
            .header("origin", SITE)
    }

    /// A call in Google's JSON form, as whoever is logged in; `wait` is for
    /// the whole answer.
    async fn post(
        &self,
        url: &str,
        body: Vec<u8>,
        wait: Option<Duration>,
    ) -> Result<Response, Failed> {
        const KIND: &str = "application/json+protobuf";
        let url: url::Url = url.parse().map_err(unreachable)?;
        let proof = self
            .google
            .session()
            .get(&url, "SAPISID")
            .map(|secret| crypto::cookie_proof(secret, now() / 1000, SITE));
        let mut ask = Ask::post(url, body)
            .header("accept", "*/*")
            .header("content-type", KIND)
            .header("origin", SITE)
            .header("referer", format!("{SITE}/"))
            .header("sec-fetch-dest", "empty")
            .header("sec-fetch-mode", "cors")
            .header("sec-fetch-site", "same-site")
            .header("x-goog-api-key", WEB_APP_KEY)
            .header("x-user-agent", "grpc-web-javascript/0.1")
            .wait(wait);
        if let Some(proof) = proof {
            ask = ask.header("authorization", proof);
        }
        self.google.send(ask).await.map_err(unreachable)
    }

    /// `what` was asked, for the log.
    async fn sound(&self, what: &str, answer: Response) -> Result<Response, Failed> {
        if answer.status().is_success() {
            return Ok(answer);
        }
        let status = answer.status();
        let body = answer.bytes().await.unwrap_or_default();
        let (code, detail) = codes(&body);
        tracing::warn!(
            "Google refused {what}: HTTP {}, code {code}, detail {detail}",
            status.as_u16()
        );
        Err(google_error(status, &body))
    }

    /// A call in Google's JSON form. Tried again when the relay itself had
    /// trouble: it knows a repeated request by its id.
    async fn json(&self, service: &str, body: &Value) -> Result<Value, Failed> {
        let url = format!("{}{SERVICE}{service}", self.hosts.messaging);
        let body = body.to_string().into_bytes();
        let mut trouble = None;
        for attempt in 1.. {
            let answer = self.post(&url, body.clone(), Some(ANSWER_WAIT)).await?;
            if answer.status().is_server_error() && attempt < TRIES {
                trouble = Some(answer.status().as_u16());
                tokio::time::sleep(Duration::from_secs(attempt.into())).await;
                continue;
            }
            let answer = match (self.sound(service, answer).await, trouble) {
                // The try before this one may have gone through: nobody is
                // to take it for refused, and send it anew.
                (Err(Failed::Unknown(_)), Some(status)) => {
                    return Err(Failed::Other(format!("{ANSWERED}{status})")));
                }
                (answer, _) => answer?,
            };
            let body = answer.bytes().await.map_err(unreachable)?;
            return Ok(serde_json::from_slice(&body).unwrap_or(Value::Null));
        }
        std::unreachable!("the loop answers");
    }

    fn auth(&self, session: &Session) -> wire::Auth {
        wire::Auth {
            request: new_id(),
            network: NETWORK.to_owned(),
            token: session.token.clone(),
            version: Some(self.version.clone()),
        }
    }

    fn version_json(&self) -> Value {
        let version = &self.version;
        message([
            (3, json!(version.year)),
            (4, json!(version.month)),
            (5, json!(version.day)),
            (7, json!(version.major)),
            (9, json!(version.minor)),
        ])
    }

    fn auth_json(&self, session: &Session, request: &str) -> Value {
        message([
            (1, json!(request)),
            (3, json!(NETWORK)),
            (6, pblite::bytes(&session.token)),
            (7, self.version_json()),
        ])
    }

    // Pairing.

    /// How the phone lists this computer: as a web page, or `beside` one, as
    /// a tablet.
    pub fn describe(&self, beside: bool) -> wire::Browser {
        let system = match self.platform {
            Platform::Windows => "Windows",
            Platform::MacOs => "macOS",
            _ => "Linux",
        };
        wire::Browser {
            user_agent: self.user_agent.clone(),
            // Chrome, or another.
            browser: if self.user_agent.contains("Chrome/") {
                2
            } else {
                1
            },
            system: system.to_owned(),
            tablet: beside,
            device: if beside { 2 } else { 1 },
        }
    }

    /// Renews the login, proving with the pairing's key whose it is. `proof`
    /// is for a relay that asked for one; it names the computer then, as at
    /// its registration.
    pub async fn renew(
        &self,
        session: &Session,
        proof: Option<&Proof>,
        pushes: &Pushes,
    ) -> Result<(Vec<u8>, i64), Failed> {
        let what = pushes.pblite();
        let about = match proof {
            Some(proof) => message([
                (1, json!([3, session.account.device])),
                what,
                (39, proof.pblite()),
            ]),
            None => message([what]),
        };
        let request = new_id();
        let micros = now() * 1000;
        let body = message([
            (1, self.auth_json(session, &request)),
            (2, session.browser.pblite()),
            (3, json!(micros.to_string())),
            (4, pblite::bytes(&session.renewal.sign(&request, micros))),
            (13, about),
            (16, json!(2)),
        ]);
        let answer = self.json("Registration/RegisterRefresh", &body).await?;
        let token = pblite::read_bytes(pblite::at(&answer, &[2, 1]));
        if token.is_empty() {
            return Err(Failed::Other("Google did not renew the login".to_owned()));
        }
        Ok((token, pblite::read_int(pblite::at(&answer, &[2, 2]))))
    }

    /// Introduces a computer of the Google account to the relay: the
    /// account's phones, and with `key` a login of its own, for which Google
    /// may want `proof`. `device` is a name this app made up for itself.
    pub async fn sign_in(
        &self,
        device: &str,
        key: Option<Vec<u8>>,
        proof: Option<&Proof>,
    ) -> Result<SignedIn, Failed> {
        let mode = if key.is_some() { Value::Null } else { json!(1) };
        let key = key.map_or(Value::Null, |key| {
            pblite::bytes(&wire::RenewalKey { key }.encode_to_vec())
        });
        let auth = message([
            (1, json!(new_id())),
            (3, json!(NETWORK)),
            (7, self.version_json()),
        ]);
        let body = message([
            (1, auth),
            (
                2,
                message([
                    (1, json!([3, device])),
                    (36, key),
                    (39, proof.map_or(Value::Null, Proof::pblite)),
                ]),
            ),
            (3, mode),
            (4, json!(NETWORK)),
        ]);
        let answer = self.json("Registration/SignInGaia", &body).await?;
        Ok(signed_in(&answer))
    }

    // Messaging.

    /// Opens the long poll everything arrives on. `id` is the same for all
    /// polls of one run.
    pub async fn listen(&self, session: &Session, id: &str) -> Result<Response, Failed> {
        let url = format!("{}{SERVICE}Messaging/ReceiveMessages", self.hosts.messaging);
        let body = message([
            (1, self.auth_json(session, id)),
            (4, message([(2, json!([]))])),
        ]);
        let answer = self.post(&url, body.to_string().into_bytes(), None).await?;
        self.sound("ReceiveMessages", answer).await
    }

    /// Hands the phone a request.
    pub async fn request(
        &self,
        session: &Session,
        request: &wire::Request,
        first_list: bool,
    ) -> Result<(), Failed> {
        // Asking for updates is not kept for a phone that is away.
        let keep = if request.action == wire::Action::Updates as i32 {
            Value::Null
        } else {
            json!(session.token_life.to_string())
        };
        let kind = if first_list { 16 } else { 2 };
        self.hand(session, request, kind, keep).await
    }

    /// Hands the phone a message of a pairing.
    pub async fn pair(&self, session: &Session, request: &wire::Request) -> Result<(), Failed> {
        // As Google's client sorts them.
        let kind = if request.action == wire::Action::PairLast as i32 {
            2
        } else {
            20
        };
        let keep = json!(PAIRING_KEPT.to_string());
        self.hand(session, request, kind, keep).await
    }

    async fn hand(
        &self,
        session: &Session,
        request: &wire::Request,
        kind: i32,
        keep: Value,
    ) -> Result<(), Failed> {
        // Of several phones of one account, this one.
        let to = pblite::bytes(session.account.registration.as_bytes());
        // The phone is known by its registration there, not by a network.
        let auth = message([
            (1, json!(request.id)),
            (6, pblite::bytes(&session.token)),
            (7, self.version_json()),
        ]);
        let body = message([
            (1, session.phone.pblite()),
            (
                2,
                message([
                    (1, json!(request.id)),
                    (2, json!(19)),
                    (12, pblite::bytes(&request.encode_to_vec())),
                    (23, json!([[], kind])),
                ]),
            ),
            (3, auth),
            (5, keep),
            (9, json!([to])),
        ]);
        self.json("Messaging/SendMessage", &body).await.map(drop)
    }

    /// Tells the relay what arrived, so it does not come again.
    pub async fn acknowledge(&self, session: &Session, ids: &[String]) -> Result<(), Failed> {
        let taken: Vec<Value> = ids
            .iter()
            .map(|id| json!([id, session.browser.pblite()]))
            .collect();
        let body = message([
            (1, self.auth_json(session, &new_id())),
            (2, json!([])),
            (4, json!(taken)),
        ]);
        self.json("Messaging/AckMessages", &body).await.map(drop)
    }

    // Files.

    fn upload(&self, url: String, length: usize, mime: &str, command: &str) -> RequestBuilder {
        self.headers(self.http.post(url))
            .header(
                "content-type",
                "application/x-www-form-urlencoded;charset=UTF-8",
            )
            .header("x-goog-upload-header-content-length", length.to_string())
            .header("x-goog-upload-header-content-type", mime)
            .header("x-goog-upload-command", command)
    }

    /// Leaves an encrypted file with the relay for the phone to fetch.
    pub async fn put_file(
        &self,
        session: &Session,
        sealed: Vec<u8>,
        mime: &str,
    ) -> Result<String, Failed> {
        let start = wire::StartUpload {
            kind: 1,
            auth: Some(self.auth(session)),
            phone: Some(session.phone.wire()),
        };
        let length = sealed.len();
        let url = format!("{}/upload", self.hosts.pairing);
        let answer = self
            .upload(url, length, mime, "start")
            .header("x-goog-upload-protocol", "resumable")
            .body(BASE64.encode(start.encode_to_vec()))
            .timeout(ANSWER_WAIT)
            .send()
            .await
            .map_err(unreachable)?;
        let answer = checked("an upload", answer)?;
        let refused = || Failed::Other("Google did not take the file".to_owned());
        let url = answer
            .headers()
            .get("x-goog-upload-url")
            .and_then(|url| url.to_str().ok())
            .ok_or_else(refused)?
            .to_owned();
        let answer = self
            .upload(url, length, mime, "upload, finalize")
            .header("x-goog-upload-offset", "0")
            .body(sealed)
            .send()
            .await
            .map_err(unreachable)?;
        let answer = checked("a file", answer)?;
        let body = answer.bytes().await.map_err(unreachable)?;
        // Protobuf, sometimes as base64.
        let body = BASE64.decode(&body).unwrap_or_else(|_| body.to_vec());
        wire::Uploaded::decode(&body[..])
            .ok()
            .and_then(|uploaded| uploaded.file)
            .map(|file| file.id)
            .filter(|id| !id.is_empty())
            .ok_or_else(refused)
    }

    pub async fn get_file(&self, session: &Session, id: &str) -> Result<Vec<u8>, Failed> {
        let wanted = wire::Download {
            file: Some(wire::WantedFile {
                id: id.to_owned(),
                encrypted: true,
            }),
            auth: Some(self.auth(session)),
        };
        let answer = self
            .headers(self.http.get(format!("{}/upload", self.hosts.pairing)))
            .header(
                "x-goog-download-metadata",
                BASE64.encode(wanted.encode_to_vec()),
            )
            .send()
            .await
            .map_err(unreachable)?;
        let answer = checked("a download", answer)?;
        let body = answer.bytes().await.map_err(unreachable)?;
        Ok(body.to_vec())
    }
}

/// Whether `text` is an e-mail address. Anything looser would take a word
/// with an `@` for a second account, and refuse the login.
fn is_address(text: &str) -> bool {
    !text.contains([' ', '/', ':', ','])
        && text.split_once('@').is_some_and(|(name, host)| {
            !name.is_empty() && !host.contains('@') && host.trim_matches('.').contains('.')
        })
}

/// The addresses of the accounts in the web client's configuration: of the
/// one in use, and of all the browser has.
fn addresses(config: &Value) -> Vec<String> {
    fn collect(value: &Value, found: &mut Vec<String>) {
        match value {
            Value::String(text) if is_address(text) => {
                let address = text.to_lowercase();
                if !found.contains(&address) {
                    found.push(address);
                }
            }
            Value::Array(items) => items.iter().for_each(|item| collect(item, found)),
            _ => {}
        }
    }
    let mut found = Vec::new();
    collect(pblite::at(config, &[5, 2]), &mut found);
    collect(pblite::at(config, &[6]), &mut found);
    found
}

/// A registration's id: a UUID's text, as bytes.
fn registration_id(value: &Value) -> String {
    String::from_utf8(pblite::read_bytes(value))
        .ok()
        .filter(|id| id.len() == 36)
        .unwrap_or_else(|| pblite::read_text(value))
}

fn signed_in(answer: &Value) -> SignedIn {
    let device = pblite::at(answer, &[3, 1, 1]);
    let list = |at| {
        pblite::at(answer, &[3, at])
            .as_array()
            .into_iter()
            .flatten()
    };
    let mut registrations: Vec<Registration> = list(3)
        .map(|one| Registration {
            id: registration_id(pblite::at(one, &[1])),
            kind: pblite::read_int(pblite::at(one, &[3])),
            seen: pblite::read_int(pblite::at(one, &[7])),
            pairing: wire::PairingState::decode(&pblite::read_bytes(pblite::at(one, &[8]))[..])
                .unwrap_or_default(),
        })
        .filter(|one| !one.id.is_empty())
        .collect();
    // The devices again, by the number each has for pairing (1: a phone to
    // pair with). A phone's may be here alone, or its time be missing above.
    for one in list(2) {
        let id = registration_id(pblite::at(one, &[1]));
        let number = u64::try_from(pblite::read_int(pblite::at(one, &[7]))).unwrap_or(0);
        if let Some(known) = registrations.iter_mut().find(|known| known.id == id) {
            if known.pairing.since == 0 {
                known.pairing.since = number;
            }
        } else if !id.is_empty() && pblite::read_int(pblite::at(one, &[4])) == 1 {
            registrations.push(Registration {
                id,
                kind: 1,
                seen: 0,
                pairing: wire::PairingState {
                    on: true,
                    since: number.max(1),
                },
            });
        }
    }
    SignedIn {
        browser: crate::session::Device {
            user: pblite::read_int(pblite::at(device, &[1])),
            source: pblite::read_text(pblite::at(device, &[2])),
            network: pblite::read_text(pblite::at(device, &[3])),
        },
        registrations,
        token: pblite::read_bytes(pblite::at(answer, &[4, 1])),
        token_life: pblite::read_int(pblite::at(answer, &[4, 2])),
    }
}

/// The numbers in what Google says when it refuses: `[code, words,
/// details]`, the code one of gRPC's, and Tachyon's own among the details; 0
/// where it gives none.
fn codes(body: &[u8]) -> (i64, i64) {
    let said: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let details = pblite::at(&said, &[3]).as_array().into_iter().flatten();
    let own = details
        .filter(|detail| pblite::read_text(pblite::at(detail, &[1])).ends_with("TachyonError"))
        .map(|detail| pblite::read_int(pblite::at(detail, &[2, 1])));
    (
        pblite::read_int(pblite::at(&said, &[1])),
        own.max_by_key(|own| (*own == 49, *own)).unwrap_or(0),
    )
}

fn google_error(status: StatusCode, body: &[u8]) -> Failed {
    match codes(body) {
        (_, 49) => Failed::Proof(PROOF.to_owned()),
        (7, _) => Failed::NotAllowed,
        (5, _) => Failed::Unknown(5),
        (16, _) => Failed::Unknown(16),
        _ => match status {
            StatusCode::UNAUTHORIZED | StatusCode::NOT_FOUND => Failed::Unknown(status.as_u16()),
            StatusCode::FORBIDDEN => Failed::NotAllowed,
            _ => Failed::Other(format!("{ANSWERED}{})", status.as_u16())),
        },
    }
}

/// `what` was asked, for the log.
fn checked(what: &str, answer: Response) -> Result<Response, Failed> {
    let status = answer.status();
    if status.is_success() {
        return Ok(answer);
    }
    tracing::warn!("Google refused {what}: HTTP {}", status.as_u16());
    if matches!(
        status,
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN | StatusCode::NOT_FOUND
    ) {
        return Err(Failed::Unknown(status.as_u16()));
    }
    Err(Failed::Other(format!("{ANSWERED}{})", status.as_u16())))
}

fn version(year: i32, month: i32, day: i32) -> wire::Version {
    wire::Version {
        year,
        month,
        day,
        major: 4,
        minor: 6,
    }
}

/// The date in a client version like `messages.web.frontend-20260902.08_p0`.
fn version_in(name: &str) -> Option<wire::Version> {
    let date = name
        .split(|c: char| !c.is_ascii_digit())
        .find(|digits| digits.len() == 8)?;
    let (year, month, day) = (
        date[..4].parse().ok()?,
        date[4..6].parse().ok()?,
        date[6..].parse().ok()?,
    );
    let sound =
        (2024..2100).contains(&year) && (1..=12).contains(&month) && (1..=31).contains(&day);
    sound.then(|| version(year, month, day))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_web_clients_version_is_its_date() {
        let found = version_in("messages.web.frontend-20270103.08_p0").unwrap();
        assert_eq!((found.year, found.month, found.day), (2027, 1, 3));
        assert_eq!((found.major, found.minor), (4, 6));
        assert_eq!(version_in("messages.web.frontend"), None);
        assert_eq!(version_in("x-20261399"), None);
    }

    #[test]
    fn googles_refusals_are_told_apart() {
        let said = |status: u16, body: &str| {
            google_error(StatusCode::from_u16(status).unwrap(), body.as_bytes())
        };
        let proof = r#"[7,"denied",[["type.googleapis.com/x.TachyonError",[49]]]]"#;
        assert_eq!(said(403, proof), Failed::Proof(PROOF.to_owned()));
        let other = r#"[7,"denied",[["type.googleapis.com/x.TachyonError",[3]]]]"#;
        assert_eq!(said(403, other), Failed::NotAllowed);
        assert_eq!(said(401, r#"[16,"who?"]"#), Failed::Unknown(16));
        assert_eq!(said(404, "<html>"), Failed::Unknown(404));
        assert!(matches!(said(429, ""), Failed::Other(why) if why.contains("429")));
        let codes = [said(403, proof), said(403, other), said(429, "")].map(|no| no.code());
        assert_eq!(codes, [Some(49), Some(7), Some(429)]);
        assert_eq!(unreachable("no route").code(), None);
    }

    #[test]
    fn the_accounts_of_the_window_are_read() {
        let config = json!([
            "v",
            null,
            null,
            null,
            [null, "A@example.org"],
            [["a@example.org"]]
        ]);
        assert_eq!(addresses(&config), ["a@example.org"]);
        let config = json!([
            "v",
            null,
            null,
            null,
            [null, "a@example.org"],
            [["a@example.org"], ["b@example.org"]]
        ]);
        assert_eq!(addresses(&config).len(), 2);
        assert!(addresses(&json!(["v"])).is_empty());
        // What only has an @ in it is not another account.
        let config = json!([
            "v",
            null,
            null,
            null,
            [null, "a@example.org", "0"],
            [["a@example.org", "@ann", "x@2", "https://a@example.org"]]
        ]);
        assert_eq!(addresses(&config), ["a@example.org"]);
    }

    #[test]
    fn ids_are_random_uuids() {
        assert_eq!(uuid_of([0xff; 16]), "ffffffff-ffff-4fff-bfff-ffffffffffff");
        assert_ne!(new_id(), new_id());
    }
}
