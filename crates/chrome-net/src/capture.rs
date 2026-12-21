//! A local HTTPS server that records what each client shows of itself: the
//! ClientHello, the negotiated ALPN, and the start of the first request
//! (HTTP/2 frames or the HTTP/1.1 head). It answers 200, or 101 to a
//! WebSocket upgrade, so a client's request completes.
//!
//! It serves a fresh self-signed certificate for `localhost`. Real Chrome
//! reaches it with `--ignore-certificate-errors` (`examples/capture.rs`);
//! the tests reach it with certificate verification off, which changes
//! nothing in the ClientHello.

use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};

use btls::asn1::Asn1Time;
use btls::ec::{EcGroup, EcKey};
use btls::hash::MessageDigest;
use btls::nid::Nid;
use btls::pkey::PKey;
use btls::ssl::{AlpnError, SslAcceptor, SslMethod};
use btls::x509::extension::SubjectAlternativeName;
use btls::x509::{X509Builder, X509NameBuilder};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;

use crate::fingerprint::{self, ClientHello, Http2Start};

/// The page served to a plain request: it opens a WebSocket back to the
/// server, so one visit by a browser shows both kinds of connection.
const PAGE: &str = "<!doctype html><title>capture</title><script>new WebSocket(`wss://${location.host}/ws`)</script>";

/// What one connection showed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Capture {
    pub client_hello: ClientHello,
    pub ja3: String,
    pub ja3n: String,
    pub ja4: String,
    /// The protocol the server picked from the client's ALPN list.
    pub negotiated_alpn: Option<String>,
    pub http2: Option<Http2Start>,
    /// The Akamai HTTP/2 fingerprint, when the connection was HTTP/2.
    pub akamai: Option<String>,
    /// The HTTP/1.1 request line and header names, when it was HTTP/1.1.
    pub http1: Option<(String, Vec<String>)>,
}

/// A running capture server.
pub struct CaptureServer {
    pub port: u16,
    captures: mpsc::UnboundedReceiver<Capture>,
}

impl CaptureServer {
    /// Listens on 127.0.0.1 at `port` (0 for any free port).
    pub async fn start(port: u16) -> io::Result<Self> {
        let acceptor = acceptor().map_err(io::Error::other)?;
        let listener = TcpListener::bind(("127.0.0.1", port)).await?;
        let port = listener.local_addr()?.port();
        let (tx, captures) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let acceptor = acceptor.clone();
                let tx = tx.clone();
                tokio::spawn(async move {
                    if let Ok(capture) = serve(acceptor, stream).await {
                        let _ = tx.send(capture);
                    }
                });
            }
        });
        Ok(Self { port, captures })
    }

    /// The next connection's capture.
    pub async fn next(&mut self) -> Option<Capture> {
        self.captures.recv().await
    }
}

fn acceptor() -> Result<SslAcceptor, btls::error::ErrorStack> {
    let group = EcGroup::from_curve_name(Nid::X9_62_PRIME256V1)?;
    let key = PKey::from_ec_key(EcKey::generate(&group)?)?;
    let mut name = X509NameBuilder::new()?;
    name.append_entry_by_text("CN", "localhost")?;
    let name = name.build();
    let mut cert = X509Builder::new()?;
    cert.set_version(2)?;
    cert.set_subject_name(&name)?;
    cert.set_issuer_name(&name)?;
    cert.set_pubkey(&key)?;
    let not_before = Asn1Time::days_from_now(0)?;
    let not_after = Asn1Time::days_from_now(1)?;
    cert.set_not_before(&not_before)?;
    cert.set_not_after(&not_after)?;
    let san = SubjectAlternativeName::new()
        .dns("localhost")
        .build(&cert.x509v3_context(None, None))?;
    cert.append_extension(&san)?;
    cert.sign(&key, MessageDigest::sha256())?;
    let cert = cert.build();

    let mut builder = SslAcceptor::mozilla_intermediate_v5(SslMethod::tls())?;
    builder.set_certificate(&cert)?;
    builder.set_private_key(&key)?;
    builder.set_alpn_select_callback(|_, client| {
        for wanted in [&b"h2"[..], b"http/1.1"] {
            let mut list = client;
            while let Some((&len, rest)) = list.split_first() {
                let (proto, rest) = rest.split_at((len as usize).min(rest.len()));
                if proto == wanted {
                    return Ok(proto);
                }
                list = rest;
            }
        }
        Err(AlpnError::NOACK)
    });
    Ok(builder.build())
}

async fn serve(acceptor: SslAcceptor, mut tcp: TcpStream) -> io::Result<Capture> {
    // The first record, read before the handshake and replayed into it.
    let mut first = Vec::new();
    let mut chunk = [0u8; 4096];
    while fingerprint::record_len(&first).is_none_or(|len| first.len() < len) {
        let n = tcp.read(&mut chunk).await?;
        if n == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        first.extend_from_slice(&chunk[..n]);
    }
    let len = fingerprint::record_len(&first).unwrap_or(0);
    let hello = ClientHello::parse(&first[..len]).map_err(io::Error::other)?;

    let stream = Prefixed {
        prefix: first,
        pos: 0,
        inner: tcp,
    };
    let ssl = btls::ssl::Ssl::new(acceptor.context()).map_err(io::Error::other)?;
    let mut tls = tokio_btls::SslStream::new(ssl, stream).map_err(io::Error::other)?;
    Pin::new(&mut tls)
        .accept()
        .await
        .map_err(|e| io::Error::other(format!("handshake: {e:?}")))?;
    let negotiated_alpn = tls
        .ssl()
        .selected_alpn_protocol()
        .map(|p| String::from_utf8_lossy(p).into_owned());

    let mut capture = Capture {
        ja3: hello.ja3(),
        ja3n: hello.ja3n(),
        ja4: hello.ja4(),
        client_hello: hello,
        negotiated_alpn: negotiated_alpn.clone(),
        http2: None,
        akamai: None,
        http1: None,
    };

    let mut buf = Vec::new();
    if negotiated_alpn.as_deref() == Some("h2") {
        let start = loop {
            match fingerprint::parse_http2_start(&buf).map_err(io::Error::other)? {
                Some(start) => break start,
                None => {
                    let n = tls.read(&mut chunk).await?;
                    if n == 0 {
                        return Err(io::ErrorKind::UnexpectedEof.into());
                    }
                    buf.extend_from_slice(&chunk[..n]);
                }
            }
        };
        // SETTINGS, the ACK of the client's, then `:status 200` and
        // `content-type: text/html` on stream 1, and the page.
        let mut reply = Vec::new();
        reply.extend_from_slice(&[0, 0, 0, 4, 0, 0, 0, 0, 0]);
        reply.extend_from_slice(&[0, 0, 0, 4, 1, 0, 0, 0, 0]);
        let block: &[u8] = b"\x88\x0f\x10\x09text/html";
        reply.extend_from_slice(&[0, 0, block.len() as u8, 1, 0x4, 0, 0, 0, 1]);
        reply.extend_from_slice(block);
        let len = PAGE.len();
        reply.extend_from_slice(&[
            (len >> 16) as u8,
            (len >> 8) as u8,
            len as u8,
            0,
            0x1,
            0,
            0,
            0,
            1,
        ]);
        reply.extend_from_slice(PAGE.as_bytes());
        tls.write_all(&reply).await?;
        tls.flush().await?;
        capture.akamai = Some(start.akamai());
        capture.http2 = Some(start);
    } else {
        while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
            let n = tls.read(&mut chunk).await?;
            if n == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            buf.extend_from_slice(&chunk[..n]);
        }
        let head = String::from_utf8_lossy(&buf).into_owned();
        let key = head.split("\r\n").find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("sec-websocket-key")
                .then(|| value.trim().to_string())
        });
        let reply = match key {
            Some(key) => format!(
                "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n",
                crate::websocket::accept_key(&key)
            ),
            None => format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\n\r\n{PAGE}",
                PAGE.len()
            ),
        };
        tls.write_all(reply.as_bytes()).await?;
        tls.flush().await?;
        capture.http1 = Some(fingerprint::http1_header_order(&head));
    }
    // Let the client read the answer before the connection closes.
    tokio::spawn(async move {
        let mut sink = [0u8; 4096];
        let _ = tokio::time::timeout(std::time::Duration::from_secs(5), async {
            while matches!(tls.read(&mut sink).await, Ok(n) if n > 0) {}
        })
        .await;
    });
    Ok(capture)
}

/// A stream that first replays bytes already read from it.
struct Prefixed {
    prefix: Vec<u8>,
    pos: usize,
    inner: TcpStream,
}

impl AsyncRead for Prefixed {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        if self.pos < self.prefix.len() {
            let n = (self.prefix.len() - self.pos).min(buf.remaining());
            let pos = self.pos;
            buf.put_slice(&self.prefix[pos..pos + n]);
            self.pos += n;
            return Poll::Ready(Ok(()));
        }
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

impl AsyncWrite for Prefixed {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(cx, buf)
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}
