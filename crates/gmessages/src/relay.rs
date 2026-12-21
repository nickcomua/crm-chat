//! Google's relay between this app and the phone, as Messages for web talks
//! to it.

use std::sync::Arc;
use std::time::Duration;

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use crm_chat_chrome_net::wreq::{Client, RequestBuilder, Response, StatusCode};
use crm_chat_network::browser::{
    chrome_user_agent, client_hints, ChromeBrand, Platform, CHROME_MAJOR,
};
use crm_chat_network::{Error, Result};
use crm_chat_web_session::{Ask, Browser};
use prost::Message;
use serde_json::{json, Value};

use crate::crypto;
use crate::pblite::{self, message};
use crate::session::{now, Session, BY_ACCOUNT};
use crate::wire;

/// The key Messages for web carries in its page: it names that web app to
/// Google's API and is the same for everyone. It is no one's secret.
pub(crate) const WEB_APP_KEY: &str = "AIzaSyCA4RsOZUFrm9whhtGosPlJLmVPnfSHKz8";
pub(crate) const SITE: &str = "https://messages.google.com";
const SERVICE: &str = "/$rpc/google.internal.communications.instantmessaging.v1.";
/// The network a QR pairing is on.
const PAIRED_BY_CODE: &str = "Bugle";
/// Where the phone's camera is sent; the pairing follows the `#`.
const CODE: &str = "https://support.google.com/messages/?p=web_computer#?c=";
/// The web client's version when its page does not say.
const VERSION: (i32, i32, i32) = (2026, 9, 2);
const ANSWER_WAIT: Duration = Duration::from_secs(60);
const TRIES: u32 = 3;
/// How long the phone may find a pairing's messages, in microseconds.
const PAIRING_KEPT: i64 = 300_000_000;

/// How a request to the relay failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failed {
    /// The relay does not know this login any more.
    Unknown,
    /// Google wants a proof only its own web page can give.
    Proof,
    /// Google does not let this account pair.
    NotAllowed,
    /// Anything else, in words.
    Other(String),
}

impl From<Failed> for Error {
    fn from(failed: Failed) -> Self {
        match failed {
            Failed::Unknown => Error::new("This device is not paired with the phone any more"),
            Failed::Proof => Error::new(PROOF),
            Failed::NotAllowed => Error::new(NOT_ALLOWED),
            Failed::Other(why) => Error::new(why),
        }
    }
}

const PROOF: &str = "Google wants a proof here that only its own web page can give (code 49), and this app makes none up. Google Messages cannot be used through this Google account here now";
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
    /// The browser a Google account logged in with, and its cookies: the
    /// relay's calls go out as it.
    google: Option<Arc<Browser>>,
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
    pub fn new(hosts: Hosts) -> Result<Self> {
        let platform = if cfg!(target_os = "windows") {
            Platform::Windows
        } else if cfg!(target_os = "macos") {
            Platform::MacOs
        } else {
            Platform::Linux
        };
        let user_agent = chrome_user_agent(CHROME_MAJOR, platform);
        let http = crm_chat_chrome_net::client_builder(&user_agent)
            .connect_timeout(Duration::from_secs(20))
            .build()
            .map_err(|error| Error::new(format!("No connection can be made: {error}")))?;
        let (year, month, day) = VERSION;
        Ok(Self {
            http,
            hosts,
            user_agent,
            platform,
            version: version(year, month, day),
            google: None,
        })
    }

    /// As the browser a Google account logged in with.
    pub fn with_google(hosts: Hosts, browser: Arc<Browser>) -> Result<Self> {
        let user_agent = browser.session().browser.user_agent.clone();
        Ok(Self {
            user_agent,
            google: Some(browser),
            ..Self::new(hosts)?
        })
    }

    pub fn google(&self) -> Option<&Arc<Browser>> {
        self.google.as_ref()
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
        let wait = Duration::from_secs(10);
        let answer = if let Some(google) = &self.google {
            let ask = Ask::get(url.parse().ok()?)
                .header("accept", "*/*")
                .header("referer", format!("{SITE}/"))
                .header("x-goog-api-key", WEB_APP_KEY)
                .wait(Some(wait));
            google.send(ask).await.ok()?
        } else {
            self.headers(self.http.get(url), "same-origin")
                .header("x-goog-api-key", WEB_APP_KEY)
                .timeout(wait)
                .send()
                .await
                .ok()?
        };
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

    fn headers(&self, request: RequestBuilder, from: &str) -> RequestBuilder {
        let mut request = request.header("user-agent", &self.user_agent);
        for (name, value) in client_hints(&self.user_agent, ChromeBrand::GoogleChrome) {
            request = request.header(name, value);
        }
        request = request
            .header("accept", "*/*")
            .header("sec-fetch-site", from)
            .header("sec-fetch-mode", "cors")
            .header("sec-fetch-dest", "empty")
            .header("referer", format!("{SITE}/"))
            .header("accept-language", "en-US,en;q=0.9");
        if from == "cross-site" {
            request = request.header("origin", SITE);
        }
        request
    }

    fn call(&self, url: String, kind: &str, body: Vec<u8>) -> RequestBuilder {
        self.headers(self.http.post(url), "cross-site")
            .header("content-type", kind)
            .header("x-goog-api-key", WEB_APP_KEY)
            .header("x-user-agent", "grpc-web-javascript/0.1")
            .body(body)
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
        let Some(google) = &self.google else {
            let mut request = self.call(url.to_owned(), KIND, body);
            if let Some(wait) = wait {
                request = request.timeout(wait);
            }
            return tokio::time::timeout(ANSWER_WAIT, request.send())
                .await
                .map_err(|_| Failed::Other("Google Messages does not answer".to_owned()))?
                .map_err(unreachable);
        };
        let url: url::Url = url.parse().map_err(unreachable)?;
        let proof = google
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
        google.send(ask).await.map_err(unreachable)
    }

    async fn sound(&self, answer: Response) -> Result<Response, Failed> {
        if self.google.is_none() || answer.status().is_success() {
            return checked(answer).await;
        }
        let status = answer.status();
        let body = answer.bytes().await.unwrap_or_default();
        Err(google_error(status, &body))
    }

    /// A call of `Pairing`, in protobuf.
    async fn pairing<A: Message + Default>(
        &self,
        method: &str,
        body: &impl Message,
    ) -> Result<A, Failed> {
        let url = format!("{}{SERVICE}Pairing/{method}", self.hosts.pairing);
        let answer = self
            .call(url, "application/x-protobuf", body.encode_to_vec())
            .timeout(ANSWER_WAIT)
            .send()
            .await
            .map_err(unreachable)?;
        let body = checked(answer).await?.bytes().await.map_err(unreachable)?;
        A::decode(&body[..]).map_err(unreachable)
    }

    /// A call in Google's JSON form. Tried again when the relay itself had
    /// trouble: it knows a repeated request by its id.
    async fn json(&self, service: &str, body: &Value) -> Result<Value, Failed> {
        let url = format!("{}{SERVICE}{service}", self.hosts.messaging);
        let body = body.to_string().into_bytes();
        for attempt in 1.. {
            let answer = self.post(&url, body.clone(), Some(ANSWER_WAIT)).await?;
            if answer.status().is_server_error() && attempt < TRIES {
                tokio::time::sleep(Duration::from_secs(attempt.into())).await;
                continue;
            }
            let body = self
                .sound(answer)
                .await?
                .bytes()
                .await
                .map_err(unreachable)?;
            return Ok(serde_json::from_slice(&body).unwrap_or(Value::Null));
        }
        std::unreachable!("the loop answers");
    }

    fn auth(&self, session: &Session, network: &str) -> wire::Auth {
        wire::Auth {
            request: new_id(),
            network: network.to_owned(),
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
        let network = match session.network() {
            "" => Value::Null,
            network => json!(network),
        };
        message([
            (1, json!(request)),
            (3, network),
            (6, pblite::bytes(&session.token)),
            (7, self.version_json()),
        ])
    }

    // Pairing.

    /// How the phone lists this computer.
    pub fn describe(&self) -> wire::Browser {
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
            device: 1,
        }
    }

    /// Introduces this app to the relay. The answer's first code is valid
    /// for its `valid_for`.
    pub async fn register(&self, session: &mut Session) -> Result<wire::Registered> {
        let answer: wire::Registered = self
            .pairing(
                "RegisterPhoneRelay",
                &wire::Register {
                    auth: Some(wire::Auth {
                        token: Vec::new(),
                        ..self.auth(session, PAIRED_BY_CODE)
                    }),
                    browser: Some(self.describe()),
                    keys: Some(wire::KeyData {
                        renewal: Some(wire::PublicKey {
                            kind: 2,
                            key: session.renewal.public()?,
                        }),
                    }),
                },
            )
            .await?;
        let token = answer.token.clone().unwrap_or_default();
        if token.token.is_empty() || answer.pairing.is_empty() {
            return Err(Error::new("Google gave no pairing code. Try again"));
        }
        session.set_token(token.token, token.life);
        Ok(answer)
    }

    pub async fn new_code(&self, session: &Session) -> Result<wire::NewCode> {
        let body = wire::Register {
            auth: Some(self.auth(session, PAIRED_BY_CODE)),
            ..Default::default()
        };
        Ok(self.pairing("RefreshPhoneRelay", &body).await?)
    }

    /// The link a QR code of `pairing` holds: the phone gets the keys from
    /// it, the relay never does.
    pub fn link(session: &Session, pairing: Vec<u8>) -> String {
        let code = wire::Code {
            pairing,
            aes: session.keys.aes.to_vec(),
            hmac: session.keys.hmac.to_vec(),
        };
        format!("{CODE}{}", BASE64.encode(code.encode_to_vec()))
    }

    pub async fn unpair(&self, session: &Session) -> Result<(), Failed> {
        let body = wire::Unpair {
            auth: Some(self.auth(session, "")),
            browser: Some(session.browser.wire()),
        };
        self.pairing::<wire::Empty>("RevokeRelayPairing", &body)
            .await
            .map(drop)
    }

    /// Renews the login, proving with the pairing's key whose it is.
    pub async fn renew(&self, session: &Session) -> Result<(Vec<u8>, i64), Failed> {
        let request = new_id();
        let micros = now() * 1000;
        let body = message([
            (1, self.auth_json(session, &request)),
            (2, session.browser.pblite()),
            (3, json!(micros.to_string())),
            (4, pblite::bytes(&session.renewal.sign(&request, micros))),
            (13, message([(9, json!([]))])),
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
    /// account's phones, and with `key` a login of its own. `device` is a
    /// name this app made up for itself.
    pub async fn sign_in(&self, device: &str, key: Option<Vec<u8>>) -> Result<SignedIn, Failed> {
        let mode = if key.is_some() { Value::Null } else { json!(1) };
        let key = key.map_or(Value::Null, |key| {
            pblite::bytes(&wire::RenewalKey { key }.encode_to_vec())
        });
        let auth = message([
            (1, json!(new_id())),
            (3, json!(BY_ACCOUNT)),
            (7, self.version_json()),
        ]);
        let body = message([
            (1, auth),
            (2, message([(1, json!([3, device])), (36, key)])),
            (3, mode),
            (4, json!(BY_ACCOUNT)),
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
        self.sound(answer).await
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
        let to = session.account.as_ref().map(|account| {
            // Of several phones of one account, this one.
            pblite::bytes(account.registration.as_bytes())
        });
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
            (9, json!(to.into_iter().collect::<Vec<_>>())),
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
        self.headers(self.http.post(url), "cross-site")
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
            auth: Some(self.auth(session, session.network())),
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
        let answer = checked(answer).await?;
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
        let body = checked(answer).await?.bytes().await.map_err(unreachable)?;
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
            auth: Some(self.auth(session, session.network())),
        };
        let answer = self
            .headers(
                self.http.get(format!("{}/upload", self.hosts.pairing)),
                "cross-site",
            )
            .header(
                "x-goog-download-metadata",
                BASE64.encode(wanted.encode_to_vec()),
            )
            .send()
            .await
            .map_err(unreachable)?;
        let body = checked(answer).await?.bytes().await.map_err(unreachable)?;
        Ok(body.to_vec())
    }
}

/// The addresses of the accounts in the web client's configuration: of the
/// one in use, and of all the browser has.
fn addresses(config: &Value) -> Vec<String> {
    fn collect(value: &Value, found: &mut Vec<String>) {
        match value {
            Value::String(text) if text.contains('@') && !text.contains([' ', '/']) => {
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
    let registrations = pblite::at(answer, &[3, 3]).as_array();
    SignedIn {
        browser: crate::session::Device {
            user: pblite::read_int(pblite::at(device, &[1])),
            source: pblite::read_text(pblite::at(device, &[2])),
            network: pblite::read_text(pblite::at(device, &[3])),
        },
        registrations: registrations
            .into_iter()
            .flatten()
            .map(|one| Registration {
                id: registration_id(pblite::at(one, &[1])),
                kind: pblite::read_int(pblite::at(one, &[3])),
                seen: pblite::read_int(pblite::at(one, &[7])),
                pairing: wire::PairingState::decode(&pblite::read_bytes(pblite::at(one, &[8]))[..])
                    .unwrap_or_default(),
            })
            .filter(|one| !one.id.is_empty())
            .collect(),
        token: pblite::read_bytes(pblite::at(answer, &[4, 1])),
        token_life: pblite::read_int(pblite::at(answer, &[4, 2])),
    }
}

/// What Google says when it refuses an account: `[code, words, details]`,
/// the code one of gRPC's.
fn google_error(status: StatusCode, body: &[u8]) -> Failed {
    let said: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let details = pblite::at(&said, &[3]).as_array().into_iter().flatten();
    let proof = details
        .filter(|detail| pblite::read_text(pblite::at(detail, &[1])).ends_with("TachyonError"))
        .any(|detail| pblite::read_int(pblite::at(detail, &[2, 1])) == 49);
    match pblite::read_int(pblite::at(&said, &[1])) {
        _ if proof => Failed::Proof,
        7 => Failed::NotAllowed,
        5 | 16 => Failed::Unknown,
        _ => match status {
            StatusCode::UNAUTHORIZED | StatusCode::NOT_FOUND => Failed::Unknown,
            StatusCode::FORBIDDEN => Failed::NotAllowed,
            _ => Failed::Other(format!(
                "Google Messages answered with an error ({})",
                status.as_u16()
            )),
        },
    }
}

async fn checked(answer: Response) -> Result<Response, Failed> {
    let status = answer.status();
    if status.is_success() {
        return Ok(answer);
    }
    if matches!(
        status,
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN | StatusCode::NOT_FOUND
    ) {
        return Err(Failed::Unknown);
    }
    Err(Failed::Other(format!(
        "Google Messages answered with an error ({})",
        status.as_u16()
    )))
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
        assert_eq!(said(403, proof), Failed::Proof);
        let other = r#"[7,"denied",[["type.googleapis.com/x.TachyonError",[3]]]]"#;
        assert_eq!(said(403, other), Failed::NotAllowed);
        assert_eq!(said(401, r#"[16,"who?"]"#), Failed::Unknown);
        assert_eq!(said(404, "<html>"), Failed::Unknown);
        assert!(matches!(said(429, ""), Failed::Other(why) if why.contains("429")));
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
    }

    #[test]
    fn ids_are_random_uuids() {
        assert_eq!(uuid_of([0xff; 16]), "ffffffff-ffff-4fff-bfff-ffffffffffff");
        assert_ne!(new_id(), new_id());
    }

    #[test]
    fn a_code_carries_the_pairing_and_the_keys() {
        let session = Session::new();
        let link = Relay::link(&session, vec![1, 2, 3]);
        let code = BASE64.decode(link.strip_prefix(CODE).unwrap()).unwrap();
        let code = wire::Code::decode(&code[..]).unwrap();
        assert_eq!(code.pairing, [1, 2, 3]);
        assert_eq!(code.aes, session.keys.aes);
        assert_eq!(code.hmac, session.keys.hmac);
    }
}
