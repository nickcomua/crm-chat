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
    AsyncStreamingHttpResponse, DisconnectReason, HttpError, TransportError, UploadBody,
    WHATSAPP_WEB_ORIGIN, WHATSAPP_WEB_WS_URL,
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

/// How much of an upload is read at a time.
const UPLOAD_PIECE: usize = 64 * 1024;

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

    fn supports_upload_streaming(&self) -> bool {
        true
    }

    /// Media goes out this way only. Runs on a blocking thread of the
    /// runtime: it reads `body` there and hands the pieces to the request,
    /// which waits for them, so a large file is never whole in memory.
    fn execute_upload(
        &self,
        mut request: HttpRequest,
        body: UploadBody,
        content_length: u64,
    ) -> Result<HttpResponse, HttpError> {
        let runtime = tokio::runtime::Handle::try_current().map_err(HttpError::adapter)?;
        request.body = None;
        let (pieces, receiver) = tokio::sync::mpsc::channel::<std::io::Result<Bytes>>(2);
        let stream = futures_util::stream::unfold(receiver, |mut receiver| async move {
            receiver.recv().await.map(|piece| (piece, receiver))
        });
        // With its length, the body is not sent chunked.
        let sending = self
            .request(request)?
            .header(wreq::header::CONTENT_LENGTH, content_length)
            .body(wreq::Body::wrap_stream(stream))
            .send();
        let answer = runtime.spawn(async move {
            let response = sending.await.map_err(http_error)?;
            let status = response.status().as_u16();
            let body = response.bytes().await.map_err(http_error)?;
            Ok(HttpResponse::new(status, body.to_vec()))
        });
        let mut body = std::io::Read::take(body, content_length);
        loop {
            let mut piece = vec![0; UPLOAD_PIECE];
            let read = match std::io::Read::read(&mut body, &mut piece) {
                Ok(0) => break,
                Ok(read) => read,
                Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(err) => {
                    let _ = pieces.blocking_send(Err(err));
                    break;
                }
            };
            piece.truncate(read);
            // The request ended early: its answer says why.
            if pieces.blocking_send(Ok(piece.into())).is_err() {
                break;
            }
        }
        drop(pieces);
        runtime.block_on(answer).map_err(HttpError::adapter)?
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

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    use super::*;

    /// Without it whatsapp-rust sends no photo, voice message or file.
    #[tokio::test]
    async fn an_upload_is_streamed_whole_with_its_length() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/mms", listener.local_addr().unwrap());
        let file: Vec<u8> = (0..300_000u32).map(|at| at as u8).collect();
        let length = file.len();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut got = Vec::new();
            loop {
                let mut piece = [0; 8192];
                let read = socket.read(&mut piece).await.unwrap();
                got.extend_from_slice(&piece[..read]);
                let head = got.windows(4).position(|end| end == b"\r\n\r\n");
                if read == 0 || head.is_some_and(|head| got.len() >= head + 4 + length) {
                    let body = got.split_off(head.unwrap() + 4);
                    socket
                        .write_all(b"HTTP/1.1 401 No\r\nContent-Length: 2\r\n\r\nno")
                        .await
                        .unwrap();
                    return (String::from_utf8(got).unwrap().to_lowercase(), body);
                }
            }
        });
        let sent = file.clone();
        let answer = tokio::task::spawn_blocking(move || {
            let client = ChromeHttpClient::new().unwrap();
            assert!(client.supports_upload_streaming());
            client.execute_upload(
                HttpRequest::post(url),
                Box::new(std::io::Cursor::new(sent)),
                length as u64,
            )
        })
        .await
        .unwrap()
        .unwrap();
        // A refusal is an answer: whatsapp-rust renews its media login on it.
        assert_eq!(answer.status_code, 401);
        let (head, body) = server.await.unwrap();
        assert!(head.contains("content-length: 300000"), "{head}");
        assert!(!head.contains("transfer-encoding"), "{head}");
        assert_eq!(body, file);
    }
}
