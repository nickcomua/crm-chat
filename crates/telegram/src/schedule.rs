//! Sending without sound and scheduled messages, as Telegram's Send
//! button offers them: `disable_notification` and a `scheduling_state` in
//! `messageSendOptions`. A scheduled message is not in the chat's history
//! (`getChatScheduledMessages` lists them); Telegram sends it at its time,
//! or once the other user is online, and then deletes the scheduled copy
//! (`updateDeleteMessages`) as the sent one arrives (`updateNewMessage`).
//! "Send now" is `editMessageSchedulingState` with no state.

use tdlib_rs::enums;
use tdlib_rs::{functions, types};

pub use crm_chat_core::{Schedule, SendOptions};

use crate::{chat_tdlib_id, enrich, message_from_td, public_error, Client, Message};

/// TDLib's send options; none when the message goes at once with sound.
pub(crate) fn send_options(options: &SendOptions) -> Option<types::MessageSendOptions> {
    let effect = options
        .effect
        .as_deref()
        .and_then(|effect| effect.parse::<i64>().ok())
        .unwrap_or(0);
    if !options.silent && options.schedule.is_none() && effect == 0 {
        return None;
    }
    Some(types::MessageSendOptions {
        disable_notification: options.silent,
        scheduling_state: options.schedule.map(scheduling_state),
        effect_id: effect,
        ..types::MessageSendOptions::default()
    })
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

/// Scheduled messages went from TDLib's list, not by this client's doing or
/// maybe so: they are asked for once more. TDLib reads the list anew after
/// every reconnect, and an answer from before a message was scheduled takes
/// the message off again. It does not notice, and the message would be
/// missing here until the next reconnect. One that Telegram still has comes
/// back into the list; for one this client deleted TDLib asks nothing.
pub(crate) fn look_again(client_id: i32, td_chat_id: i64, ids: &[i64]) {
    let Ok(runtime) = tokio::runtime::Handle::try_current() else {
        return;
    };
    for id in ids
        .iter()
        .copied()
        .filter(|id| crate::live::is_scheduled_id(*id))
    {
        runtime.spawn(async move {
            if functions::get_message(td_chat_id, id, client_id)
                .await
                .is_ok()
            {
                crate::diag!("a scheduled message was missing from the list: read again");
            }
        });
    }
}

/// How far back [`went_out`] looks.
const OWN_TAIL: i32 = 50;

/// The chat's newest message, when it is the account's own and so is every
/// one after the newest of `read`. Telegram counts a scheduled message as
/// unread for its own sender once it goes out, so a chat read only up to the
/// newest incoming message would stay unread.
pub(crate) async fn went_out(td_chat_id: i64, read: &[i64], client_id: i32) -> Option<i64> {
    let enums::Chat::Chat(chat) = functions::get_chat(td_chat_id, client_id).await.ok()?;
    if chat.unread_count == 0 || !chat.last_message?.is_outgoing {
        return None;
    }
    // What this device has: the messages that count here are kept here.
    let enums::Messages::Messages(page) =
        functions::get_chat_history(td_chat_id, 0, 0, OWN_TAIL, true, client_id)
            .await
            .ok()?;
    let newest_first = page
        .messages
        .iter()
        .flatten()
        .map(|message| (message.id, message.is_outgoing));
    own_tail(newest_first, *read.iter().max()?)
}

/// The newest of `(id, own)`, when all that are newer than `read` are own.
fn own_tail(newest_first: impl Iterator<Item = (i64, bool)>, read: i64) -> Option<i64> {
    let mut newest = None;
    for (id, own) in newest_first {
        if id <= read {
            return newest;
        }
        if !own {
            return None;
        }
        newest = newest.or(Some(id));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{
        by_send_time, own_tail, scheduled_of, scheduling_state, send_options, Schedule, SendOptions,
    };
    use crate::Message;
    use tdlib_rs::{enums, types};

    #[test]
    fn own_messages_after_the_newest_one_read_are_read_too() {
        let tail = |messages: &[(i64, bool)], read| own_tail(messages.iter().copied(), read);
        assert_eq!(tail(&[(9, true), (8, true), (7, false)], 7), Some(9));
        // Nothing newer, or one from someone else that was not read.
        assert_eq!(tail(&[(7, false), (6, true)], 7), None);
        assert_eq!(tail(&[(9, true), (8, false), (7, false)], 7), None);
        // The one read is further back than what was looked at.
        assert_eq!(tail(&[(9, true), (8, true)], 7), None);
    }

    #[test]
    fn plain_sends_have_no_options() {
        assert_eq!(send_options(&SendOptions::default()), None);
    }

    #[test]
    fn a_silent_send_disables_the_notification_only() {
        let options = send_options(&SendOptions {
            silent: true,
            ..SendOptions::default()
        })
        .expect("options");
        assert!(options.disable_notification);
        assert_eq!(options.scheduling_state, None);
    }

    #[test]
    fn a_scheduled_send_carries_its_time_or_when_online() {
        let at = send_options(&SendOptions {
            silent: false,
            schedule: Some(Schedule::At {
                date: 1_800_000_000,
            }),
            ..SendOptions::default()
        })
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
                link: None,
                effect: None,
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
