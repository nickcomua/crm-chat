//! What an account finds again outside its chats: the messages that mention
//! it, those it kept, its notes on people, and the events of its groups.

use serde::{Deserialize, Serialize};

use crate::Message;

/// A message out of its chat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotedMessage {
    /// The chat, or the forum's topic, it opens in.
    pub chat_id: String,
    /// What that is called.
    pub title: String,
    pub message: Message,
}

/// A page of them, newest first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct NotedPage {
    pub messages: Vec<NotedMessage>,
    /// Where the next page starts; absent on the last.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

/// A thread to start in a forum's topic, or a post.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewThread {
    pub name: String,
    /// The message it starts from; none for one of its own.
    #[serde(default)]
    pub message: Option<String>,
    /// Its first message, which a post must have.
    #[serde(default)]
    pub text: String,
}

/// Something new for a group to plan.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewEvent {
    pub title: String,
    #[serde(default)]
    pub description: String,
    /// Where, in words.
    #[serde(default)]
    pub place: String,
    /// Unix seconds.
    pub start: i32,
    #[serde(default)]
    pub end: Option<i32>,
}

/// Something a group plans.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedEvent {
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// Where: a channel's name, or what was written.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub place: String,
    /// Unix seconds.
    pub start: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<i32>,
    /// It is on now.
    #[serde(default)]
    pub on: bool,
    /// How many said they come.
    #[serde(default)]
    pub coming: i32,
    /// This account did.
    #[serde(default)]
    pub mine: bool,
}
