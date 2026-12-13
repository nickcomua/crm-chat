//! Sending without sound and scheduled messages, as Telegram's Send
//! button offers them: `disable_notification` and a `scheduling_state` in
//! `messageSendOptions`. A scheduled message is not in the chat's history
//! (`getChatScheduledMessages` lists them); Telegram sends it at its time,
//! or once the other user is online, and then deletes the scheduled copy
//! (`updateDeleteMessages`) as the sent one arrives (`updateNewMessage`).
//! "Send now" is `editMessageSchedulingState` with no state.

use serde::{Deserialize, Serialize};
use tdlib_rs::enums;
use tdlib_rs::{functions, types};

use crate::{chat_tdlib_id, enrich, message_from_td, public_error, Client, Message};

/// How a message is sent: without a notification, and when.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SendOptions {
    /// Recipients get no sound or vibration ("Send without sound").
    #[serde(default)]
    pub silent: bool,
    /// When Telegram sends it; at once when absent.
    #[serde(default)]
    pub schedule: Option<Schedule>,
}

/// When a scheduled message goes out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "_tag")]
pub enum Schedule {
    /// At this time (Unix seconds), at most 367 days ahead.
    At { date: i32 },
    /// Once the other user is online: private chats whose user's last
    /// seen is shared.
    WhenOnline,
}

impl SendOptions {
    /// TDLib's send options; none when the message goes at once with sound.
    pub(crate) fn td(&self) -> Option<types::MessageSendOptions> {
        if !self.silent && self.schedule.is_none() {
            return None;
        }
        Some(types::MessageSendOptions {
            disable_notification: self.silent,
            scheduling_state: self.schedule.map(scheduling_state),
            ..types::MessageSendOptions::default()
        })
    }
}

/// TDLib's scheduling state for a time.
pub(crate) fn scheduling_state(schedule: Schedule) -> enums::MessageSchedulingState {
    match schedule {
        Schedule::At { date } => {
            enums::MessageSchedulingState::SendAtDate(types::MessageSchedulingStateSendAtDate {
                send_date: date,
                repeat_period: 0,
            })
        }
        Schedule::WhenOnline => enums::MessageSchedulingState::SendWhenOnline,
    }
}

/// When a scheduled message goes out, from TDLib's state; None for a
/// message that is not scheduled.
pub(crate) fn scheduled_of(state: Option<&enums::MessageSchedulingState>) -> Option<Schedule> {
    match state? {
        enums::MessageSchedulingState::SendAtDate(at) => Some(Schedule::At { date: at.send_date }),
        enums::MessageSchedulingState::SendWhenOnline => Some(Schedule::WhenOnline),
        // A video Telegram is still converting: about then.
        enums::MessageSchedulingState::SendWhenVideoProcessed(video) => Some(Schedule::At {
            date: video.send_date,
        }),
    }
}

/// Scheduled messages in the order they go out: by time, then "when
/// online", then by id.
fn by_send_time(messages: &mut [Message]) {
    let key = |message: &Message| match message.scheduled {
        Some(Schedule::At { date }) => (0, i64::from(date)),
        Some(Schedule::WhenOnline) => (1, 0),
        None => (2, 0),
    };
    messages.sort_by(|a, b| {
        key(a).cmp(&key(b)).then_with(|| {
            a.id.parse::<i64>()
                .unwrap_or_default()
                .cmp(&b.id.parse::<i64>().unwrap_or_default())
        })
    });
}

fn message_id(message_id: &str) -> Result<i64, String> {
    message_id
        .parse::<i64>()
        .map_err(|_| "message id is not a Telegram id".to_owned())
}

impl Client {
    /// The chat's scheduled messages, in the order they go out.
    pub async fn scheduled_messages(
        &self,
        id: &str,
        chat_id: &str,
    ) -> Result<Vec<Message>, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let enums::Messages::Messages(page) =
            functions::get_chat_scheduled_messages(td_chat_id, client_id)
                .await
                .map_err(public_error)?;
        let mut messages = page
            .messages
            .into_iter()
            .flatten()
            .map(message_from_td)
            .collect::<Vec<_>>();
        by_send_time(&mut messages);
        enrich::enrich(&mut messages, td_chat_id, client_id).await;
        Ok(messages)
    }

    /// Sends a scheduled message at once ("Send now"), or moves it to
    /// another time.
    pub async fn reschedule(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        schedule: Option<Schedule>,
    ) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        functions::edit_message_scheduling_state(
            td_chat_id,
            message_id(message)?,
            schedule.map(scheduling_state),
            client_id,
        )
        .await
        .map_err(public_error)
    }
}

#[cfg(test)]
mod tests {
    use super::{by_send_time, scheduled_of, scheduling_state, Schedule, SendOptions};
    use crate::Message;
    use tdlib_rs::{enums, types};

    #[test]
    fn plain_sends_have_no_options() {
        assert_eq!(SendOptions::default().td(), None);
    }

    #[test]
    fn a_silent_send_disables_the_notification_only() {
        let options = SendOptions {
            silent: true,
            schedule: None,
        }
        .td()
        .expect("options");
        assert!(options.disable_notification);
        assert_eq!(options.scheduling_state, None);
    }

    #[test]
    fn a_scheduled_send_carries_its_time_or_when_online() {
        let at = SendOptions {
            silent: false,
            schedule: Some(Schedule::At {
                date: 1_800_000_000,
            }),
        }
        .td()
        .expect("options");
        assert!(!at.disable_notification);
        assert_eq!(
            at.scheduling_state,
            Some(enums::MessageSchedulingState::SendAtDate(
                types::MessageSchedulingStateSendAtDate {
                    send_date: 1_800_000_000,
                    repeat_period: 0,
                }
            ))
        );
        assert_eq!(
            scheduling_state(Schedule::WhenOnline),
            enums::MessageSchedulingState::SendWhenOnline
        );
    }

    #[test]
    fn options_come_from_the_page_as_json() {
        let options: SendOptions = serde_json::from_value(serde_json::json!({
            "silent": true,
            "schedule": { "_tag": "At", "date": 1_800_000_000 }
        }))
        .unwrap();
        assert_eq!(
            options,
            SendOptions {
                silent: true,
                schedule: Some(Schedule::At {
                    date: 1_800_000_000
                }),
            }
        );
        let online: SendOptions = serde_json::from_value(serde_json::json!({
            "schedule": { "_tag": "WhenOnline" }
        }))
        .unwrap();
        assert_eq!(online.schedule, Some(Schedule::WhenOnline));
        assert!(!online.silent);
        let none: SendOptions = serde_json::from_value(serde_json::json!({})).unwrap();
        assert_eq!(none, SendOptions::default());
    }

    #[test]
    fn a_scheduled_message_says_when_it_goes() {
        assert_eq!(scheduled_of(None), None);
        assert_eq!(
            scheduled_of(Some(&enums::MessageSchedulingState::SendWhenOnline)),
            Some(Schedule::WhenOnline)
        );
        assert_eq!(
            scheduled_of(Some(&enums::MessageSchedulingState::SendAtDate(
                types::MessageSchedulingStateSendAtDate {
                    send_date: 5,
                    repeat_period: 0,
                }
            ))),
            Some(Schedule::At { date: 5 })
        );
        let message = Message {
            id: "9".into(),
            scheduled: Some(Schedule::At { date: 5 }),
            ..Message::default()
        };
        assert_eq!(
            serde_json::to_value(&message).unwrap()["scheduled"],
            serde_json::json!({ "_tag": "At", "date": 5 })
        );
    }

    #[test]
    fn scheduled_messages_list_in_the_order_they_go_out() {
        let at = |id: &str, scheduled: Option<Schedule>| Message {
            id: id.into(),
            scheduled,
            ..Message::default()
        };
        let mut messages = vec![
            at("40", Some(Schedule::WhenOnline)),
            at("30", Some(Schedule::At { date: 200 })),
            at("20", Some(Schedule::At { date: 100 })),
            at("10", Some(Schedule::At { date: 200 })),
        ];
        by_send_time(&mut messages);
        assert_eq!(
            messages
                .iter()
                .map(|message| message.id.as_str())
                .collect::<Vec<_>>(),
            vec!["20", "10", "30", "40"]
        );
    }
}
