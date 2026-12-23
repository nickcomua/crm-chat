//! How the network the mock poses as behaves where networks differ and the
//! page must not care: what a message's id looks like, whether a sent
//! message's id changes, and what comes before, after or instead of the
//! answer to a send. Each follows that network's client (`crates/telegram`,
//! `crates/messenger`, …), and the contract (`Network::send_message`).

use crm_chat_core::{LiveEvent, Network};
use crm_chat_network::{Error, Result};

use crate::world::ID_STEP;

/// What follows a send from A's device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sends {
    /// Answered as on its way under a temporary id; `Sent` brings the
    /// network's (TDLib, TikTok).
    Later,
    /// As `Later`, the id staying (WhatsApp).
    LaterSameId,
    /// Shown under this client's own id, which `Sent` replaces before the
    /// send is answered (`crates/account-kit`: Signal, Slack, Google Chat,
    /// LinkedIn, X). A refusal is a message that failed, not an error.
    Told,
    /// As `Told`, and still on its way: the phone says later that it went
    /// (Google Messages).
    ToldThenLater,
    /// Answered as sent, and nothing follows (Messenger).
    Answered,
    /// As `Answered`, the network's own copy coming in before the answer,
    /// as `Message` (Discord).
    EchoedAsNew,
    /// The same, as `Sent` with an id that never changed (Instagram).
    EchoedAsSent,
}

impl Sends {
    pub fn of(pose: Network) -> Self {
        match pose {
            Network::Telegram | Network::TikTok => Self::Later,
            Network::WhatsApp => Self::LaterSameId,
            Network::Messenger => Self::Answered,
            Network::Discord => Self::EchoedAsNew,
            Network::Instagram => Self::EchoedAsSent,
            Network::GoogleMessages => Self::ToldThenLater,
            _ => Self::Told,
        }
    }

    /// The network answers the send only once it has the message.
    pub fn later(self) -> bool {
        matches!(self, Self::Later | Self::LaterSameId | Self::ToldThenLater)
    }

    /// A big file goes up whole before there is a message at all: until then
    /// only `Progress` says so, and the app closing loses it (WhatsApp).
    pub fn uploads_first(self) -> bool {
        matches!(self, Self::LaterSameId)
    }

    /// Whether a message the network refused can be sent again.
    pub fn resends(self) -> bool {
        matches!(self, Self::Later | Self::Told)
    }

    /// What it refuses is an error of the send itself, and no message.
    pub fn refuses_at_once(self) -> bool {
        matches!(
            self,
            Self::Answered | Self::EchoedAsNew | Self::EchoedAsSent
        )
    }

    /// What the page hears of a send comes before its answer.
    pub fn tells_first(self) -> bool {
        matches!(
            self,
            Self::Told | Self::ToldThenLater | Self::EchoedAsNew | Self::EchoedAsSent
        )
    }
}

/// Whether a forwarded message says whose it was (`Forwards::names_origin`):
/// WhatsApp, Discord, Instagram and Signal say only that it was forwarded.
pub fn names_origin(pose: Network) -> bool {
    !matches!(
        pose,
        Network::WhatsApp | Network::Discord | Network::Instagram | Network::Signal
    )
}

/// Where the network's own links lead (`Joining::link_hosts`). No two
/// networks have one in common: the page finds the network by them.
pub fn link_hosts(pose: Network) -> &'static [&'static str] {
    match pose {
        Network::Discord => &["discord.gg"],
        Network::Signal => &["signal.group", "sgnl:"],
        Network::WhatsApp => &["chat.whatsapp.com", "whatsapp.com/channel"],
        _ => &["t.me", "telegram.me", "telegram.dog", "tg:"],
    }
}

/// What its invite links begin with, after `https://`.
pub fn invites_at(pose: Network) -> &'static str {
    match pose {
        Network::Discord => "discord.gg/",
        Network::Signal => "signal.group/#",
        Network::WhatsApp => "chat.whatsapp.com/",
        _ => "t.me/+",
    }
}

/// What the links to its public channels begin with, after `https://`.
pub fn channels_at(pose: Network) -> &'static str {
    match pose {
        Network::WhatsApp => "whatsapp.com/channel/",
        _ => "t.me/",
    }
}

// An odd factor and its inverse modulo 2^63: ids in no order.
const MIX: u64 = 0x1E37_79B9_7F4A_7C15;
const LOW: u64 = (1 << 63) - 1;

const fn inverse(of: u64) -> u64 {
    // Newton's: each step doubles the bits that are right.
    let mut x = of;
    let mut step = 0;
    while step < 6 {
        x = x.wrapping_mul(2u64.wrapping_sub(of.wrapping_mul(x)));
        step += 1;
    }
    x & LOW
}

fn mixed(id: u64) -> u64 {
    id.wrapping_mul(MIX) & LOW
}

fn unmixed(id: u64) -> u64 {
    (id & LOW).wrapping_mul(inverse(MIX)) & LOW
}

// Discord's snowflakes are past a double's safe range, in order.
const SNOWFLAKE: u64 = 1 << 60;

/// The id of message `id` as the page sees it.
pub fn shown_id(pose: Network, id: u64) -> String {
    match pose {
        Network::Telegram => id.to_string(),
        // The phone's own row numbers.
        Network::GoogleMessages => (id / ID_STEP).to_string(),
        Network::Discord => (SNOWFLAKE | id).to_string(),
        // As an encrypted chat's: 64 random bits.
        Network::Messenger => ((1 << 63) | mixed(id)).to_string(),
        Network::WhatsApp => format!("3EB0{:016X}", mixed(id)),
        Network::TikTok => format!("t{}", (1 << 63) | mixed(id)),
        _ => format!("m-{:016x}", mixed(id)),
    }
}

/// The id of message `id` while it is on its way from A's device.
pub fn waiting_id(pose: Network, id: u64) -> String {
    match (Sends::of(pose), pose) {
        // Between the network's own, as TDLib's.
        (Sends::Later, _) if pose == Network::Telegram => (id + 1).to_string(),
        (Sends::LaterSameId, _) => shown_id(pose, id),
        (_, Network::Messenger) => format!("outbox-{id}"),
        _ => format!("local-{id}"),
    }
}

/// The id of message `id` once the network refused it: another again with
/// TDLib.
pub fn failed_id(pose: Network, id: u64) -> String {
    match pose {
        Network::Telegram => (id + 2).to_string(),
        // The phone took it, and could not send it.
        Network::GoogleMessages => shown_id(pose, id),
        _ => waiting_id(pose, id),
    }
}

/// The message a page's id names: any network's, as no two look alike. One
/// that waits, or failed, gives a number that is no message's
/// (`State::waiting`).
pub fn known_id(id: &str) -> Result<u64> {
    let unknown = || Error::new(format!("Not a message id: {id:?}"));
    let hex = |digits: &str| u64::from_str_radix(digits, 16).map_err(|_| unknown());
    let number = |digits: &str| digits.parse::<u64>().map_err(|_| unknown());
    if let Some(rest) = id.strip_prefix("3EB0") {
        return hex(rest).map(unmixed);
    }
    if let Some(rest) = id.strip_prefix("m-") {
        return hex(rest).map(unmixed);
    }
    if let Some(rest) = id.strip_prefix("local-").or(id.strip_prefix("outbox-")) {
        return number(rest).map(|id| id + 1);
    }
    let value = number(id.strip_prefix('t').unwrap_or(id))?;
    Ok(if value >> 63 == 1 {
        unmixed(value)
    } else if value >> 60 == 1 {
        value & !SNOWFLAKE
    } else if value < ID_STEP {
        value * ID_STEP
    } else {
        value
    })
}

/// An event's message ids as the page sees them; its messages have theirs
/// already (`State::view_message`), as `Sent` and `SendFailed` do.
pub fn dressed(pose: Network, event: LiveEvent) -> LiveEvent {
    let shown = |id: String| match id.parse::<u64>() {
        Ok(id) => shown_id(pose, id),
        Err(_) => id,
    };
    if pose == Network::Telegram {
        return event;
    }
    match event {
        LiveEvent::Edited {
            chat_id,
            message_id,
            text,
            entities,
            media,
            poll,
            link_preview,
        } => LiveEvent::Edited {
            chat_id,
            message_id: shown(message_id),
            text,
            entities,
            media,
            poll,
            link_preview,
        },
        LiveEvent::Extras {
            chat_id,
            message_id,
            extras,
        } => LiveEvent::Extras {
            chat_id,
            message_id: shown(message_id),
            extras,
        },
        LiveEvent::Location {
            chat_id,
            message_id,
            location,
        } => LiveEvent::Location {
            chat_id,
            message_id: shown(message_id),
            location,
        },
        LiveEvent::Deleted {
            chat_id,
            message_ids,
            kept,
            expired,
        } => LiveEvent::Deleted {
            chat_id,
            message_ids: message_ids.into_iter().map(shown).collect(),
            kept: kept.into_iter().map(shown).collect(),
            expired: expired.into_iter().map(shown).collect(),
        },
        LiveEvent::WasEdited {
            chat_id,
            message_id,
        } => LiveEvent::WasEdited {
            chat_id,
            message_id: shown(message_id),
        },
        LiveEvent::Reactions {
            chat_id,
            message_id,
            reactions,
            comments,
        } => LiveEvent::Reactions {
            chat_id,
            message_id: shown(message_id),
            reactions,
            comments,
        },
        LiveEvent::Pinned {
            chat_id,
            message_id,
            pinned,
        } => LiveEvent::Pinned {
            chat_id,
            message_id: shown(message_id),
            pinned,
        },
        LiveEvent::Opened {
            chat_id,
            message_id,
        } => LiveEvent::Opened {
            chat_id,
            message_id: shown(message_id),
        },
        LiveEvent::Views {
            chat_id,
            message_id,
            views,
        } => LiveEvent::Views {
            chat_id,
            message_id: shown(message_id),
            views,
        },
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const POSES: [Network; 8] = [
        Network::Telegram,
        Network::WhatsApp,
        Network::Messenger,
        Network::Instagram,
        Network::Discord,
        Network::TikTok,
        Network::GoogleMessages,
        Network::Slack,
    ];

    #[test]
    fn every_networks_ids_come_back() {
        for pose in POSES {
            for id in [1, 2, 7, 4000].map(|n| n * ID_STEP) {
                let shown = shown_id(pose, id);
                assert_eq!(known_id(&shown).expect("an id"), id, "{pose:?}: {shown}");
                if !matches!(Sends::of(pose), Sends::LaterSameId) {
                    // One on its way is no message of the network's.
                    let waiting = waiting_id(pose, id);
                    assert_ne!(waiting, shown);
                    assert_eq!(known_id(&waiting).expect("an id") - id, 1, "{waiting}");
                }
            }
        }
    }

    #[test]
    fn a_view_count_names_the_post_as_the_page_knows_it() {
        for pose in POSES {
            let views = LiveEvent::Views {
                chat_id: "a:c".into(),
                message_id: ID_STEP.to_string(),
                views: 7,
            };
            let LiveEvent::Views { message_id, .. } = dressed(pose, views) else {
                panic!("another event");
            };
            assert_eq!(message_id, shown_id(pose, ID_STEP), "{pose:?}");
        }
    }

    #[test]
    fn messengers_ids_are_in_no_order() {
        let ids: Vec<u64> = (1..20)
            .map(|n| {
                shown_id(Network::Messenger, n * ID_STEP)
                    .parse()
                    .expect("digits")
            })
            .collect();
        assert!(ids.windows(2).any(|pair| pair[0] > pair[1]));
        assert!(ids.windows(2).any(|pair| pair[0] < pair[1]));
    }
}
