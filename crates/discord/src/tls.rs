//! Connections as Chrome makes them (`crm-chat-chrome-net`): BoringSSL with
//! the TLS and HTTP/2 fingerprint of the Chrome the account's identity
//! names, for REST and for both WebSockets.

use crate::error::{Error, Result};

/// A WebSocket to Discord over the Chrome-profile connection.
pub type WsStream = tokio_tungstenite::WebSocketStream<crm_chat_chrome_net::wreq::Upgraded>;

/// Opens the WebSocket a `tungstenite` request describes (URL and headers)
/// as the Chrome of `user_agent`.
pub async fn connect_ws(
    request: tokio_tungstenite::tungstenite::handshake::client::Request,
    user_agent: &str,
) -> std::result::Result<WsStream, String> {
    let client = crm_chat_chrome_net::websocket_client(user_agent);
    let upgraded = crm_chat_chrome_net::websocket_request(&client, request)
        .await
        .map_err(|err| err.to_string())?;
    Ok(tokio_tungstenite::WebSocketStream::from_raw_socket(
        upgraded.stream,
        tokio_tungstenite::tungstenite::protocol::Role::Client,
        None,
    )
    .await)
}

/// An HTTP client that connects as the Chrome of `user_agent`.
pub fn http_client(user_agent: &str) -> Result<crm_chat_chrome_net::wreq::Client> {
    crm_chat_chrome_net::client_builder(user_agent)
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(Error::Http)
}
