//! Words kept to be sent again and again.

use serde::{Deserialize, Serialize};

/// A text the account keeps for its answers, put into the message by its
/// short name after a "/".
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickReply {
    /// Empty for one that is still to be made.
    #[serde(default)]
    pub id: String,
    /// Without the "/", and without spaces.
    pub shortcut: String,
    pub text: String,
}
