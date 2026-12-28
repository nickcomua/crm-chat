//! Choices made when something is sent, forwarded, pinned or looked for, and
//! who has seen it.

use serde::{Deserialize, Serialize};

use crate::{ChatPreview, FoundMessage, Sender, SharedKind};

/// What becomes of the link's card under a text (`SendOptions::link`).
/// Absent, the network makes its usual one.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LinkCard {
    /// No card.
    pub off: bool,
    /// Which of the text's links it is of; "" for the first.
    pub url: String,
    /// A big picture or a small one; as the network likes when absent.
    pub large: Option<bool>,
    /// Over the text, not under it.
    pub above: bool,
}

/// How messages are forwarded.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ForwardHow {
    /// As new messages, which do not say whose they were.
    pub hide_sender: bool,
    /// Pictures and files without the words under them. A network can leave
    /// these out only where the sender is hidden too.
    pub hide_caption: bool,
    /// Without sound.
    pub silent: bool,
}

impl ForwardHow {
    /// Nothing asked for: an ordinary forward.
    #[must_use]
    pub fn plain(&self) -> bool {
        *self == Self::default()
    }
}

/// Somebody, and when they did what is asked about; 0 when that is not told.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonAt {
    pub who: Sender,
    pub at: i32,
    /// The emoji they gave a story of this account's; "" for none, and for
    /// anything but a story.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reaction: String,
}

/// A page of people, and where the next starts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct PeoplePage {
    pub people: Vec<PersonAt>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

/// Who has read a message of this account's.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ReadBy {
    /// The other side in a private chat; those who read it in a group.
    /// Empty and no `refusal`: nobody yet.
    pub people: Vec<PersonAt>,
    /// Why the network does not say; "" when it does.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub refusal: String,
}

/// What is looked for (`Search::find_messages`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SearchQuery {
    /// One chat; "" for all of them.
    pub chat_id: String,
    /// May be "" where a kind or a sender is given.
    pub text: String,
    /// A [`Sender::id`], in one chat.
    pub sender: Option<String>,
    pub kind: Option<SharedKind>,
    /// Between these moments, Unix seconds; 0 for no bound.
    pub after: i32,
    pub before: i32,
    /// Posts of public channels, the account in them or not, in place of
    /// its own chats.
    pub public: bool,
    /// A page's [`FoundPage::next`].
    pub from: Option<String>,
}

/// A page of what a search found, newest first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct FoundPage {
    pub messages: Vec<FoundMessage>,
    /// The chats of `messages` that are not in the account's list.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub chats: Vec<ChatPreview>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
    /// Why nothing (more) is found, in words, when that is not that there is
    /// nothing: the day's free searches are used up.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub refusal: String,
}
