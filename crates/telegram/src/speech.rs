//! Telegram's own speech recogniser (`speechToText`): the recording is
//! recognised on Telegram's servers. The app's own way is on the device.
//!
//! TDLib facts (td_api.tl): `recognizeSpeech` answers `ok` once it is asked,
//! and the text comes with the message's content (`speech_recognition_result`:
//! pending, text or error). An account with Premium has no limit; any other
//! has a few tries a week for short recordings, which
//! `updateSpeechRecognitionTrial` names. A secret chat's messages cannot be
//! recognised (`can_recognize_speech`).

use std::time::Duration;

use crm_chat_core::{SpeechAllowance, Transcript};
use tdlib_rs::{enums, functions, types};

use crate::actions::message_id;
use crate::refusals::refusal;
use crate::{chat_tdlib_id, public_error, rt, Client};

/// How long Telegram may take with one recording.
const ANSWERS: Duration = Duration::from_secs(120);

/// How often TDLib's copy of the message is looked at meanwhile.
const LOOKS: Duration = Duration::from_millis(400);

/// How far Telegram is with a message.
#[derive(Debug, PartialEq, Eq)]
enum Heard {
    /// Not asked yet, or still at work.
    Waiting,
    Text(String),
    Refused(String),
    /// Not a voice or round video message.
    Nothing,
}

fn heard(content: enums::MessageContent) -> Heard {
    let result = match content {
        enums::MessageContent::MessageVoiceNote(voice) => {
            voice.voice_note.speech_recognition_result
        }
        enums::MessageContent::MessageVideoNote(round) => {
            round.video_note.speech_recognition_result
        }
        _ => return Heard::Nothing,
    };
    match result {
        None | Some(enums::SpeechRecognitionResult::Pending(_)) => Heard::Waiting,
        Some(enums::SpeechRecognitionResult::Text(text)) => Heard::Text(text.text),
        Some(enums::SpeechRecognitionResult::Error(failed)) => {
            Heard::Refused(why_not(failed.error))
        }
    }
}

/// Why Telegram gives no text, in words for the person.
fn why_not(error: types::Error) -> String {
    match error.message.as_str() {
        // Also the answer once the free tries are used up.
        "PREMIUM_ACCOUNT_REQUIRED" => {
            "Telegram reads no voice messages for this account now: without Premium it has \
             only a few free tries."
                .into()
        }
        "TRANSCRIPTION_FAILED" => "Telegram could not read this recording.".into(),
        "MSG_VOICE_MISSING" => "There is no speech in this message.".into(),
        _ => refusal(error),
    }
}

/// What the account may have recognised, from the trial TDLib last named.
fn allowance(
    premium: bool,
    trial: Option<&types::UpdateSpeechRecognitionTrial>,
) -> SpeechAllowance {
    match trial {
        _ if premium => SpeechAllowance::default(),
        Some(trial) => SpeechAllowance {
            left: Some(u32::try_from(trial.left_count).unwrap_or(0)),
            longest: u32::try_from(trial.max_media_duration)
                .ok()
                .filter(|most| *most > 0),
            resets: (trial.next_reset_date > 0).then_some(i64::from(trial.next_reset_date)),
        },
        // TDLib has not named a trial: there is none.
        None => SpeechAllowance {
            left: Some(0),
            ..SpeechAllowance::default()
        },
    }
}

impl Client {
    async fn heard(&self, chat: i64, message: i64, client_id: i32) -> Result<Heard, String> {
        let enums::Message::Message(message) = functions::get_message(chat, message, client_id)
            .await
            .map_err(public_error)?;
        Ok(heard(message.content))
    }

    /// A voice or round video message as text, as Telegram recognises it.
    pub async fn transcribe(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
    ) -> Result<Transcript, String> {
        let client_id = self.ready_client(id)?;
        let chat = chat_tdlib_id(id, chat_id)?;
        let message = message_id(message)?;
        // Telegram keeps what it recognised: that costs no try.
        if let Heard::Text(text) = self.heard(chat, message, client_id).await? {
            return Ok(transcript(text));
        }
        functions::recognize_speech(chat, message, client_id)
            .await
            .map_err(why_not)?;
        rt::timeout(ANSWERS, async {
            loop {
                match self.heard(chat, message, client_id).await? {
                    Heard::Text(text) => return Ok(transcript(text)),
                    Heard::Refused(why) => return Err(why),
                    Heard::Nothing => return Err("There is no speech in this message.".into()),
                    Heard::Waiting => rt::sleep(LOOKS).await,
                }
            }
        })
        .await
        .map_err(|_| "Telegram did not answer in time.")?
    }

    /// What Telegram still recognises for the account this week.
    pub async fn speech_allowance(&self, id: &str) -> Result<SpeechAllowance, String> {
        let client_id = self.ready_client(id)?;
        let premium = matches!(
            functions::get_option("is_premium".into(), client_id).await,
            Ok(enums::OptionValue::Boolean(option)) if option.value
        );
        let trials = self.shared.speech_trials.lock().expect("speech trials");
        Ok(allowance(premium, trials.get(&client_id)))
    }
}

fn transcript(text: String) -> Transcript {
    Transcript {
        text,
        ..Transcript::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trial(left: i32, longest: i32, resets: i32) -> types::UpdateSpeechRecognitionTrial {
        types::UpdateSpeechRecognitionTrial {
            max_media_duration: longest,
            weekly_count: 2,
            left_count: left,
            next_reset_date: resets,
        }
    }

    #[test]
    fn an_account_without_premium_has_what_the_trial_says() {
        assert_eq!(
            allowance(false, Some(&trial(1, 300, 1_800_000_000))),
            SpeechAllowance {
                left: Some(1),
                longest: Some(300),
                resets: Some(1_800_000_000),
            }
        );
        assert_eq!(allowance(false, None).left, Some(0));
        // 0 is "unknown" for both.
        let unknown = allowance(false, Some(&trial(0, 0, 0)));
        assert_eq!((unknown.longest, unknown.resets), (None, None));
    }

    #[test]
    fn a_refusal_is_in_words() {
        let says = |message: &str| {
            why_not(types::Error {
                code: 400,
                message: message.into(),
            })
        };
        for code in [
            "PREMIUM_ACCOUNT_REQUIRED",
            "TRANSCRIPTION_FAILED",
            "MSG_VOICE_MISSING",
        ] {
            assert!(says(code).ends_with('.'), "{code}");
            assert!(!says(code).contains('_'), "{code}");
        }
        assert_eq!(says("SOMETHING_ELSE"), "SOMETHING_ELSE");
    }

    #[test]
    fn premium_has_no_limit() {
        assert_eq!(
            allowance(true, Some(&trial(0, 300, 1))),
            SpeechAllowance::default()
        );
    }
}
