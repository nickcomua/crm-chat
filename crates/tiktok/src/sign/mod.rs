//! Web request signing: the `X-Dynosaur` and `X-Gnarly` query parameters
//! TikTok's web client (webmssdk) adds to passport and web API requests.
//!
//! The passport login endpoints refuse a request without them ("Maximum
//! number of attempts reached"), and each signature is accepted once. The IM
//! endpoints (`im-api`, `im-ws`) take the session cookie and are not signed.
//!
//! webmssdk changes every few months. [`Profile`] holds the values of the
//! version this was written against; the tests reproduce, byte for byte,
//! requests the real web client signed (`vectors.rs`), so a change in the
//! algorithm here fails a test. When TikTok moves on, capture new requests
//! from the web client, decode them with [`decode`] and update both.

mod cipher;
pub mod dynosaur;
pub mod gnarly;
#[cfg(test)]
mod vectors;

use md5::{Digest, Md5};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

pub use cipher::Key;

/// One request to sign.
#[derive(Debug, Clone, Copy)]
pub struct SignRequest<'a> {
    /// The query string as it will be sent, percent-encoded, without any
    /// signature parameter.
    pub query: &'a str,
    pub body: &'a [u8],
    pub user_agent: &'a str,
    /// The `msToken` cookie's current value ("" before TikTok set one).
    pub ms_token: &'a str,
    /// Host and path of the page the request comes from, e.g.
    /// `www.tiktok.com/login/qrcode`.
    pub page: &'a str,
}

/// Turns a query string into the signed query string to send.
pub trait Signer: Send + Sync + std::fmt::Debug {
    fn sign(&self, request: &SignRequest<'_>) -> String;
}

/// The fixed values one webmssdk version writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub version: &'static str,
    pub scm_version: &'static str,
    /// The canvas fingerprint hash of the browser.
    pub canvas: u32,
    pub ubcode: u32,
    pub envcode: u32,
}

impl Profile {
    /// webmssdk 5.3.3 as tiktok.com served it in December 2026.
    pub const WEBMSSDK_5_3_3: Profile = Profile {
        version: "5.3.3",
        scm_version: "1.0.0.422",
        canvas: 2_076_588_074,
        ubcode: 14,
        envcode: 1,
    };
}

/// Everything about one signature that is not the request: the time, the
/// page's counters and per-load values, and the two random keys.
#[derive(Debug, Clone)]
pub struct Moment {
    pub timestamp: u32,
    pub total_requests: u32,
    pub signed_requests: u32,
    pub gnarly_field8: u32,
    pub dynosaur_field8: u32,
    pub gnarly_key: Key,
    pub dynosaur_key: Key,
}

/// Signs like the web client: per-session values fixed when created, request
/// counters that grow, fresh keys and time for each request.
#[derive(Debug)]
pub struct WebSigner {
    profile: Profile,
    extra: dynosaur::Extra,
    gnarly_field8: u32,
    dynosaur_field8: u32,
    counters: Mutex<(u32, u32)>,
}

impl WebSigner {
    pub fn new(profile: Profile) -> Self {
        let micros = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_micros() as u32;
        WebSigner {
            profile,
            extra: dynosaur::Extra::default(),
            gnarly_field8: micros,
            // The two parts of webmssdk start a few hundred microseconds apart.
            dynosaur_field8: micros.wrapping_add(650),
            // A page has made a few unsigned requests before its first signed one.
            counters: Mutex::new((8, 0)),
        }
    }
}

impl Default for WebSigner {
    fn default() -> Self {
        Self::new(Profile::WEBMSSDK_5_3_3)
    }
}

impl Signer for WebSigner {
    fn sign(&self, request: &SignRequest<'_>) -> String {
        let (total, signed) = {
            let mut counters = self.counters.lock().expect("signer counters");
            counters.0 += 2;
            counters.1 += 1;
            *counters
        };
        let moment = Moment {
            timestamp: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs() as u32,
            total_requests: total,
            signed_requests: signed,
            gnarly_field8: self.gnarly_field8,
            dynosaur_field8: self.dynosaur_field8,
            gnarly_key: Key::random(),
            dynosaur_key: Key::random(),
        };
        sign_at(&self.profile, &self.extra, request, &moment)
    }
}

fn md5_hex(data: &[u8]) -> String {
    Md5::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The signed query: `query&X-Dynosaur=…&msToken=…&X-Bogus=1&X-Gnarly=…`.
/// `X-Dynosaur` covers the query; `X-Gnarly` covers the query with
/// `X-Dynosaur` and `msToken` appended. Neither value is percent-encoded,
/// as the web client sends them.
pub fn sign_at(
    profile: &Profile,
    extra: &dynosaur::Extra,
    request: &SignRequest<'_>,
    moment: &Moment,
) -> String {
    let dyno_record = dynosaur::Fields {
        query: request.query.as_bytes(),
        body: request.body,
        user_agent: request.user_agent.as_bytes(),
        envcode: profile.envcode,
        ubcode: profile.ubcode,
        canvas: profile.canvas,
        version: profile.version,
        scm_version: profile.scm_version,
        timestamp: moment.timestamp,
        field8: moment.dynosaur_field8,
        total_requests: moment.total_requests,
        signed_requests: moment.signed_requests,
        page: request.page,
        extra,
    }
    .record();
    let dyno = dynosaur::seal(&dynosaur::payload(&dyno_record), moment.dynosaur_key);

    let with_dyno = format!(
        "{}&X-Dynosaur={dyno}&msToken={}",
        request.query, request.ms_token
    );
    let gnarly_record = gnarly::Fields {
        envcode: profile.envcode,
        ubcode: profile.ubcode,
        query_md5: md5_hex(with_dyno.as_bytes()),
        body_md5: md5_hex(request.body),
        user_agent_md5: md5_hex(request.user_agent.as_bytes()),
        timestamp: moment.timestamp,
        canvas: profile.canvas,
        field8: moment.gnarly_field8,
        version: profile.version.to_owned(),
        scm_version: profile.scm_version.to_owned(),
        total_requests: moment.total_requests,
        signed_requests: moment.signed_requests,
    }
    .record();
    let gnarly = gnarly::seal(
        &gnarly::payload(&gnarly_record, &gnarly::ORDER),
        moment.gnarly_key,
    );
    format!("{with_dyno}&X-Bogus=1&X-Gnarly={gnarly}")
}

/// A signature's fields as text, for looking at captured requests.
pub fn decode(x_gnarly: Option<&str>, x_dynosaur: Option<&str>) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if let Some((_, payload)) = x_gnarly.and_then(gnarly::open) {
        for (index, value) in gnarly::fields(&payload).unwrap_or_default() {
            let text = match index {
                3 | 4 | 5 | 9 | 10 => String::from_utf8_lossy(&value).into_owned(),
                _ => value
                    .iter()
                    .fold(0u64, |acc, b| (acc << 8) | u64::from(*b))
                    .to_string(),
            };
            out.push((format!("gnarly.{index}"), text));
        }
    }
    if let Some((_, _, payload)) = x_dynosaur.and_then(dynosaur::open) {
        for (tag, value) in dynosaur::fields(&payload).unwrap_or_default() {
            let text = match tag {
                43 | 46 | 48 | 56 => value.iter().map(|b| format!("{b:02x}")).collect(),
                _ => dynosaur::unscramble(&value).unwrap_or_else(|| format!("{value:?}")),
            };
            out.push((format!("dynosaur.{tag}"), text));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The parts of a captured signed query.
    struct Captured<'a> {
        query: &'a str,
        dyno: &'a str,
        ms_token: &'a str,
        gnarly: &'a str,
        signed: &'a str,
    }

    fn split(url: &str) -> Captured<'_> {
        let signed = url.split_once('?').map_or(url, |(_, query)| query);
        let (query, rest) = signed.split_once("&X-Dynosaur=").expect("X-Dynosaur");
        let (dyno, rest) = rest.split_once("&msToken=").expect("msToken");
        let (ms_token, rest) = rest.split_once("&X-Bogus=1&X-Gnarly=").expect("X-Gnarly");
        Captured {
            query,
            dyno,
            ms_token,
            gnarly: rest,
            signed,
        }
    }

    /// Values the web page had at the time; also in the captured signatures.
    fn extra() -> dynosaur::Extra {
        dynosaur::Extra {
            proof: 2_648_561_990,
            scm_version: "1.0.0.3058".into(),
            bundle_digest: "f740fd5f455bfc47da61751a70f009c9".into(),
            proof_hash: Some(0xb7e5_a9ea),
        }
    }

    fn reproduce(url: &str, body: &[u8], timestamp: u32, total: u32, signed: u32) {
        let c = split(url);
        let (gnarly_key, _) = gnarly::open(c.gnarly).expect("gnarly opens");
        let (header, dynosaur_key, _) = dynosaur::open(c.dyno).expect("dynosaur opens");
        assert_eq!(header, dynosaur::HEADER);
        let moment = Moment {
            timestamp,
            total_requests: total,
            signed_requests: signed,
            gnarly_field8: 1_774_394_973,
            dynosaur_field8: 1_774_395_623,
            gnarly_key,
            dynosaur_key,
        };
        let request = SignRequest {
            query: c.query,
            body,
            user_agent: vectors::USER_AGENT,
            ms_token: c.ms_token,
            page: "www.tiktok.com/login/qrcode",
        };
        assert_eq!(
            sign_at(&Profile::WEBMSSDK_5_3_3, &extra(), &request, &moment),
            c.signed
        );
    }

    #[test]
    fn reproduces_the_web_clients_get_signature() {
        reproduce(vectors::GET_QRCODE, b"", 1_797_353_150, 59_759, 21_367);
    }

    #[test]
    fn reproduces_the_web_clients_post_signature() {
        reproduce(
            vectors::STORE_REGION,
            vectors::STORE_REGION_BODY.as_bytes(),
            1_797_353_179,
            59_832,
            21_394,
        );
    }

    #[test]
    fn decodes_captured_fields() {
        let c = split(vectors::GET_QRCODE);
        let fields = decode(Some(c.gnarly), Some(c.dyno));
        let get = |k: &str| fields.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
        assert_eq!(get("gnarly.9"), Some("5.3.3"));
        assert_eq!(get("gnarly.7"), Some("2076588074"));
        assert_eq!(get("dynosaur.53"), Some("www.tiktok.com/login/qrcode"));
        assert_eq!(get("dynosaur.42"), Some("5.3.3"));
    }

    #[test]
    fn web_signer_output_opens_with_this_requests_hashes() {
        let signer = WebSigner::default();
        let request = SignRequest {
            query: "aid=1459&did=1",
            body: b"",
            user_agent: vectors::USER_AGENT,
            ms_token: "abc",
            page: "www.tiktok.com/login/qrcode",
        };
        let first = signer.sign(&request);
        let second = signer.sign(&request);
        assert_ne!(first, second, "fresh keys per request");
        let c = split(&first);
        let fields = decode(Some(c.gnarly), Some(c.dyno));
        let get = |k: &str| fields.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
        assert_eq!(
            get("gnarly.3"),
            Some(md5_hex(
                b"aid=1459&did=1&X-Dynosaur="
                    .iter()
                    .chain(c.dyno.as_bytes())
                    .chain(b"&msToken=abc")
                    .copied()
                    .collect::<Vec<_>>()
                    .as_slice()
            ))
        );
        assert_eq!(
            get("dynosaur.46"),
            Some(format!("{:08x}", dynosaur::hash(b"aid=1459&did=1")))
        );
        assert_eq!(get("gnarly.13"), Some("1".into()));
    }
}
