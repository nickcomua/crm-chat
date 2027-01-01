//! What some messages carry besides text and media: a bot's buttons, a card
//! (a shared story, a gift, a bill), a checklist, a die, an effect, a long
//! post. A network fills what it has; the page draws whatever is there.

use serde::{Deserialize, Serialize};

use crate::{Article, BigEmoji, Media, Sender};

/// A message's extras, in [`Message::extras`](crate::Message::extras). A
/// change to them (a bot edits its buttons, someone ticks a task) comes as
/// [`LiveEvent::Extras`](crate::LiveEvent::Extras), all of them at once.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Extras {
    /// The buttons under the message, in rows.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub buttons: Vec<Vec<MessageButton>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card: Option<Card>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checklist: Option<Checklist>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dice: Option<Dice>,
    /// The effect it was sent with, by [`MessageEffect::id`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effect: Option<String>,
    /// The message is a long post with headings, tables and pictures.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub article: Option<Article>,
    /// This account starred it (`Stars`), which nobody else sees.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub starred: bool,
}

impl Extras {
    /// `None` when there is nothing in them, as a message has it.
    #[must_use]
    pub fn found(self) -> Option<Box<Self>> {
        (self != Self::default()).then(|| Box::new(self))
    }
}

/// A button under a message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageButton {
    /// What `Bots::press_button` takes: the network's own, opaque here.
    pub id: String,
    pub text: String,
    pub does: ButtonDoes,
}

/// What a button does. The page does it itself, but for `Answer`, and asks
/// before anything leaves the app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "_tag")]
pub enum ButtonDoes {
    /// Tells the bot (`Bots::press_button`).
    Answer,
    /// Opens a web page.
    Link { url: String },
    /// Opens a bot's own small app, which is a web page.
    App { url: String },
    /// Copies this text.
    Copy { text: String },
    /// Opens a person, by [`Person::user`](crate::Person::user).
    Person { user: String },
    /// Asks for money: never done here.
    Pay,
    /// Cannot be used here, and why.
    Unavailable { reason: String },
}

/// What a bot says to a pressed button.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ButtonAnswer {
    /// "" when it only did something.
    pub text: String,
    /// To be shown until it is closed, not for a moment.
    pub alert: bool,
    /// A page it wants opened; "" for none.
    pub url: String,
}

/// The keyboard a bot shows in place of the letters: a key sends its text.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChatKeyboard {
    /// The message that brought it, which an answer in a group replies to.
    pub message_id: String,
    /// None: the bot only wants a reply to its message.
    pub rows: Vec<Vec<KeyboardKey>>,
    pub placeholder: String,
    /// Goes once a key was pressed.
    pub one_time: bool,
    /// The bot wants its message replied to.
    pub reply: bool,
}

/// A key of a [`ChatKeyboard`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyboardKey {
    pub text: String,
    pub does: KeyDoes,
}

/// What a key sends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "_tag")]
pub enum KeyDoes {
    /// Its text, as a message of one's own.
    Send,
    /// This account's phone number: the page asks first.
    SendPhone,
    /// Where this device is: the page asks first.
    SendLocation,
    App {
        url: String,
    },
    Unavailable {
        reason: String,
    },
}

/// What a bot's chat offers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BotMenu {
    pub commands: Vec<BotCommand>,
    /// What the bot says it does, shown in an empty chat.
    pub about: String,
    /// The bot was not started yet: Start in place of the message field.
    pub start: bool,
}

/// A bot's command.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BotCommand {
    /// As it is sent, with its slash: `/help`, or `/help@bot` in a group
    /// with several bots.
    pub command: String,
    pub about: String,
    /// What is written after it, where the network has names for that:
    /// `/ban user:… reason:…` (`Bots::run_command`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<CommandOption>,
}

/// One thing a [`BotCommand`] takes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandOption {
    pub name: String,
    pub about: String,
    pub required: bool,
    /// Only one of these fits; empty where anything does.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<String>,
}

/// A message that is no text and no file of its own, shown as a card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    pub kind: CardKind,
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub facts: Vec<CardFact>,
    /// Its pictures, videos or a sticker; none loaded unasked that the
    /// network would count as seen.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub media: Vec<Media>,
    /// Why what is behind it does not open here ("50 Stars to unlock"); ""
    /// when nothing is held back.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub locked: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opens: Option<CardOpens>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CardKind {
    Story,
    Gift,
    Giveaway,
    Bill,
    PaidMedia,
    Game,
    /// Something that happens at a time, to say whether one comes.
    Event,
    /// An invite to a group.
    Invite,
    Other,
}

/// One line of a card: "Winners", "10".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardFact {
    pub label: String,
    pub value: String,
    /// The value is a moment in Unix seconds, for the page to write out.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub date: bool,
}

impl CardFact {
    pub fn new(label: &str, value: impl Into<String>) -> Self {
        Self {
            label: label.to_owned(),
            value: value.into(),
            date: false,
        }
    }

    pub fn date(label: &str, at: i32) -> Self {
        Self {
            date: true,
            ..Self::new(label, at.to_string())
        }
    }
}

/// Where a tap on a card goes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "_tag")]
pub enum CardOpens {
    /// A story, as `Stories::stories` names it.
    Story {
        user: String,
        story: String,
    },
    /// Another message of the chat.
    Message {
        #[serde(rename = "messageId")]
        message_id: String,
    },
    Link {
        url: String,
    },
}

/// A to-do list several people may tick.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Checklist {
    pub title: String,
    pub tasks: Vec<ChecklistTask>,
    /// This account may tick and untick (`Checklists::mark_tasks`).
    pub can_mark: bool,
    pub can_add: bool,
}

/// One task.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChecklistTask {
    pub id: i32,
    pub text: String,
    pub done: bool,
    /// Who ticked it, where the network says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<Sender>,
}

/// A die (or a dart, a ball, a slot machine) the network threw: everybody
/// sees the same number.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Dice {
    pub emoji: String,
    /// 0 while it still rolls.
    pub value: i32,
    /// The pictures of it rolling, then of where it stops, each drawn over
    /// the one before (a slot machine has several).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rolling: Vec<BigEmoji>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stops: Vec<BigEmoji>,
}

/// An animation a message can be sent with, played over the chat.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageEffect {
    pub id: String,
    pub emoji: String,
    /// Only for accounts that pay the network.
    pub premium: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub animation: Option<BigEmoji>,
}
