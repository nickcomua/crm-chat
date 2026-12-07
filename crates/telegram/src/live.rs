//! Real-time updates. TDLib pushes updates (new messages, edits, deletes,
//! read markers, drafts, presence) through the receive loop; this module
//! queues the ones the page shows, per account, and the page long-polls them
//! with `Client::updates`.

use std::collections::{HashMap, HashSet, VecDeque};
use std::time::Duration;

use serde::Serialize;
use tdlib_rs::enums::{self, Update};
use tdlib_rs::functions;

use super::{chat_preview, content_text, message_from_td, rt, ChatPreview, Message, Shared};
use crate::media::{media_from_content, Media};

/// The longest a poll waits for the first update.
pub const POLL_WAIT: Duration = Duration::from_secs(25);
/// Updates kept per account while nobody polls; older ones are dropped.
const QUEUE_LIMIT: usize = 2_000;

/// One change the page applies. Chat ids are namespaced like everywhere else
/// (`account:chat`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "_tag", rename_all_fields = "camelCase")]
pub enum LiveEvent {
    /// A new message, incoming or sent from any device.
    Message { chat_id: String, message: Message },
    /// Telegram refused a message this account sent; `message` carries the
    /// failure (and its new id).
    SendFailed {
        chat_id: String,
        old_id: String,
        message: Message,
    },
    /// A message this account sent got its server id.
    Sent {
        chat_id: String,
        old_id: String,
        message: Message,
    },
    Edited {
        chat_id: String,
        message_id: String,
        text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        media: Option<Media>,
    },
    Deleted {
        chat_id: String,
        message_ids: Vec<String>,
    },
    /// Secret media was opened (here or on another device): its timer runs.
    Opened { chat_id: String, message_id: String },
    /// The chat-list row changed (last message, unread, receipt, draft).
    Preview { preview: ChatPreview },
    /// A user's presence; `chat_id` is their private chat.
    Status { chat_id: String, status: Presence },
    /// How far a download or upload is: `done` of `total` bytes.
    Progress {
        file_id: i32,
        done: i64,
        total: i64,
        upload: bool,
        complete: bool,
    },
}

/// A user's last-seen state, as Telegram shares it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "_tag", rename_all_fields = "camelCase")]
pub enum Presence {
    Online,
    /// Unix seconds.
    Offline { was_online: i32 },
    Recently,
    LastWeek,
    LastMonth,
    /// Never shared, a bot, or a deleted account.
    Hidden,
}

pub fn presence(status: &enums::UserStatus) -> Presence {
    match status {
        enums::UserStatus::Online(_) => Presence::Online,
        enums::UserStatus::Offline(offline) => Presence::Offline {
            was_online: offline.was_online,
        },
        enums::UserStatus::Recently(_) => Presence::Recently,
        enums::UserStatus::LastWeek(_) => Presence::LastWeek,
        enums::UserStatus::LastMonth(_) => Presence::LastMonth,
        enums::UserStatus::Empty => Presence::Hidden,
    }
}

/// One account's pending updates.
#[derive(Default)]
pub struct Queue {
    events: VecDeque<LiveEvent>,
    /// Chats whose row changed; read fresh from TDLib when polled.
    dirty: HashSet<i64>,
    /// The latest progress of each file moving; TDLib reports many steps
    /// for a big file, the page needs only the newest.
    progress: HashMap<i32, LiveEvent>,
}

impl Queue {
    fn push(&mut self, event: LiveEvent) {
        if self.events.len() >= QUEUE_LIMIT {
            self.events.pop_front();
        }
        self.events.push_back(event);
    }

    fn is_empty(&self) -> bool {
        self.events.is_empty() && self.dirty.is_empty() && self.progress.is_empty()
    }
}

pub type Queues = HashMap<i32, Queue>;

fn account_for(shared: &Shared, client_id: i32) -> Option<String> {
    shared
        .ids
        .lock()
        .expect("ids")
        .iter()
        .find_map(|(account, id)| (*id == client_id).then(|| account.clone()))
}

/// Queues an update for the page, if it is one the page shows. Runs on the
/// update task; it never calls TDLib, so it cannot wait on its own receive loop.
pub fn record(shared: &Shared, client_id: i32, update: Update) {
    let Some(account) = account_for(shared, client_id) else {
        return;
    };
    let chat = |chat_id: i64| format!("{account}:{chat_id}");
    let mut dirty = None;
    let event = match update {
        Update::NewMessage(update) => {
            let chat_id = update.message.chat_id;
            dirty = Some(chat_id);
            Some(LiveEvent::Message {
                chat_id: chat(chat_id),
                message: message_from_td(update.message),
            })
        }
        Update::MessageSendFailed(update) => {
            let chat_id = update.message.chat_id;
            dirty = Some(chat_id);
            Some(LiveEvent::SendFailed {
                chat_id: chat(chat_id),
                old_id: update.old_message_id.to_string(),
                message: message_from_td(update.message),
            })
        }
        Update::MessageSendSucceeded(update) => {
            let chat_id = update.message.chat_id;
            dirty = Some(chat_id);
            Some(LiveEvent::Sent {
                chat_id: chat(chat_id),
                old_id: update.old_message_id.to_string(),
                message: message_from_td(update.message),
            })
        }
        Update::MessageContent(update) => {
            dirty = Some(update.chat_id);
            Some(LiveEvent::Edited {
                chat_id: chat(update.chat_id),
                message_id: update.message_id.to_string(),
                media: media_from_content(&update.new_content),
                text: content_text(update.new_content),
            })
        }
        Update::DeleteMessages(update) if update.is_permanent => {
            dirty = Some(update.chat_id);
            Some(LiveEvent::Deleted {
                chat_id: chat(update.chat_id),
                message_ids: update.message_ids.iter().map(i64::to_string).collect(),
            })
        }
        Update::MessageContentOpened(update) => Some(LiveEvent::Opened {
            chat_id: chat(update.chat_id),
            message_id: update.message_id.to_string(),
        }),
        Update::ChatLastMessage(update) => {
            dirty = Some(update.chat_id);
            None
        }
        Update::ChatReadInbox(update) => {
            dirty = Some(update.chat_id);
            None
        }
        Update::ChatReadOutbox(update) => {
            dirty = Some(update.chat_id);
            None
        }
        Update::ChatDraftMessage(update) => {
            dirty = Some(update.chat_id);
            None
        }
        Update::ChatPhoto(update) => {
            dirty = Some(update.chat_id);
            None
        }
        Update::File(update) => {
            let progress = progress(&update.file);
            if let Some(event) = progress {
                let mut queues = shared.live.lock().expect("live");
                queues
                    .entry(client_id)
                    .or_default()
                    .progress
                    .insert(update.file.id, event);
                drop(queues);
                shared.live_tick.send_modify(|tick| *tick = tick.wrapping_add(1));
            }
            return;
        }
        // A private chat's id is the user's id.
        Update::UserStatus(update) => Some(LiveEvent::Status {
            chat_id: chat(update.user_id),
            status: presence(&update.status),
        }),
        _ => None,
    };
    if event.is_none() && dirty.is_none() {
        return;
    }
    {
        let mut queues = shared.live.lock().expect("live");
        let queue = queues.entry(client_id).or_default();
        if let Some(event) = event {
            queue.push(event);
        }
        if let Some(chat_id) = dirty {
            queue.dirty.insert(chat_id);
        }
    }
    shared.live_tick.send_modify(|tick| *tick = tick.wrapping_add(1));
}

/// Uploads this client staged: one Telegram has is removed; one TDLib failed
/// (it cannot resume an upload after a reload) is sent again from its staged
/// file, and the page sees the new message in place of the failure.
async fn settle_uploads(
    events: Vec<LiveEvent>,
    account_dir: &std::path::Path,
    client_id: i32,
) -> Vec<LiveEvent> {
    let mut settled = Vec::with_capacity(events.len());
    for event in events {
        match &event {
            LiveEvent::Sent { old_id, .. } => {
                if let Ok(old) = old_id.parse::<i64>() {
                    if let Some(entry) = crate::outbox::find(account_dir, old).await {
                        crate::outbox::forget(entry.staged.dir).await;
                    }
                }
                settled.push(event);
            }
            LiveEvent::SendFailed { chat_id, old_id, message } => {
                let entry = match old_id.parse::<i64>() {
                    Ok(old) => crate::outbox::find(account_dir, old).await,
                    Err(_) => None,
                };
                let failed_id = message.id.parse::<i64>().unwrap_or_default();
                // Already sent again (after a restart): TDLib's failed copy
                // goes, quietly.
                if entry.is_none() {
                    if let Ok(old) = old_id.parse::<i64>() {
                        if let Some(newer) = crate::outbox::replacing(account_dir, old).await {
                            crate::outbox::drop_message(newer.chat_id, failed_id, client_id).await;
                            settled.push(LiveEvent::Deleted {
                                chat_id: chat_id.clone(),
                                message_ids: vec![old_id.clone(), message.id.clone()],
                            });
                            continue;
                        }
                    }
                }
                match entry {
                    Some(entry) => match crate::outbox::retry(entry, failed_id, client_id).await {
                        Some(resent) => {
                            settled.push(LiveEvent::Deleted {
                                chat_id: chat_id.clone(),
                                message_ids: vec![old_id.clone(), message.id.clone()],
                            });
                            settled.push(LiveEvent::Message {
                                chat_id: chat_id.clone(),
                                message: resent,
                            });
                        }
                        None => settled.push(event),
                    },
                    None => settled.push(event),
                }
            }
            _ => settled.push(event),
        }
    }
    settled
}

/// A file's transfer progress, if it is moving or has just finished.
fn progress(file: &tdlib_rs::types::File) -> Option<LiveEvent> {
    let total = if file.size > 0 { file.size } else { file.expected_size };
    let uploading = file.remote.is_uploading_active;
    let downloading = file.local.is_downloading_active;
    if uploading {
        return Some(LiveEvent::Progress {
            file_id: file.id,
            done: file.remote.uploaded_size,
            total,
            upload: true,
            complete: false,
        });
    }
    if downloading {
        return Some(LiveEvent::Progress {
            file_id: file.id,
            done: file.local.downloaded_size,
            total,
            upload: false,
            complete: false,
        });
    }
    // Finished (or stopped): one last report so the page drops its bar.
    (file.local.is_downloading_completed || file.remote.is_uploading_completed).then_some(
        LiveEvent::Progress {
            file_id: file.id,
            done: total,
            total,
            upload: file.remote.is_uploading_completed && !file.local.is_downloading_completed,
            complete: true,
        },
    )
}

/// Waits up to `POLL_WAIT` for updates, then returns everything queued.
pub async fn poll(
    shared: &Shared,
    account: &str,
    client_id: i32,
    account_dir: &std::path::Path,
) -> Vec<LiveEvent> {
    let mut tick = shared.live_tick.subscribe();
    let empty = shared
        .live
        .lock()
        .expect("live")
        .get(&client_id)
        .is_none_or(Queue::is_empty);
    if empty {
        // A short pause after the first update gathers a burst (and a big
        // file's progress steps) into one reply.
        if rt::timeout(POLL_WAIT, tick.changed()).await.is_ok() {
            rt::sleep(Duration::from_millis(150)).await;
        }
    }
    let (events, dirty) = {
        let mut queues = shared.live.lock().expect("live");
        let queue = queues.entry(client_id).or_default();
        let mut events = queue.events.drain(..).collect::<Vec<_>>();
        events.extend(queue.progress.drain().map(|(_, event)| event));
        (events, std::mem::take(&mut queue.dirty))
    };
    let mut events = settle_uploads(events, account_dir, client_id).await;
    for chat_id in dirty {
        if let Ok(enums::Chat::Chat(chat)) = functions::get_chat(chat_id, client_id).await {
            if let Some(preview) = chat_preview(account, chat) {
                events.push(LiveEvent::Preview { preview });
            }
        }
    }
    events
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_serialize_for_the_page() {
        let event = LiveEvent::Deleted {
            chat_id: "acct:7".into(),
            message_ids: vec!["5".into()],
        };
        assert_eq!(
            serde_json::to_value(&event).unwrap(),
            serde_json::json!({"_tag": "Deleted", "chatId": "acct:7", "messageIds": ["5"]})
        );
        let status = LiveEvent::Status {
            chat_id: "acct:7".into(),
            status: Presence::Offline { was_online: 10 },
        };
        assert_eq!(
            serde_json::to_value(&status).unwrap(),
            serde_json::json!({"_tag": "Status", "chatId": "acct:7",
                "status": {"_tag": "Offline", "wasOnline": 10}})
        );
    }

    #[test]
    fn file_progress_reports_bytes_moving_and_completion() {
        let file = |downloading: bool, done: i64, completed: bool| -> tdlib_rs::types::File {
            serde_json::from_value(serde_json::json!({
                "@type": "file", "id": 9, "size": 1000, "expected_size": 1000,
                "local": {"@type": "localFile", "path": "", "can_be_downloaded": true,
                    "can_be_deleted": false, "is_downloading_active": downloading,
                    "is_downloading_completed": completed, "download_offset": 0,
                    "downloaded_prefix_size": done, "downloaded_size": done},
                "remote": {"@type": "remoteFile", "id": "", "unique_id": "",
                    "is_uploading_active": false, "is_uploading_completed": true, "uploaded_size": 0}
            }))
            .expect("TDLib file")
        };
        assert_eq!(
            progress(&file(true, 250, false)),
            Some(LiveEvent::Progress { file_id: 9, done: 250, total: 1000, upload: false, complete: false })
        );
        assert!(matches!(
            progress(&file(false, 1000, true)),
            Some(LiveEvent::Progress { complete: true, .. })
        ));
    }

    #[test]
    fn a_full_queue_drops_the_oldest_update() {
        let mut queue = Queue::default();
        for index in 0..=QUEUE_LIMIT {
            queue.push(LiveEvent::Deleted {
                chat_id: "a:1".into(),
                message_ids: vec![index.to_string()],
            });
        }
        assert_eq!(queue.events.len(), QUEUE_LIMIT);
        assert!(matches!(
            queue.events.front(),
            Some(LiveEvent::Deleted { message_ids, .. }) if message_ids[0] == "1"
        ));
    }
}
