//! MCS, the protocol of Google's push connection (`mtalk.google.com:5228`
//! over TLS): what Play Services, Chrome and microG speak to receive FCM
//! pushes. Codec only, no I/O: the frames, the login, heartbeats, the data
//! messages that carry the pushes, and the acknowledgement that stops Google
//! from sending one again.
//!
//! It is the receiving half of route (b) in
//! `docs/plans/android-native-push.md`: our own connection to Google, for a
//! network that sends FCM but not Web Push. The checkin and the token
//! registration that come before it (`android.clients.google.com`) are not
//! here: what they claim to be is the owner's decision (that page,
//! "Impersonation").
//!
//! The messages are Chromium's `google_apis/gcm/protocol/mcs.proto`, with
//! only the fields used here; the tags and the version are
//! `google_apis/gcm/base/mcs_util.h` and `engine/connection_handler_impl.cc`.
//!
//! # Framing
//!
//! The client's first bytes are the version (41), then frames; the server
//! answers the same way. A frame is the message's tag (one byte), its length
//! as a varint (at most 5 bytes), then the message.

use prost::Message;

/// The protocol version, the first byte each way.
pub const VERSION: u8 = 41;

/// The largest message taken: Google's pushes are at most 4 KB of data, so
/// anything near this is a broken stream.
const MAX_MESSAGE: usize = 1 << 20;

/// The extension id of a selective acknowledgement in an [`IqStanza`].
const SELECTIVE_ACK: i32 = 12;

/// The message tags used here (`MCSProtoTag`).
pub mod tag {
    pub const HEARTBEAT_PING: u8 = 0;
    pub const HEARTBEAT_ACK: u8 = 1;
    pub const LOGIN_REQUEST: u8 = 2;
    pub const LOGIN_RESPONSE: u8 = 3;
    pub const CLOSE: u8 = 4;
    pub const IQ_STANZA: u8 = 7;
    pub const DATA_MESSAGE_STANZA: u8 = 8;
    pub const STREAM_ERROR_STANZA: u8 = 10;
}

#[derive(Clone, PartialEq, Message)]
pub struct HeartbeatPing {
    #[prost(int32, optional, tag = "1")]
    pub stream_id: Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub last_stream_id_received: Option<i32>,
    #[prost(int64, optional, tag = "3")]
    pub status: Option<i64>,
}

#[derive(Clone, PartialEq, Message)]
pub struct HeartbeatAck {
    #[prost(int32, optional, tag = "1")]
    pub stream_id: Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub last_stream_id_received: Option<i32>,
    #[prost(int64, optional, tag = "3")]
    pub status: Option<i64>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Setting {
    #[prost(string, tag = "1")]
    pub name: String,
    #[prost(string, tag = "2")]
    pub value: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct ErrorInfo {
    #[prost(int32, tag = "1")]
    pub code: i32,
    #[prost(string, optional, tag = "2")]
    pub message: Option<String>,
    #[prost(string, optional, tag = "3")]
    pub r#type: Option<String>,
}

#[derive(Clone, PartialEq, Message)]
pub struct HeartbeatConfig {
    #[prost(bool, optional, tag = "1")]
    pub upload_stat: Option<bool>,
    #[prost(string, optional, tag = "2")]
    pub ip: Option<String>,
    #[prost(int32, optional, tag = "3")]
    pub interval_ms: Option<i32>,
}

#[derive(Clone, PartialEq, Message)]
pub struct LoginRequest {
    /// The client's name; may be empty.
    #[prost(string, tag = "1")]
    pub id: String,
    #[prost(string, tag = "2")]
    pub domain: String,
    #[prost(string, tag = "3")]
    pub user: String,
    #[prost(string, tag = "4")]
    pub resource: String,
    #[prost(string, tag = "5")]
    pub auth_token: String,
    #[prost(string, optional, tag = "6")]
    pub device_id: Option<String>,
    #[prost(int64, optional, tag = "7")]
    pub last_rmq_id: Option<i64>,
    #[prost(message, repeated, tag = "8")]
    pub setting: Vec<Setting>,
    /// Pushes received since the last acknowledgement: Google drops them
    /// instead of sending them again.
    #[prost(string, repeated, tag = "10")]
    pub received_persistent_id: Vec<String>,
    #[prost(bool, optional, tag = "12")]
    pub adaptive_heartbeat: Option<bool>,
    #[prost(bool, optional, tag = "14")]
    pub use_rmq2: Option<bool>,
    #[prost(int64, optional, tag = "15")]
    pub account_id: Option<i64>,
    /// `ANDROID_ID` (2), the only one.
    #[prost(int32, optional, tag = "16")]
    pub auth_service: Option<i32>,
    #[prost(int32, optional, tag = "17")]
    pub network_type: Option<i32>,
    #[prost(int64, optional, tag = "18")]
    pub status: Option<i64>,
}

#[derive(Clone, PartialEq, Message)]
pub struct LoginResponse {
    #[prost(string, tag = "1")]
    pub id: String,
    #[prost(string, optional, tag = "2")]
    pub jid: Option<String>,
    #[prost(message, optional, tag = "3")]
    pub error: Option<ErrorInfo>,
    #[prost(message, repeated, tag = "4")]
    pub setting: Vec<Setting>,
    #[prost(int32, optional, tag = "5")]
    pub stream_id: Option<i32>,
    #[prost(int32, optional, tag = "6")]
    pub last_stream_id_received: Option<i32>,
    #[prost(message, optional, tag = "7")]
    pub heartbeat_config: Option<HeartbeatConfig>,
    #[prost(int64, optional, tag = "8")]
    pub server_timestamp: Option<i64>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Extension {
    #[prost(int32, tag = "1")]
    pub id: i32,
    #[prost(bytes = "vec", tag = "2")]
    pub data: Vec<u8>,
}

#[derive(Clone, PartialEq, Message)]
pub struct IqStanza {
    #[prost(int64, optional, tag = "1")]
    pub rmq_id: Option<i64>,
    /// GET 0, SET 1, RESULT 2, IQ_ERROR 3.
    #[prost(int32, tag = "2")]
    pub r#type: i32,
    #[prost(string, tag = "3")]
    pub id: String,
    #[prost(string, optional, tag = "4")]
    pub from: Option<String>,
    #[prost(string, optional, tag = "5")]
    pub to: Option<String>,
    #[prost(message, optional, tag = "6")]
    pub error: Option<ErrorInfo>,
    #[prost(message, optional, tag = "7")]
    pub extension: Option<Extension>,
    #[prost(string, optional, tag = "8")]
    pub persistent_id: Option<String>,
    #[prost(int32, optional, tag = "9")]
    pub stream_id: Option<i32>,
    #[prost(int32, optional, tag = "10")]
    pub last_stream_id_received: Option<i32>,
}

#[derive(Clone, PartialEq, Message)]
pub struct SelectiveAck {
    #[prost(string, repeated, tag = "1")]
    pub id: Vec<String>,
}

#[derive(Clone, PartialEq, Message)]
pub struct AppData {
    #[prost(string, tag = "1")]
    pub key: String,
    #[prost(string, tag = "2")]
    pub value: String,
}

/// A push. `from` is the sender (the network's Firebase project number);
/// `app_data` is what the network sent as the message's `data`, plus
/// Google's own keys; `raw_data` is a Web Push body sent over FCM.
#[derive(Clone, PartialEq, Message)]
pub struct DataMessageStanza {
    #[prost(string, optional, tag = "2")]
    pub id: Option<String>,
    #[prost(string, tag = "3")]
    pub from: String,
    #[prost(string, optional, tag = "4")]
    pub to: Option<String>,
    #[prost(string, tag = "5")]
    pub category: String,
    #[prost(string, optional, tag = "6")]
    pub token: Option<String>,
    #[prost(message, repeated, tag = "7")]
    pub app_data: Vec<AppData>,
    #[prost(bool, optional, tag = "8")]
    pub from_trusted_server: Option<bool>,
    /// The id to acknowledge it by.
    #[prost(string, optional, tag = "9")]
    pub persistent_id: Option<String>,
    #[prost(int32, optional, tag = "10")]
    pub stream_id: Option<i32>,
    #[prost(int32, optional, tag = "11")]
    pub last_stream_id_received: Option<i32>,
    #[prost(string, optional, tag = "13")]
    pub reg_id: Option<String>,
    #[prost(int64, optional, tag = "16")]
    pub device_user_id: Option<i64>,
    #[prost(int32, optional, tag = "17")]
    pub ttl: Option<i32>,
    #[prost(int64, optional, tag = "18")]
    pub sent: Option<i64>,
    #[prost(int32, optional, tag = "19")]
    pub queued: Option<i32>,
    #[prost(int64, optional, tag = "20")]
    pub status: Option<i64>,
    #[prost(bytes = "vec", optional, tag = "21")]
    pub raw_data: Option<Vec<u8>>,
    #[prost(bool, optional, tag = "24")]
    pub immediate_ack: Option<bool>,
}

impl DataMessageStanza {
    /// The value of `key` in the push's data.
    pub fn data(&self, key: &str) -> Option<&str> {
        self.app_data
            .iter()
            .find(|entry| entry.key == key)
            .map(|entry| entry.value.as_str())
    }
}

/// A message from Google.
#[derive(Debug, Clone, PartialEq)]
pub enum Packet {
    HeartbeatPing(HeartbeatPing),
    HeartbeatAck(HeartbeatAck),
    LoginResponse(LoginResponse),
    Close,
    Iq(IqStanza),
    Data(DataMessageStanza),
    /// A tag not read here (presence, stream errors, …), as it came.
    Other {
        tag: u8,
        message: Vec<u8>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The server speaks another version.
    Version(u8),
    /// A length over 5 bytes, or over [`MAX_MESSAGE`].
    Length,
    /// A message that does not decode as its tag says.
    Message { tag: u8 },
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Version(version) => write!(f, "MCS version {version}, not {VERSION}"),
            Self::Length => f.write_str("an MCS frame with a bad length"),
            Self::Message { tag } => write!(f, "an MCS message (tag {tag}) that does not decode"),
        }
    }
}

impl std::error::Error for Error {}

/// One frame: the tag, the length, the message.
pub fn frame(tag: u8, message: &impl Message) -> Vec<u8> {
    let length = message.encoded_len();
    let mut out = Vec::with_capacity(1 + prost::length_delimiter_len(length) + length);
    out.push(tag);
    message
        .encode_length_delimited(&mut out)
        .expect("a Vec grows");
    out
}

/// What the client sends first: the version, then the login.
pub fn hello(login: &LoginRequest) -> Vec<u8> {
    let mut out = vec![VERSION];
    out.extend(frame(tag::LOGIN_REQUEST, login));
    out
}

/// The login of a checked-in device: its android id and security token (the
/// checkin's answer), and the pushes received since the last
/// acknowledgement. `client` names the client; may be empty.
pub fn login_request(
    client: &str,
    android_id: u64,
    security_token: u64,
    received: Vec<String>,
) -> LoginRequest {
    LoginRequest {
        id: client.to_owned(),
        domain: "mcs.android.com".to_owned(),
        user: android_id.to_string(),
        resource: android_id.to_string(),
        auth_token: security_token.to_string(),
        device_id: Some(format!("android-{android_id:x}")),
        last_rmq_id: Some(1),
        setting: vec![Setting {
            name: "new_vc".to_owned(),
            value: "1".to_owned(),
        }],
        received_persistent_id: received,
        adaptive_heartbeat: Some(false),
        use_rmq2: Some(true),
        account_id: None,
        auth_service: Some(2),
        network_type: Some(1),
        status: None,
    }
}

/// The answer to Google's heartbeat ping.
pub fn heartbeat_ack() -> Vec<u8> {
    frame(tag::HEARTBEAT_ACK, &HeartbeatAck::default())
}

/// A heartbeat of our own, to keep the connection open through NATs.
pub fn heartbeat_ping() -> Vec<u8> {
    frame(tag::HEARTBEAT_PING, &HeartbeatPing::default())
}

/// Acknowledges pushes by their persistent ids, so that Google does not
/// send them again on the next connection.
pub fn selective_ack(ids: Vec<String>) -> Vec<u8> {
    let ack = SelectiveAck { id: ids };
    frame(
        tag::IQ_STANZA,
        &IqStanza {
            r#type: 1,
            id: String::new(),
            extension: Some(Extension {
                id: SELECTIVE_ACK,
                data: ack.encode_to_vec(),
            }),
            ..IqStanza::default()
        },
    )
}

/// Reads Google's side of the connection from bytes as they arrive.
#[derive(Debug, Default)]
pub struct Decoder {
    buffer: Vec<u8>,
    versioned: bool,
}

impl Decoder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Bytes as they came off the connection.
    pub fn push(&mut self, bytes: &[u8]) {
        self.buffer.extend_from_slice(bytes);
    }

    /// The next whole message, `None` until one has arrived. An error
    /// leaves the stream unusable: close the connection.
    pub fn packet(&mut self) -> Result<Option<Packet>, Error> {
        if !self.versioned {
            let Some(&version) = self.buffer.first() else {
                return Ok(None);
            };
            if version != VERSION {
                return Err(Error::Version(version));
            }
            self.buffer.remove(0);
            self.versioned = true;
        }
        let Some(&tag) = self.buffer.first() else {
            return Ok(None);
        };
        let Some((length, used)) = varint(&self.buffer[1..])? else {
            return Ok(None);
        };
        if length > MAX_MESSAGE {
            return Err(Error::Length);
        }
        let start = 1 + used;
        if self.buffer.len() < start + length {
            return Ok(None);
        }
        let message: Vec<u8> = self.buffer.drain(..start + length).skip(start).collect();
        packet(tag, message).map(Some)
    }
}

/// A varint length at the start of `bytes`: its value and size, `None` if
/// it has not all arrived.
fn varint(bytes: &[u8]) -> Result<Option<(usize, usize)>, Error> {
    let mut value: u64 = 0;
    for (index, &byte) in bytes.iter().enumerate() {
        if index == 5 {
            return Err(Error::Length);
        }
        value |= u64::from(byte & 0x7f) << (7 * index);
        if byte & 0x80 == 0 {
            let value = usize::try_from(value).map_err(|_| Error::Length)?;
            return Ok(Some((value, index + 1)));
        }
    }
    if bytes.len() >= 5 {
        return Err(Error::Length);
    }
    Ok(None)
}

fn packet(tag: u8, message: Vec<u8>) -> Result<Packet, Error> {
    let bad = |_| Error::Message { tag };
    Ok(match tag {
        tag::HEARTBEAT_PING => {
            Packet::HeartbeatPing(HeartbeatPing::decode(&*message).map_err(bad)?)
        }
        tag::HEARTBEAT_ACK => Packet::HeartbeatAck(HeartbeatAck::decode(&*message).map_err(bad)?),
        tag::LOGIN_RESPONSE => {
            Packet::LoginResponse(LoginResponse::decode(&*message).map_err(bad)?)
        }
        tag::CLOSE => Packet::Close,
        tag::IQ_STANZA => Packet::Iq(IqStanza::decode(&*message).map_err(bad)?),
        tag::DATA_MESSAGE_STANZA => {
            Packet::Data(DataMessageStanza::decode(&*message).map_err(bad)?)
        }
        tag => Packet::Other { tag, message },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A push written out by hand from `mcs.proto`'s field numbers, so the
    /// numbers are checked against the protocol and not against prost: from
    /// "622", category "cat", data `k=v`, persistent id "p", raw data 1 2.
    const PUSH: [u8; 28] = [
        tag::DATA_MESSAGE_STANZA,
        26,
        0x1a,
        3,
        b'6',
        b'2',
        b'2', // 3 from
        0x2a,
        3,
        b'c',
        b'a',
        b't', // 5 category
        0x3a,
        6,
        0x0a,
        1,
        b'k',
        0x12,
        1,
        b'v', // 7 app_data
        0x4a,
        1,
        b'p', // 9 persistent_id
        0xaa,
        0x01,
        2,
        1,
        2, // 21 raw_data
    ];

    fn after_version(bytes: &[u8]) -> Decoder {
        let mut decoder = Decoder::new();
        decoder.push(&[VERSION]);
        decoder.push(bytes);
        decoder
    }

    #[test]
    fn a_push_written_by_hand_reads() {
        let mut decoder = after_version(&PUSH);
        let Some(Packet::Data(push)) = decoder.packet().unwrap() else {
            panic!("a data message");
        };
        assert_eq!(push.from, "622");
        assert_eq!(push.category, "cat");
        assert_eq!(push.data("k"), Some("v"));
        assert_eq!(push.data("x"), None);
        assert_eq!(push.persistent_id.as_deref(), Some("p"));
        assert_eq!(push.raw_data.as_deref(), Some(&[1u8, 2][..]));
        assert_eq!(decoder.packet().unwrap(), None);
    }

    #[test]
    fn a_push_read_a_byte_at_a_time_is_the_same_push() {
        let mut decoder = Decoder::new();
        let mut packets = Vec::new();
        for byte in std::iter::once(VERSION).chain(PUSH) {
            decoder.push(&[byte]);
            while let Some(packet) = decoder.packet().unwrap() {
                packets.push(packet);
            }
        }
        assert_eq!(packets.len(), 1);
        assert!(matches!(&packets[0], Packet::Data(push) if push.from == "622"));
    }

    #[test]
    fn another_version_is_refused() {
        let mut decoder = Decoder::new();
        decoder.push(&[38, 0, 0]);
        assert_eq!(decoder.packet(), Err(Error::Version(38)));
    }

    #[test]
    fn a_length_of_more_than_five_bytes_is_refused() {
        let mut decoder = after_version(&[tag::DATA_MESSAGE_STANZA, 0x80, 0x80, 0x80, 0x80, 0x80]);
        assert_eq!(decoder.packet(), Err(Error::Length));
        let mut decoder = after_version(&[tag::DATA_MESSAGE_STANZA, 0x80, 0x80, 0x80, 0x10]);
        assert_eq!(
            decoder.packet(),
            Err(Error::Length),
            "over the largest message"
        );
    }

    #[test]
    fn frames_follow_one_another_and_a_long_one_waits_for_its_end() {
        let big = DataMessageStanza {
            from: "1".into(),
            category: "c".into(),
            app_data: vec![AppData {
                key: "body".into(),
                value: "x".repeat(300),
            }],
            ..DataMessageStanza::default()
        };
        let mut bytes = heartbeat_ping();
        bytes.extend(frame(tag::DATA_MESSAGE_STANZA, &big));
        bytes.extend(frame(tag::CLOSE, &HeartbeatAck::default()));
        let mut decoder = after_version(&bytes[..bytes.len() - 10]);
        assert!(matches!(
            decoder.packet().unwrap(),
            Some(Packet::HeartbeatPing(_))
        ));
        assert_eq!(decoder.packet().unwrap(), None, "the push is not all here");
        decoder.push(&bytes[bytes.len() - 10..]);
        assert_eq!(decoder.packet().unwrap(), Some(Packet::Data(big)));
        assert_eq!(decoder.packet().unwrap(), Some(Packet::Close));
        assert_eq!(decoder.packet().unwrap(), None);
    }

    #[test]
    fn a_heartbeat_is_a_tag_and_an_empty_message() {
        assert_eq!(heartbeat_ack(), [tag::HEARTBEAT_ACK, 0]);
        assert_eq!(heartbeat_ping(), [tag::HEARTBEAT_PING, 0]);
    }

    #[test]
    fn the_login_names_the_device_and_what_was_received() {
        let hello = hello(&login_request("", 4_660, 99, vec!["0:1".into()]));
        assert_eq!(hello[0], VERSION);
        assert_eq!(hello[1], tag::LOGIN_REQUEST);
        let (length, used) = varint(&hello[2..]).unwrap().unwrap();
        assert_eq!(hello.len(), 2 + used + length);
        let login = LoginRequest::decode(&hello[2 + used..]).unwrap();
        assert_eq!(login.user, "4660");
        assert_eq!(login.resource, "4660");
        assert_eq!(login.auth_token, "99");
        assert_eq!(login.device_id.as_deref(), Some("android-1234"));
        assert_eq!(login.domain, "mcs.android.com");
        assert_eq!(login.auth_service, Some(2));
        assert_eq!(login.received_persistent_id, ["0:1"]);
    }

    #[test]
    fn a_selective_ack_carries_the_ids_in_extension_twelve() {
        let bytes = selective_ack(vec!["a".into(), "b".into()]);
        let mut decoder = after_version(&bytes);
        let Some(Packet::Iq(iq)) = decoder.packet().unwrap() else {
            panic!("an iq");
        };
        assert_eq!(iq.r#type, 1);
        let extension = iq.extension.unwrap();
        assert_eq!(extension.id, 12);
        assert_eq!(
            SelectiveAck::decode(&*extension.data).unwrap().id,
            ["a", "b"]
        );
    }

    #[test]
    fn an_unknown_tag_is_handed_over_as_it_came() {
        let mut decoder = after_version(&[tag::STREAM_ERROR_STANZA, 2, 0x0a, 0]);
        assert_eq!(
            decoder.packet().unwrap(),
            Some(Packet::Other {
                tag: tag::STREAM_ERROR_STANZA,
                message: vec![0x0a, 0],
            })
        );
    }

    #[test]
    fn a_message_that_does_not_decode_is_an_error() {
        // Field 3 (from) as a varint, then a truncated string.
        let mut decoder = after_version(&[tag::DATA_MESSAGE_STANZA, 3, 0x1a, 5, b'x']);
        assert_eq!(
            decoder.packet(),
            Err(Error::Message {
                tag: tag::DATA_MESSAGE_STANZA
            })
        );
    }
}
