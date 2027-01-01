//! GraphQL as Meta's web pages call it: persisted queries by `doc_id`,
//! posted as a form with the page's tokens, the build it came from and a
//! request counter. Read from the requests www.instagram.com sends.
//!
//! Shared with Messenger: the form and the response envelope are the same
//! on facebook.com; what differs (the `av` actor, `__crn`, extra headers)
//! comes from the caller.

use std::sync::atomic::{AtomicU64, Ordering};

use crm_chat_chrome_net::wreq;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use url::Url;

use super::http::{Body, Fetch, Http};
use super::page::{jazoest, PageConfig};
use crate::Error;

/// A persisted query or mutation of the web client: its name (the page's
/// `fb_api_req_friendly_name`) and `doc_id`. The ids change when Meta
/// rebuilds the page's queries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Operation {
    pub name: &'static str,
    pub doc_id: &'static str,
}

/// The page state every request repeats.
pub struct PageRequests {
    page: PageConfig,
    /// `av`: who acts (Instagram: the account's `17841…` id).
    actor_id: String,
    /// `__user`: the Facebook user, "0" on Instagram.
    user: String,
    /// Network-specific fixed parameters, in the page's order after
    /// `__user` (`__d=www`) and at the end (`__crn`).
    leading: Vec<(String, String)>,
    trailing: Vec<(String, String)>,
    /// `__req`: the page's request counter, base 36.
    counter: AtomicU64,
    /// `__s`: three random base-36 words the page makes per load.
    session: String,
    dpr: String,
}

fn base36(mut n: u64) -> String {
    const DIGITS: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    if n == 0 {
        return "0".into();
    }
    let mut out = Vec::new();
    while n > 0 {
        out.push(DIGITS[(n % 36) as usize]);
        n /= 36;
    }
    out.reverse();
    String::from_utf8(out).expect("ASCII digits")
}

fn random_word() -> String {
    let n = uuid::Uuid::new_v4().as_u128() as u64 % 36u64.pow(6);
    format!("{:0>6}", base36(n))
}

impl PageRequests {
    pub fn new(
        page: PageConfig,
        actor_id: String,
        user: String,
        leading: Vec<(String, String)>,
        trailing: Vec<(String, String)>,
        dpr: String,
    ) -> Self {
        Self {
            page,
            actor_id,
            user,
            leading,
            trailing,
            counter: AtomicU64::new(1),
            session: format!("{}:{}:{}", random_word(), random_word(), random_word()),
            dpr,
        }
    }

    pub fn page(&self) -> &PageConfig {
        &self.page
    }

    /// How many requests this page made, so a page kept over a restart
    /// counts on (`going_on`).
    pub fn made(&self) -> u64 {
        self.counter.load(Ordering::SeqCst)
    }

    /// The page as an earlier run left it: its web session and its request
    /// counter.
    pub fn going_on(mut self, session: String, made: u64) -> Self {
        self.session = session;
        self.counter = AtomicU64::new(made);
        self
    }

    /// The page load's web session (`__s`, `WebSession.getId()`): what
    /// Instagram's `PolarisInstajax` also sends as `X-Web-Session-ID`.
    pub fn session(&self) -> &str {
        &self.session
    }

    /// The parameters a request from the page carries: the form of a
    /// GraphQL call, the query string of an upload.
    pub fn params(&self) -> Vec<(String, String)> {
        let req = base36(self.counter.fetch_add(1, Ordering::SeqCst));
        let page = &self.page;
        let mut params = vec![("av".to_owned(), self.actor_id.clone())];
        params.extend(self.leading.iter().cloned());
        params.extend([
            ("__user".to_owned(), self.user.clone()),
            ("__a".to_owned(), "1".to_owned()),
            ("__req".to_owned(), req),
            ("__hs".to_owned(), page.haste_session.clone()),
            ("dpr".to_owned(), self.dpr.clone()),
            ("__ccg".to_owned(), page.connection_class.clone()),
            ("__rev".to_owned(), page.server_revision.to_string()),
            ("__s".to_owned(), self.session.clone()),
            ("__hsi".to_owned(), page.hsi.clone()),
            (
                "__comet_req".to_owned(),
                page.comet_env.unwrap_or(7).to_string(),
            ),
            ("fb_dtsg".to_owned(), page.dtsg.clone()),
            (page.jazoest_param.clone(), jazoest(&page.dtsg)),
            ("lsd".to_owned(), page.lsd.clone()),
            ("__spin_r".to_owned(), page.spin_r.to_string()),
            ("__spin_b".to_owned(), page.spin_b.clone()),
            ("__spin_t".to_owned(), page.spin_t.to_string()),
        ]);
        params.extend(self.trailing.iter().cloned());
        params
    }
}

/// One GraphQL error as Meta reports it.
#[derive(Debug, Clone, Deserialize)]
pub struct GraphQlError {
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub code: Option<i64>,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub severity: Option<String>,
    /// Which part of the answer it is about.
    #[serde(default)]
    pub path: Option<serde_json::Value>,
}

impl GraphQlError {
    fn text(&self) -> String {
        let mut text = [
            Some(self.message.as_str()),
            self.summary.as_deref(),
            self.description.as_deref(),
        ]
        .into_iter()
        .flatten()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(": ");
        if let Some(code) = self.code {
            text.push_str(&format!(" ({code})"));
        }
        if let Some(path) = &self.path {
            text.push_str(&format!(" at {path}"));
        }
        text
    }
}

/// Every error an answer reports, whole.
fn errors_text(errors: &[GraphQlError]) -> String {
    errors
        .iter()
        .map(GraphQlError::text)
        .collect::<Vec<_>>()
        .join("; ")
}

/// What an answer that was not understood is made of: its names and kinds
/// of values, whole, without the values themselves, which may be somebody's
/// messages.
fn outline(value: &serde_json::Value) -> String {
    use serde_json::Value;
    match value {
        Value::Null => "null".into(),
        Value::Bool(_) => "bool".into(),
        Value::Number(_) => "number".into(),
        Value::String(_) => "text".into(),
        Value::Array(items) => match items.first() {
            Some(first) => format!("[{}; {}]", outline(first), items.len()),
            None => "[]".into(),
        },
        Value::Object(fields) => {
            let fields = fields
                .iter()
                .map(|(name, value)| format!("{name}: {}", outline(value)))
                .collect::<Vec<_>>();
            format!("{{{}}}", fields.join(", "))
        }
    }
}

/// Why an answer could not be read as what was asked for: the errors it
/// reports itself, or else what it is made of.
fn not_understood(name: &str, body: &[u8], e: &serde_json::Error) -> Error {
    let body = strip_guard(body);
    let errors = serde_json::from_slice::<Envelope<serde_json::Value>>(body)
        .map(|envelope| errors_text(&envelope.errors))
        .unwrap_or_default();
    let said = if !errors.is_empty() {
        errors
    } else if let Ok(value) = serde_json::from_slice(body) {
        outline(&value)
    } else {
        format!("no JSON, {} bytes", body.len())
    };
    Error::Protocol(format!("{name}: unexpected answer ({e}): {said}"))
}

#[derive(Deserialize)]
struct Envelope<T> {
    data: Option<T>,
    #[serde(default)]
    errors: Vec<GraphQlError>,
    /// A failed request outside GraphQL (`{"error": 1357001, ...}`: the
    /// login is gone).
    #[serde(default)]
    error: Option<i64>,
    #[serde(default, rename = "errorSummary")]
    error_summary: Option<String>,
    #[serde(default)]
    require_login: Option<bool>,
}

/// Meta prefixes some JSON with `for (;;);` against script inclusion.
pub fn strip_guard(body: &[u8]) -> &[u8] {
    body.strip_prefix(b"for (;;);").unwrap_or(body)
}

/// Whether a page's path is one where Instagram wants the person to do
/// something before anything else goes on: a check, a consent, an account
/// that is suspended.
pub fn wants_person(path: &str) -> bool {
    path.contains("checkpoint")
        || [
            "/challenge",
            "/auth_platform",
            "/consent",
            "/accounts/suspended",
            "/accounts/disabled",
            "/two_step_verification",
        ]
        .iter()
        .any(|step| path.starts_with(step))
}

/// The page where the person has to do something first, if that is what an
/// answer says: it was sent on to such a page, or names one. `ORIGIN`'s
/// home when it says so without a page of Instagram's.
pub fn required_action(url: &Url, body: &[u8]) -> Option<String> {
    #[derive(Deserialize)]
    struct Said {
        #[serde(default)]
        message: serde_json::Value,
        #[serde(default)]
        checkpoint_url: serde_json::Value,
        #[serde(default)]
        challenge: serde_json::Value,
        #[serde(default)]
        errors: serde_json::Value,
    }
    let home = Url::parse(crate::ORIGIN).expect("ORIGIN is a URL");
    if wants_person(url.path()) {
        let mut page = home;
        page.set_path(url.path());
        page.set_query(url.query());
        return Some(page.into());
    }
    let said: Said = serde_json::from_slice(strip_guard(body)).ok()?;
    let named = [&said.checkpoint_url, &said.challenge["url"]]
        .into_iter()
        .filter_map(serde_json::Value::as_str)
        .find(|page| !page.is_empty());
    // `feedback_required`: activity Instagram found suspicious.
    let asks = |message: &str| {
        [
            "checkpoint_required",
            "challenge_required",
            "consent_required",
            "feedback_required",
        ]
        .contains(&message)
    };
    let errors = said.errors.as_array().into_iter().flatten();
    let asked = errors
        .map(|error| &error["message"])
        .chain([&said.message])
        .filter_map(serde_json::Value::as_str)
        .any(asks);
    if named.is_none() && !asked {
        return None;
    }
    let page = named
        .and_then(|page| home.join(page).ok())
        .filter(|page| {
            page.scheme() == "https"
                && page
                    .host_str()
                    .is_some_and(|host| host == "instagram.com" || host.ends_with(".instagram.com"))
        })
        .unwrap_or(home);
    Some(page.into())
}

/// Turns a GraphQL response body into its `data`, or the error it
/// reports.
pub fn decode<T: DeserializeOwned>(name: &str, body: &[u8]) -> Result<T, Error> {
    let envelope: Envelope<T> =
        serde_json::from_slice(strip_guard(body)).map_err(|e| not_understood(name, body, &e))?;
    if envelope.require_login == Some(true) || envelope.error == Some(1_357_001) {
        return Err(Error::LoggedOut(format!(
            "{name}: {}",
            envelope.error_summary.unwrap_or_default()
        )));
    }
    match envelope.data {
        Some(data) => {
            for error in &envelope.errors {
                tracing::warn!(operation = name, "partial GraphQL error: {}", error.text());
            }
            Ok(data)
        }
        None => {
            let text = errors_text(&envelope.errors);
            let text = if text.is_empty() {
                envelope
                    .error_summary
                    .unwrap_or_else(|| "no data and no error".into())
            } else {
                text
            };
            Err(Error::Protocol(format!("{name}: {text}")))
        }
    }
}

/// Calls `operation` with `variables` from the page at `referer`, adding
/// the caller's `headers` (Instagram's `x-ig-app-id`, …), and returns its
/// `data`.
pub async fn call<V: Serialize, R: DeserializeOwned>(
    http: &Http,
    requests: &PageRequests,
    endpoint: &Url,
    referer: &Url,
    operation: Operation,
    variables: &V,
    headers: &[(&str, String)],
) -> Result<R, Error> {
    let variables = serde_json::to_string(variables).expect("variables serialize");
    let mut form = requests.params();
    form.extend([
        ("fb_api_caller_class".to_owned(), "RelayModern".to_owned()),
        (
            "fb_api_req_friendly_name".to_owned(),
            operation.name.to_owned(),
        ),
        ("variables".to_owned(), variables),
        ("server_timestamps".to_owned(), "true".to_owned()),
        ("doc_id".to_owned(), operation.doc_id.to_owned()),
    ]);
    let mut all: Vec<(&str, String)> = vec![
        ("referer", referer.to_string()),
        ("x-fb-friendly-name", operation.name.to_owned()),
        ("x-fb-lsd", requests.page().lsd.clone()),
    ];
    all.extend(headers.iter().cloned());
    let response = http
        .send(
            wreq::Method::POST,
            endpoint.clone(),
            Fetch::Api,
            &all,
            Some(Body::Form(form)),
        )
        .await?;
    if let Some(page) = required_action(&response.url, &response.body) {
        return Err(Error::Checkpoint(page));
    }
    match response.status {
        200 => decode(operation.name, &response.body),
        401 | 403 => {
            // A dead session answers with a login or checkpoint body.
            decode::<R>(operation.name, &response.body).and_then(|_| {
                Err(Error::LoggedOut(format!(
                    "{}: {}",
                    operation.name, response.status
                )))
            })
        }
        status => {
            // What it said besides, if it said anything.
            let said =
                serde_json::from_slice::<Envelope<serde_json::Value>>(strip_guard(&response.body))
                    .map(|envelope| errors_text(&envelope.errors))
                    .unwrap_or_default();
            Err(Error::Status {
                what: [operation.name, &said].join(if said.is_empty() { "" } else { ": " }),
                status,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_in_base36() {
        assert_eq!(base36(0), "0");
        assert_eq!(base36(35), "z");
        assert_eq!(base36(36), "10");
        assert_eq!(base36(48), "1c");
        assert_eq!(random_word().len(), 6);
    }

    #[test]
    fn decodes_data_and_errors() {
        #[derive(Deserialize, Debug)]
        struct Sent {
            message_id: String,
        }
        let ok: Sent = decode(
            "Send",
            br#"for (;;);{"data":{"message_id":"mid.$1"},"extensions":{"is_final":true}}"#,
        )
        .unwrap();
        assert_eq!(ok.message_id, "mid.$1");
        let err = decode::<Sent>(
            "Send",
            br#"{"errors":[{"message":"A server error occured","severity":"CRITICAL","code":1675030}],"data":null}"#,
        )
        .unwrap_err();
        assert!(err.to_string().contains("A server error occured"));
        assert!(matches!(
            decode::<Sent>(
                "Send",
                br#"{"error":1357001,"errorSummary":"Not logged in"}"#
            ),
            Err(Error::LoggedOut(_))
        ));
    }

    #[test]
    fn an_answer_that_is_not_understood_is_told_whole() {
        #[derive(Deserialize, Debug)]
        struct Data {
            #[serde(rename = "sent")]
            _sent: Sent,
        }
        #[derive(Deserialize, Debug)]
        struct Sent {
            #[serde(rename = "message_id")]
            _message_id: String,
        }
        let said = |body: &str| {
            decode::<Data>("Send", body.as_bytes())
                .unwrap_err()
                .to_string()
        };
        let long = "x".repeat(900);
        // The part asked for is missing and the errors say why.
        let refused = said(&format!(
            r#"{{"data":{{"sent":null}},"errors":[{{"message":"{long} field_exception","code":1675030,"path":["sent"]}},{{"message":"second"}}]}}"#
        ));
        assert!(refused.ends_with(&format!(
            r#"{long} field_exception (1675030) at ["sent"]; second"#
        )));
        // No error: what came, without what people wrote.
        let other = said(r#"{"data":{"sent":{"id":"mid.1","list":[{"text":"hello"},{}]}}}"#);
        assert!(
            other.ends_with("{data: {sent: {id: text, list: [{text: text}; 2]}}}"),
            "{other}"
        );
        assert!(said("<html>hello</html>").ends_with("no JSON, 18 bytes"));
    }

    #[test]
    fn what_instagram_asks_of_the_person_is_told_from_errors() {
        let query = "https://www.instagram.com/graphql/query";
        let said =
            |url: &str, body: &str| required_action(&Url::parse(url).unwrap(), body.as_bytes());
        let home = "https://www.instagram.com/";
        for (body, page) in [
            (
                r#"{"message":"checkpoint_required","checkpoint_url":"https://www.instagram.com/challenge/x/"}"#,
                "https://www.instagram.com/challenge/x/",
            ),
            (
                r#"{"message":"challenge_required","challenge":{"url":"/challenge/y/"}}"#,
                "https://www.instagram.com/challenge/y/",
            ),
            (r#"{"message":"feedback_required","spam":true}"#, home),
            (
                r#"{"data":null,"errors":[{"message":"consent_required"}]}"#,
                home,
            ),
            // Another site's page is not opened as Instagram's.
            (
                r#"{"checkpoint_url":"https://instagram.com.evil.example/"}"#,
                home,
            ),
            (r#"{"checkpoint_url":"javascript:alert(1)"}"#, home),
        ] {
            assert_eq!(said(query, body).as_deref(), Some(page), "{body}");
        }
        for body in [
            r#"{"data":{"x":1},"message":{"a":1}}"#,
            r#"{"errors":[{"message":"A server error"}]}"#,
            "<html>checkpoint</html>",
            "",
        ] {
            assert_eq!(said(query, body), None, "{body}");
        }
        // Sent on to such a page.
        for path in [
            "challenge/?next=/",
            "accounts/suspended/",
            "consent/?flow=x",
        ] {
            let url = format!("{home}{path}");
            assert_eq!(said(&url, "<html>"), Some(url));
        }
        assert_eq!(said(&format!("{home}direct/inbox/"), "<html>"), None);
    }
}
