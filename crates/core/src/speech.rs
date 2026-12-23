//! A voice or round video message as text, whoever recognised it: this
//! device (`crates/speech`) or the network's own servers (`SpeechToText`).

use serde::{Deserialize, Serialize};

/// One word of a [`Transcript`]: its place in the text and when it is said.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpokenWord {
    /// Where it starts and ends in the text, in UTF-16 units, as an
    /// entity's place is.
    pub start: u32,
    pub end: u32,
    /// When it is said, in milliseconds from the recording's start.
    pub from: u32,
    pub to: u32,
}

/// What a recording says.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Transcript {
    /// Empty when no words were recognised.
    pub text: String,
    /// The words with their times; none where the recogniser gives none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<SpokenWord>,
    /// The language it was heard in (ISO 639-1), where it is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// Recognised on this device: the recording was sent nowhere.
    #[serde(default)]
    pub on_device: bool,
}

/// What an account may have recognised by its network.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeechAllowance {
    /// How many recordings are left; none where the network sets no limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<u32>,
    /// The longest recording it takes, in seconds, where it names one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub longest: Option<u32>,
    /// When `left` starts over (Unix seconds), where the network says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resets: Option<i64>,
}
