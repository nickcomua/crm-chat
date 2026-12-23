//! Polls: asked, voted in and ended by messages of their own, which name
//! the poll by who asked and when.

use crm_chat_account_kit::model::Message;
use crm_chat_account_kit::polls::{Ballot, Vote};
use crm_chat_core::ServiceEvent;
use crm_chat_network::{Error, Result};
use presage::libsignal_service::prelude::Uuid;
use presage::libsignal_service::proto::data_message::{PollCreate, PollTerminate, PollVote};
use presage::libsignal_service::proto::{data_message, DataMessage};
use presage::store::Thread;

use crate::client::{named, Worker};
use crate::convert::chat_id;
use crate::lines;

/// Signal's apps take no more, of the answers and of their length.
const OPTIONS: usize = 10;
const LENGTH: usize = 100;

/// What somebody did in a poll.
#[derive(Debug, Clone, PartialEq)]
pub struct Polling {
    pub thread: Thread,
    pub who: Uuid,
    pub time: u64,
    /// Who asked, and when.
    pub author: Uuid,
    pub target: u64,
    pub act: Act,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    Voted { round: u32, options: Vec<usize> },
    Ended,
}

/// A vote or the end of a poll in `data`, which `who` sent.
pub fn read(thread: &Thread, who: Uuid, time: u64, data: &DataMessage) -> Option<Polling> {
    let (author, target, act) = if let Some(vote) = &data.poll_vote {
        let author = Uuid::from_slice(vote.target_author_aci_binary()).ok()?;
        let options = vote.option_indexes.iter();
        let options = options.map(|at| usize::try_from(*at).unwrap_or(usize::MAX));
        let act = Act::Voted {
            round: vote.vote_count(),
            options: options.collect(),
        };
        (author, vote.target_sent_timestamp?, act)
    } else {
        let end = data.poll_terminate.as_ref()?;
        // Only who asked can end it.
        (who, end.target_sent_timestamp?, Act::Ended)
    };
    Some(Polling {
        thread: thread.clone(),
        who,
        time,
        author,
        target,
        act,
    })
}

/// A new poll in `data`, whose question is the message's text.
pub fn asked(data: &DataMessage) -> Option<(String, Ballot)> {
    let poll = data.poll_create.as_ref()?;
    let ballot = Ballot {
        options: poll.options.clone(),
        multiple: poll.allow_multiple(),
        ..Ballot::default()
    };
    Some((poll.question().to_owned(), ballot))
}

pub fn made(question: &str, ballot: &Ballot) -> Result<PollCreate> {
    if ballot.options.len() > OPTIONS {
        return Err(Error::new("A poll on Signal has ten answers at most"));
    }
    let long = |text: &str| text.encode_utf16().count() > LENGTH;
    if long(question) || ballot.options.iter().any(|option| long(option)) {
        return Err(Error::new(
            "A poll's question and answers have 100 characters at most on Signal",
        ));
    }
    Ok(PollCreate {
        question: Some(question.to_owned()),
        allow_multiple: Some(ballot.multiple),
        options: ballot.options.clone(),
    })
}

fn vote(author: Uuid, target: u64, vote: &Vote) -> DataMessage {
    let options = vote.options.iter();
    DataMessage {
        poll_vote: Some(PollVote {
            target_author_aci_binary: Some(author.as_bytes().to_vec()),
            target_sent_timestamp: Some(target),
            option_indexes: options.filter_map(|at| u32::try_from(*at).ok()).collect(),
            vote_count: Some(vote.round),
        }),
        required_protocol_version: Some(data_message::ProtocolVersion::Polls as u32),
        ..Default::default()
    }
}

impl Worker {
    pub(crate) async fn vote(&self, message: &Message, choice: &Vote) -> Result<()> {
        let (target, author) = named(message)?;
        let data = vote(author, target, choice);
        self.post(&message.chat, data).await.map(drop)
    }

    pub(crate) async fn end_poll(&self, message: &Message) -> Result<()> {
        let (target, _) = named(message)?;
        let time = self.now();
        let data = DataMessage {
            poll_terminate: Some(PollTerminate {
                target_sent_timestamp: Some(target),
            }),
            required_protocol_version: Some(data_message::ProtocolVersion::Polls as u32),
            timestamp: Some(time),
            ..Default::default()
        };
        let thread = self.thread(&message.chat)?;
        self.post_at(&thread, data, time).await?;
        lines::tell(&self.hub, &message.chat, time, self.me, ended(message))
    }

    /// Somebody voted, or ended their poll.
    pub(crate) fn polled(&self, polling: Polling) -> Result<()> {
        // One from before this device was linked is not here.
        let Some(message) = self.target(polling.target, polling.author)? else {
            return Ok(());
        };
        // A vote from another chat is none.
        if message.poll.is_none() || message.chat != chat_id(&polling.thread) {
            return Ok(());
        }
        let hub = &self.hub;
        match polling.act {
            Act::Voted { round, options } => {
                let vote = Vote {
                    who: polling.who.to_string(),
                    round,
                    options,
                };
                hub.poll(&message.chat, &message.id, |poll| poll.count(vote))
            }
            Act::Ended => {
                hub.poll(&message.chat, &message.id, |poll| poll.closed = true)?;
                let line = ended(&message);
                lines::tell(hub, &message.chat, polling.time, polling.who, line)
            }
        }
    }
}

fn ended(poll: &Message) -> ServiceEvent {
    ServiceEvent::Did {
        text: format!("ended the poll \u{201c}{}\u{201d}", poll.text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_poll_is_read_as_it_is_asked_voted_in_and_ended() {
        let (ann, bob) = (Uuid::from_u128(2), Uuid::from_u128(3));
        let thread = Thread::Group([7; 32]);
        let ballot = Ballot {
            options: vec!["Red".into(), "Blue".into()],
            multiple: true,
            ..Ballot::default()
        };
        let asking = DataMessage {
            poll_create: Some(made("Colour?", &ballot).expect("fine")),
            ..Default::default()
        };
        assert_eq!(asked(&asking), Some(("Colour?".into(), ballot.clone())));
        assert_eq!(read(&thread, ann, 5, &asking), None);

        let choice = Vote {
            who: bob.to_string(),
            round: 2,
            options: vec![0, 1],
        };
        let voted = read(&thread, bob, 6, &vote(ann, 5, &choice)).expect("a vote");
        assert_eq!((voted.author, voted.target, voted.who), (ann, 5, bob));
        let (round, options) = (2, vec![0, 1]);
        assert_eq!(voted.act, Act::Voted { round, options });

        // Whoever ends a poll names only their own.
        let end = DataMessage {
            poll_terminate: Some(PollTerminate {
                target_sent_timestamp: Some(5),
            }),
            ..Default::default()
        };
        let end = read(&thread, bob, 7, &end).expect("an end");
        assert_eq!((end.author, end.target, end.act), (bob, 5, Act::Ended));

        let many = Ballot {
            options: vec!["x".into(); 11],
            ..Ballot::default()
        };
        assert!(made("Colour?", &many).is_err());
        assert!(made(&"x".repeat(101), &ballot).is_err());
    }
}
