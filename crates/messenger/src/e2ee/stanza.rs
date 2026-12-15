//! Outgoing stanzas in WhatsApp's binary XML, with Messenger's device JIDs.
//!
//! Incoming stanzas are decoded by `wacore-binary`. Its encoder cannot
//! write a Messenger device JID (`<user>:<device>@msgr`), which the web
//! client sends as the `FB_JID` token (`246, user, device u16, "msgr"`),
//! so this client encodes what it sends itself, with the same token
//! dictionary.

use wacore_binary::token::{
    index_of_token, TokenKind, BINARY_20, BINARY_32, BINARY_8, DICTIONARY_0, FB_JID, JID_PAIR,
    LIST_16, LIST_8, LIST_EMPTY,
};

/// A JID: `user@server`, or a Messenger device `user:device@msgr`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Jid {
    pub user: String,
    pub device: Option<u16>,
    pub server: String,
}

impl Jid {
    /// The server JID (`s.whatsapp.net`).
    pub fn server() -> Self {
        Self {
            user: String::new(),
            device: None,
            server: "s.whatsapp.net".to_owned(),
        }
    }

    /// A Messenger account (`<id>@msgr`).
    pub fn user(id: &str) -> Self {
        Self {
            user: id.to_owned(),
            device: None,
            server: "msgr".to_owned(),
        }
    }

    /// One device of a Messenger account (`<id>:<device>@msgr`).
    pub fn device(id: &str, device: u16) -> Self {
        Self {
            user: id.to_owned(),
            device: Some(device),
            server: "msgr".to_owned(),
        }
    }

    /// Parses `user@server` or `user:device@server` (also `user.agent:device`).
    pub fn parse(text: &str) -> Option<Self> {
        let (left, server) = text.rsplit_once('@').unwrap_or(("", text));
        let (user, device) = match left.split_once(':') {
            Some((user, device)) => (user, device.parse().ok()),
            None => (left, None),
        };
        let user = user.split_once('.').map_or(user, |(u, _)| u);
        Some(Self {
            user: user.to_owned(),
            device,
            server: server.to_owned(),
        })
    }

    /// The account without the device.
    pub fn to_user(&self) -> Self {
        Self {
            device: None,
            ..self.clone()
        }
    }
}

impl std::fmt::Display for Jid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match (self.user.is_empty(), self.device) {
            (true, _) => write!(f, "{}", self.server),
            (false, Some(device)) => write!(f, "{}:{device}@{}", self.user, self.server),
            (false, None) => write!(f, "{}@{}", self.user, self.server),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Str(String),
    Jid(Jid),
}

impl From<&str> for Value {
    fn from(text: &str) -> Self {
        Value::Str(text.to_owned())
    }
}

impl From<String> for Value {
    fn from(text: String) -> Self {
        Value::Str(text)
    }
}

impl From<Jid> for Value {
    fn from(jid: Jid) -> Self {
        Value::Jid(jid)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    None,
    Bytes(Vec<u8>),
    Nodes(Vec<Stanza>),
}

/// An outgoing stanza.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stanza {
    pub tag: String,
    pub attrs: Vec<(String, Value)>,
    pub content: Content,
}

impl Stanza {
    pub fn new(tag: &str) -> Self {
        Self {
            tag: tag.to_owned(),
            attrs: Vec::new(),
            content: Content::None,
        }
    }

    pub fn attr(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.attrs.push((key.to_owned(), value.into()));
        self
    }

    pub fn bytes(mut self, bytes: impl Into<Vec<u8>>) -> Self {
        self.content = Content::Bytes(bytes.into());
        self
    }

    pub fn children(mut self, children: impl IntoIterator<Item = Stanza>) -> Self {
        self.content = Content::Nodes(children.into_iter().collect());
        self
    }

    /// The stanza in binary, with the leading format byte (0, plain).
    pub fn encode(&self) -> Vec<u8> {
        let mut out = vec![0u8];
        write_node(&mut out, self);
        out
    }
}

fn write_list_start(out: &mut Vec<u8>, size: usize) {
    if size == 0 {
        out.push(LIST_EMPTY);
    } else if size < 256 {
        out.push(LIST_8);
        out.push(size as u8);
    } else {
        out.push(LIST_16);
        out.extend_from_slice(&(size as u16).to_be_bytes());
    }
}

fn write_node(out: &mut Vec<u8>, node: &Stanza) {
    let has_content = node.content != Content::None;
    write_list_start(out, 1 + node.attrs.len() * 2 + usize::from(has_content));
    write_string(out, &node.tag);
    for (key, value) in &node.attrs {
        write_string(out, key);
        match value {
            Value::Str(text) => write_string(out, text),
            Value::Jid(jid) => write_jid(out, jid),
        }
    }
    match &node.content {
        Content::None => {}
        Content::Bytes(bytes) => write_bytes(out, bytes),
        Content::Nodes(children) => {
            write_list_start(out, children.len());
            for child in children {
                write_node(out, child);
            }
        }
    }
}

fn write_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
    let len = bytes.len();
    if len < 256 {
        out.push(BINARY_8);
        out.push(len as u8);
    } else if len < 1 << 20 {
        out.push(BINARY_20);
        out.push(((len >> 16) & 0x0f) as u8);
        out.push((len >> 8) as u8);
        out.push(len as u8);
    } else {
        out.push(BINARY_32);
        out.extend_from_slice(&(len as u32).to_be_bytes());
    }
    out.extend_from_slice(bytes);
}

fn write_string(out: &mut Vec<u8>, text: &str) {
    match index_of_token(text) {
        Some(TokenKind::Single(index)) => out.push(index),
        Some(TokenKind::Double(dict, index)) => {
            out.push(DICTIONARY_0 + dict);
            out.push(index);
        }
        None => write_bytes(out, text.as_bytes()),
    }
}

fn write_jid(out: &mut Vec<u8>, jid: &Jid) {
    // Messenger JIDs are always `FB_JID`, an account as device 0.
    match jid.device {
        _ if jid.server == "msgr" => {
            out.push(FB_JID);
            write_string(out, &jid.user);
            out.extend_from_slice(&jid.device.unwrap_or(0).to_be_bytes());
            write_string(out, &jid.server);
        }
        _ => {
            out.push(JID_PAIR);
            if jid.user.is_empty() {
                out.push(LIST_EMPTY);
            } else {
                write_string(out, &jid.user);
            }
            write_string(out, &jid.server);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wacore_decodes_what_this_encodes() {
        let stanza = Stanza::new("message")
            .attr("id", "7538669164152587166")
            .attr("to", Jid::device("100011317180769", 0))
            .attr("type", "text")
            .children([Stanza::new("participants").children([Stanza::new("to")
                .attr("jid", Jid::device("61597672918382", 1))
                .children([Stanza::new("enc")
                    .attr("v", "3")
                    .attr("type", "pkmsg")
                    .bytes(vec![0x33; 300])])])]);
        let bytes = stanza.encode();
        let node = wacore_binary::marshal::unmarshal_ref(&bytes[1..]).unwrap();
        let node = node.to_owned();
        assert_eq!(node.tag, "message");
        // wacore renders device 0 without it.
        assert_eq!(
            node.attrs.get("to").map(|v| v.to_string()).as_deref(),
            Some("100011317180769@msgr")
        );
        let Some(wacore_binary::NodeContent::Nodes(children)) = &node.content else {
            panic!("no children");
        };
        let Some(wacore_binary::NodeContent::Nodes(to)) = &children[0].content else {
            panic!("no participants");
        };
        assert_eq!(
            to[0].attrs.get("jid").map(|v| v.to_string()).as_deref(),
            Some("61597672918382:1@msgr")
        );
        let server = Stanza::new("iq").attr("to", Jid::server()).encode();
        let node = wacore_binary::marshal::unmarshal_ref(&server[1..])
            .unwrap()
            .to_owned();
        assert_eq!(
            node.attrs.get("to").map(|v| v.to_string()).as_deref(),
            Some("s.whatsapp.net")
        );
    }

    #[test]
    fn parses_jids() {
        assert_eq!(
            Jid::parse("61597672918382:1@msgr"),
            Some(Jid::device("61597672918382", 1))
        );
        assert_eq!(Jid::parse("5@msgr").unwrap().to_string(), "5@msgr");
        assert_eq!(Jid::server().to_string(), "s.whatsapp.net");
    }
}
