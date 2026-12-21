//! GraphQL by persisted query (`doc_id`), as the web page sends it: a form
//! POST to `/api/graphql/` with the page's tokens. Shared with Instagram.

use std::sync::atomic::{AtomicU32, Ordering};

use serde::de::DeserializeOwned;
use crm_chat_chrome_net::wreq;
use serde::{Deserialize, Serialize};

use super::http::{Body, Fetch, Http, Response};
use super::page::jazoest;
use crate::Error;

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
}

impl GraphQl {
    pub fn new(http: Http, tokens: PageTokens) -> Self {
        Self {
            http,
            tokens,
            counter: AtomicU32::new(1),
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
        let Request { url, headers, form } = self.request(operation, variables);
        self.http.post_once(url, &headers, form).await
    }

    /// Runs `operation` with `variables` and decodes its `data`.
    pub async fn query<V: Serialize, T: DeserializeOwned>(
        &self,
        operation: &Operation,
        variables: &V,
    ) -> Result<T, Error> {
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
        if response.status != 200 {
            return Err(Error::Status {
                what: operation.name,
                status: response.status,
            });
        }
        // A streamed answer has one JSON object per line; the first is the
        // query's result.
        let text = response.text();
        let first = text.lines().next().unwrap_or_default();
        let envelope: Envelope<T> = serde_json::from_str(first)
            .map_err(|e| Error::Protocol(format!("{}: {e}: {}", operation.name, short(first))))?;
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
    #[test]
    fn counts_in_base_36() {
        assert_eq!(super::radix36(0), "0");
        assert_eq!(super::radix36(35), "z");
        assert_eq!(super::radix36(36), "10");
    }
}
