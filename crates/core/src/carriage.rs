//! Which way messages go where a network has more than one: a phone's texts
//! go over the internet (RCS) or through the carrier (SMS, MMS), which may
//! charge for them.

use serde::{Deserialize, Serialize};

/// The way a message went, or a chat's next one goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Carriage {
    Rcs,
    Sms,
    Mms,
}

impl Carriage {
    /// Through the carrier, who may charge for it.
    #[must_use]
    pub fn by_carrier(self) -> bool {
        self != Self::Rcs
    }
}

/// Why nothing can be written in a chat, said in place of the composer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Closed {
    /// The sender takes no answers, as the network says.
    NoReplies,
    /// It goes through the carrier, which the person has not allowed
    /// (`CarrierTexts`).
    CarrierOff,
    /// The same, because the phone has no RCS at all now: it is off there, or
    /// not connected yet.
    RcsOff,
    /// Only its admins write: a channel, or a group that says so.
    AdminsOnly,
    /// The chat's admins took it from this account.
    Restricted,
    /// This account is no longer in the group, or the group is no more.
    NotMember,
    /// The topic is closed.
    TopicClosed,
    /// This account blocked them.
    Blocked,
    /// The other side's account was deleted.
    Gone,
    /// They take messages from their contacts only.
    ContactsOnly,
}

/// A SIM card of the phone's that chats can go by.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimCard {
    pub id: String,
    /// The carrier's name.
    pub name: String,
    /// Its phone number as people read it; "" when the phone does not say.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub number: String,
    /// Whether it does RCS; absent when the phone does not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rcs: Option<bool>,
}
