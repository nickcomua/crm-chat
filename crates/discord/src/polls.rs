//! Discord's polls, as its documentation has them
//! (docs.discord.com/developers/resources/poll, and
//! docs.discord.food/resources/message for the vote a user makes): a
//! question, up to ten answers, one or several of them to choose, and an
//! end one hour to 32 days away. A poll is never anonymous, and only its
//! author ends it early.

use crm_chat_chrome_net::wreq::Method;
use crm_chat_core::{NewPoll, Poll, PollOption};
use serde::{Deserialize, Serialize};
use twilight_model::poll::Poll as WirePoll;
use twilight_model::user::User;

use crate::error::Result;
use crate::model::message_from_wire;
use crate::rest::RestClient;
use crate::{snowflake, Client, Message};

const QUESTION_MAX: usize = 300;
const ANSWER_MAX: usize = 55;
const ANSWERS_MAX: usize = 10;
const HOUR: i32 = 3600;
/// Discord's own default, and its longest: 32 days.
const HOURS_DEFAULT: i32 = 24;
const HOURS_MAX: i32 = 32 * 24;

/// `poll` of `POST /channels/{id}/messages`.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PollRequest {
    question: PollText,
    answers: Vec<AnswerRequest>,
    duration: i32,
    allow_multiselect: bool,
    layout_type: u8,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
struct PollText {
    text: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
struct AnswerRequest {
    poll_media: PollText,
}

/// `PUT /channels/{id}/polls/{mid}/answers/@me`: every answer chosen; none
/// takes the vote back.
#[derive(Debug, Serialize)]
struct VoteRequest<'a> {
    answer_ids: &'a [i32],
}

#[derive(Debug, Deserialize)]
struct Voters {
    users: Vec<User>,
}

/// `MESSAGE_POLL_VOTE_ADD` / `MESSAGE_POLL_VOTE_REMOVE` dispatch payload.
#[derive(Debug, Clone, Deserialize)]
pub struct PollVoteEvent {
    pub user_id: String,
    pub channel_id: String,
    pub message_id: String,
    #[serde(default)]
    pub guild_id: Option<String>,
    pub answer_id: i32,
}

/// The request for a new poll, or why Discord would refuse it.
pub fn request_of(poll: &NewPoll) -> std::result::Result<PollRequest, String> {
    if poll.quiz {
        return Err("Discord has no quizzes".into());
    }
    if poll.anonymous {
        return Err("Discord shows who voted".into());
    }
    let question = poll.question.trim();
    if question.is_empty() || question.chars().count() > QUESTION_MAX {
        return Err(format!(
            "A poll's question has 1 to {QUESTION_MAX} characters"
        ));
    }
    let answers: Vec<&str> = poll
        .options
        .iter()
        .map(|option| option.trim())
        .filter(|option| !option.is_empty())
        .collect();
    if !(2..=ANSWERS_MAX).contains(&answers.len()) {
        return Err(format!("A poll has 2 to {ANSWERS_MAX} options"));
    }
    if answers
        .iter()
        .any(|answer| answer.chars().count() > ANSWER_MAX)
    {
        return Err(format!("An option has at most {ANSWER_MAX} characters"));
    }
    let hours = match poll.duration {
        ..=0 => HOURS_DEFAULT,
        seconds => seconds / HOUR + i32::from(seconds % HOUR > 0),
    };
    if hours > HOURS_MAX {
        return Err("A poll runs for at most 32 days".into());
    }
    Ok(PollRequest {
        question: PollText {
            text: question.to_owned(),
        },
        answers: answers
            .into_iter()
            .map(|answer| AnswerRequest {
                poll_media: PollText {
                    text: answer.to_owned(),
                },
            })
            .collect(),
        duration: hours,
        allow_multiselect: poll.multiple,
        layout_type: 1,
    })
}

/// A message's poll as the page shows it.
pub fn poll_of(message_id: &str, wire: &WirePoll, now: i64) -> Poll {
    let expiry = wire.expiry.map_or(0, |at| at.as_secs());
    let finished = wire
        .results
        .as_ref()
        .is_some_and(|results| results.is_finalized);
    let options = wire
        .answers
        .iter()
        .map(|answer| {
            let counted = wire.results.as_ref().and_then(|results| {
                results
                    .answer_counts
                    .iter()
                    .find(|count| count.id == answer.answer_id)
            });
            let text = answer.poll_media.text.clone().unwrap_or_default();
            // An answer's own emoji stands before its text; a custom one is
            // an image, which has no place here.
            let emoji = answer
                .poll_media
                .emoji
                .as_ref()
                .filter(|emoji| emoji.id.is_none())
                .and_then(|emoji| emoji.name.as_deref())
                .unwrap_or("");
            PollOption {
                id: i32::from(answer.answer_id),
                text: format!("{emoji} {text}").trim().to_owned(),
                voters: counted.map_or(0, |count| i32::try_from(count.count).unwrap_or(i32::MAX)),
                chosen: counted.is_some_and(|count| count.me_voted),
                ..PollOption::default()
            }
        })
        .collect();
    let mut poll = Poll {
        id: message_id.to_owned(),
        question: wire.question.text.clone().unwrap_or_default(),
        options,
        multiple: wire.allow_multiselect,
        closed: finished || (expiry > 0 && expiry <= now),
        close_date: i32::try_from(expiry).unwrap_or(0),
        ..Poll::default()
    };
    recount(&mut poll);
    poll
}

/// The shares and the total, after the counts changed.
fn recount(poll: &mut Poll) {
    let total: i32 = poll
        .options
        .iter()
        .fold(0, |sum, option| sum.saturating_add(option.voters));
    poll.total = total;
    for option in &mut poll.options {
        option.percent = i32::try_from(
            (i64::from(option.voters) * 100)
                .checked_div(i64::from(total))
                .unwrap_or(0),
        )
        .unwrap_or(0);
    }
    poll.revocable = !poll.closed && poll.options.iter().any(|option| option.chosen);
}

/// One vote more or less for an answer. False when the poll already shows
/// it: this account's vote may be counted by the message and told again.
pub fn voted(poll: &mut Poll, answer: i32, own: bool, added: bool) -> bool {
    let Some(option) = poll.options.iter_mut().find(|option| option.id == answer) else {
        return false;
    };
    if own {
        if option.chosen == added {
            return false;
        }
        option.chosen = added;
    }
    let change = if added { 1 } else { -1 };
    option.voters = option.voters.saturating_add(change).max(0);
    recount(poll);
    true
}

/// A poll sent anew by Discord, with the counts known before when it left
/// them out ("unknown results", its documentation says).
pub fn renewed(wire: &WirePoll, mut poll: Poll, known: Option<&Poll>) -> Poll {
    if let (None, Some(known)) = (&wire.results, known) {
        for option in &mut poll.options {
            if let Some(before) = known.options.iter().find(|before| before.id == option.id) {
                option.voters = before.voters;
                option.chosen = before.chosen;
            }
        }
        recount(&mut poll);
    }
    poll
}

impl RestClient {
    async fn vote(&self, target_id: &str, message_id: &str, answers: &[i32]) -> Result<()> {
        let (_, channel_id) = snowflake::parse_target_id(target_id)?;
        let mid = snowflake::parse_id(message_id)?;
        self.request_empty(
            Method::PUT,
            &format!("PUT /channels/{channel_id}/polls/:id/answers/@me"),
            &format!("/channels/{channel_id}/polls/{mid}/answers/@me"),
            Some(&VoteRequest {
                answer_ids: answers,
            }),
            true,
        )
        .await
    }

    async fn poll_voters(
        &self,
        target_id: &str,
        message_id: &str,
        answer: i32,
    ) -> Result<Vec<User>> {
        let (_, channel_id) = snowflake::parse_target_id(target_id)?;
        let mid = snowflake::parse_id(message_id)?;
        let voters: Voters = self
            .request_json(
                Method::GET,
                &format!("GET /channels/{channel_id}/polls/:id/answers/:id"),
                &format!("/channels/{channel_id}/polls/{mid}/answers/{answer}?limit=100"),
                Option::<&()>::None,
                true,
            )
            .await?;
        Ok(voters.users)
    }

    async fn end_poll(&self, target_id: &str, message_id: &str) -> Result<()> {
        let (_, channel_id) = snowflake::parse_target_id(target_id)?;
        let mid = snowflake::parse_id(message_id)?;
        self.request_empty(
            Method::POST,
            &format!("POST /channels/{channel_id}/polls/:id/expire"),
            &format!("/channels/{channel_id}/polls/{mid}/expire"),
            Option::<&()>::None,
            true,
        )
        .await
    }
}

impl Client {
    pub async fn send_poll(&self, target_id: &str, poll: PollRequest) -> Result<Message> {
        let forum_id = self.resolve_forum_id(target_id).await?;
        let wire = self.rest.send_poll(target_id, poll).await?;
        let self_id = self.self_user_id().await;
        Ok(message_from_wire(&wire, &self_id, forum_id.as_deref()))
    }

    /// Votes for these answers alone; none takes the vote back. The new
    /// counts come over the Gateway.
    pub async fn vote(&self, target_id: &str, message_id: &str, answers: &[i32]) -> Result<()> {
        self.rest.vote(target_id, message_id, answers).await
    }

    /// Who chose an answer, by name (up to 100).
    pub async fn poll_voters(
        &self,
        target_id: &str,
        message_id: &str,
        answer: i32,
    ) -> Result<Vec<String>> {
        let users = self.rest.poll_voters(target_id, message_id, answer).await?;
        Ok(users
            .into_iter()
            .map(|user| user.global_name.unwrap_or(user.name))
            .collect())
    }

    /// Ends this account's poll now.
    pub async fn end_poll(&self, target_id: &str, message_id: &str) -> Result<()> {
        self.rest.end_poll(target_id, message_id).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(options: &[&str]) -> NewPoll {
        NewPoll {
            question: "Which one?".into(),
            options: options.iter().map(|option| (*option).into()).collect(),
            ..NewPoll::default()
        }
    }

    /// The documentation's example poll, with one vote of this account's.
    fn wire(results: bool) -> WirePoll {
        let mut poll = serde_json::json!({
            "question": { "text": "Which one?" },
            "answers": [
                { "answer_id": 1, "poll_media": { "text": "First", "emoji": { "id": null, "name": "🎉" } } },
                { "answer_id": 2, "poll_media": { "text": "Second" } }
            ],
            "expiry": "2030-01-01T00:00:00.000000+00:00",
            "allow_multiselect": false,
            "layout_type": 1
        });
        if results {
            poll["results"] = serde_json::json!({
                "is_finalized": false,
                "answer_counts": [{ "id": 1, "count": 3, "me_voted": true }]
            });
        }
        serde_json::from_value(poll).expect("a poll")
    }

    #[test]
    fn the_request_is_the_documented_one() {
        let poll = NewPoll {
            multiple: true,
            duration: 5400,
            ..asked(&["First ", "", "Second"])
        };
        assert_eq!(
            serde_json::to_value(request_of(&poll).unwrap()).unwrap(),
            serde_json::json!({
                "question": { "text": "Which one?" },
                "answers": [
                    { "poll_media": { "text": "First" } },
                    { "poll_media": { "text": "Second" } }
                ],
                "duration": 2,
                "allow_multiselect": true,
                "layout_type": 1
            })
        );
        assert_eq!(request_of(&asked(&["a", "b"])).unwrap().duration, 24);
        assert_eq!(
            serde_json::to_string(&VoteRequest { answer_ids: &[2] }).unwrap(),
            r#"{"answer_ids":[2]}"#
        );
    }

    #[test]
    fn what_discord_refuses_is_not_sent() {
        assert!(request_of(&asked(&["a"])).is_err());
        assert!(request_of(&asked(&["a"; 11])).is_err());
        assert!(request_of(&asked(&["a", &"b".repeat(56)])).is_err());
        for poll in [
            NewPoll {
                quiz: true,
                ..asked(&["a", "b"])
            },
            NewPoll {
                anonymous: true,
                ..asked(&["a", "b"])
            },
            NewPoll {
                duration: 33 * 24 * HOUR,
                ..asked(&["a", "b"])
            },
        ] {
            assert!(request_of(&poll).is_err());
        }
    }

    #[test]
    fn a_poll_shows_its_counts_and_its_end() {
        let poll = poll_of("7", &wire(true), 1_800_000_000);
        assert_eq!((poll.total, poll.closed, poll.revocable), (3, false, true));
        assert_eq!(poll.close_date, 1_893_456_000);
        assert_eq!(poll.options[0].text, "🎉 First");
        assert_eq!((poll.options[0].percent, poll.options[1].percent), (100, 0));
        assert!(poll_of("7", &wire(true), 1_900_000_000).closed);
    }

    #[test]
    fn votes_told_one_by_one_are_counted_once() {
        let mut poll = poll_of("7", &wire(true), 0);
        // This account's own vote is in the message already.
        assert!(!voted(&mut poll, 1, true, true));
        assert!(voted(&mut poll, 2, false, true));
        assert_eq!((poll.total, poll.options[1].percent), (4, 25));
        assert!(voted(&mut poll, 1, true, false));
        assert_eq!((poll.options[0].voters, poll.revocable), (2, false));
        assert!(!voted(&mut poll, 9, false, true));
    }

    #[test]
    fn left_out_results_keep_the_known_ones() {
        let known = poll_of("7", &wire(true), 0);
        let bare = wire(false);
        let poll = renewed(&bare, poll_of("7", &bare, 0), Some(&known));
        assert_eq!(poll, known);
    }
}
