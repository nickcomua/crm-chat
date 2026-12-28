//! Polls and quizzes, as Telegram's apps show them: the question, the
//! options, and once the account voted (or the poll closed) each option's
//! share. Voting is `setPollAnswer` (an empty list takes the vote back),
//! the poll's author stops it with `stopPoll`, and a new one goes out as
//! `inputMessagePoll`. TDLib sends a poll's new counts as
//! `updateMessageContent` (`updatePoll` is for bots only).

use tdlib_rs::enums::{self, MessageContent};
use tdlib_rs::{functions, types};

use crm_chat_core::{Media, PeoplePage, PersonAt, Sender, Upload};
pub use crm_chat_core::{NewPoll, Poll, PollOption};

use crate::actions::message_id;
use crate::rich::entities;
use crate::schedule::SendOptions;
use crate::{chat_tdlib_id, enrich, message_from_td, public_error, Client, Message};

/// The longest question Telegram takes from a user.
pub const QUESTION_MAX: usize = 255;
/// The longest option.
pub const OPTION_MAX: usize = 100;
/// Options a poll may have, as Telegram's apps offer them.
pub const OPTIONS_MIN: usize = 2;
pub const OPTIONS_MAX: usize = 10;
/// The longest quiz explanation.
pub const EXPLANATION_MAX: usize = 200;

/// The poll of a poll message.
pub(crate) fn poll_of(content: &MessageContent) -> Option<Poll> {
    match content {
        MessageContent::MessagePoll(message) => Some(Poll {
            about: message.description.text.clone(),
            media: message.media.as_ref().and_then(media_of),
            can_add: message.can_add_option,
            ..poll_from(&message.poll)
        }),
        _ => None,
    }
}

/// The picture, video or file of a poll or of one of its options. A place
/// or a link there is named in words already.
fn media_of(media: &enums::PollMedia) -> Option<Media> {
    let none = crate::media::no_caption();
    match media {
        enums::PollMedia::Photo(photo) => crate::media::photo(&photo.photo, &none),
        enums::PollMedia::Video(video) => Some(crate::media::video(&video.video, &none)),
        enums::PollMedia::Animation(gif) => Some(crate::media::animation(&gif.animation, &none)),
        enums::PollMedia::Sticker(sticker) => Some(crate::media::sticker(&sticker.sticker)),
        enums::PollMedia::Audio(audio) => Some(crate::media::audio(&audio.audio, &none)),
        enums::PollMedia::Document(file) => Some(crate::media::document(&file.document, &none)),
        enums::PollMedia::Link(_) | enums::PollMedia::Location(_) | enums::PollMedia::Venue(_) => {
            None
        }
    }
}

/// TDLib's poll as the page shows it.
pub(crate) fn poll_from(poll: &types::Poll) -> Poll {
    let count = poll.options.len();
    // Shown in `option_order` when it names every option once.
    let order: Vec<usize> = {
        let mut order = poll
            .option_order
            .iter()
            .filter_map(|place| usize::try_from(*place).ok())
            .filter(|place| *place < count)
            .collect::<Vec<_>>();
        let mut seen = order.clone();
        seen.sort_unstable();
        seen.dedup();
        if order.len() != count || seen.len() != count {
            order = (0..count).collect();
        }
        order
    };
    let options = order
        .into_iter()
        .filter_map(|place| {
            let option = poll.options.get(place)?;
            Some(PollOption {
                id: i32::try_from(place).ok()?,
                text: option.text.text.clone(),
                entities: entities(&option.text),
                voters: option.voter_count.max(0),
                percent: option.vote_percentage.clamp(0, 100),
                chosen: option.is_chosen,
                pending: option.is_being_chosen,
                media: option.media.as_ref().and_then(media_of),
                by: option.author.as_ref().map(|author| Sender {
                    id: crate::sender_ref(author),
                    name: String::new(),
                }),
            })
        })
        .collect::<Vec<_>>();
    let (quiz, correct, explanation) = match &poll.r#type {
        enums::PollType::Regular => (false, Vec::new(), types::FormattedText::default()),
        enums::PollType::Quiz(quiz) => (
            true,
            quiz.correct_option_ids.clone(),
            quiz.explanation.clone(),
        ),
    };
    let voted = poll.options.iter().any(|option| option.is_chosen);
    Poll {
        id: poll.id.to_string(),
        question: poll.question.text.clone(),
        question_entities: entities(&poll.question),
        options,
        total: poll.total_voter_count.max(0),
        anonymous: poll.is_anonymous,
        multiple: poll.allows_multiple_answers,
        quiz,
        correct,
        explanation_entities: entities(&explanation),
        explanation: explanation.text,
        closed: poll.is_closed,
        revocable: voted && !quiz && !poll.is_closed && poll.allows_revoting,
        hidden_results: !poll.can_see_results,
        restricted: poll
            .vote_restriction_reason
            .as_ref()
            .map(restriction)
            .unwrap_or_default(),
        close_date: poll.close_date,
        about: String::new(),
        media: None,
        can_add: false,
    }
}

/// Why the account cannot vote, as a line under the poll. A closed poll
/// says "Final results" instead.
fn restriction(reason: &enums::PollVoteRestrictionReason) -> String {
    match reason {
        enums::PollVoteRestrictionReason::Closed => "",
        enums::PollVoteRestrictionReason::YetUnsent => "The poll is not sent yet",
        enums::PollVoteRestrictionReason::Scheduled => "The poll is scheduled",
        enums::PollVoteRestrictionReason::CountryRestricted(_) => {
            "Voting is not available in your country"
        }
        enums::PollVoteRestrictionReason::MembershipRequired(_) => {
            "Only members of the chat for more than a day can vote"
        }
        enums::PollVoteRestrictionReason::Other => "You cannot vote in this poll",
    }
    .to_owned()
}

fn plain(text: &str) -> types::FormattedText {
    types::FormattedText {
        text: text.to_owned(),
        entities: Vec::new(),
    }
}

/// The poll to send, or why Telegram would refuse it: a question, two to
/// ten options none of them empty or repeated, a quiz's right option.
pub(crate) fn poll_content(poll: &NewPoll) -> Result<enums::InputMessageContent, String> {
    let question = poll.question.trim();
    if question.is_empty() {
        return Err("Enter a question".into());
    }
    if question.chars().count() > QUESTION_MAX {
        return Err(format!(
            "The question is longer than {QUESTION_MAX} characters"
        ));
    }
    let options = poll
        .options
        .iter()
        .map(|option| option.trim())
        .filter(|option| !option.is_empty())
        .collect::<Vec<_>>();
    if options.len() < OPTIONS_MIN {
        return Err("Add at least two options".into());
    }
    if options.len() > OPTIONS_MAX {
        return Err(format!("A poll has at most {OPTIONS_MAX} options"));
    }
    if options
        .iter()
        .any(|option| option.chars().count() > OPTION_MAX)
    {
        return Err(format!("An option is longer than {OPTION_MAX} characters"));
    }
    let mut unique = options.clone();
    unique.sort_unstable();
    unique.dedup();
    if unique.len() != options.len() {
        return Err("Two options are the same".into());
    }
    let explanation = poll.explanation.trim();
    let r#type = if poll.quiz {
        // The right option's place among the options that are left.
        let correct = poll
            .correct
            .and_then(|place| usize::try_from(place).ok())
            .and_then(|place| poll.options.get(place))
            .map(|option| option.trim())
            .and_then(|chosen| options.iter().position(|option| *option == chosen))
            .and_then(|place| i32::try_from(place).ok())
            .ok_or_else(|| "Choose the correct answer".to_owned())?;
        if explanation.chars().count() > EXPLANATION_MAX {
            return Err(format!(
                "The explanation is longer than {EXPLANATION_MAX} characters"
            ));
        }
        enums::InputPollType::Quiz(types::InputPollTypeQuiz {
            correct_option_ids: vec![correct],
            explanation: plain(explanation),
            explanation_media: None,
        })
    } else {
        enums::InputPollType::Regular(types::InputPollTypeRegular {
            allow_adding_options: poll.open,
        })
    };
    Ok(enums::InputMessageContent::InputMessagePoll(
        types::InputMessagePoll {
            question: plain(question),
            options: options
                .iter()
                .map(|option| types::InputPollOption {
                    text: plain(option),
                    media: None,
                })
                .collect(),
            description: Some(poll.about.trim())
                .filter(|about| !about.is_empty())
                .map(plain),
            media: None,
            is_anonymous: poll.anonymous,
            // A quiz has one right answer, as in Telegram's apps.
            allows_multiple_answers: poll.multiple && !poll.quiz,
            // A vote in a poll may be taken back; a quiz answer may not.
            allows_revoting: !poll.quiz,
            members_only: false,
            country_codes: Vec::new(),
            shuffle_options: false,
            hide_results_until_closes: false,
            r#type,
            open_period: poll.duration.max(0),
            close_date: 0,
        },
    ))
}

/// Refuses a poll that runs longer than Telegram allows this account.
async fn within_longest(seconds: i32, client_id: i32) -> Result<(), String> {
    let longest = match functions::get_option("poll_open_period_max".into(), client_id).await {
        Ok(enums::OptionValue::Integer(longest)) => longest.value,
        // Not said: Telegram answers the send itself.
        _ => return Ok(()),
    };
    if i64::from(seconds) > longest {
        return Err(format!(
            "Telegram closes a poll after {} minutes at most",
            longest / 60
        ));
    }
    Ok(())
}

/// Voters asked for at once: TDLib's most.
const VOTERS_PAGE: i32 = 50;

impl Client {
    /// Votes in a poll for the options with these ids (`PollOption::id`);
    /// none takes the account's vote back.
    pub async fn vote(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        option_ids: &[i32],
    ) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        functions::set_poll_answer(
            td_chat_id,
            message_id(message)?,
            option_ids.to_vec(),
            client_id,
        )
        .await
        .map_err(public_error)
    }

    /// Who voted for an option of a public poll (`user:<id>` or
    /// `chat:<id>`), up to 50, as Telegram has them now.
    pub async fn poll_voters(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        option_id: i32,
    ) -> Result<Vec<String>, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let enums::PollVoters::PollVoters(voters) = functions::get_poll_voters(
            td_chat_id,
            message_id(message)?,
            option_id,
            0,
            50,
            client_id,
        )
        .await
        .map_err(public_error)?;
        Ok(voters
            .voters
            .iter()
            .map(|voter| crate::sender_ref(&voter.voter_id))
            .collect())
    }

    /// Who chose an option and when, a page at a time.
    pub async fn poll_voters_page(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        option_id: i32,
        from: Option<&str>,
    ) -> Result<PeoplePage, String> {
        let client_id = self.ready_client(id)?;
        let offset = from
            .map(str::parse::<i32>)
            .transpose()
            .map_err(|_| "bad page of voters".to_owned())?
            .unwrap_or(0);
        let enums::PollVoters::PollVoters(found) = functions::get_poll_voters(
            chat_tdlib_id(id, chat_id)?,
            message_id(message)?,
            option_id,
            offset,
            VOTERS_PAGE,
            client_id,
        )
        .await
        .map_err(public_error)?;
        let mut names = enrich::Names::default();
        let mut people = Vec::new();
        for voter in &found.voters {
            let who = crate::sender_ref(&voter.voter_id);
            people.push(PersonAt {
                reaction: String::new(),
                who: Sender {
                    name: names.of(&who, client_id).await,
                    id: who,
                },
                at: voter.date,
            });
        }
        let next = offset.saturating_add(i32::try_from(people.len()).unwrap_or(i32::MAX));
        Ok(PeoplePage {
            next: (!people.is_empty() && next < found.total_count).then(|| next.to_string()),
            people,
        })
    }

    /// Adds an option to a poll that takes them.
    pub async fn add_poll_option(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        text: &str,
    ) -> Result<(), String> {
        let text = text.trim();
        if text.is_empty() {
            return Err("Enter the option".into());
        }
        if text.chars().count() > OPTION_MAX {
            return Err(format!("An option is longer than {OPTION_MAX} characters"));
        }
        let client_id = self.ready_client(id)?;
        functions::add_poll_option(
            chat_tdlib_id(id, chat_id)?,
            message_id(message)?,
            types::InputPollOption {
                text: plain(text),
                media: None,
            },
            client_id,
        )
        .await
        .map_err(public_error)
    }

    /// Stages a new poll's pictures and puts them in its content; answers
    /// their directories, which stay until Telegram has the poll.
    async fn add_photos(
        &self,
        id: &str,
        poll: &NewPoll,
        content: &mut enums::InputMessageContent,
    ) -> Result<Vec<std::path::PathBuf>, String> {
        let enums::InputMessageContent::InputMessagePoll(input) = content else {
            return Ok(Vec::new());
        };
        // `poll_content` left out the empty options; their pictures go too.
        let photos = poll
            .options
            .iter()
            .enumerate()
            .filter(|(_, option)| !option.trim().is_empty())
            .map(|(place, _)| poll.option_photos.get(place).and_then(Option::as_ref));
        let slots = input.options.iter_mut().map(|option| &mut option.media);
        let mut wanted: Vec<(&Upload, &mut Option<enums::InputPollMedia>)> = slots
            .zip(photos)
            .filter_map(|(slot, photo)| Some((photo?, slot)))
            .collect();
        wanted.extend(poll.photo.as_ref().map(|photo| (photo, &mut input.media)));
        let mut dirs = Vec::new();
        for (photo, slot) in wanted {
            let staged = match crate::media::stage(photo.clone(), &self.root.join(id)).await {
                Ok(staged) => staged,
                Err(error) => {
                    for dir in dirs {
                        crate::outbox::forget(dir).await;
                    }
                    return Err(error);
                }
            };
            let content = crate::media::content(&staged, 0).await;
            dirs.push(staged.dir);
            match content {
                enums::InputMessageContent::InputMessagePhoto(photo) => {
                    *slot = Some(enums::InputPollMedia::Photo(types::InputPollMediaPhoto {
                        photo: photo.photo,
                    }));
                }
                _ => {
                    for dir in dirs {
                        crate::outbox::forget(dir).await;
                    }
                    return Err("A poll takes pictures only".into());
                }
            }
        }
        Ok(dirs)
    }

    /// Closes a poll this account sent: no more votes, final results.
    pub async fn stop_poll(&self, id: &str, chat_id: &str, message: &str) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        functions::stop_poll(td_chat_id, message_id(message)?, client_id)
            .await
            .map_err(public_error)
    }

    /// Sends a poll or a quiz. Telegram takes them in groups, channels and
    /// Saved Messages; a private chat refuses them.
    pub async fn send_poll(
        &self,
        id: &str,
        chat_id: &str,
        poll: &NewPoll,
        options: &SendOptions,
    ) -> Result<Message, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let mut content = poll_content(poll)?;
        if poll.duration > 0 {
            within_longest(poll.duration, client_id).await?;
        }
        functions::get_chat(td_chat_id, client_id)
            .await
            .map_err(public_error)?;
        let pictures = self.add_photos(id, poll, &mut content).await?;
        // In a forum topic, the poll goes to that topic (`threads.rs`).
        let sent = functions::send_message(
            td_chat_id,
            crate::threads::topic_of(chat_id),
            None,
            crate::schedule::send_options(options),
            content,
            client_id,
        )
        .await;
        let sent = match sent {
            Ok(enums::Message::Message(sent)) => sent,
            Err(error) => {
                for dir in pictures {
                    crate::outbox::forget(dir).await;
                }
                return Err(public_error(error));
            }
        };
        crate::outbox::record_pictures(td_chat_id, sent.id, pictures).await;
        let mut sent = vec![message_from_td(sent)];
        enrich::enrich(&mut sent, td_chat_id, client_id).await;
        sent.pop().ok_or_else(|| "REQUEST_FAILED".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::{poll_content, poll_from, NewPoll, Poll};
    use tdlib_rs::{enums, types};

    fn option(text: &str, voters: i32, percent: i32, chosen: bool) -> types::PollOption {
        types::PollOption {
            id: String::new(),
            text: types::FormattedText {
                text: text.into(),
                entities: Vec::new(),
            },
            media: None,
            voter_count: voters,
            vote_percentage: percent,
            recent_voter_ids: Vec::new(),
            is_chosen: chosen,
            is_being_chosen: false,
            author: None,
            addition_date: 0,
        }
    }

    fn td_poll(options: Vec<types::PollOption>, r#type: enums::PollType) -> types::Poll {
        types::Poll {
            id: 77,
            question: types::FormattedText {
                text: "Lunch?".into(),
                entities: Vec::new(),
            },
            options,
            total_voter_count: 4,
            recent_voter_ids: Vec::new(),
            can_get_voters: false,
            can_see_results: true,
            is_anonymous: true,
            allows_multiple_answers: false,
            allows_revoting: true,
            members_only: false,
            country_codes: Vec::new(),
            option_order: Vec::new(),
            r#type,
            open_period: 0,
            close_date: 0,
            is_closed: false,
            vote_restriction_reason: None,
        }
    }

    #[test]
    fn a_voted_poll_carries_its_counts_and_can_be_retracted() {
        let poll = poll_from(&td_poll(
            vec![option("Pizza", 3, 75, true), option("Sushi", 1, 25, false)],
            enums::PollType::Regular,
        ));
        assert_eq!(poll.id, "77");
        assert_eq!(poll.question, "Lunch?");
        assert_eq!(poll.total, 4);
        assert!(poll.anonymous && !poll.quiz && !poll.closed);
        assert!(poll.revocable);
        assert_eq!(
            poll.options
                .iter()
                .map(|option| (
                    option.id,
                    option.text.as_str(),
                    option.percent,
                    option.chosen
                ))
                .collect::<Vec<_>>(),
            vec![(0, "Pizza", 75, true), (1, "Sushi", 25, false)]
        );
        assert_eq!(
            serde_json::to_value(&poll).unwrap(),
            serde_json::json!({
                "id": "77", "question": "Lunch?", "total": 4, "anonymous": true,
                "multiple": false, "quiz": false, "closed": false, "revocable": true,
                "options": [
                    {"id": 0, "text": "Pizza", "voters": 3, "percent": 75, "chosen": true},
                    {"id": 1, "text": "Sushi", "voters": 1, "percent": 25, "chosen": false}
                ]
            })
        );
        let back: Poll = serde_json::from_value(serde_json::to_value(&poll).unwrap()).unwrap();
        assert_eq!(back, poll);
    }

    #[test]
    fn an_unvoted_or_closed_poll_cannot_be_retracted() {
        let unvoted = poll_from(&td_poll(
            vec![option("Yes", 0, 0, false), option("No", 0, 0, false)],
            enums::PollType::Regular,
        ));
        assert!(!unvoted.revocable);
        let mut closed = td_poll(
            vec![option("Yes", 1, 100, true), option("No", 0, 0, false)],
            enums::PollType::Regular,
        );
        closed.is_closed = true;
        closed.vote_restriction_reason = Some(enums::PollVoteRestrictionReason::Closed);
        let closed = poll_from(&closed);
        assert!(closed.closed && !closed.revocable);
        assert_eq!(closed.restricted, "");
        let mut fixed = td_poll(
            vec![option("Yes", 1, 100, true), option("No", 0, 0, false)],
            enums::PollType::Regular,
        );
        fixed.allows_revoting = false;
        assert!(!poll_from(&fixed).revocable);
    }

    #[test]
    fn a_quiz_answered_carries_its_right_option_and_explanation() {
        let quiz = poll_from(&td_poll(
            vec![
                option("Mercury", 1, 50, false),
                option("Venus", 1, 50, true),
                option("Mars", 0, 0, false),
            ],
            enums::PollType::Quiz(types::PollTypeQuiz {
                correct_option_ids: vec![0],
                explanation: types::FormattedText {
                    text: "Mercury is closest".into(),
                    entities: Vec::new(),
                },
                explanation_media: None,
            }),
        ));
        assert!(quiz.quiz);
        assert_eq!(quiz.correct, vec![0]);
        assert_eq!(quiz.explanation, "Mercury is closest");
        // A quiz answer stays.
        assert!(!quiz.revocable);
    }

    #[test]
    fn shuffled_options_keep_their_telegram_ids() {
        let mut shuffled = td_poll(
            vec![
                option("A", 0, 0, false),
                option("B", 0, 0, false),
                option("C", 0, 0, false),
            ],
            enums::PollType::Regular,
        );
        shuffled.option_order = vec![2, 0, 1];
        let poll = poll_from(&shuffled);
        assert_eq!(
            poll.options
                .iter()
                .map(|option| (option.id, option.text.as_str()))
                .collect::<Vec<_>>(),
            vec![(2, "C"), (0, "A"), (1, "B")]
        );
        // An order that does not name every option once is ignored.
        shuffled.option_order = vec![2, 2, 1];
        let poll = poll_from(&shuffled);
        assert_eq!(
            poll.options
                .iter()
                .map(|option| option.id)
                .collect::<Vec<_>>(),
            vec![0, 1, 2]
        );
    }

    #[test]
    fn a_restricted_poll_says_why() {
        let mut restricted = td_poll(
            vec![option("Yes", 0, 0, false), option("No", 0, 0, false)],
            enums::PollType::Regular,
        );
        restricted.vote_restriction_reason =
            Some(enums::PollVoteRestrictionReason::MembershipRequired(
                types::PollVoteRestrictionReasonMembershipRequired { chat_id: 5 },
            ));
        restricted.can_see_results = false;
        let poll = poll_from(&restricted);
        assert_eq!(
            poll.restricted,
            "Only members of the chat for more than a day can vote"
        );
        assert!(poll.hidden_results);
    }

    fn new_poll(question: &str, options: &[&str]) -> NewPoll {
        NewPoll {
            question: question.into(),
            options: options.iter().map(|option| (*option).to_owned()).collect(),
            anonymous: true,
            ..NewPoll::default()
        }
    }

    #[test]
    fn a_new_poll_needs_a_question_and_two_different_options() {
        assert_eq!(
            poll_content(&new_poll(" ", &["a", "b"])).unwrap_err(),
            "Enter a question"
        );
        assert_eq!(
            poll_content(&new_poll("Q", &["a", " "])).unwrap_err(),
            "Add at least two options"
        );
        assert_eq!(
            poll_content(&new_poll("Q", &["a", "a"])).unwrap_err(),
            "Two options are the same"
        );
        let eleven = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11"];
        assert!(poll_content(&new_poll("Q", &eleven)).is_err());
        let long = "x".repeat(101);
        assert!(poll_content(&new_poll("Q", &["a", &long])).is_err());
        let enums::InputMessageContent::InputMessagePoll(poll) =
            poll_content(&new_poll(" Lunch? ", &["Pizza", "", "Sushi "])).unwrap()
        else {
            panic!("not a poll");
        };
        assert_eq!(poll.question.text, "Lunch?");
        assert_eq!(
            poll.options
                .iter()
                .map(|option| option.text.text.as_str())
                .collect::<Vec<_>>(),
            vec!["Pizza", "Sushi"]
        );
        assert!(poll.is_anonymous && poll.allows_revoting && !poll.allows_multiple_answers);
        assert!(matches!(poll.r#type, enums::InputPollType::Regular(_)));
    }

    #[test]
    fn a_new_quiz_names_its_right_option_among_those_left() {
        let mut quiz = new_poll("Closest planet?", &["Venus", "", "Mercury"]);
        quiz.quiz = true;
        quiz.multiple = true;
        assert_eq!(
            poll_content(&quiz).unwrap_err(),
            "Choose the correct answer"
        );
        quiz.correct = Some(2);
        quiz.explanation = "It orbits closest".into();
        let enums::InputMessageContent::InputMessagePoll(poll) = poll_content(&quiz).unwrap()
        else {
            panic!("not a poll");
        };
        // A quiz is one answer, never taken back.
        assert!(!poll.allows_multiple_answers && !poll.allows_revoting);
        let enums::InputPollType::Quiz(kind) = poll.r#type else {
            panic!("not a quiz");
        };
        assert_eq!(kind.correct_option_ids, vec![1]);
        assert_eq!(kind.explanation.text, "It orbits closest");
    }
}
