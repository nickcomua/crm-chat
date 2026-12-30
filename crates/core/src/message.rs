//! A message as the page shows it, and the parts it is made of.

use serde::Serialize;

use crate::{
    BigEmoji, Contact, Entity, ForwardOrigin, LinkMedia, LinkPreview, Location, Media, Poll,
    Schedule,
};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct Message {
    pub id: String,
    pub text: String,
    /// `text` is this app's own words in English ("Photo", a grey line), not
    /// what somebody wrote: only such a text may the page translate.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub label: bool,
    /// The text as its writer typed it, for changing it, when `text` and
    /// `entities` do not give it back. The account's own messages only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub typed: Option<String>,
    /// Telegram's formatting and custom emoji in `text`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub entities: Vec<Entity>,
    /// Telegram's animation, when the message is one emoji.
    #[serde(default, rename = "bigEmoji", skip_serializing_if = "Option::is_none")]
    pub big_emoji: Option<BigEmoji>,
    pub outgoing: bool,
    pub date: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media: Option<Media>,
    /// Set while this client's message is still on its way (`Pending`), or
    /// when Telegram refused it (`Failed`); absent once sent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sending: Option<Sending>,
    /// Who wrote it: a user or a chat (a channel, an anonymous admin).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sender: Option<Sender>,
    /// The message it replies to, as Telegram shows it above the text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply: Option<Reply>,
    /// Where a forwarded message came from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forward: Option<Forward>,
    /// Messages sent together as an album share this id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album: Option<String>,
    /// Sent without sound. Telegram: as the message's notification said
    /// (`is_silent`), so only a client that keeps notifications knows;
    /// false elsewhere.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub silent: bool,
    /// Edited after it was sent.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub edited: bool,
    /// Emoji reactions, as Telegram counts them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reactions: Vec<Reaction>,
    /// The texts this client saw before the message was edited, oldest
    /// first: a local copy, not Telegram's (see `history.rs`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub earlier: Vec<String>,
    /// Telegram deleted it; this client kept what it had received.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deleted: bool,
    /// Its disappearing (auto-delete) timer ran out: it is gone from the
    /// network, and kept here. Such a message is `deleted` too.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub expired: bool,
    /// When its timer ends (Unix seconds), where the client goes by it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires: Option<i32>,
    /// Pinned in its chat.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pinned: bool,
    /// The forum topic or comment thread it is in, as that thread's chat
    /// id ends (`threads.rs`): `t5`, `c1048576`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread: Option<String>,
    /// A channel post's number of comments, when the channel has a
    /// discussion group.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comments: Option<i32>,
    /// A poll or quiz message's poll (`polls.rs`); `text` is its question.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub poll: Option<Poll>,
    /// A location, venue or live location (`places.rs`); `text` is
    /// at most its line for lists and notifications.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<Location>,
    /// The contacts it shares (`places.rs`); `text` as above.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub contacts: Vec<Contact>,
    /// A scheduled message: when it goes out (`schedule.rs`). Such a
    /// message is not in the chat's history.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scheduled: Option<Schedule>,
    /// The preview card Telegram shows for a link in the text.
    #[serde(
        default,
        rename = "linkPreview",
        skip_serializing_if = "Option::is_none"
    )]
    pub link_preview: Option<LinkPreview>,
    /// Media this client downloaded from a link in the text (`LinkMedia`).
    #[serde(default, rename = "linkMedia", skip_serializing_if = "Option::is_none")]
    pub link_media: Option<LinkMedia>,
    /// The way it went, where the network has more than one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub carriage: Option<crate::Carriage>,
    /// Buttons, a card, a checklist, a die, an effect, a long post.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extras: Option<Box<crate::Extras>>,
    /// Not something somebody wrote but what happened in the chat, shown as
    /// a grey line; its words are in `text` (`service.rs`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service: Option<crate::ServiceEvent>,
    /// The name of a kind of message this client cannot show yet ("Story",
    /// "Checklist"); `text` is what it says besides, or the name again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unshown: Option<String>,
    /// The network says that it only passes something on: a post, a story, a
    /// reel. What else tells it is in [`Message::is_shared`].
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shared: bool,
    /// How many saw a channel's post; absent where the network does not
    /// count.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub views: Option<i32>,
    /// Who wrote a channel's post, where the channel says so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
}

impl Message {
    /// Whether nobody's own word is in it: something passed on, which is a
    /// post, a story, a link or another's message. The page has the same rule
    /// (`web/src/shownChat.ts`), for messages that come while it is open.
    #[must_use]
    pub fn is_shared(&self) -> bool {
        let card = self.link_preview.is_some() || self.link_media.is_some();
        self.service.is_none()
            && !self.deleted
            && (self.shared
                || self.forward.is_some()
                || (card && (self.label || self.text.trim().is_empty()))
                || only_links(&self.text))
    }
}

/// Whether a text is web addresses and nothing else.
#[must_use]
pub fn only_links(text: &str) -> bool {
    let mut words = text.split_whitespace().peekable();
    words.peek().is_some()
        && words.all(|word| word.starts_with("https://") || word.starts_with("http://"))
}

/// A message's author. `id` is `user:<id>` or `chat:<id>`; `name` is filled
/// in by `enrich` (TDLib's update loop cannot look names up).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct Sender {
    pub id: String,
    pub name: String,
}

/// The message a reply answers: its id, chat, author and text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reply {
    pub message_id: String,
    /// The replied message's own chat, when it is in another one.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub chat_id: String,
    pub sender: String,
    /// That author's [`Sender::id`]; "" where the network does not say.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sender_id: String,
    pub text: String,
    /// `text` is this app's own words, as [`Message::label`].
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub label: bool,
    /// `text` is only the part of the message that was answered.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub quoted: bool,
}

/// Who a forwarded message is from. `source` is `user:<id>` or
/// `chat:<id>` until `enrich` puts the name in `from`. The rest is where a
/// tap on "Forwarded from" goes (`origin.rs`); ids are TDLib's, "" when
/// Telegram does not say.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Forward {
    pub from: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
    #[serde(default)]
    pub origin: ForwardOrigin,
    /// The original message: a channel post's chat and id; for a message a
    /// chat posted as itself, only the chat.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub chat_id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub message_id: String,
    /// For a copy in Saved Messages (or a channel's discussion group), the
    /// message it was forwarded from last: TDLib's `forward_info.source`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub saved_chat_id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub saved_message_id: String,
}

/// One emoji reaction on a message: how many reacted, and whether this
/// account did.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct Reaction {
    pub emoji: String,
    pub count: i32,
    pub chosen: bool,
    /// A custom emoji reaction's id; `emoji` is then empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom: Option<String>,
}

/// An outgoing message that Telegram does not have yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(tag = "_tag")]
pub enum Sending {
    Pending,
    /// `retry`: whether sending it again can work.
    Failed {
        error: String,
        retry: bool,
    },
}
