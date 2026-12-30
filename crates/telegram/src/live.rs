//! Real-time updates. TDLib pushes updates (new messages, edits, deletes,
//! read markers, drafts, presence) through the receive loop; this module
//! queues the ones the page shows, per account, and the page long-polls them
//! with `Client::updates`.

use std::collections::{HashMap, HashSet, VecDeque};
use std::time::Duration;

use tdlib_rs::enums::{self, Update};
use tdlib_rs::functions;

pub use crm_chat_core::{Connection, Folder, LiveEvent, Presence};

use super::{chat_preview, content_text, message_from_td, reactions_of, rt, Shared};
use crate::history::Change;
use crate::media::media_from_content;

/// The longest a poll waits for the first update.
pub const POLL_WAIT: Duration = Duration::from_secs(25);
/// Updates kept per account while nobody polls; older ones are dropped.
const QUEUE_LIMIT: usize = 2_000;

/// TDLib's connection state as the page names it.
pub(crate) fn connection_of(state: &enums::ConnectionState) -> Connection {
    match state {
        enums::ConnectionState::WaitingForNetwork => Connection::WaitingForNetwork,
        enums::ConnectionState::ConnectingToProxy => Connection::ConnectingToProxy,
        enums::ConnectionState::Connecting => Connection::Connecting,
        enums::ConnectionState::Updating => Connection::Updating,
        enums::ConnectionState::Ready => Connection::Ready,
    }
}

/// One of TDLib's chat folders as the page shows it.
pub(crate) fn folder_of(info: &tdlib_rs::types::ChatFolderInfo) -> Folder {
    Folder {
        id: info.id,
        title: info.name.text.text.clone(),
        icon: info.icon.name.clone(),
    }
}

/// A user's presence now. TDLib sends no update when an online status
/// runs out (`expires`, as when the user's app closed without going
/// offline): past it, the user shows offline since then, as Telegram's
/// apps show it.
pub fn presence(status: &enums::UserStatus) -> Presence {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i32);
    presence_at(status, now)
}

fn presence_at(status: &enums::UserStatus, now: i32) -> Presence {
    match status {
        enums::UserStatus::Online(online) if online.expires > 0 && online.expires <= now => {
            Presence::Offline {
                was_online: online.expires,
            }
        }
        enums::UserStatus::Online(_) => Presence::Online,
        enums::UserStatus::Offline(offline) => Presence::Offline {
            was_online: offline.was_online,
        },
        enums::UserStatus::Recently(_) => Presence::Recently,
        enums::UserStatus::LastWeek(_) => Presence::LastWeek,
        enums::UserStatus::LastMonth(_) => Presence::LastMonth,
        enums::UserStatus::Empty => Presence::LongAgo,
    }
}

/// One account's pending updates.
#[derive(Default)]
pub struct Queue {
    events: VecDeque<LiveEvent>,
    /// Chats whose row changed; read fresh from TDLib when polled.
    dirty: HashSet<i64>,
    /// Messages whose extras (`extras.rs`) may have changed, by chat and
    /// id; read whole from TDLib when polled.
    extras: HashSet<(i64, i64)>,
    /// The latest progress of each file moving; TDLib reports many steps
    /// for a big file, the page needs only the newest.
    progress: HashMap<i32, LiveEvent>,
    /// Edits and deletes to keep a copy of (`history.rs`).
    kept: Vec<Change>,
    /// The latest history download progress (`report`): per chat, and the
    /// background download's under "".
    latest: HashMap<String, LiveEvent>,
}

impl Queue {
    /// Edits and deletes not yet kept, taken from the queue.
    pub(crate) fn take_kept(&mut self) -> Vec<Change> {
        std::mem::take(&mut self.kept)
    }

    fn push(&mut self, event: LiveEvent) {
        if self.events.len() >= QUEUE_LIMIT {
            self.events.pop_front();
        }
        self.events.push_back(event);
    }

    fn is_empty(&self) -> bool {
        self.events.is_empty()
            && self.dirty.is_empty()
            && self.extras.is_empty()
            && self.progress.is_empty()
            && self.kept.is_empty()
            && self.latest.is_empty()
    }
}

pub type Queues = HashMap<i32, Queue>;

/// Queues the row of a chat whose rights changed, and that the page asks for
/// them again (`rights.rs`).
pub(crate) fn rights_changed(shared: &Shared, client_id: i32, chat_id: i64) {
    let Some(account) = account_for(shared, client_id) else {
        return;
    };
    {
        let mut queues = shared.live.lock().expect("live");
        let queue = queues.entry(client_id).or_default();
        queue.push(crate::rights::event(&account, chat_id));
        queue.dirty.insert(chat_id);
    }
    shared
        .live_tick
        .send_modify(|tick| *tick = tick.wrapping_add(1));
}

/// Queues the row of a chat that is not as TDLib last told.
pub(crate) fn row_changed(shared: &Shared, client_id: i32, chat_id: i64) {
    topics_changed(shared, client_id, chat_id, Vec::new());
}

/// Queues the states of topics that were counted (`forums.rs`), and the row
/// of their forum.
pub(crate) fn topics_changed(
    shared: &Shared,
    client_id: i32,
    chat_id: i64,
    states: Vec<(i32, crm_chat_core::TopicState)>,
) {
    let Some(account) = account_for(shared, client_id) else {
        return;
    };
    {
        let mut queues = shared.live.lock().expect("live");
        let queue = queues.entry(client_id).or_default();
        for (topic_id, state) in states {
            queue.push(LiveEvent::Topic {
                chat_id: format!("{account}:{chat_id}"),
                topic_id,
                info: None,
                state: Some(state),
            });
        }
        queue.dirty.insert(chat_id);
    }
    shared
        .live_tick
        .send_modify(|tick| *tick = tick.wrapping_add(1));
}

/// Queues that who has stories changed: once, however many did meanwhile.
pub(crate) fn stories_changed(shared: &Shared, client_id: i32) {
    {
        let mut queues = shared.live.lock().expect("live");
        let queue = queues.entry(client_id).or_default();
        queue
            .events
            .retain(|event| !matches!(event, LiveEvent::Stories));
        queue.push(LiveEvent::Stories);
    }
    shared
        .live_tick
        .send_modify(|tick| *tick = tick.wrapping_add(1));
}

/// Queues how far a history download is (`HistoryProgress`, `Backfill`).
/// Only the newest of each reaches the page, however many came meanwhile.
pub(crate) fn report(shared: &Shared, client_id: i32, event: LiveEvent) {
    let key = match &event {
        LiveEvent::HistoryProgress { chat_id, .. } => chat_id.clone(),
        _ => String::new(),
    };
    shared
        .live
        .lock()
        .expect("live")
        .entry(client_id)
        .or_default()
        .latest
        .insert(key, event);
    shared
        .live_tick
        .send_modify(|tick| *tick = tick.wrapping_add(1));
}

/// Queues a file's progress; only its newest reaches the page.
pub(crate) fn file_progress(shared: &Shared, client_id: i32, event: LiveEvent) {
    let LiveEvent::Progress { file_id, .. } = event else {
        return;
    };
    shared
        .live
        .lock()
        .expect("live")
        .entry(client_id)
        .or_default()
        .progress
        .insert(file_id, event);
    shared
        .live_tick
        .send_modify(|tick| *tick = tick.wrapping_add(1));
}

pub(crate) fn account_for(shared: &Shared, client_id: i32) -> Option<String> {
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
    let mut extras = None;
    let mut kept = Vec::new();
    let mut also = None;
    let event = match update {
        Update::ConnectionState(update) => {
            let state = connection_of(&update.state);
            shared
                .connection
                .lock()
                .expect("connection")
                .insert(client_id, state);
            Some(LiveEvent::Connection { state })
        }
        Update::ChatFolders(update) => {
            let folders = update
                .chat_folders
                .iter()
                .map(folder_of)
                .collect::<Vec<_>>();
            shared
                .folders
                .lock()
                .expect("folders")
                .insert(client_id, folders.clone());
            Some(LiveEvent::Folders { folders })
        }
        // The chats Saved Messages has messages from, kept for its profile.
        Update::SavedMessagesTopic(update) => {
            shared
                .saved_topics
                .lock()
                .expect("saved topics")
                .entry(client_id)
                .or_default()
                .insert(update.topic.id, update.topic);
            None
        }
        Update::MessageIsPinned(update) => {
            dirty = Some(update.chat_id);
            Some(LiveEvent::Pinned {
                chat_id: chat(update.chat_id),
                message_id: update.message_id.to_string(),
                pinned: update.is_pinned,
            })
        }
        Update::NewMessage(update) => {
            let chat_id = update.message.chat_id;
            dirty = Some(chat_id);
            let message = message_from_td(update.message);
            shared
                .history
                .lock()
                .expect("history")
                .remember(client_id, chat_id, &message);
            Some(LiveEvent::Message {
                chat_id: chat(chat_id),
                message,
            })
        }
        Update::MessageSendFailed(update) => {
            let chat_id = update.message.chat_id;
            if let Some(started) = shared
                .sends
                .lock()
                .expect("sends")
                .remove(&(client_id, update.old_message_id))
            {
                crate::diag!(
                    "send {} failed after {} ms: {} {} (retry {})",
                    update.old_message_id,
                    started.elapsed().as_millis(),
                    update.error.code,
                    super::public_error(update.error.clone()),
                    match &update.message.sending_state {
                        Some(enums::MessageSendingState::Failed(failed)) => failed.can_retry,
                        _ => false,
                    }
                );
            }
            dirty = Some(chat_id);
            Some(LiveEvent::SendFailed {
                chat_id: chat(chat_id),
                old_id: update.old_message_id.to_string(),
                message: message_from_td(update.message),
            })
        }
        Update::MessageSendSucceeded(update) => {
            let chat_id = update.message.chat_id;
            if let Some(started) = shared
                .sends
                .lock()
                .expect("sends")
                .remove(&(client_id, update.old_message_id))
            {
                crate::diag!(
                    "send {} reached Telegram as {} after {} ms",
                    update.old_message_id,
                    update.message.id,
                    started.elapsed().as_millis()
                );
            }
            dirty = Some(chat_id);
            let message = message_from_td(update.message);
            shared
                .history
                .lock()
                .expect("history")
                .remember(client_id, chat_id, &message);
            Some(LiveEvent::Sent {
                chat_id: chat(chat_id),
                old_id: update.old_message_id.to_string(),
                message,
            })
        }
        Update::ActiveLiveLocationMessages(update) => {
            shared
                .live_shares
                .lock()
                .expect("live shares")
                .insert(client_id, crate::places::shares_of(&update.messages));
            None
        }
        // A live location moved or was stopped: not an edit of its text.
        Update::MessageContent(update)
            if matches!(
                update.new_content,
                enums::MessageContent::MessageLiveLocation(_)
            ) =>
        {
            crate::places::moved(&update.new_content).map(|location| LiveEvent::Location {
                chat_id: chat(update.chat_id),
                message_id: update.message_id.to_string(),
                location,
            })
        }
        // A call that ended: its line stays as it was told.
        Update::MessageContent(update)
            if crate::service::event_of(&update.new_content, "").is_some() =>
        {
            dirty = Some(update.chat_id);
            None
        }
        Update::MessageContent(update) => {
            dirty = Some(update.chat_id);
            extras = Some((update.chat_id, update.message_id));
            let media = media_from_content(&update.new_content);
            let entities = crate::rich::content_entities(&update.new_content);
            let poll = crate::polls::poll_of(&update.new_content);
            let link_preview = crate::link_preview::link_preview_of(&update.new_content);
            let text = content_text(update.new_content);
            let shown = media
                .as_ref()
                .map_or(text.as_str(), |media| media.caption.as_str());
            kept.extend(shared.history.lock().expect("history").edited(
                client_id,
                update.chat_id,
                update.message_id,
                shown,
            ));
            Some(LiveEvent::Edited {
                chat_id: chat(update.chat_id),
                message_id: update.message_id.to_string(),
                media,
                text,
                entities,
                poll,
                link_preview,
            })
        }
        Update::MessageEdited(update) => {
            extras = Some((update.chat_id, update.message_id));
            // A bot that only changed its buttons did not edit: TDLib then
            // gives no date.
            (update.edit_date != 0).then(|| LiveEvent::WasEdited {
                chat_id: chat(update.chat_id),
                message_id: update.message_id.to_string(),
            })
        }
        Update::ChatReplyMarkup(update) => Some(LiveEvent::Keyboard {
            chat_id: chat(update.chat_id),
            keyboard: update
                .reply_markup_message
                .as_ref()
                .and_then(crate::extras::keyboard_of),
        }),
        Update::AvailableMessageEffects(update) => {
            let mut effects = update.reaction_effect_ids;
            effects.extend(update.sticker_effect_ids);
            shared
                .effects
                .lock()
                .expect("effects")
                .insert(client_id, effects);
            None
        }
        Update::ChatOnlineMemberCount(update) => Some(LiveEvent::Headcount {
            chat_id: chat(update.chat_id),
            online: update.online_member_count,
            members: None,
        }),
        Update::UserFullInfo(update) => {
            let note = update.user_full_info.note.as_ref();
            let text = note.map_or("", |note| note.text.as_str());
            shared
                .told
                .note_told(client_id, update.user_id, text)
                .then(|| LiveEvent::PersonNote {
                    user: crate::places::user_ref(update.user_id),
                    text: text.to_owned(),
                })
        }
        Update::MessageInteractionInfo(update) => {
            also = crate::rooms::views(&account, &update);
            Some(LiveEvent::Reactions {
                chat_id: chat(update.chat_id),
                message_id: update.message_id.to_string(),
                reactions: update
                    .interaction_info
                    .as_ref()
                    .map(reactions_of)
                    .unwrap_or_default(),
                comments: update
                    .interaction_info
                    .as_ref()
                    .and_then(|info| info.reply_info.as_ref())
                    .map(|replies| replies.reply_count.max(0)),
            })
        }
        Update::ForumTopicInfo(update) => Some(LiveEvent::Topic {
            chat_id: chat(update.info.chat_id),
            topic_id: update.info.forum_topic_id,
            info: Some(crate::threads::topic_info_of(&update.info)),
            state: None,
        }),
        Update::ForumTopic(update) => Some(LiveEvent::Topic {
            chat_id: chat(update.chat_id),
            topic_id: update.forum_topic_id,
            info: None,
            state: Some(crm_chat_core::TopicState {
                unread: shared
                    .forums
                    .topic(client_id, update.chat_id, update.forum_topic_id),
                ..crate::threads::topic_state_of(&update)
            }),
        }),
        // A forum seen as topics or as messages (here or in another app).
        Update::ChatViewAsTopics(update) => {
            dirty = Some(update.chat_id);
            None
        }
        Update::DeleteMessages(update) if update.is_permanent => {
            dirty = Some(update.chat_id);
            let changes = shared.history.lock().expect("history").deleted(
                client_id,
                update.chat_id,
                &update.message_ids,
            );
            let taken = |all: bool| {
                changes
                    .iter()
                    .filter_map(|change| match change {
                        Change::Deleted { message, .. } if all || message.expired => {
                            Some(message.id.clone())
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            };
            let (kept_ids, expired) = (taken(true), taken(false));
            crate::schedule::look_again(client_id, update.chat_id, &update.message_ids);
            kept.extend(changes);
            Some(LiveEvent::Deleted {
                chat_id: chat(update.chat_id),
                message_ids: update.message_ids.iter().map(i64::to_string).collect(),
                kept: kept_ids,
                expired,
            })
        }
        Update::DeleteMessages(update) => {
            // Not permanent: a message only left TDLib's cache, except a
            // scheduled one (TDLib's id has bit 4 set and holds its date).
            // Rescheduled, it gets a new id and the old one goes like this;
            // the page's list of scheduled messages drops it.
            let scheduled: Vec<String> = update
                .message_ids
                .iter()
                .filter(|id| is_scheduled_id(**id))
                .map(i64::to_string)
                .collect();
            (!scheduled.is_empty()).then(|| LiveEvent::Deleted {
                chat_id: chat(update.chat_id),
                message_ids: scheduled,
                kept: Vec::new(),
                expired: Vec::new(),
            })
        }
        Update::ChatPosition(update) => {
            dirty = Some(update.chat_id);
            None
        }
        Update::ChatAddedToList(update) => {
            dirty = Some(update.chat_id);
            None
        }
        Update::ChatRemovedFromList(update) => {
            dirty = Some(update.chat_id);
            None
        }
        Update::ChatTitle(update) => {
            dirty = Some(update.chat_id);
            None
        }
        Update::ChatNotificationSettings(update) => {
            dirty = Some(update.chat_id);
            None
        }
        // The chat's auto-delete timer, set here or on another device.
        Update::ChatMessageAutoDeleteTime(update) => {
            dirty = Some(update.chat_id);
            None
        }
        Update::ChatIsMarkedAsUnread(update) => {
            dirty = Some(update.chat_id);
            None
        }
        // The chat's row says whether it has scheduled messages.
        Update::ChatHasScheduledMessages(update) => {
            dirty = Some(update.chat_id);
            None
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
        // A mention came or was read, here or on another device.
        Update::ChatUnreadMentionCount(update) => {
            dirty = Some(update.chat_id);
            None
        }
        // A reaction to a message of this account's came or was seen.
        Update::ChatUnreadReactionCount(update) => {
            dirty = Some(update.chat_id);
            None
        }
        Update::MessageUnreadReactions(update) => {
            dirty = Some(update.chat_id);
            None
        }
        Update::DefaultReactionType(update) => {
            if let enums::ReactionType::Emoji(emoji) = update.reaction_type {
                let mut quick = shared.quick.lock().expect("quick");
                quick.insert(client_id, emoji.emoji);
            }
            None
        }
        Update::MessageMentionRead(update) => {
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
            let key = (client_id, update.file.id);
            let file = &update.file;
            // A remembered message's file is on the device: keep a link to
            // it (`history.rs`), as TDLib deletes it with the message.
            shared
                .history
                .lock()
                .expect("history")
                .downloaded(client_id, file);
            if file.remote.is_uploading_active {
                shared
                    .uploads
                    .lock()
                    .expect("uploads")
                    .entry(key)
                    .or_insert_with(|| {
                        crate::diag!(
                            "upload of file {} started: {} bytes",
                            file.id,
                            file.size.max(file.expected_size)
                        );
                        std::time::Instant::now()
                    });
            } else if let Some(started) = shared.uploads.lock().expect("uploads").remove(&key) {
                crate::diag!(
                    "upload of file {} {} after {} ms",
                    file.id,
                    if file.remote.is_uploading_completed {
                        "done"
                    } else {
                        "stopped"
                    },
                    started.elapsed().as_millis()
                );
            }
            let progress = progress(&update.file);
            if let Some(event) = progress {
                file_progress(shared, client_id, event);
            }
            return;
        }
        // The account's own user: its name or number may be another now.
        Update::User(update)
            if shared.me.lock().expect("me").get(&client_id) == Some(&update.user.id) =>
        {
            Some(LiveEvent::Reach {
                reach: crate::renewal::reach(
                    update.user.usernames.as_ref(),
                    &update.user.phone_number,
                ),
            })
        }
        // A private chat's id is the user's id.
        Update::UserStatus(update) => Some(LiveEvent::Status {
            chat_id: chat(update.user_id),
            status: presence(&update.status),
        }),
        // "typing…" and the like; names are added when polled.
        Update::ChatAction(update) => crate::typing::event_of(&account, update),
        _ => None,
    };
    if event.is_none() && dirty.is_none() && extras.is_none() {
        return;
    }
    let news = dirty.is_some()
        || [&event, &also]
            .into_iter()
            .flatten()
            .any(crm_chat_network::news::is_news);
    {
        let mut queues = shared.live.lock().expect("live");
        let queue = queues.entry(client_id).or_default();
        if let Some(event) = event {
            queue.push(event);
        }
        if let Some(event) = also {
            queue.push(event);
        }
        queue.kept.extend(kept);
        queue.extras.extend(extras);
        if let Some(chat_id) = dirty {
            queue.dirty.insert(chat_id);
        }
    }
    if news {
        shared.news.raise();
    }
    shared
        .live_tick
        .send_modify(|tick| *tick = tick.wrapping_add(1));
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
                    } else {
                        crate::outbox::forget_pictures(account_dir, old).await;
                    }
                }
                settled.push(event);
            }
            LiveEvent::SendFailed {
                chat_id,
                old_id,
                message,
            } => {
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
                                kept: Vec::new(),
                                expired: Vec::new(),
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
                                kept: Vec::new(),
                                expired: Vec::new(),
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
    let total = if file.size > 0 {
        file.size
    } else {
        file.expected_size
    };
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

/// What others edited and deleted since it was last saved.
pub fn take_kept(shared: &Shared, client_id: i32) -> Vec<crate::history::Change> {
    let mut queues = shared.live.lock().expect("live");
    queues
        .get_mut(&client_id)
        .map(Queue::take_kept)
        .unwrap_or_default()
}

/// Waits up to `POLL_WAIT` for updates, then returns everything queued.
pub async fn poll(
    shared: &Shared,
    account: &str,
    client_id: i32,
    account_dir: &std::path::Path,
    first: bool,
) -> Vec<LiveEvent> {
    let mut tick = shared.live_tick.subscribe();
    // The messages remembered before a restart, so their deletes are kept.
    crate::history::open(&shared.history, account_dir, client_id).await;
    // A page's first poll answers at once with the connection state, which
    // TDLib may have reported before the page was listening.
    if first {
        let state = shared
            .connection
            .lock()
            .expect("connection")
            .get(&client_id)
            .copied()
            .unwrap_or(Connection::Connecting);
        let folders = shared
            .folders
            .lock()
            .expect("folders")
            .get(&client_id)
            .cloned();
        let mut first = vec![LiveEvent::Connection { state }];
        first.extend(folders.map(|folders| LiveEvent::Folders { folders }));
        return first;
    }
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
    let (events, dirty, extras, kept) = {
        let mut queues = shared.live.lock().expect("live");
        let queue = queues.entry(client_id).or_default();
        let mut events = queue.events.drain(..).collect::<Vec<_>>();
        events.extend(queue.progress.drain().map(|(_, event)| event));
        events.extend(queue.latest.drain().map(|(_, event)| event));
        (
            events,
            std::mem::take(&mut queue.dirty),
            std::mem::take(&mut queue.extras),
            std::mem::take(&mut queue.kept),
        )
    };
    crate::history::flush(&shared.history, account_dir, client_id, kept).await;
    let mut events = settle_uploads(events, account_dir, client_id).await;
    let mut names = crate::enrich::Names::default();
    for event in &mut events {
        if let LiveEvent::Message { chat_id, message }
        | LiveEvent::Sent {
            chat_id, message, ..
        }
        | LiveEvent::SendFailed {
            chat_id, message, ..
        } = event
        {
            let td_chat_id = crate::chat_tdlib_id(account, chat_id).unwrap_or(0);
            crate::enrich::enrich_with(
                std::slice::from_mut(message),
                td_chat_id,
                client_id,
                &mut names,
            )
            .await;
        }
    }
    for event in &mut events {
        if let LiveEvent::Edited {
            poll: Some(poll), ..
        } = event
        {
            crate::enrich::name_poll(poll, &mut names, client_id).await;
        }
    }
    for (chat_id, message_id) in extras {
        events.push(LiveEvent::Extras {
            chat_id: format!("{account}:{chat_id}"),
            message_id: message_id.to_string(),
            extras: crate::extras::now(chat_id, message_id, client_id).await,
        });
    }
    crate::typing::name_senders(&mut events, client_id).await;
    let me = shared
        .me
        .lock()
        .expect("me")
        .get(&client_id)
        .copied()
        .unwrap_or(0);
    for chat_id in dirty {
        if let Ok(enums::Chat::Chat(chat)) = functions::get_chat(chat_id, client_id).await {
            let chat = crate::mute::with_default(chat, me, client_id).await;
            if let Some(preview) = chat_preview(shared, client_id, account, chat, me) {
                events.push(LiveEvent::Preview { preview });
            }
        }
    }
    events
}

/// Whether a TDLib message id is a scheduled message's (TDLib's
/// `MessageId::SCHEDULED_MASK`).
pub(crate) fn is_scheduled_id(id: i64) -> bool {
    id & 4 != 0
}

#[cfg(test)]
mod tests {

    #[test]
    fn an_online_status_runs_out() {
        use tdlib_rs::{enums, types};
        let online = enums::UserStatus::Online(types::UserStatusOnline { expires: 100 });
        assert_eq!(
            super::presence_at(&online, 99),
            crm_chat_core::Presence::Online
        );
        assert_eq!(
            super::presence_at(&online, 100),
            crm_chat_core::Presence::Offline { was_online: 100 }
        );
    }

    #[test]
    fn scheduled_ids_are_told_apart() {
        // A sent message's id is its server id shifted by 20.
        assert!(!super::is_scheduled_id(5 << 20));
        // TDLib's scheduled ids carry bit 4.
        assert!(super::is_scheduled_id((7 << 3) | 4));
    }
    use super::*;

    #[test]
    fn events_serialize_for_the_page() {
        let event = LiveEvent::Deleted {
            chat_id: "acct:7".into(),
            message_ids: vec!["5".into()],
            kept: Vec::new(),
            expired: Vec::new(),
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
            Some(LiveEvent::Progress {
                file_id: 9,
                done: 250,
                total: 1000,
                upload: false,
                complete: false
            })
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
                kept: Vec::new(),
                expired: Vec::new(),
            });
        }
        assert_eq!(queue.events.len(), QUEUE_LIMIT);
        assert!(matches!(
            queue.events.front(),
            Some(LiveEvent::Deleted { message_ids, .. }) if message_ids[0] == "1"
        ));
    }

    #[test]
    fn a_new_auto_delete_timer_refreshes_the_chat_row() {
        let shared = Shared::new();
        shared.ids.lock().expect("ids").insert("a".into(), 1);
        record(
            &shared,
            1,
            Update::ChatMessageAutoDeleteTime(tdlib_rs::types::UpdateChatMessageAutoDeleteTime {
                chat_id: 7,
                message_auto_delete_time: 86_400,
            }),
        );
        let queues = shared.live.lock().expect("live");
        assert!(queues.get(&1).is_some_and(|queue| queue.dirty.contains(&7)));
    }
}
