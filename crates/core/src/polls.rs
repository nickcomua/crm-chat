//! Polls and quizzes: a poll message's poll, and a new one from the page.

use serde::{Deserialize, Serialize};

use crate::{Entity, Media, Sender, Upload};

/// A poll message's poll (TDLib's `poll`), its options in the order they
/// are shown.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Poll {
    pub id: String,
    pub question: String,
    /// The question's custom emoji.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub question_entities: Vec<Entity>,
    pub options: Vec<PollOption>,
    /// Everyone who voted.
    pub total: i32,
    pub anonymous: bool,
    /// More than one option may be chosen.
    pub multiple: bool,
    pub quiz: bool,
    /// A quiz's right options (their `id`s), once Telegram tells: after
    /// answering, or once it closed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub correct: Vec<i32>,
    /// A quiz's explanation, shown once answered.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub explanation: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub explanation_entities: Vec<Entity>,
    /// No more votes: "Final results".
    pub closed: bool,
    /// The account's vote may be taken back ("Retract vote").
    #[serde(default)]
    pub revocable: bool,
    /// The results stay hidden until the poll closes.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden_results: bool,
    /// Why the account cannot vote; "" when it can (or the poll closed).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub restricted: String,
    /// When it closes by itself (Unix seconds); 0 when it does not.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub close_date: i32,
    /// More about it, under the question, and its picture or video.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub about: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media: Option<Media>,
    /// This account may add an option (`Polls::add_poll_option`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub can_add: bool,
}

/// One answer of a poll.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PollOption {
    /// The option's place in TDLib's list, 0-based: what `setPollAnswer`
    /// takes. Not its place on screen when the poll shuffles its options.
    pub id: i32,
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub entities: Vec<Entity>,
    pub voters: i32,
    /// Its share of the votes, 0–100, as Telegram rounds it.
    pub percent: i32,
    /// This account chose it.
    pub chosen: bool,
    /// A vote for it is on its way.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pending: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media: Option<Media>,
    /// Who added it after the poll was made.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<Sender>,
}

fn is_zero(value: &i32) -> bool {
    *value == 0
}

/// A new poll from the page's dialog.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewPoll {
    pub question: String,
    pub options: Vec<String>,
    #[serde(default)]
    pub anonymous: bool,
    #[serde(default)]
    pub multiple: bool,
    #[serde(default)]
    pub quiz: bool,
    /// A quiz's right option: its place in `options`.
    #[serde(default)]
    pub correct: Option<i32>,
    #[serde(default)]
    pub explanation: String,
    /// How long it takes votes, in seconds; 0 until it is closed.
    #[serde(default)]
    pub duration: i32,
    /// Others may add options of their own.
    #[serde(default)]
    pub open: bool,
    /// More about it, under the question.
    #[serde(default)]
    pub about: String,
    /// A picture for the whole poll, and one for each of `options`, in their
    /// order; none where one has none.
    #[serde(default)]
    pub photo: Option<Upload>,
    #[serde(default)]
    pub option_photos: Vec<Option<Upload>>,
}
