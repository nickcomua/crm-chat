//! Which chats of several of one's own accounts are the same chat
//! (`docs/plans/own-accounts.md`).
//!
//! A network says of a chat what it is for every member ([`One`]): a group's
//! or channel's own id, or whom a private chat is with. With the account's
//! own user that makes a name ([`One::name`]) that is the same whichever
//! member looks, so equal names are one chat, and nothing else is: never a
//! title. Two own accounts that write to each other have one name between
//! them; the same friend from two accounts has two, as those are two
//! conversations.
//!
//! The page says the same in `web/src/ones.ts`; both are held to
//! `web/src/oneCases.json`.

use serde::{Deserialize, Serialize};

use crate::Network;

/// What a chat is for every member of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum One {
    /// A group or a channel, by the id each member's account has for it.
    Group { group: String },
    /// A private chat, by the other side's `Account::user`.
    With {
        with: String,
        /// Tells a chat from another with the same person (Messenger's
        /// encrypted one).
        #[serde(default, skip_serializing_if = "String::is_empty")]
        way: String,
    },
}

impl One {
    /// `None` for an empty id: such a chat is no other's.
    pub fn group(id: impl Into<String>) -> Option<Self> {
        let group = id.into();
        (!group.is_empty()).then_some(Self::Group { group })
    }

    pub fn with(user: impl Into<String>) -> Option<Self> {
        Self::with_by(user, "")
    }

    pub fn with_by(user: impl Into<String>, way: &str) -> Option<Self> {
        let with = user.into();
        (!with.is_empty()).then(|| Self::With {
            with,
            way: way.to_owned(),
        })
    }

    /// The chat's name for every member, seen from the account of the user
    /// `me`. `None` where that is not known, or for a chat with oneself.
    pub fn name(&self, network: Network, me: &str) -> Option<String> {
        let network = network.as_str();
        match self {
            Self::Group { group } => Some(format!("{network} g {group}")),
            Self::With { with, .. } if me.is_empty() || with == me => None,
            Self::With { with, way } => {
                let (one, other) = if me < with.as_str() {
                    (me, with.as_str())
                } else {
                    (with.as_str(), me)
                };
                Some(format!("{network} p{way} {one} {other}"))
            }
        }
    }

    /// Whether it is a private chat with one of `own`, the users of one's own
    /// accounts on the network: it is never unread and never notifies.
    pub fn is_own<'a>(&self, mut own: impl Iterator<Item = &'a str>) -> bool {
        match self {
            Self::Group { .. } => false,
            Self::With { with, .. } => own.any(|user| user == with),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::One;
    use crate::Network;
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct Sample {
        network: Network,
        me: String,
        one: One,
        name: Option<String>,
    }

    #[test]
    fn the_names_are_the_ones_the_page_makes() {
        let samples: Vec<Sample> =
            serde_json::from_str(include_str!("../../../web/src/oneCases.json")).expect("samples");
        assert!(samples.len() > 5);
        for sample in samples {
            let name = sample.one.name(sample.network, &sample.me);
            assert_eq!(name, sample.name, "{:?} of {}", sample.one, sample.me);
        }
    }

    #[test]
    fn a_chat_of_two_own_accounts_is_known_from_one_side() {
        let chat = One::with("2").expect("a person");
        assert!(chat.is_own(["1", "2"].into_iter()));
        assert!(!chat.is_own(["1", "3"].into_iter()));
        let group = One::group("2").expect("a group");
        assert!(!group.is_own(["1", "2"].into_iter()));
        assert_eq!(One::group(""), None);
        assert_eq!(One::with(""), None);
    }
}
