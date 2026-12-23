//! Communities: several groups kept together under one name, with a group
//! for announcements that everyone in the community is in.

use serde::{Deserialize, Serialize};

/// Where a group stands: the community it is in, or those it may join.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommunityPlace {
    /// The one it is in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub community: Option<Community>,
    /// Those this account may put it into; none for a group in one already.
    #[serde(default)]
    pub own: Vec<NamedCommunity>,
    /// This account may make a community of it.
    #[serde(default)]
    pub may_make: bool,
}

/// A community, by name.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NamedCommunity {
    pub id: String,
    pub title: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Community {
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// This account looks after it: puts groups in, takes them out, ends it.
    pub runs: bool,
    /// The one for announcements first.
    pub groups: Vec<CommunityGroup>,
}

/// A group of a community, in the chat list or not.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommunityGroup {
    /// The chat's id, once this account is in it too.
    pub id: String,
    pub title: String,
    /// How many are in it; absent where the network does not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub members: Option<i32>,
    /// This account is in it.
    pub joined: bool,
    /// The one for announcements: it stays with its community.
    pub announcements: bool,
}
