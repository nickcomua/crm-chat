//! Who may do what in a group or channel: what its plain members may send,
//! what an admin may do, and how that leaves this account in one chat.

use serde::{Deserialize, Serialize};

use crate::Closed;

/// Something a group lets its plain members do, or not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum MemberRight {
    Text,
    Photos,
    Videos,
    Files,
    Music,
    Voice,
    RoundVideo,
    /// Stickers and GIFs.
    Stickers,
    Polls,
    /// A link's preview; the link itself is text.
    Links,
    /// Adding people.
    Invite,
    Pin,
    /// The chat's name, picture and description.
    ChangeInfo,
    /// Making topics.
    Topics,
}

impl MemberRight {
    /// Those of a message: without all of them there is nothing to write.
    pub const SENDING: [Self; 9] = [
        Self::Text,
        Self::Photos,
        Self::Videos,
        Self::Files,
        Self::Music,
        Self::Voice,
        Self::RoundVideo,
        Self::Stickers,
        Self::Polls,
    ];
}

/// Something an admin may do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum AdminRight {
    ChangeInfo,
    /// Writing in a channel.
    Post,
    /// Changing others' posts in a channel.
    EditPosts,
    /// Deleting others' messages.
    DeleteMessages,
    Invite,
    /// Limiting and removing people.
    Ban,
    Pin,
    Topics,
    /// Making others admins.
    AddAdmins,
    Calls,
    Stories,
    /// Changing the words beside members' names.
    Tags,
    /// Being shown as the group rather than by name.
    Anonymous,
}

/// What someone is in a group or channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "_tag")]
pub enum Role {
    Owner,
    Admin {
        rights: Vec<AdminRight>,
    },
    Member,
    /// In it, but without `refused`.
    Restricted {
        refused: Vec<MemberRight>,
        /// Unix seconds; 0 for good.
        #[serde(default)]
        until: i64,
    },
    /// Removed, and not let back in.
    Banned {
        #[serde(default)]
        until: i64,
    },
    /// Not in it.
    Left,
}

/// What a group's admins ask of its plain members (`Moderation`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GroupRules {
    /// What none of them may do.
    pub refused: Vec<MemberRight>,
    /// Seconds between two messages of one; 0: no slow mode.
    pub slow: i32,
    /// The ones of them the network lets its admins choose; empty: each.
    /// Where only writing as a whole is one, `Text` stands for all of
    /// [`MemberRight::SENDING`].
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<MemberRight>,
}

/// What this account may write in a chat now.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WriteRule {
    /// Why nothing can be written at all.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub closed: Option<Closed>,
    /// The kinds of message the chat does not take from this account.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub refused: Vec<MemberRight>,
    /// Slow mode: seconds between this account's messages; 0 when off, or
    /// where it does not bind this account (an admin).
    pub slow: i32,
    /// When the next message may go, Unix seconds; 0: now.
    pub next_at: i64,
}

impl WriteRule {
    /// The rule for a plain member of a chat that refuses `everyone`, and
    /// this account `own` besides.
    #[must_use]
    pub fn of(everyone: &[MemberRight], own: &[MemberRight]) -> Self {
        let nothing = |refused: &[MemberRight]| {
            MemberRight::SENDING
                .iter()
                .all(|kind| refused.contains(kind))
        };
        let mut refused = [everyone, own].concat();
        refused.sort_unstable();
        refused.dedup();
        let closed = if nothing(everyone) {
            Some(Closed::AdminsOnly)
        } else {
            nothing(&refused).then_some(Closed::Restricted)
        };
        Self {
            closed,
            refused,
            ..Self::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chat_that_takes_nothing_is_closed() {
        let (first, rest) = MemberRight::SENDING.split_at(4);
        assert_eq!(WriteRule::of(first, &[]).closed, None);
        assert_eq!(WriteRule::of(first, rest).closed, Some(Closed::Restricted));
        let all = MemberRight::SENDING;
        assert_eq!(WriteRule::of(&all, &[]).closed, Some(Closed::AdminsOnly));
    }

    #[test]
    fn a_role_reads_as_the_page_writes_it() {
        let role: Role =
            serde_json::from_str(r#"{"_tag":"Restricted","refused":["Text"]}"#).expect("a role");
        let refused = vec![MemberRight::Text];
        assert_eq!(role, Role::Restricted { refused, until: 0 });
    }
}
