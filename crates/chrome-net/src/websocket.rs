//! WebSocket upgrades over the Chrome-profile client: the TLS handshake is
//! the client's own (with `http/1.1` as the only ALPN protocol, as Chrome
//! offers on a WebSocket connection), the upgrade request is an ordinary
//! HTTP/1.1 GET, and the caller frames the upgraded stream with its own
//! WebSocket library (`tokio_tungstenite::WebSocketStream::from_raw_socket`).

use http::header::{
    HeaderMap, HeaderValue, CONNECTION, SEC_WEBSOCKET_ACCEPT, SEC_WEBSOCKET_KEY,
    SEC_WEBSOCKET_VERSION, UPGRADE,
};
use http::{StatusCode, Version};

use base64::Engine as _;

/// `Sec-WebSocket-Accept` for a key (RFC 6455 §4.2.2).
pub fn accept_key(key: &str) -> String {
    const GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
    let digest = btls::sha::sha1(format!("{key}{GUID}").as_bytes());
    base64::engine::general_purpose::STANDARD.encode(digest)
}

/// Why an upgrade failed.
#[derive(Debug, thiserror::Error)]
pub enum UpgradeError {
    #[error("websocket: {0}")]
    Http(#[from] wreq::Error),
    /// The server answered something other than 101; the response's status
    /// and headers, for the caller to tell a refusal (401, 403) apart.
    #[error("websocket: the server answered {status}")]
    Refused {
        status: StatusCode,
        headers: HeaderMap,
    },
    #[error("websocket: {0}")]
    Handshake(&'static str),
}

/// An upgraded connection and the server's 101 response headers.
pub struct Upgraded {
    pub stream: wreq::Upgraded,
    pub headers: HeaderMap,
}

/// The headers' names as Chrome writes them in HTTP/1.1, in their order.
/// Left alone, the client writes them in lower case, which Discord's edge
/// answers with 403.
fn chrome_spelling(headers: &HeaderMap) -> wreq::header::OrigHeaderMap {
    let mut spelled = wreq::header::OrigHeaderMap::new();
    for name in headers.keys() {
        let written: String = match name.as_str() {
            "sec-websocket-extensions" => "Sec-WebSocket-Extensions".into(),
            "sec-websocket-key" => "Sec-WebSocket-Key".into(),
            "sec-websocket-protocol" => "Sec-WebSocket-Protocol".into(),
            "sec-websocket-version" => "Sec-WebSocket-Version".into(),
            plain => plain
                .split('-')
                .map(|word| match word.split_at_checked(1) {
                    Some((first, rest)) => first.to_ascii_uppercase() + rest,
                    None => String::new(),
                })
                .collect::<Vec<_>>()
                .join("-"),
        };
        spelled.insert(written);
    }
    spelled
}

/// Opens `url` (`wss://` or `ws://`) as a WebSocket through `client` and
/// returns the upgraded stream. `headers` are the caller's (Origin,
/// User-Agent, Cookie, subprotocols…); this adds the upgrade headers.
pub async fn upgrade(
    client: &wreq::Client,
    url: &str,
    headers: HeaderMap,
) -> Result<Upgraded, UpgradeError> {
    let url = if let Some(rest) = url.strip_prefix("wss://") {
        format!("https://{rest}")
    } else if let Some(rest) = url.strip_prefix("ws://") {
        format!("http://{rest}")
    } else {
        url.to_string()
    };
    let mut key = [0u8; 16];
    btls::rand::rand_bytes(&mut key).map_err(|_| UpgradeError::Handshake("no random bytes"))?;
    let key = base64::engine::general_purpose::STANDARD.encode(key);

    // Chromium 159's order (tests/fixtures/chromium-159-wss.json): Host,
    // Connection, Pragma, Cache-Control, User-Agent, Upgrade, Origin,
    // Sec-WebSocket-Version, Accept-Encoding, Accept-Language, Cookie,
    // Sec-WebSocket-Key, Sec-WebSocket-Extensions. Other headers of the
    // caller's (a subprotocol) go before the key. No
    // Sec-WebSocket-Extensions: the callers' WebSocket libraries do not
    // speak permessage-deflate.
    use http::header::{ACCEPT_ENCODING, ACCEPT_LANGUAGE, COOKIE, ORIGIN, USER_AGENT};
    let mut all = HeaderMap::new();
    // Host first, as Chrome sends it; left out, the client adds it last.
    let uri: http::Uri = url
        .parse()
        .map_err(|_| UpgradeError::Handshake("bad URL"))?;
    let authority = uri
        .authority()
        .ok_or(UpgradeError::Handshake("URL without a host"))?;
    let default_port = match uri.scheme_str() {
        Some("https") => 443,
        _ => 80,
    };
    let host = match authority.port_u16() {
        Some(port) if port != default_port => format!("{}:{port}", authority.host()),
        _ => authority.host().to_string(),
    };
    all.insert(
        http::header::HOST,
        HeaderValue::from_str(&host).map_err(|_| UpgradeError::Handshake("bad host"))?,
    );
    let put = |all: &mut HeaderMap, name: http::header::HeaderName| {
        for value in headers.get_all(&name) {
            all.append(name.clone(), value.clone());
        }
    };
    all.insert(CONNECTION, HeaderValue::from_static("Upgrade"));
    all.insert("pragma", HeaderValue::from_static("no-cache"));
    all.insert("cache-control", HeaderValue::from_static("no-cache"));
    put(&mut all, USER_AGENT);
    all.insert(UPGRADE, HeaderValue::from_static("websocket"));
    put(&mut all, ORIGIN);
    all.insert(SEC_WEBSOCKET_VERSION, HeaderValue::from_static("13"));
    all.insert(
        ACCEPT_ENCODING,
        HeaderValue::from_static("gzip, deflate, br, zstd"),
    );
    put(&mut all, ACCEPT_LANGUAGE);
    put(&mut all, COOKIE);
    for (name, value) in &headers {
        if !all.contains_key(name) {
            all.append(name.clone(), value.clone());
        }
    }
    all.insert(
        SEC_WEBSOCKET_KEY,
        HeaderValue::from_str(&key).map_err(|_| UpgradeError::Handshake("key"))?,
    );

    let spelled = chrome_spelling(&all);
    let response = client
        .get(&url)
        .version(Version::HTTP_11)
        .headers(all)
        .orig_headers(spelled)
        .send()
        .await?;
    let status = response.status();
    if status != StatusCode::SWITCHING_PROTOCOLS {
        return Err(UpgradeError::Refused {
            status,
            headers: response.headers().clone(),
        });
    }
    let headers = response.headers().clone();
    let accepted = headers
        .get(SEC_WEBSOCKET_ACCEPT)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v == accept_key(&key));
    if !accepted {
        return Err(UpgradeError::Handshake("bad Sec-WebSocket-Accept"));
    }
    let stream = response.upgrade().await?;
    Ok(Upgraded { stream, headers })
}

/// [`upgrade`] for a request built the `tungstenite` way
/// (`IntoClientRequest`): its URL and the caller's headers are kept; the
/// upgrade headers tungstenite put in (`Host`, `Connection`, `Upgrade`,
/// `Sec-WebSocket-Key`, `Sec-WebSocket-Version`) are made again here.
pub async fn upgrade_request(
    client: &wreq::Client,
    request: http::Request<()>,
) -> Result<Upgraded, UpgradeError> {
    let url = request.uri().to_string();
    let mut headers = request.into_parts().0.headers;
    for name in [
        http::header::HOST,
        CONNECTION,
        UPGRADE,
        SEC_WEBSOCKET_KEY,
        SEC_WEBSOCKET_VERSION,
    ] {
        headers.remove(name);
    }
    upgrade(client, &url, headers).await
}

#[cfg(test)]
mod tests {
    #[test]
    fn rfc_6455_example_key() {
        assert_eq!(
            super::accept_key("dGhlIHNhbXBsZSBub25jZQ=="),
            "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
        );
    }
}
