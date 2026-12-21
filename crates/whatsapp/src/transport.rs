//! The connections whatsapp-rust makes, as Chrome makes them
//! (`crm-chat-chrome-net`, `docs/plans/client-identity.md`).
//!
//! The linked device says it is Chrome on Linux (`session::device_props`).
//! whatsapp-rust's own transport and HTTP client speak rustls, whose
//! ClientHello is nobody's browser. These replace them: the chat socket
//! (`wss://web.whatsapp.com/ws/chat`) and media and version requests go
//! through BoringSSL with the current Chrome's TLS and HTTP/2 fingerprint and
//! the headers WhatsApp Web's page sends.

use std::sync::Arc;

use crm_chat_chrome_net::wreq;
use crm_chat_network::browser;
use futures_util::stream::{SplitSink, SplitStream};
use futures_util::{SinkExt, StreamExt, TryStreamExt};
use tokio::sync::Mutex;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use tokio_tungstenite::tungstenite::protocol::{CloseFrame, Role};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::WebSocketStream;
use whatsapp_rust::bytes::Bytes;
use whatsapp_rust::http::{HttpClient, HttpRequest, HttpResponse};
use whatsapp_rust::transport::{Transport, TransportEvent, TransportFactory};
use whatsapp_rust::wacore::net::{
    AsyncStreamingHttpResponse, DisconnectReason, HttpError, TransportError, WHATSAPP_WEB_ORIGIN,
    WHATSAPP_WEB_WS_URL,
};
use whatsapp_rust::{async_channel, async_trait};

/// The User-Agent of the Chrome the device says it is.
fn user_agent() -> String {
    browser::chrome_user_agent(browser::CHROME_MAJOR, browser::Platform::Linux)
}

type Socket = WebSocketStream<wreq::Upgraded>;

/// Opens the chat socket.
pub struct ChromeTransportFactory {
    url: String,
}

impl ChromeTransportFactory {
    pub fn new() -> Self {
        Self {
            url: WHATSAPP_WEB_WS_URL.to_string(),
        }
    }
}

impl Default for ChromeTransportFactory {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl TransportFactory for ChromeTransportFactory {
    async fn create_transport(
        &self,
    ) -> Result<(Arc<dyn Transport>, async_channel::Receiver<TransportEvent>), TransportError> {
        let user_agent = user_agent();
        let mut headers = wreq::header::HeaderMap::new();
        headers.insert(
            wreq::header::ORIGIN,
            wreq::header::HeaderValue::from_static(WHATSAPP_WEB_ORIGIN),
        );
        headers.insert(
            wreq::header::USER_AGENT,
            wreq::header::HeaderValue::from_str(&user_agent)?,
        );
        headers.insert(
            wreq::header::ACCEPT_LANGUAGE,
            wreq::header::HeaderValue::from_static("en-US,en;q=0.9"),
        );
        let client = crm_chat_chrome_net::websocket_client(&user_agent);
        let upgraded = crm_chat_chrome_net::websocket(&client, &self.url, headers).await?;
        let socket = WebSocketStream::from_raw_socket(upgraded.stream, Role::Client, None).await;
        Ok(from_socket(socket))
    }
}

const EVENT_CHANNEL_CAPACITY: usize = 64;

/// The socket as whatsapp-rust's [`Transport`] and its event channel, the
/// way whatsapp-rust-tokio-transport's `from_websocket` does it.
fn from_socket(socket: Socket) -> (Arc<dyn Transport>, async_channel::Receiver<TransportEvent>) {
    let (sink, stream) = socket.split();
    let (events, receiver) = async_channel::bounded(EVENT_CHANNEL_CAPACITY);
    let (shutdown, shutdown_rx) = tokio::sync::watch::channel(false);
    // Connected before any data.
    let _ = events.try_send(TransportEvent::Connected);
    tokio::spawn(read_pump(stream, events, shutdown_rx));
    let transport = Arc::new(ChromeTransport {
        sink: Mutex::new(Some(sink)),
        shutdown,
    });
    (transport, receiver)
}

struct ChromeTransport {
    sink: Mutex<Option<SplitSink<Socket, Message>>>,
    shutdown: tokio::sync::watch::Sender<bool>,
}

#[async_trait]
impl Transport for ChromeTransport {
    async fn send(&self, data: Bytes) -> Result<(), TransportError> {
        let mut sink = self.sink.lock().await;
        let sink = sink.as_mut().ok_or("socket is closed")?;
        sink.send(Message::Binary(data)).await?;
        Ok(())
    }

    async fn disconnect(&self) {
        let _ = self.shutdown.send(true);
        if let Some(mut sink) = self.sink.lock().await.take() {
            let _ = sink
                .send(Message::Close(Some(CloseFrame {
                    code: CloseCode::Normal,
                    reason: "".into(),
                })))
                .await;
        }
    }
}

async fn read_pump(
    mut stream: SplitStream<Socket>,
    events: async_channel::Sender<TransportEvent>,
    mut shutdown: tokio::sync::watch::Receiver<bool>,
) {
    let mut reason = DisconnectReason::Unknown;
    loop {
        let next = tokio::select! {
            _ = shutdown.changed() => break,
            next = stream.next() => next,
        };
        match next {
            Some(Ok(Message::Binary(data))) => {
                let sent = tokio::select! {
                    _ = shutdown.changed() => break,
                    sent = events.send(TransportEvent::DataReceived(data)) => sent,
                };
                if sent.is_err() {
                    break;
                }
            }
            Some(Ok(Message::Close(frame))) => {
                reason = DisconnectReason::ServerClose {
                    code: frame.as_ref().map(|frame| u16::from(frame.code)),
                    reason: frame
                        .map(|frame| frame.reason.to_string())
                        .unwrap_or_default(),
                };
                break;
            }
            // Pings are answered by tungstenite; WhatsApp sends no text.
            Some(Ok(_)) => {}
            Some(Err(err)) => {
                reason = DisconnectReason::ReadError(err.to_string());
                break;
            }
            None => {
                reason = DisconnectReason::StreamEnded;
                break;
            }
        }
    }
    if *shutdown.borrow() {
        let _ = tokio::time::timeout(
            std::time::Duration::from_millis(500),
            events.send(TransportEvent::Disconnected(reason)),
        )
        .await;
    } else {
        let _ = events.send(TransportEvent::Disconnected(reason)).await;
    }
}

/// Media, version and other HTTP requests of whatsapp-rust, through the
/// current Chrome's connection. Redirects are not followed (the core checks
/// the media host it asked for).
pub struct ChromeHttpClient {
    client: wreq::Client,
}

impl ChromeHttpClient {
    pub fn new() -> Result<Self, wreq::Error> {
        let user_agent = user_agent();
        let client = crm_chat_chrome_net::client_builder(&user_agent)
            .user_agent(user_agent)
            .redirect(wreq::redirect::Policy::none())
            .connect_timeout(std::time::Duration::from_secs(10))
            .build()?;
        Ok(Self { client })
    }

    fn request(&self, request: HttpRequest) -> Result<wreq::RequestBuilder, HttpError> {
        let method = wreq::Method::from_bytes(request.method.as_bytes())
            .map_err(|_| HttpError::adapter(Unsupported(request.method.clone())))?;
        let mut builder = self.client.request(method, &request.url);
        for (name, value) in &request.headers {
            builder = builder.header(name.as_str(), value.as_str());
        }
        if let Some(body) = request.body {
            builder = builder.body(body);
        }
        Ok(builder)
    }
}

#[derive(Debug, thiserror::Error)]
#[error("unsupported HTTP method {0}")]
struct Unsupported(String);

fn http_error(err: wreq::Error) -> HttpError {
    if err.is_timeout() {
        HttpError::timeout(err)
    } else {
        HttpError::adapter(err)
    }
}

#[async_trait]
impl HttpClient for ChromeHttpClient {
    async fn execute(&self, request: HttpRequest) -> Result<HttpResponse, HttpError> {
        let response = self.request(request)?.send().await.map_err(http_error)?;
        let status = response.status().as_u16();
        let body = response.bytes().await.map_err(http_error)?;
        Ok(HttpResponse::new(status, body.to_vec()))
    }

    fn supports_async_streaming(&self) -> bool {
        true
    }

    fn execute_async_streaming(
        &self,
        request: HttpRequest,
    ) -> Option<
        whatsapp_rust::wacore::runtime::BoxFuture<
            '_,
            Result<AsyncStreamingHttpResponse, HttpError>,
        >,
    > {
        Some(Box::pin(async move {
            let response = self.request(request)?.send().await.map_err(http_error)?;
            let status = response.status().as_u16();
            let body = response
                .bytes_stream()
                .map_err(std::io::Error::other)
                .into_async_read();
            Ok(AsyncStreamingHttpResponse::new(status, Box::pin(body)))
        }))
    }
}
