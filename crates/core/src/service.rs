//! Service lines: what happened in a chat, told as a grey line among its
//! messages ("Ann joined", "Bob pinned a message", "Missed call").
//!
//! A network fills [`Message::service`](crate::Message::service) with what
//! happened and calls [`Message::tell`](crate::Message::tell) once names
//! are known, which puts the words in `text`: the chat list, the thread and
//! old clients all read those. One that only has a sentence of the network's
//! own uses [`ServiceEvent::Note`].

use serde::{Deserialize, Serialize};

use crate::{Carriage, Message, Sender};

/// What happened. Who did it is the message's `sender`, or this account
/// where the message is `outgoing`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "_tag", rename_all_fields = "camelCase")]
pub enum ServiceEvent {
    /// The sender came in, by a link or by themselves.
    Joined,
    Left,
    /// The sender added these people.
    Added {
        who: Vec<Sender>,
    },
    /// The sender took these people out.
    Removed {
        who: Vec<Sender>,
    },
    /// The group or channel was made.
    Created {
        title: String,
    },
    Renamed {
        title: String,
    },
    PhotoChanged,
    PhotoRemoved,
    Pinned {
        /// The pinned message's id; empty where the network does not say.
        #[serde(default)]
        message_id: String,
    },
    Call {
        /// Nobody answered it.
        missed: bool,
        #[serde(default)]
        video: bool,
        /// How long it was; 0 where that is not known.
        #[serde(default)]
        seconds: i32,
    },
    /// New messages disappear after this long; 0: no longer.
    Timer {
        seconds: i32,
    },
    /// The chat's messages go another way from here on ("now RCS").
    Carriage {
        carriage: Carriage,
    },
    /// Anything else the sender did, as the words after their name: "took a
    /// screenshot".
    Did {
        text: String,
    },
    /// Anything else, in the network's or the client's own words. A name
    /// in it is part of the words.
    Note {
        text: String,
    },
}

/// "Ann", "Ann and Bob", "Ann, Bob and 3 others".
fn names(who: &[Sender], me: &str) -> String {
    let name = |person: &Sender| {
        if !me.is_empty() && person.id == me {
            "you".to_owned()
        } else if person.name.is_empty() {
            "someone".to_owned()
        } else {
            person.name.clone()
        }
    };
    match who {
        [] => "someone".into(),
        [one] => name(one),
        [one, two] => format!("{} and {}", name(one), name(two)),
        [one, two, rest @ ..] => format!("{}, {} and {} more", name(one), name(two), rest.len()),
    }
}

/// "1 day", "2 hours", "45 seconds": the largest unit that divides it.
fn span(seconds: i32) -> String {
    let units = [
        (604_800, "week"),
        (86_400, "day"),
        (3_600, "hour"),
        (60, "minute"),
        (1, "second"),
    ];
    let (size, unit) = units
        .into_iter()
        .find(|(size, _)| seconds % size == 0)
        .unwrap_or((1, "second"));
    let count = seconds / size;
    format!("{count} {unit}{}", if count == 1 { "" } else { "s" })
}

impl ServiceEvent {
    /// The line, as the chat shows it. `me` is this account's own id, as a
    /// `Sender::id` ("" where not known).
    #[must_use]
    pub fn words(&self, sender: Option<&Sender>, outgoing: bool, me: &str) -> String {
        let actor = if outgoing || sender.is_some_and(|s| !me.is_empty() && s.id == me) {
            "You".to_owned()
        } else {
            sender
                .map(|sender| sender.name.clone())
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| "Someone".into())
        };
        match self {
            Self::Joined => format!("{actor} joined"),
            Self::Left => format!("{actor} left"),
            Self::Added { who } => format!("{actor} added {}", names(who, me)),
            Self::Removed { who } => format!("{actor} removed {}", names(who, me)),
            Self::Created { title } if title.is_empty() => format!("{actor} created the group"),
            Self::Created { title } => format!("{actor} created “{title}”"),
            Self::Renamed { title } => format!("{actor} changed the name to “{title}”"),
            Self::PhotoChanged => format!("{actor} changed the photo"),
            Self::PhotoRemoved => format!("{actor} removed the photo"),
            Self::Pinned { .. } => format!("{actor} pinned a message"),
            Self::Call {
                missed,
                video,
                seconds,
            } => {
                // Each sentence whole: the page finds its words by it.
                let call = if *video { "video call" } else { "call" };
                let long = match seconds {
                    0 => String::new(),
                    1..=59 => span(*seconds),
                    _ => span(seconds / 60 * 60),
                };
                match (missed, outgoing, video, long.is_empty()) {
                    (true, false, false, _) => "Missed call".into(),
                    (true, false, true, _) => "Missed video call".into(),
                    (true, true, false, _) => "Your call was not answered".into(),
                    (true, true, true, _) => "Your video call was not answered".into(),
                    (false, true, _, true) => format!("Outgoing {call}"),
                    (false, true, _, false) => format!("Outgoing {call}, {long}"),
                    (false, false, _, true) => format!("Incoming {call}"),
                    (false, false, _, false) => format!("Incoming {call}, {long}"),
                }
            }
            Self::Timer { seconds: 0 } => format!("{actor} turned off disappearing messages"),
            Self::Timer { seconds } => {
                format!("{actor} set messages to disappear after {}", span(*seconds))
            }
            Self::Carriage { carriage } => match carriage {
                Carriage::Rcs => "This chat now goes by RCS".into(),
                Carriage::Sms | Carriage::Mms => "This chat now goes by SMS and MMS".into(),
            },
            Self::Did { text } => format!("{actor} {text}"),
            Self::Note { text } => text.clone(),
        }
    }
}

impl Message {
    /// Puts a service line's words in `text`, now that names are known;
    /// any other message stays as it is.
    pub fn tell(&mut self, me: &str) {
        if let Some(service) = &self.service {
            self.text = service.words(self.sender.as_ref(), self.outgoing, me);
            self.label = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(id: &str, name: &str) -> Sender {
        Sender {
            id: id.into(),
            name: name.into(),
        }
    }

    fn line(event: ServiceEvent) -> String {
        event.words(Some(&person("user:2", "Ann")), false, "user:1")
    }

    #[test]
    fn a_line_says_who_did_what() {
        assert_eq!(line(ServiceEvent::Joined), "Ann joined");
        let who = vec![person("user:1", "Me"), person("user:3", "Bob")];
        let added = ServiceEvent::Added { who };
        assert_eq!(line(added.clone()), "Ann added you and Bob");
        assert_eq!(added.words(None, true, ""), "You added Me and Bob");
        let many: Vec<_> = (3..8)
            .map(|id| person(&format!("user:{id}"), "X"))
            .collect();
        let removed = ServiceEvent::Removed { who: many };
        assert_eq!(line(removed), "Ann removed X, X and 3 more");
        // Nobody named.
        assert_eq!(ServiceEvent::Left.words(None, false, ""), "Someone left");
    }

    #[test]
    fn calls_and_timers_are_said_in_whole_units() {
        let call = |missed, seconds| ServiceEvent::Call {
            missed,
            video: false,
            seconds,
        };
        assert_eq!(line(call(true, 0)), "Missed call");
        assert_eq!(line(call(false, 125)), "Incoming call, 2 minutes");
        assert_eq!(
            call(true, 0).words(None, true, ""),
            "Your call was not answered"
        );
        let timer = |seconds| line(ServiceEvent::Timer { seconds });
        assert_eq!(timer(0), "Ann turned off disappearing messages");
        assert_eq!(timer(86_400), "Ann set messages to disappear after 1 day");
        assert_eq!(
            timer(5_400),
            "Ann set messages to disappear after 90 minutes"
        );
    }

    #[test]
    fn telling_leaves_other_messages_alone() {
        let mut message = Message {
            text: "hello".into(),
            ..Message::default()
        };
        message.tell("");
        assert_eq!(message.text, "hello");
        message.service = Some(ServiceEvent::Note {
            text: "Now encrypted".into(),
        });
        message.tell("");
        assert_eq!(message.text, "Now encrypted");
    }
}
