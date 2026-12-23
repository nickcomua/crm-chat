//! What the account shows others of itself while it is there.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StatusKind {
    #[default]
    Online,
    Away,
    /// Not to be disturbed: the network tells the account of nothing.
    Busy,
    /// Shown as not there.
    Hidden,
}

impl StatusKind {
    pub const ALL: [StatusKind; 4] = [
        StatusKind::Online,
        StatusKind::Away,
        StatusKind::Busy,
        StatusKind::Hidden,
    ];
}

/// Kept with the account on its network, so it holds on every device.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnStatus {
    pub kind: StatusKind,
    /// A few words beside it, "" for none.
    #[serde(default)]
    pub text: String,
}
