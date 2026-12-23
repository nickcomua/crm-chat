//! Which of a chat's messages the network tells the account of.

use serde::{Deserialize, Serialize};

/// Kept with the account on its network, so it holds on every device. A
/// muted chat tells of nothing, whatever this says.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NoticeLevel {
    #[default]
    All,
    /// Only messages that mention the account, or answer it.
    Mentions,
    Nothing,
}

impl NoticeLevel {
    pub const ALL: [NoticeLevel; 3] = [
        NoticeLevel::All,
        NoticeLevel::Mentions,
        NoticeLevel::Nothing,
    ];
}
