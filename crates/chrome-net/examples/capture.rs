//! Records what real Chrome shows a server, for the fixtures the
//! fingerprint test compares our client with.
//!
//! ```sh
//! cargo run -p crm-chat-chrome-net --example capture -- 8443 3
//! # in another shell, one request per capture:
//! chromium --headless=new --ignore-certificate-errors --user-data-dir=$(mktemp -d) \
//!   --dump-dom https://localhost:8443/
//! chromium --headless=new --ignore-certificate-errors --user-data-dir=$(mktemp -d) \
//!   --virtual-time-budget=3000 --dump-dom \
//!   'data:text/html,<script>new WebSocket("wss://localhost:8443/ws")</script>'
//! ```
//!
//! Prints one JSON capture per connection on standard output.

use crm_chat_chrome_net::capture::CaptureServer;

#[tokio::main]
async fn main() {
    let mut args = std::env::args().skip(1);
    let port = args.next().and_then(|p| p.parse().ok()).unwrap_or(8443);
    let count: usize = args.next().and_then(|n| n.parse().ok()).unwrap_or(1);
    let mut server = CaptureServer::start(port).await.expect("listen");
    eprintln!("capture: listening on https://localhost:{}/", server.port);
    for _ in 0..count {
        let Some(capture) = server.next().await else {
            break;
        };
        println!("{}", serde_json::to_string_pretty(&capture).expect("json"));
    }
}
