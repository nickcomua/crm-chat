//! Step sentences as `scenarios/STEPS.md` writes them, with placeholders
//! (`A sends {text} to {chat}`), made into regexes, and what the
//! placeholders name: chats, messages, kinds of media, a chat's state, a
//! connection state.

use std::time::Duration;

use anyhow::{bail, Result};
use crm_chat_core::{Connection, MediaKind};
use regex::Regex;

const KIND: &str =
    "photo|video|voice message|round video message|document|music file|GIF|sticker|view-once photo";
const CHAT: &str = r#"the chat with B|the chat with A|the group "[^"]*"|the channel "[^"]*"|the topic "[^"]*" of the forum "[^"]*"|A's own notes"#;
const STATE: &str =
    "not pinned|pinned|archived|in the main list|not marked unread|marked unread|not muted|muted|read";
const CONN: &str = "connecting|ready|waiting for the network|logged out";

/// A sentence's regex: each placeholder one capture group.
pub fn compile(sentence: &str) -> Regex {
    let msg = format!(r#"(?:"[^"]*"|(?:A|B)'s last (?:{KIND}))(?: in (?:{CHAT}))?"#);
    let mut out = String::from("^");
    let mut rest = sentence;
    while let Some(start) = rest.find('{') {
        out.push_str(&regex::escape(&rest[..start]));
        let end = rest[start..].find('}').expect("a closed placeholder") + start;
        let group = match &rest[start + 1..end] {
            "text" | "emoji" => r#""([^"]*)""#.to_owned(),
            "n" | "s" => r"(\d+)".to_owned(),
            "chat" => format!("({CHAT})"),
            "msg" => format!("({msg})"),
            "kind" => format!("({KIND})"),
            "state" => format!("({STATE})"),
            "conn" => format!("({CONN})"),
            other => panic!("no placeholder {{{other}}} in {sentence:?}"),
        };
        out.push_str(&group);
        rest = &rest[end + 1..];
    }
    out.push_str(&regex::escape(rest));
    out.push('$');
    // "1 vote" and "2 votes": the noun after a number may take an s.
    let out = out
        .replace(r"(\d+) vote", r"(\d+) votes?")
        .replace(r"(\d+) notification", r"(\d+) notifications?")
        .replace(r"(\d+) message", r"(\d+) messages?")
        .replace(r"(\d+) comment", r"(\d+) comments?")
        .replace(r"(\d+) scheduled message", r"(\d+) scheduled messages?")
        .replace(r"(\d+) pages", r"(\d+) pages?");
    Regex::new(&out).unwrap_or_else(|error| panic!("{sentence:?}: {error}"))
}

/// A check's own bound, `… within {s} seconds`, taken off the sentence.
pub fn within(step: &str) -> (&str, Option<Duration>) {
    let re = regex::Regex::new(r"^(.*) within (\d+) seconds?$").expect("a regex");
    match re.captures(step) {
        Some(caps) => {
            let seconds = caps[2].parse().unwrap_or(15);
            let start = caps.get(1).map(|m| m.end()).unwrap_or(step.len());
            (&step[..start], Some(Duration::from_secs(seconds)))
        }
        None => (step, None),
    }
}

/// A chat of A's, as a scenario names it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ChatRef {
    /// `the chat with B` (also `the chat with A`, from B's side).
    Direct,
    Group(String),
    Channel(String),
    Topic {
        topic: String,
        forum: String,
    },
    Notes,
}

impl ChatRef {
    pub fn parse(text: &str) -> Result<Self> {
        let quoted = |s: &str| -> Vec<String> {
            s.split('"')
                .enumerate()
                .filter(|(i, _)| i % 2 == 1)
                .map(|(_, part)| part.to_owned())
                .collect()
        };
        Ok(match text {
            "the chat with B" | "the chat with A" => Self::Direct,
            "A's own notes" => Self::Notes,
            _ if text.starts_with("the group ") => Self::Group(quoted(text).remove(0)),
            _ if text.starts_with("the channel ") => Self::Channel(quoted(text).remove(0)),
            _ if text.starts_with("the topic ") => {
                let mut names = quoted(text);
                let forum = names.remove(1);
                Self::Topic {
                    topic: names.remove(0),
                    forum,
                }
            }
            other => bail!("not a chat: {other:?}"),
        })
    }
}

impl std::fmt::Display for ChatRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Direct => write!(f, "the chat with B"),
            Self::Group(name) => write!(f, "the group {name:?}"),
            Self::Channel(name) => write!(f, "the channel {name:?}"),
            Self::Topic { topic, forum } => write!(f, "the topic {topic:?} of the forum {forum:?}"),
            Self::Notes => write!(f, "A's own notes"),
        }
    }
}

/// Who sent a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    A,
    B,
}

/// A kind of message the scenarios name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Photo,
    Video,
    Voice,
    Round,
    Document,
    Music,
    Gif,
    Sticker,
    ViewOnce,
}

impl Kind {
    pub fn parse(text: &str) -> Result<Self> {
        Ok(match text {
            "photo" | "photos" => Self::Photo,
            "video" => Self::Video,
            "voice message" => Self::Voice,
            "round video message" => Self::Round,
            "document" => Self::Document,
            "music file" => Self::Music,
            "GIF" => Self::Gif,
            "sticker" => Self::Sticker,
            "view-once photo" => Self::ViewOnce,
            other => bail!("not a kind of message: {other:?}"),
        })
    }

    pub fn media(self) -> MediaKind {
        match self {
            Self::Photo | Self::ViewOnce => MediaKind::Photo,
            Self::Video => MediaKind::Video,
            Self::Voice => MediaKind::Voice,
            Self::Round => MediaKind::VideoNote,
            Self::Document => MediaKind::Document,
            Self::Music => MediaKind::Audio,
            Self::Gif => MediaKind::Animation,
            Self::Sticker => MediaKind::Sticker,
        }
    }

    /// The sample's file name in the samples directory.
    pub fn sample(self) -> &'static str {
        match self {
            Self::Photo | Self::ViewOnce => "photo.jpg",
            Self::Video => "video.mp4",
            Self::Voice => "voice.ogg",
            Self::Round => "round.mp4",
            Self::Document => "document.pdf",
            Self::Music => "music.mp3",
            Self::Gif => "gif.mp4",
            Self::Sticker => "sticker.webp",
        }
    }
}

/// A message as a scenario names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MsgRef {
    pub what: Named,
    /// `… in {chat}`: the copy in that chat.
    pub chat: Option<ChatRef>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Named {
    /// By its text.
    Text(String),
    /// `B's last photo`, `A's last voice message`.
    Last(Side, Kind),
}

impl MsgRef {
    pub fn parse(text: &str) -> Result<Self> {
        // The chat follows the closing quote, or the kind.
        let end = if let Some(rest) = text.strip_prefix('"') {
            rest.find('"').map(|at| at + 2).unwrap_or(text.len())
        } else {
            text.find(" in ").unwrap_or(text.len())
        };
        let (what, rest) = text.split_at(end);
        let chat = match rest.strip_prefix(" in ") {
            Some(chat) => Some(ChatRef::parse(chat)?),
            None if rest.is_empty() => None,
            None => bail!("not a message: {text:?}"),
        };
        let what = if let Some(quoted) = what.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
            Named::Text(quoted.to_owned())
        } else if let Some(kind) = what.strip_prefix("B's last ") {
            Named::Last(Side::B, Kind::parse(kind)?)
        } else if let Some(kind) = what.strip_prefix("A's last ") {
            Named::Last(Side::A, Kind::parse(kind)?)
        } else {
            bail!("not a message: {text:?}")
        };
        Ok(Self { what, chat })
    }
}

/// A chat's place or mark (`{state}`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Pinned(bool),
    Archived,
    MainList,
    MarkedUnread(bool),
    Muted(bool),
    Read,
}

impl State {
    pub fn parse(text: &str) -> Result<Self> {
        Ok(match text {
            "pinned" => Self::Pinned(true),
            "not pinned" => Self::Pinned(false),
            "archived" => Self::Archived,
            "in the main list" => Self::MainList,
            "marked unread" => Self::MarkedUnread(true),
            "not marked unread" => Self::MarkedUnread(false),
            "muted" => Self::Muted(true),
            "not muted" => Self::Muted(false),
            "read" => Self::Read,
            other => bail!("not a chat state: {other:?}"),
        })
    }

    /// A negative state: it must then hold for the quiet period.
    pub fn negative(self) -> bool {
        matches!(
            self,
            Self::Pinned(false) | Self::MarkedUnread(false) | Self::Muted(false)
        )
    }

    pub fn holds(self, row: &crm_chat_core::ChatPreview) -> bool {
        match self {
            Self::Pinned(on) => row.pinned == on,
            Self::Archived => row.archived,
            Self::MainList => !row.archived,
            Self::MarkedUnread(on) => row.marked_unread == on,
            Self::Muted(on) => row.muted == on,
            Self::Read => row.unread == 0 && !row.marked_unread,
        }
    }
}

/// `{conn}`.
pub fn connection(text: &str) -> Result<Vec<Connection>> {
    Ok(match text {
        "connecting" => vec![
            Connection::Connecting,
            Connection::ConnectingToProxy,
            Connection::Updating,
        ],
        "ready" => vec![Connection::Ready],
        "waiting for the network" => vec![Connection::WaitingForNetwork],
        "logged out" => vec![Connection::LoggedOut],
        other => bail!("not a connection state: {other:?}"),
    })
}

#[cfg(test)]
mod tests {
    use super::{compile, within, ChatRef, Kind, MsgRef, Named, Side, State};

    #[test]
    fn sentences_become_regexes() {
        let re = compile("A sends {text} to {chat}");
        let caps = re
            .captures(r#"A sends "hi there" to the group "Test group""#)
            .expect("matches");
        assert_eq!(&caps[1], "hi there");
        assert_eq!(&caps[2], r#"the group "Test group""#);
        assert!(!re.is_match(r#"A sends "x" to the moon"#));
        let votes = compile("the poll {text} shows {n} vote");
        assert!(votes.is_match(r#"the poll "Q" shows 1 vote"#));
        assert!(votes.is_match(r#"the poll "Q" shows 2 votes"#));
    }

    #[test]
    fn messages_are_named_by_text_or_as_the_last_of_a_kind() {
        let re = compile("{msg} is marked sent");
        assert!(re.is_match(r#""tick 1" is marked sent"#));
        assert!(re.is_match("A's last voice message is marked sent"));
        assert!(re.is_match(r#""keep this" in A's own notes is marked sent"#));
        assert_eq!(
            MsgRef::parse("B's last round video message").expect("parses"),
            MsgRef {
                what: Named::Last(Side::B, Kind::Round),
                chat: None
            }
        );
        let in_notes = MsgRef::parse(r#""keep this" in A's own notes"#).expect("parses");
        assert_eq!(in_notes.what, Named::Text("keep this".into()));
        assert_eq!(in_notes.chat, Some(ChatRef::Notes));
        let inside = MsgRef::parse(r#""look in the group""#).expect("parses");
        assert_eq!(inside.what, Named::Text("look in the group".into()));
        assert_eq!(inside.chat, None);
    }

    #[test]
    fn chats_parse() {
        assert_eq!(
            ChatRef::parse(r#"the topic "T" of the forum "F""#).expect("parses"),
            ChatRef::Topic {
                topic: "T".into(),
                forum: "F".into()
            }
        );
        assert_eq!(
            ChatRef::parse("the chat with A").expect("parses"),
            ChatRef::Direct
        );
        assert!(ChatRef::parse("the moon").is_err());
        assert!(State::parse("not pinned").expect("parses").negative());
        assert!(!State::parse("archived").expect("parses").negative());
    }

    #[test]
    fn a_bound_is_taken_off() {
        let (rest, bound) = within("A gets a push within 10 seconds");
        assert_eq!(rest, "A gets a push");
        assert_eq!(bound, Some(std::time::Duration::from_secs(10)));
        assert_eq!(within("A gets a push").1, None);
    }
}
