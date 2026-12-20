//! What a server sees of a client before it reads a single request: the TLS
//! ClientHello and, over HTTP/2, the connection's first frames. JA3, JA4 and
//! the Akamai HTTP/2 fingerprint are computed from them.
//!
//! The parser takes raw bytes, so the same code reads a capture of real
//! Chrome (`examples/capture.rs`) and our own client (`tests/fingerprint.rs`).

use serde::{Deserialize, Serialize};

/// A GREASE value (RFC 8701): `0x?a?a` with both bytes equal.
pub fn is_grease(value: u16) -> bool {
    value & 0x0f0f == 0x0a0a && value >> 8 == value & 0xff
}

/// Every GREASE value is written as this one, so two hellos compare equal.
pub const GREASE: u16 = 0x0a0a;

fn normal(value: u16) -> u16 {
    if is_grease(value) {
        GREASE
    } else {
        value
    }
}

/// The parts of a ClientHello that make up a fingerprint. GREASE values are
/// written as [`GREASE`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientHello {
    /// The record layer's version.
    pub record_version: u16,
    /// `legacy_version` (0x0303 for TLS 1.2 and 1.3).
    pub version: u16,
    pub session_id_len: usize,
    pub ciphers: Vec<u16>,
    /// Extension types in the order sent.
    pub extensions: Vec<u16>,
    pub server_name: Option<String>,
    pub alpn: Vec<String>,
    pub supported_groups: Vec<u16>,
    pub key_share_groups: Vec<u16>,
    pub ec_point_formats: Vec<u8>,
    pub signature_algorithms: Vec<u16>,
    pub supported_versions: Vec<u16>,
    pub psk_key_exchange_modes: Vec<u8>,
    pub compress_certificate: Vec<u16>,
    /// ALPS (`application_settings`), old (17513) or new (17613) codepoint,
    /// with the protocols it names.
    pub application_settings: Option<(u16, Vec<String>)>,
    /// The trust anchor IDs of the `trust_anchors` extension (0xca34), hex:
    /// Chrome asks for the roots of its root store by ID.
    pub trust_anchors: Option<String>,
    /// The length of each extension's body, by type, in the order sent. Key
    /// shares, pre-shared keys and ECH carry random bytes but fixed lengths.
    pub extension_lengths: Vec<(u16, usize)>,
}

/// Why bytes are not a ClientHello.
#[derive(Debug, PartialEq, Eq)]
pub struct NotAClientHello(pub &'static str);

impl std::fmt::Display for NotAClientHello {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "not a ClientHello: {}", self.0)
    }
}

impl std::error::Error for NotAClientHello {}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], NotAClientHello> {
        if self.0.len() < n {
            return Err(NotAClientHello("truncated"));
        }
        let (head, rest) = self.0.split_at(n);
        self.0 = rest;
        Ok(head)
    }
    fn u8(&mut self) -> Result<u8, NotAClientHello> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, NotAClientHello> {
        let b = self.take(2)?;
        Ok(u16::from_be_bytes([b[0], b[1]]))
    }
    fn u24(&mut self) -> Result<usize, NotAClientHello> {
        let b = self.take(3)?;
        Ok((b[0] as usize) << 16 | (b[1] as usize) << 8 | b[2] as usize)
    }
    fn vec8(&mut self) -> Result<Reader<'a>, NotAClientHello> {
        let n = self.u8()? as usize;
        Ok(Reader(self.take(n)?))
    }
    fn vec16(&mut self) -> Result<Reader<'a>, NotAClientHello> {
        let n = self.u16()? as usize;
        Ok(Reader(self.take(n)?))
    }
    fn u16s(mut self) -> Result<Vec<u16>, NotAClientHello> {
        let mut out = Vec::new();
        while !self.0.is_empty() {
            out.push(normal(self.u16()?));
        }
        Ok(out)
    }
    fn strings8(mut self) -> Result<Vec<String>, NotAClientHello> {
        let mut out = Vec::new();
        while !self.0.is_empty() {
            let s = self.vec8()?;
            out.push(String::from_utf8_lossy(s.0).into_owned());
        }
        Ok(out)
    }
}

/// How many bytes the first TLS record needs in all, once its 5-byte header
/// is in `buf`; `None` before that.
pub fn record_len(buf: &[u8]) -> Option<usize> {
    (buf.len() >= 5).then(|| 5 + u16::from_be_bytes([buf[3], buf[4]]) as usize)
}

impl ClientHello {
    /// Parses the first TLS record of a connection. Chrome's hello fits in
    /// one record even with a post-quantum key share.
    pub fn parse(record: &[u8]) -> Result<Self, NotAClientHello> {
        let mut r = Reader(record);
        if r.u8()? != 0x16 {
            return Err(NotAClientHello("not a handshake record"));
        }
        let record_version = r.u16()?;
        let mut r = r.vec16()?;
        if r.u8()? != 1 {
            return Err(NotAClientHello("not a ClientHello message"));
        }
        let len = r.u24()?;
        let mut r = Reader(r.take(len)?);
        let version = r.u16()?;
        r.take(32)?;
        let session_id_len = r.vec8()?.0.len();
        let ciphers = r.vec16()?.u16s()?;
        r.vec8()?;
        let mut hello = ClientHello {
            record_version,
            version,
            session_id_len,
            ciphers,
            extensions: Vec::new(),
            server_name: None,
            alpn: Vec::new(),
            supported_groups: Vec::new(),
            key_share_groups: Vec::new(),
            ec_point_formats: Vec::new(),
            signature_algorithms: Vec::new(),
            supported_versions: Vec::new(),
            psk_key_exchange_modes: Vec::new(),
            compress_certificate: Vec::new(),
            application_settings: None,
            trust_anchors: None,
            extension_lengths: Vec::new(),
        };
        let mut exts = r.vec16()?;
        while !exts.0.is_empty() {
            let ty = normal(exts.u16()?);
            let mut body = exts.vec16()?;
            hello.extensions.push(ty);
            hello.extension_lengths.push((ty, body.0.len()));
            match ty {
                0 => {
                    let mut list = body.vec16()?;
                    if list.u8()? == 0 {
                        let name = list.vec16()?;
                        hello.server_name = Some(String::from_utf8_lossy(name.0).into_owned());
                    }
                }
                10 => hello.supported_groups = body.vec16()?.u16s()?,
                11 => hello.ec_point_formats = body.vec8()?.0.to_vec(),
                13 => hello.signature_algorithms = body.vec16()?.u16s()?,
                16 => hello.alpn = body.vec16()?.strings8()?,
                27 => hello.compress_certificate = body.vec8()?.u16s()?,
                43 => hello.supported_versions = body.vec8()?.u16s()?,
                45 => hello.psk_key_exchange_modes = body.vec8()?.0.to_vec(),
                51 => {
                    let mut shares = body.vec16()?;
                    while !shares.0.is_empty() {
                        hello.key_share_groups.push(normal(shares.u16()?));
                        shares.vec16()?;
                    }
                }
                0xca34 => {
                    let list = body.vec16()?;
                    hello.trust_anchors =
                        Some(list.0.iter().map(|b| format!("{b:02x}")).collect());
                }
                17513 | 17613 => {
                    hello.application_settings = Some((ty, body.vec16()?.strings8()?));
                }
                _ => {}
            }
        }
        Ok(hello)
    }

    /// The extensions sorted: Chrome shuffles them on every connection
    /// (since Chrome 110), so only the set can be compared.
    pub fn extension_set(&self) -> Vec<u16> {
        let mut set = self.extensions.clone();
        set.sort_unstable();
        set
    }

    /// The extension lengths sorted by type, for the same reason.
    pub fn extension_length_set(&self) -> Vec<(u16, usize)> {
        let mut set = self.extension_lengths.clone();
        set.sort_unstable();
        set
    }

    /// The JA3 string: version, ciphers, extensions in the order sent,
    /// groups, point formats; GREASE left out.
    pub fn ja3(&self) -> String {
        fn join<T: ToString>(values: impl Iterator<Item = T>) -> String {
            values.map(|v| v.to_string()).collect::<Vec<_>>().join("-")
        }
        let no_grease = |v: &&u16| **v != GREASE;
        format!(
            "{},{},{},{},{}",
            self.version,
            join(self.ciphers.iter().filter(no_grease)),
            join(self.extensions.iter().filter(no_grease)),
            join(self.supported_groups.iter().filter(no_grease)),
            join(self.ec_point_formats.iter()),
        )
    }

    /// JA3 with the extensions sorted ("JA3N"), stable across Chrome's
    /// shuffling.
    pub fn ja3n(&self) -> String {
        let mut sorted = self.clone();
        sorted.extensions = self.extension_set();
        sorted.ja3()
    }

    /// The JA4 fingerprint (FoxIO's JA4, `t13d1516h2_8daaf6152771_…`).
    pub fn ja4(&self) -> String {
        let real = |v: &&u16| **v != GREASE;
        let version = match self.supported_versions.iter().filter(real).max() {
            Some(0x0304) => "13",
            Some(0x0303) => "12",
            Some(0x0302) => "11",
            Some(0x0301) => "10",
            _ => match self.version {
                0x0303 => "12",
                _ => "00",
            },
        };
        let sni = if self.server_name.is_some() { 'd' } else { 'i' };
        let ciphers: Vec<u16> = self.ciphers.iter().filter(real).copied().collect();
        let extensions: Vec<u16> = self.extensions.iter().filter(real).copied().collect();
        let alpn = match self.alpn.first().map(|a| a.as_bytes()) {
            Some([only]) => format!("{}{}", *only as char, *only as char),
            Some([first, .., last]) => format!("{}{}", *first as char, *last as char),
            _ => "00".into(),
        };
        let hex = |values: &[u16]| {
            values
                .iter()
                .map(|v| format!("{v:04x}"))
                .collect::<Vec<_>>()
                .join(",")
        };
        let hash = |text: &str| {
            if text.is_empty() {
                return "000000000000".to_string();
            }
            btls::sha::sha256(text.as_bytes())[..6]
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        };
        let mut sorted_ciphers = ciphers.clone();
        sorted_ciphers.sort_unstable();
        let mut sorted_exts: Vec<u16> = extensions
            .iter()
            .copied()
            .filter(|e| *e != 0 && *e != 16)
            .collect();
        sorted_exts.sort_unstable();
        let sigalgs: Vec<u16> = self
            .signature_algorithms
            .iter()
            .filter(real)
            .copied()
            .collect();
        let ext_part = if sigalgs.is_empty() {
            hex(&sorted_exts)
        } else {
            format!("{}_{}", hex(&sorted_exts), hex(&sigalgs))
        };
        format!(
            "t{version}{sni}{:02}{:02}{alpn}_{}_{}",
            ciphers.len().min(99),
            extensions.len().min(99),
            hash(&hex(&sorted_ciphers)),
            hash(&ext_part),
        )
    }
}

/// The client's side of an HTTP/2 connection up to its first request: what
/// the Akamai fingerprint is made of, and the request's header order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Http2Start {
    /// SETTINGS, in the order sent.
    pub settings: Vec<(u16, u32)>,
    /// The connection-level WINDOW_UPDATE increment, 0 for none.
    pub window_update: u32,
    /// PRIORITY frames before the first request: (stream, exclusive,
    /// depends on, weight).
    pub priority_frames: Vec<(u32, bool, u32, u8)>,
    /// The first HEADERS frame's priority: (exclusive, depends on, weight).
    pub headers_priority: Option<(bool, u32, u8)>,
    /// Every header name of the first request, pseudo-headers first, in
    /// order.
    pub header_order: Vec<String>,
}

impl Http2Start {
    /// The Akamai fingerprint: `settings|window_update|priority|pseudo`.
    pub fn akamai(&self) -> String {
        let settings = self
            .settings
            .iter()
            .map(|(id, value)| format!("{id}:{value}"))
            .collect::<Vec<_>>()
            .join(";");
        let priority = if self.priority_frames.is_empty() {
            "0".to_string()
        } else {
            self.priority_frames
                .iter()
                .map(|(stream, exclusive, dep, weight)| {
                    format!("{stream}:{}:{dep}:{weight}", u8::from(*exclusive))
                })
                .collect::<Vec<_>>()
                .join(",")
        };
        let pseudo = self
            .header_order
            .iter()
            .filter_map(|name| name.strip_prefix(':'))
            .map(|name| &name[..1])
            .collect::<Vec<_>>()
            .join(",");
        format!("{settings}|{}|{priority}|{pseudo}", self.window_update)
    }
}

/// The client connection preface.
pub const H2_PREFACE: &[u8] = b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n";

/// Reads [`Http2Start`] from the bytes a client sent after the TLS
/// handshake, once they hold the first complete HEADERS frame; `Ok(None)`
/// while more bytes are needed.
pub fn parse_http2_start(buf: &[u8]) -> Result<Option<Http2Start>, &'static str> {
    if buf.len() < H2_PREFACE.len() {
        return Ok(None);
    }
    if &buf[..H2_PREFACE.len()] != H2_PREFACE {
        return Err("no HTTP/2 preface");
    }
    let mut rest = &buf[H2_PREFACE.len()..];
    let mut start = Http2Start {
        settings: Vec::new(),
        window_update: 0,
        priority_frames: Vec::new(),
        headers_priority: None,
        header_order: Vec::new(),
    };
    let mut block = Vec::new();
    loop {
        if rest.len() < 9 {
            return Ok(None);
        }
        let len = (rest[0] as usize) << 16 | (rest[1] as usize) << 8 | rest[2] as usize;
        let (ty, flags) = (rest[3], rest[4]);
        let stream = u32::from_be_bytes([rest[5], rest[6], rest[7], rest[8]]) & 0x7fff_ffff;
        if rest.len() < 9 + len {
            return Ok(None);
        }
        let mut payload = &rest[9..9 + len];
        rest = &rest[9 + len..];
        match ty {
            // SETTINGS (not the ACK).
            4 if flags & 1 == 0 => {
                for entry in payload.as_chunks::<6>().0 {
                    start.settings.push((
                        u16::from_be_bytes([entry[0], entry[1]]),
                        u32::from_be_bytes([entry[2], entry[3], entry[4], entry[5]]),
                    ));
                }
            }
            8 if stream == 0 && payload.len() == 4 => {
                start.window_update =
                    u32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]])
                        & 0x7fff_ffff;
            }
            2 if payload.len() == 5 => {
                let dep = u32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]]);
                start.priority_frames.push((
                    stream,
                    dep >> 31 == 1,
                    dep & 0x7fff_ffff,
                    payload[4],
                ));
            }
            // HEADERS, then CONTINUATION.
            1 | 9 => {
                if ty == 1 {
                    if flags & 0x8 != 0 {
                        let pad = *payload.first().ok_or("bad padding")? as usize;
                        payload = payload
                            .get(1..payload.len().saturating_sub(pad))
                            .ok_or("bad padding")?;
                    }
                    if flags & 0x20 != 0 {
                        let p = payload.get(..5).ok_or("bad priority")?;
                        let dep = u32::from_be_bytes([p[0], p[1], p[2], p[3]]);
                        start.headers_priority = Some((dep >> 31 == 1, dep & 0x7fff_ffff, p[4]));
                        payload = &payload[5..];
                    }
                }
                block.extend_from_slice(payload);
                if flags & 0x4 != 0 {
                    let mut decoder = hpack::Decoder::new();
                    let fields = decoder.decode(&block).map_err(|_| "bad HPACK block")?;
                    start.header_order = fields
                        .into_iter()
                        .map(|(name, _)| String::from_utf8_lossy(&name).into_owned())
                        .collect();
                    return Ok(Some(start));
                }
            }
            _ => {}
        }
    }
}

/// The header names of an HTTP/1.1 request head, in order, lowercased, and
/// its request line.
pub fn http1_header_order(head: &str) -> (String, Vec<String>) {
    let mut lines = head.split("\r\n");
    let request_line = lines.next().unwrap_or_default().to_string();
    let names = lines
        .take_while(|line| !line.is_empty())
        .filter_map(|line| line.split_once(':'))
        .map(|(name, _)| name.trim().to_ascii_lowercase())
        .collect();
    (request_line, names)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grease_values() {
        assert!(is_grease(0x0a0a));
        assert!(is_grease(0xfafa));
        assert!(!is_grease(0x0a1a));
        assert!(!is_grease(0x1301));
    }

    #[test]
    fn akamai_string_of_chrome_settings() {
        let start = Http2Start {
            settings: vec![(1, 65536), (2, 0), (4, 6291456), (6, 262144)],
            window_update: 15663105,
            priority_frames: vec![],
            headers_priority: Some((true, 0, 255)),
            header_order: vec![
                ":method".into(),
                ":authority".into(),
                ":scheme".into(),
                ":path".into(),
                "user-agent".into(),
            ],
        };
        assert_eq!(
            start.akamai(),
            "1:65536;2:0;4:6291456;6:262144|15663105|0|m,a,s,p"
        );
    }
}
