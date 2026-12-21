//! Our client's hello and HTTP/2 start, pinned to real Chromium 159's.
//!
//! The fixtures were captured from Chromium 159.0.8154.58 with
//! `examples/capture.rs` (see there): one page load over HTTP/2 and the
//! WebSocket the page opened. Each test points our client at the same
//! capture server and compares what it shows.

use crm_chat_chrome_net::capture::{Capture, CaptureServer};
use crm_chat_chrome_net::fingerprint::ClientHello;
use crm_chat_chrome_net::wreq::header::{HeaderMap, HeaderName, HeaderValue};
use crm_chat_chrome_net::{wreq, Profile};

fn fixture(name: &str) -> Capture {
    let text = match name {
        "https" => include_str!("fixtures/chromium-159-https.json"),
        "wss" => include_str!("fixtures/chromium-159-wss.json"),
        _ => unreachable!(),
    };
    serde_json::from_str(text).expect("fixture")
}

/// The parts of a hello that do not change from one connection to the
/// next: the extension order is shuffled, the ECH GREASE payload changes
/// size, and a resumed connection adds `pre_shared_key` (41).
fn stable(hello: &ClientHello) -> ClientHello {
    let mut hello = hello.clone();
    let varies = |ty: u16| ty == 41 || ty == 0xfe0d;
    hello.extensions = hello
        .extension_set()
        .into_iter()
        .filter(|ty| *ty != 41)
        .collect();
    hello.extension_lengths = hello
        .extension_length_set()
        .into_iter()
        .filter(|(ty, _)| !varies(*ty))
        .collect();
    hello
}

fn ja4(hello: &ClientHello) -> String {
    let mut hello = hello.clone();
    hello.extensions.retain(|ty| *ty != 41);
    hello.ja4()
}

fn client() -> wreq::Client {
    // Certificate verification is off for the capture server's self-signed
    // certificate; it does not change the hello.
    wreq::Client::builder()
        .emulation(Profile { major: 159 }.emulation())
        .tls_cert_verification(false)
        .build()
        .expect("client")
}

/// What `websocket_client` builds, without certificate verification.
fn websocket_client() -> wreq::Client {
    wreq::Client::builder()
        .emulation(Profile { major: 159 }.websocket_emulation())
        .tls_cert_verification(false)
        .build()
        .expect("client")
}

/// The request headers Chromium sent, in its order, with its values for
/// the ones whose value matters to the order alone.
fn chrome_page_headers() -> HeaderMap {
    let mut headers = HeaderMap::new();
    for (name, value) in [
        ("sec-ch-ua", r#""Chromium";v="159", "Not/A)Brand";v="8""#),
        ("sec-ch-ua-mobile", "?0"),
        ("sec-ch-ua-platform", r#""Linux""#),
        ("upgrade-insecure-requests", "1"),
        ("user-agent", "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/159.0.0.0 Safari/537.36"),
        ("accept", "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,image/apng,*/*;q=0.8,application/signed-exchange;v=b3;q=0.7"),
        ("sec-fetch-site", "none"),
        ("sec-fetch-mode", "navigate"),
        ("sec-fetch-user", "?1"),
        ("sec-fetch-dest", "document"),
        ("accept-encoding", "gzip, deflate, br, zstd"),
        ("accept-language", "en-US,en;q=0.9"),
        ("priority", "u=0, i"),
    ] {
        headers.insert(
            HeaderName::from_static(name),
            HeaderValue::from_static(value),
        );
    }
    headers
}

#[tokio::test]
async fn https_hello_and_http2_match_chromium_159() {
    let chrome = fixture("https");
    let mut server = CaptureServer::start(0).await.expect("server");
    let url = format!("https://localhost:{}/", server.port);
    let response = client()
        .get(&url)
        .headers(chrome_page_headers())
        .send()
        .await
        .expect("request");
    assert_eq!(response.status(), 200);
    let ours = server.next().await.expect("capture");

    assert_eq!(stable(&ours.client_hello), stable(&chrome.client_hello));
    assert_eq!(ja4(&ours.client_hello), ja4(&chrome.client_hello));
    assert_eq!(ours.ja4, "t13d1517h2_8daaf6152771_cb7bf5808d99");
    assert_eq!(ours.negotiated_alpn.as_deref(), Some("h2"));
    assert_eq!(ours.akamai, chrome.akamai);
    let (ours_h2, chrome_h2) = (ours.http2.expect("h2"), chrome.http2.expect("h2"));
    assert_eq!(ours_h2.headers_priority, chrome_h2.headers_priority);
    assert_eq!(ours_h2.header_order, chrome_h2.header_order);
}

#[tokio::test]
async fn websocket_hello_and_upgrade_match_chromium_159() {
    let chrome = fixture("wss");
    let mut server = CaptureServer::start(0).await.expect("server");
    let port = server.port;
    let mut headers = HeaderMap::new();
    for (name, value) in [
        ("origin", format!("https://localhost:{port}")),
        ("user-agent", "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/159.0.0.0 Safari/537.36".into()),
        ("accept-language", "en-US,en;q=0.9".into()),
    ] {
        headers.insert(
            HeaderName::from_static(name),
            HeaderValue::from_str(&value).expect("value"),
        );
    }
    let upgraded = crm_chat_chrome_net::websocket(
        &websocket_client(),
        &format!("wss://localhost:{port}/ws"),
        headers,
    )
    .await
    .expect("upgrade");
    drop(upgraded);
    let ours = server.next().await.expect("capture");

    assert_eq!(stable(&ours.client_hello), stable(&chrome.client_hello));
    assert_eq!(ja4(&ours.client_hello), ja4(&chrome.client_hello));
    assert_eq!(ours.negotiated_alpn.as_deref(), Some("http/1.1"));
    let (_, ours_order) = ours.http1.expect("http/1.1");
    let (_, mut chrome_order) = chrome.http1.expect("http/1.1");
    // permessage-deflate is not offered (see `websocket.rs`).
    chrome_order.retain(|name| name != "sec-websocket-extensions");
    assert_eq!(ours_order, chrome_order);
}

#[test]
fn chromium_159_fixtures_say_what_the_docs_say() {
    let https = fixture("https");
    assert_eq!(https.ja4, "t13d1517h2_8daaf6152771_cb7bf5808d99");
    assert_eq!(
        https.akamai.as_deref(),
        Some("1:65536;2:0;4:6291456;6:262144|15663105|0|m,a,s,p")
    );
    assert_eq!(
        ja4(&fixture("wss").client_hello),
        "t13d1516h1_8daaf6152771_5b37b36a67c0"
    );
}
