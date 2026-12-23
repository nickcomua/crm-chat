//! Polls: what was asked, who chose what, and the end of the voting.

use crm_chat_core::{Message, NewPoll, Poll, PollOption, SendOptions};
use crm_chat_network::{async_trait, vocabulary, Error, Polls, Result};
use serde::{Deserialize, Serialize};

use crate::accounts::{first, local, Accounts, Draft};
use crate::protocol::Protocol;

/// A poll as kept; the message's text is its question.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ballot {
    pub options: Vec<String>,
    /// More than one may be chosen.
    pub multiple: bool,
    #[serde(default)]
    pub closed: bool,
    #[serde(default)]
    pub votes: Vec<Vote>,
}

/// One person's vote, whole: a new one takes the place of the last.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Vote {
    pub who: String,
    /// Which of their votes it is, counted from 1: they may come out of
    /// order.
    pub round: u32,
    /// Places in [`Ballot::options`]; none: the vote was taken back.
    pub options: Vec<usize>,
}

impl Ballot {
    /// Which of their votes `who`'s next one is.
    pub fn next_round(&self, who: &str) -> u32 {
        let known = self.votes.iter().find(|vote| vote.who == who);
        known.map_or(1, |vote| vote.round.saturating_add(1))
    }

    /// Counts a vote, unless a later one of theirs is known or it says what
    /// cannot be.
    pub fn count(&mut self, mut vote: Vote) {
        vote.options.sort_unstable();
        vote.options.dedup();
        let possible = vote.options.iter().all(|at| *at < self.options.len())
            && (self.multiple || vote.options.len() <= 1);
        let known = self.votes.iter().position(|known| known.who == vote.who);
        if self.closed || !possible || known.is_some_and(|at| self.votes[at].round >= vote.round) {
            return;
        }
        match known {
            Some(at) => self.votes[at] = vote,
            None => self.votes.push(vote),
        }
    }

    fn chose(&self, option: usize) -> impl Iterator<Item = &str> {
        let votes = self.votes.iter();
        votes
            .filter(move |vote| vote.options.contains(&option))
            .map(|vote| vote.who.as_str())
    }

    /// As the page shows it.
    pub(crate) fn shown(&self, id: &str, question: &str, me: &str) -> Poll {
        let whole = |count: usize| i32::try_from(count).unwrap_or(i32::MAX);
        let voted = self.votes.iter().filter(|vote| !vote.options.is_empty());
        let total = whole(voted.count());
        let options = self.options.iter().enumerate().map(|(at, text)| {
            let voters = whole(self.chose(at).count());
            PollOption {
                id: whole(at),
                text: text.clone(),
                voters,
                percent: if total == 0 { 0 } else { voters * 100 / total },
                chosen: self.chose(at).any(|who| who == me),
                ..PollOption::default()
            }
        });
        Poll {
            id: id.to_owned(),
            question: question.to_owned(),
            options: options.collect(),
            total,
            multiple: self.multiple,
            closed: self.closed,
            revocable: true,
            ..Poll::default()
        }
    }
}

/// A new poll's question and what is kept of it.
fn made(poll: &NewPoll) -> Result<(String, Ballot)> {
    if poll.quiz {
        return Err(Error::unsupported(vocabulary::QUIZZES));
    }
    if poll.duration > 0 {
        return Err(Error::new("Polls here stay open until they are closed"));
    }
    if poll.anonymous {
        return Err(Error::new("This network shows who voted"));
    }
    let question = poll.question.trim().to_owned();
    if question.is_empty() {
        return Err(Error::new("A poll needs a question"));
    }
    let options = poll.options.iter().map(|option| option.trim().to_owned());
    let options: Vec<String> = options.filter(|option| !option.is_empty()).collect();
    if options.len() < 2 {
        return Err(Error::new("A poll needs two answers or more"));
    }
    let ballot = Ballot {
        options,
        multiple: poll.multiple,
        ..Ballot::default()
    };
    Ok((question, ballot))
}

impl<P: Protocol> Accounts<P> {
    /// A poll others have too.
    fn asked(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
    ) -> Result<(crate::model::Message, Ballot)> {
        let live = self.live(id)?;
        let message = live.hub.find_message(local(id, chat_id)?, message)?;
        let message = message.filter(|message| message.sending.is_none() && !message.expired);
        message
            .and_then(|message| Some((message.clone(), message.poll?)))
            .ok_or_else(|| Error::new("The poll is not there any more"))
    }
}

#[async_trait]
impl<P: Protocol> Polls for Accounts<P> {
    fn quizzes(&self) -> bool {
        false
    }

    async fn send_poll(
        &self,
        id: &str,
        chat_id: &str,
        poll: &NewPoll,
        options: &SendOptions,
    ) -> Result<Message> {
        if options.schedule.is_some() {
            return Err(Error::unsupported(vocabulary::SCHEDULED));
        }
        let live = self.live(id)?;
        let (text, ballot) = made(poll)?;
        let draft = Draft {
            text,
            poll: Some(ballot),
            ..Draft::default()
        };
        first(self.send(&live, local(id, chat_id)?, draft).await?)
    }

    async fn vote(&self, id: &str, chat_id: &str, message: &str, option_ids: &[i32]) -> Result<()> {
        let (message, ballot) = self.asked(id, chat_id, message)?;
        if ballot.closed {
            return Err(Error::new("This poll is closed"));
        }
        if !ballot.multiple && option_ids.len() > 1 {
            return Err(Error::new("This poll takes one answer"));
        }
        let place = |option: &i32| {
            let place = usize::try_from(*option).ok();
            place.filter(|place| *place < ballot.options.len())
        };
        let options: Option<Vec<usize>> = option_ids.iter().map(place).collect();
        let live = self.live(id)?;
        let vote = Vote {
            who: live.hub.me().to_owned(),
            round: ballot.next_round(live.hub.me()),
            options: options.ok_or_else(|| Error::new("The poll has no such answer"))?,
        };
        live.client.vote(&message, &vote).await?;
        let count = |ballot: &mut Ballot| ballot.count(vote);
        live.hub.poll(&message.chat, &message.id, count)
    }

    async fn poll_voters(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        option_id: i32,
    ) -> Result<Vec<String>> {
        let live = self.live(id)?;
        let (_, ballot) = self.asked(id, chat_id, message)?;
        let voters = ballot.chose(usize::try_from(option_id).unwrap_or(usize::MAX));
        let name = |who: &str| {
            if who == live.hub.me() {
                "You".to_owned()
            } else {
                live.hub.known_as(who).unwrap_or_default()
            }
        };
        Ok(voters.map(name).collect())
    }

    async fn stop_poll(&self, id: &str, chat_id: &str, message: &str) -> Result<()> {
        let (message, ballot) = self.asked(id, chat_id, message)?;
        if !message.outgoing {
            return Err(Error::new("Only who asked can close a poll"));
        }
        if ballot.closed {
            return Ok(());
        }
        let live = self.live(id)?;
        live.client.close_poll(&message).await?;
        let close = |ballot: &mut Ballot| ballot.closed = true;
        live.hub.poll(&message.chat, &message.id, close)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vote(who: &str, round: u32, options: &[usize]) -> Vote {
        Vote {
            who: who.into(),
            round,
            options: options.to_vec(),
        }
    }

    #[test]
    fn a_persons_last_vote_counts_whatever_comes_first() {
        let mut poll = Ballot {
            options: ["Red", "Green"].map(str::to_owned).to_vec(),
            ..Ballot::default()
        };
        poll.count(vote("ann", 2, &[1]));
        poll.count(vote("ann", 1, &[0]));
        poll.count(vote("bob", 1, &[0]));
        // Neither can be: the poll takes one answer, and has two.
        poll.count(vote("cat", 1, &[0, 1]));
        poll.count(vote("dan", 1, &[2]));
        let shown = poll.shown("p", "Colour?", "ann");
        assert_eq!((shown.total, shown.closed), (2, false));
        let row = |at: usize| (shown.options[at].percent, shown.options[at].chosen);
        assert_eq!((row(0), row(1)), ((50, false), (50, true)));
        assert_eq!(poll.next_round("ann"), 3);
        assert_eq!(poll.next_round("eve"), 1);

        poll.count(vote("ann", 3, &[]));
        poll.closed = true;
        poll.count(vote("bob", 2, &[1]));
        let shown = poll.shown("p", "Colour?", "ann");
        assert_eq!((shown.total, shown.options[0].percent), (1, 100));
    }

    #[test]
    fn a_poll_needs_a_question_and_two_answers() {
        let poll = |question: &str, options: &[&str]| NewPoll {
            question: question.into(),
            options: options.iter().map(|text| (*text).to_owned()).collect(),
            ..NewPoll::default()
        };
        assert!(made(&poll(" ", &["a", "b"])).is_err());
        assert!(made(&poll("Q", &["a", " "])).is_err());
        let (question, ballot) = made(&poll(" Q ", &["a", "", "b "])).expect("fine");
        assert_eq!(
            (&*question, ballot.options),
            ("Q", vec!["a".into(), "b".into()])
        );
        let quiz = NewPoll {
            quiz: true,
            ..poll("Q", &["a", "b"])
        };
        assert!(made(&quiz).is_err());
    }
}
