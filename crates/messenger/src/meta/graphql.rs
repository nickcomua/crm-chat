//! GraphQL by persisted query (`doc_id`), as the web page sends it: a form
//! POST to `/api/graphql/` with the page's tokens. Shared with Instagram.

use std::sync::atomic::{AtomicU32, Ordering};

use crm_chat_chrome_net::wreq;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use tokio::sync::watch;

use super::http::{Body, Fetch, Http, Response};
use super::page::jazoest;
use crate::Error;

/// Whether a page's path is one where Facebook wants the person to do
/// something before anything else goes on.
fn wants_person(path: &str) -> bool {
    [
        "/checkpoint",
        "/consent",
        "/privacy/consent",
        "/two_step_verification",
        "/two_factor",
        "/confirmemail.php",
    ]
    .iter()
    .any(|step| path.starts_with(step))
}

/// Facebook's error for a request without a login.
const PLEASE_LOG_IN: i64 = 1_357_001;

/// Whether an answer says that the login is over, or that the person has to
/// do something on a page of Facebook's first: it was sent on to such a
/// page, or names one.
pub fn refusal(url: &url::Url, body: &[u8]) -> Option<Error> {
    #[derive(Deserialize)]
    struct Said {
        #[serde(default)]
        error: serde_json::Value,
        #[serde(default)]
        redirect: serde_json::Value,
        #[serde(default)]
        checkpoint_url: serde_json::Value,
    }
    let home = url::Url::parse("https://www.facebook.com/").expect("a fixed URL parses");
    let on_site = |page: &url::Url| {
        page.scheme() == "https"
            && page
                .host_str()
                .is_some_and(|host| host == "facebook.com" || host.ends_with(".facebook.com"))
    };
    if wants_person(url.path()) {
        let mut page = home;
        page.set_path(url.path());
        page.set_query(url.query());
        return Some(Error::Checkpoint(page.into()));
    }
    if url.path().starts_with("/login") {
        return Some(Error::LoggedOut("facebook.com asks to log in".to_owned()));
    }
    let body = body.strip_prefix(b"for (;;);").unwrap_or(body);
    // A streamed answer has more lines; the first is the query's own.
    let first = body.split(|byte| *byte == b'\n').next()?;
    let said: Said = serde_json::from_slice(first).ok()?;
    if let Some(named) = said.checkpoint_url.as_str().filter(|page| !page.is_empty()) {
        let page = home.join(named).ok().filter(on_site).unwrap_or(home);
        return Some(Error::Checkpoint(page.into()));
    }
    let sent_on = said.redirect.as_str().and_then(|to| home.join(to).ok());
    if let Some(page) = sent_on.filter(|page| on_site(page) && wants_person(page.path())) {
        return Some(Error::Checkpoint(page.into()));
    }
    (said.error.as_i64() == Some(PLEASE_LOG_IN))
        .then(|| Error::LoggedOut("facebook.com asks to log in".to_owned()))
}

/// The page values every POST carries.
#[derive(Debug, Clone)]
pub struct PageTokens {
    pub user_id: String,
    pub dtsg: String,
    pub lsd: String,
    pub revision: i64,
    pub haste_session: String,
    pub hsi: String,
    pub spin_t: i64,
}

/// A query or mutation: its operation name and persisted id.
pub struct Operation {
    pub name: &'static str,
    pub doc_id: &'static str,
}

#[derive(Deserialize)]
struct Envelope<T> {
    data: Option<T>,
    #[serde(default)]
    errors: Vec<GraphQlError>,
}

#[derive(Debug, Deserialize)]
struct GraphQlError {
    #[serde(default)]
    message: String,
}

struct Request {
    url: url::Url,
    headers: [(&'static str, String); 3],
    form: Vec<(String, String)>,
}

/// Sends page POSTs with the request counter the page keeps.
pub struct GraphQl {
    http: Http,
    tokens: PageTokens,
    counter: AtomicU32,
    /// The page where Facebook wants the person to do something, once it
    /// said so. Nothing more is asked then.
    asks: watch::Sender<Option<String>>,
}

impl GraphQl {
    pub fn new(http: Http, tokens: PageTokens) -> Self {
        Self {
            http,
            tokens,
            counter: AtomicU32::new(1),
            asks: watch::Sender::new(None),
        }
    }

    /// Counts on from what an earlier run of this page made.
    pub fn going_on(mut self, made: u32) -> Self {
        self.counter = AtomicU32::new(made);
        self
    }

    /// How far the request counter is.
    pub fn made(&self) -> u32 {
        self.counter.load(Ordering::Relaxed)
    }

    pub fn tokens(&self) -> &PageTokens {
        &self.tokens
    }

    /// Facebook wants the person first: nothing goes out any more.
    fn stopped(&self) -> Result<(), Error> {
        match &*self.asks.borrow() {
            Some(page) => Err(Error::Checkpoint(page.clone())),
            None => Ok(()),
        }
    }

    /// Looks an answer over for a [`refusal`], and notes one that wants the
    /// person.
    pub fn heard(&self, response: &Response) -> Result<(), Error> {
        let Some(refusal) = refusal(&response.url, &response.body) else {
            return Ok(());
        };
        if let Error::Checkpoint(page) = &refusal {
            self.asks.send_replace(Some(page.clone()));
        }
        Err(refusal)
    }

    /// Waits until Facebook wants the person to do something, at this page.
    pub async fn asked(&self) -> String {
        let mut asks = self.asks.subscribe();
        let page = asks.wait_for(Option::is_some).await.ok();
        match page.and_then(|page| page.clone()) {
            Some(page) => page,
            None => std::future::pending().await,
        }
    }

    /// The query parameters the page adds to its POSTs (`__user`, `__a`,
    /// `fb_dtsg`, …).
    pub fn request_params(&self) -> Vec<(String, String)> {
        let request = self.counter.fetch_add(1, Ordering::Relaxed);
        let t = &self.tokens;
        [
            ("av", t.user_id.clone()),
            ("__aaid", "0".to_owned()),
            ("__user", t.user_id.clone()),
            ("__a", "1".to_owned()),
            ("__req", radix36(request)),
            ("__hs", t.haste_session.clone()),
            ("dpr", "1".to_owned()),
            ("__ccg", "EXCELLENT".to_owned()),
            ("__rev", t.revision.to_string()),
            ("__hsi", t.hsi.clone()),
            ("__comet_req", "15".to_owned()),
            ("fb_dtsg", t.dtsg.clone()),
            ("jazoest", jazoest(&t.dtsg)),
            ("lsd", t.lsd.clone()),
            ("__spin_r", t.revision.to_string()),
            ("__spin_b", "trunk".to_owned()),
            ("__spin_t", t.spin_t.to_string()),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .collect()
    }

    /// The site the queries go to.
    pub fn origin(&self) -> &url::Url {
        self.http.origin()
    }

    /// The address, headers and form of a query.
    fn request<V: Serialize>(&self, operation: &Operation, variables: &V) -> Request {
        let mut form = self.request_params();
        form.extend(
            [
                ("fb_api_caller_class", "RelayModern".to_owned()),
                ("fb_api_req_friendly_name", operation.name.to_owned()),
                ("server_timestamps", "true".to_owned()),
                (
                    "variables",
                    serde_json::to_string(variables).expect("variables serialize"),
                ),
                ("doc_id", operation.doc_id.to_owned()),
            ]
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v)),
        );
        let url = self
            .http
            .origin()
            .join("/api/graphql/")
            .expect("a fixed path joins");
        Request {
            url,
            headers: [
                ("x-fb-friendly-name", operation.name.to_owned()),
                ("x-fb-lsd", self.tokens.lsd.clone()),
                ("x-asbd-id", "359341".to_owned()),
            ],
            form,
        }
    }

    /// Sends `operation` once: never again, whatever becomes of it (see
    /// [`Http::post_once`]). Returns the answer as it came.
    pub async fn query_once<V: Serialize>(
        &self,
        operation: &Operation,
        variables: &V,
    ) -> Result<Response, Error> {
        self.stopped()?;
        let Request { url, headers, form } = self.request(operation, variables);
        let response = self.http.post_once(url, &headers, form).await?;
        self.heard(&response)?;
        Ok(response)
    }

    /// Runs `operation` with `variables` and decodes its `data`.
    pub async fn query<V: Serialize, T: DeserializeOwned>(
        &self,
        operation: &Operation,
        variables: &V,
    ) -> Result<T, Error> {
        let text = self.answer(operation, variables).await?;
        // A streamed answer has one JSON object per line; the first is the
        // query's result.
        data_of(operation, text.lines().next().unwrap_or_default())
    }

    /// Runs `operation` and decodes the `data` of its first line, with
    /// the lines streamed after it (the deferred parts, each a
    /// `{"label", "path", "data"}`) as they came.
    pub async fn query_streamed<V: Serialize, T: DeserializeOwned>(
        &self,
        operation: &Operation,
        variables: &V,
    ) -> Result<(T, Vec<serde_json::Value>), Error> {
        let text = self.answer(operation, variables).await?;
        let mut lines = text.lines();
        let data = data_of(operation, lines.next().unwrap_or_default())?;
        let rest = lines
            .filter_map(|line| serde_json::from_str(line).ok())
            .collect();
        Ok((data, rest))
    }

    /// The text of a 200 answer to `operation`.
    async fn answer<V: Serialize>(
        &self,
        operation: &Operation,
        variables: &V,
    ) -> Result<String, Error> {
        self.stopped()?;
        let Request { url, headers, form } = self.request(operation, variables);
        let response = self
            .http
            .send(
                wreq::Method::POST,
                url,
                Fetch::Api,
                &headers,
                Some(Body::Form(form)),
            )
            .await?;
        self.heard(&response)?;
        if response.status != 200 {
            return Err(Error::Status {
                what: operation.name,
                status: response.status,
            });
        }
        Ok(response.text())
    }
}

/// The `data` of one line of an answer to `operation`; its errors when it
/// has none.
pub fn data_of<T: DeserializeOwned>(operation: &Operation, line: &str) -> Result<T, Error> {
    let envelope: Envelope<T> = serde_json::from_str(line)
        .map_err(|e| Error::Protocol(format!("{}: {e}: {}", operation.name, short(line))))?;
    match envelope.data {
        Some(data) => Ok(data),
        None => Err(Error::Protocol(format!(
            "{} failed: {}",
            operation.name,
            envelope
                .errors
                .iter()
                .map(|e| e.message.as_str())
                .collect::<Vec<_>>()
                .join("; ")
        ))),
    }
}

fn short(text: &str) -> &str {
    &text[..text.len().min(300)]
}

fn radix36(mut n: u32) -> String {
    const DIGITS: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut out = Vec::new();
    loop {
        out.push(DIGITS[(n % 36) as usize]);
        n /= 36;
        if n == 0 {
            break;
        }
    }
    out.reverse();
    String::from_utf8(out).expect("ascii digits")
}

#[cfg(test)]
mod tests {
    use super::{refusal, Error};

    #[test]
    fn an_answer_that_wants_the_person_or_a_login_says_so() {
        let site = "https://www.facebook.com";
        let said = |path: &str, body: &str| {
            let url = url::Url::parse(&format!("{site}{path}")).expect("a URL");
            refusal(&url, body.as_bytes())
        };
        let page = |path: &str| Some(Error::Checkpoint(format!("{site}{path}")));
        let query = "/api/graphql/";
        assert_eq!(
            said("/checkpoint/1/?next=x", "<html>"),
            page("/checkpoint/1/?next=x")
        );
        assert_eq!(
            said("/privacy/consent/?flow=x", ""),
            page("/privacy/consent/?flow=x")
        );
        assert_eq!(
            said(
                query,
                r#"for (;;);{"__ar":1,"error":1,"redirect":"\/checkpoint\/2\/"}"#
            ),
            page("/checkpoint/2/")
        );
        assert_eq!(
            said(query, r#"{"checkpoint_url":"/checkpoint/3/"}"#),
            page("/checkpoint/3/")
        );
        // Another site's page is not opened as Facebook's.
        assert_eq!(
            said(query, r#"{"checkpoint_url":"https://x.example/"}"#),
            page("/")
        );
        for (path, body) in [
            ("/login/?next=x", ""),
            (query, r#"for (;;);{"error":1357001}"#),
        ] {
            assert!(matches!(said(path, body), Some(Error::LoggedOut(_))));
        }
        for body in [
            r#"{"data":{}}"#,
            r#"{"error":1357004,"redirect":"/home.php"}"#,
            "<html>checkpoint</html>",
        ] {
            assert_eq!(said(query, body), None, "{body}");
        }
    }

    #[test]
    fn counts_in_base_36() {
        assert_eq!(super::radix36(0), "0");
        assert_eq!(super::radix36(35), "z");
        assert_eq!(super::radix36(36), "10");
    }
}
