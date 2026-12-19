//! Push notifications on Android (`docs/plans/android.md`,
//! "Notifications"): where an account's pushes go, and what the app shows.
//! Every network's client takes the one and hands back the other.

use serde::{Deserialize, Serialize};

/// A Web Push address, as a UnifiedPush distributor (Sunup) gives it: the
/// endpoint the network sends to, and the keys it encrypts with (RFC 8291).
/// Each network's client registers it with its servers and keeps it in the
/// account's folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PushAddress {
    pub endpoint: String,
    /// The receiving key, P-256, base64url without padding (`p256dh`).
    pub p256dh: String,
    /// The authentication secret, base64url without padding.
    pub auth: String,
}

/// One chat's notification as it stands now. No notices: take it down.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoticeGroup {
    pub account: String,
    /// The app's key for the notification within the account: TDLib's
    /// notification group for Telegram, a number made from the chat id for
    /// the others.
    pub group: i32,
    /// The page's chat id.
    pub chat_id: String,
    pub title: String,
    /// A group or channel, not a person: the app shows each sender's name.
    pub is_group: bool,
    pub notices: Vec<Notice>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Notice {
    pub id: i32,
    /// Unix seconds.
    pub date: i32,
    pub sender: String,
    pub text: String,
    /// Sound and vibration are off for it.
    pub silent: bool,
}
