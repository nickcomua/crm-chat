//! What the mock may offer while it poses as a network: what that network's
//! own client offers, and no more. A mock with every capability hid each
//! button that no real network but Telegram answers.
//!
//! `poses.json` has a row per network: its capabilities by their
//! vocabulary names ([`vocabulary`]) and its ways to log in, in order. The
//! desktop shell's test `the_mock_poses_as_the_networks_are` (dispatch.rs)
//! holds each row against the real client. Telegram has no row: posing as
//! it, the mock has everything, for the scenarios of what only one other
//! network has; but it is searched as one types, as Telegram is.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use crm_chat_core::{MediaKind, Network};
use crm_chat_network::{vocabulary, LoginKind};

/// One network's row.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Pose {
    pub logins: Vec<LoginKind>,
    pub capabilities: BTreeSet<String>,
}

/// `poses.json`, by the network's name.
pub fn table() -> &'static BTreeMap<String, Pose> {
    static TABLE: OnceLock<BTreeMap<String, Pose>> = OnceLock::new();
    TABLE.get_or_init(|| {
        serde_json::from_str(include_str!("../poses.json")).expect("poses.json is a table of poses")
    })
}

/// What only a phone's own texts have; Telegram, which is not in the table
/// for having all the rest, has none of it.
const PHONE_ONLY: &[&str] = &[
    vocabulary::CARRIER_TEXTS,
    vocabulary::SIM_CARDS,
    vocabulary::PHONE_BOOK,
];
/// What Telegram does another way: it has Saved Messages for stars.
/// Stories of one's own are not built for it yet. The code it sends is typed
/// here, not on the phone. What members may write is a whole group's there,
/// never one topic's. A bot's command is a message there, so it is sent, never
/// run: with both, the page runs it and the bot's chat never has it. Reading
/// always tells the sender there.
const NOT_TELEGRAMS: &[&str] = &[
    vocabulary::SEARCH_ON_ENTER,
    vocabulary::STAR_MESSAGES,
    vocabulary::POST_STORIES,
    vocabulary::LOGIN_PAIR_CODE,
    vocabulary::TOPIC_RULES,
    vocabulary::RUN_FORUMS,
    vocabulary::RUN_COMMANDS,
    vocabulary::PRIVATE_READING,
    vocabulary::PRIVATE_READING_SYNC,
];

/// Whether the network has the capability, by its vocabulary name.
pub fn has(network: Network, name: &str) -> bool {
    match table().get(network.as_str()) {
        Some(pose) => pose.capabilities.contains(name),
        None => !PHONE_ONLY.contains(&name) && !NOT_TELEGRAMS.contains(&name),
    }
}

const LOGINS: &[LoginKind] = &[
    LoginKind::Qr,
    LoginKind::Code,
    LoginKind::Password,
    LoginKind::Window,
    LoginKind::Keys,
];

/// The network's ways to log in, the page's first one first.
pub fn logins(network: Network) -> &'static [LoginKind] {
    table()
        .get(network.as_str())
        .map_or(LOGINS, |pose| pose.logins.as_slice())
}

/// The media the network's client sends.
pub fn sendable(network: Network) -> Vec<MediaKind> {
    let mut kinds = Vec::new();
    let mut add = |name: &str, media: &[MediaKind]| {
        if has(network, name) {
            kinds.extend_from_slice(media);
        }
    };
    add(
        vocabulary::PHOTOS,
        &[MediaKind::Photo, MediaKind::Video, MediaKind::Animation],
    );
    add(vocabulary::VOICE, &[MediaKind::Voice]);
    add(vocabulary::ROUND_VIDEO, &[MediaKind::VideoNote]);
    add(vocabulary::FILES, &[MediaKind::Audio, MediaKind::Document]);
    kinds
}

/// Whose messages can be deleted, and for whom, as the network's client
/// has it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deletes {
    /// Anyone's in a dialog, for everyone or for oneself (Telegram).
    Anyones,
    /// One's own for everyone, any for oneself (WhatsApp, Signal).
    OwnForAll,
    /// One's own, always for everyone (Messenger, Instagram, Discord,
    /// Slack, Google Chat, LinkedIn).
    OwnOnly,
    /// Any, for oneself alone (Google Messages, X, TikTok).
    ForSelf,
}

impl Deletes {
    pub fn of(network: Network) -> Self {
        match network {
            Network::Telegram => Self::Anyones,
            Network::WhatsApp | Network::Signal => Self::OwnForAll,
            Network::GoogleMessages | Network::X | Network::TikTok => Self::ForSelf,
            _ => Self::OwnOnly,
        }
    }

    /// Whether a message can be deleted for everyone: `mine`, or another's
    /// that Telegram's rules give (`theirs`).
    pub fn for_all(self, mine: bool, theirs: bool) -> bool {
        match self {
            Self::Anyones => mine || theirs,
            Self::OwnForAll | Self::OwnOnly => mine,
            Self::ForSelf => false,
        }
    }

    pub fn for_self(self) -> bool {
        self != Self::OwnOnly
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_in_the_table_is_in_the_vocabulary() {
        for (network, pose) in table() {
            assert!(
                Network::ALL.iter().any(|known| known.as_str() == network),
                "{network} is no network"
            );
            for name in &pose.capabilities {
                assert!(
                    vocabulary::ALL.contains(&name.as_str()),
                    "{network}: {name} is not in the vocabulary"
                );
            }
        }
        // Every network but Telegram.
        assert_eq!(table().len(), Network::ALL.len() - 1);
    }
}
