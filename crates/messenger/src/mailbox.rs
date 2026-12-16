//! The mailbox: Messenger's chats over Lightspeed (groups and older
//! unencrypted chats), kept in memory as the server describes them.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use tokio::sync::{mpsc, Notify};

use crate::bootstrap::PageConfig;
use crate::kept::Undo;
use crate::ls::sp::{Attachment, AttachmentType, Contact, MessageRow, Row, Thread};
use crate::ls::{program, Requests, Response, DB_E2EE_METADATA, DB_MAILBOX};
use crate::meta::dgw::{Dgw, DgwEvent, DgwParams};
use crate::meta::http::Http;
use crate::types::{
    Chat, ChatId, ChatKind, ConnectionState, Event, HistoryCursor, HistoryPage, Media, MediaKind,
    MediaSource, Message, Reaction, ReplyTo,
};
use crate::Error;

const GATEWAY: &str = "wss://gateway.facebook.com/ws/lightspeed";

/// The mailbox of one account, live while its gateway socket is open.
#[derive(Clone)]
pub struct Mailbox {
    dgw: Dgw,
    inner: Arc<Mutex<Inner>>,
    changed: Arc<Notify>,
}

#[derive(Default)]
struct Inner {
    requests: Option<Requests>,
    me: i64,
    threads: HashMap<i64, Thread>,
    contacts: HashMap<i64, Contact>,
    participants: HashMap<i64, BTreeSet<i64>>,
    /// Per thread, by (timestamp, id).
    messages: HashMap<i64, BTreeMap<(i64, String), MessageRow>>,
    attachments: HashMap<String, Vec<Attachment>>,
    /// Per message: actor → emoji.
    reactions: HashMap<String, BTreeMap<i64, String>>,
    cursors: HashMap<i64, String>,
    has_more_before: HashMap<i64, bool>,
    /// Sync requests not answered yet, by request id: the database, and
    /// whether the request resumed from a cursor.
    pending_syncs: HashMap<u64, (i64, bool)>,
    synced: BTreeSet<i64>,
}

/// The web client's messages-range task: older messages of one thread.
#[derive(Serialize)]
struct MessagesRangeQuery<'a> {
    thread_key: i64,
    direction: i64,
    reference_timestamp_ms: i64,
    reference_message_id: &'a str,
    sync_group: i64,
    cursor: Option<&'a str>,
}

impl Mailbox {
    /// Connects the gateway socket and syncs the mailbox from its start: what
    /// the mailbox holds lives in memory only, so a cursor kept from the last
    /// session would leave the chat list empty but for what changed since.
    pub async fn start(
        http: &Http,
        page: &PageConfig,
        device_id: &str,
        events: mpsc::UnboundedSender<Event>,
    ) -> Result<Self, Error> {
        let params = DgwParams {
            endpoint: url::Url::parse(GATEWAY).expect("a fixed URL parses"),
            app_id: page.app_id.clone(),
            user_id: page.user_id.clone(),
            auth_type: "1:0".to_owned(),
            device_id: device_id.to_owned(),
            region_hint: page.region_hint.clone(),
        };
        let url = params.url();
        let mut headers = vec![
            ("Origin".to_owned(), "https://www.facebook.com".to_owned()),
            ("Cache-Control".to_owned(), "no-cache".to_owned()),
            ("Pragma".to_owned(), "no-cache".to_owned()),
            ("User-Agent".to_owned(), http.identity().user_agent.clone()),
            (
                "Accept-Language".to_owned(),
                http.identity().accept_language.clone(),
            ),
        ];
        if let Some(cookie) = http.cookie_header(&url) {
            headers.push(("Cookie".to_owned(), cookie));
        }
        let (dgw, dgw_events) = Dgw::connect(&url, &headers).await?;
        let inner = Arc::new(Mutex::new(Inner {
            requests: Some(Requests::new(
                page.app_id.clone(),
                page.ls_version,
                page.locale.clone(),
            )),
            me: page.user_id.parse().unwrap_or(0),
            ..Inner::default()
        }));
        let mailbox = Self {
            dgw,
            inner,
            changed: Arc::new(Notify::new()),
        };
        tokio::spawn(pump(mailbox.clone(), dgw_events, events));
        let half_open = Undo::new({
            let dgw = mailbox.dgw.clone();
            move || dgw.close()
        });
        for database in [DB_MAILBOX, DB_E2EE_METADATA] {
            mailbox.sync(database);
        }
        // Wait for the mailbox's first answer: the chat list.
        let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
        loop {
            let notified = mailbox.changed.notified();
            if mailbox.lock().synced.contains(&DB_MAILBOX) {
                break;
            }
            if mailbox.dgw.is_closed() {
                return Err(Error::Http(
                    "the gateway closed before the mailbox synced".to_owned(),
                ));
            }
            if tokio::time::timeout_at(deadline, notified).await.is_err() {
                return Err(Error::Http("the mailbox did not sync in 30 s".to_owned()));
            }
        }
        half_open.done();
        Ok(mailbox)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().expect("mailbox lock")
    }

    fn sync(&self, database: i64) {
        let (request_id, bytes) = {
            let mut inner = self.lock();
            let cursor = inner.cursors.get(&database).cloned();
            let (request_id, bytes) = inner
                .requests
                .as_mut()
                .expect("requests")
                .sync(database, cursor.as_deref());
            inner
                .pending_syncs
                .insert(request_id, (database, cursor.is_some()));
            (request_id, bytes)
        };
        tracing::debug!(database, request_id, "lightspeed sync");
        let stream = self.dgw.open(b"{}".to_vec());
        self.dgw.send(stream, bytes);
    }

    /// The chats the mailbox knows, newest first.
    pub fn chats(&self) -> Vec<Chat> {
        let inner = self.lock();
        let mut chats: Vec<Chat> = inner
            .threads
            .values()
            .filter(|t| shown(t))
            .map(|t| inner.chat(t))
            .collect();
        chats.sort_by_key(|c| std::cmp::Reverse(c.last_activity_ms));
        chats
    }

    /// A page of a thread's history, newest first, older than `before`.
    /// Fetches older messages from the server when the mailbox has too few.
    pub async fn history(
        &self,
        thread_key: i64,
        before: Option<&HistoryCursor>,
        limit: usize,
    ) -> Result<HistoryPage, Error> {
        for attempt in 0..3 {
            let (page, more_on_server, oldest) = {
                let inner = self.lock();
                let (page, oldest) = inner.page(thread_key, before, limit);
                let more = inner
                    .has_more_before
                    .get(&thread_key)
                    .copied()
                    .unwrap_or(true);
                (page, more, oldest)
            };
            if page.messages.len() >= limit || !more_on_server || attempt == 2 {
                return Ok(page);
            }
            let Some((timestamp_ms, message_id)) = oldest else {
                return Ok(page);
            };
            let notified = self.changed.notified();
            self.fetch_before(thread_key, timestamp_ms, &message_id);
            let _ = tokio::time::timeout(Duration::from_secs(15), notified).await;
            // Let the rest of the answer arrive.
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        unreachable!("the loop returns on its last attempt")
    }

    fn fetch_before(&self, thread_key: i64, timestamp_ms: i64, message_id: &str) {
        let bytes = {
            let mut inner = self.lock();
            let cursor = inner.cursors.get(&DB_MAILBOX).cloned();
            let sync_group = inner.threads.get(&thread_key).map_or(1, |_| 1);
            let requests = inner.requests.as_mut().expect("requests");
            let task = requests.task(
                "228",
                &format!("mrq.{thread_key}"),
                &MessagesRangeQuery {
                    thread_key,
                    direction: 0,
                    reference_timestamp_ms: timestamp_ms,
                    reference_message_id: message_id,
                    sync_group,
                    cursor: cursor.as_deref(),
                },
            );
            requests.tasks(&[task]).1
        };
        let stream = self.dgw.open(b"{}".to_vec());
        self.dgw.send(stream, bytes);
    }

    pub fn close(&self) {
        self.dgw.close();
    }

    /// A person's name, when the mailbox knows them.
    pub fn contact_name(&self, user_id: &str) -> Option<String> {
        let id: i64 = user_id.parse().ok()?;
        self.lock().name_of(id)
    }

    /// Everyone's names the mailbox knows, by user id.
    pub fn names(&self) -> HashMap<String, String> {
        self.lock()
            .contacts
            .iter()
            .filter_map(|(id, contact)| Some((id.to_string(), contact.name.clone()?)))
            .collect()
    }

    /// A message the mailbox has.
    pub fn message(&self, message_id: &str) -> Option<Message> {
        let inner = self.lock();
        inner
            .messages
            .values()
            .flat_map(|m| m.values())
            .find(|m| m.message_id == message_id)
            .map(|m| inner.message(m))
    }
}

/// Threads the page lists: the inbox and the archive, not message
/// requests or spam.
fn shown(thread: &Thread) -> bool {
    matches!(
        thread.folder.as_deref(),
        Some("inbox") | Some("archived") | None
    )
}

impl Inner {
    fn name_of(&self, id: i64) -> Option<String> {
        self.contacts.get(&id).and_then(|c| c.name.clone())
    }

    fn chat(&self, thread: &Thread) -> Chat {
        let kind = match thread.thread_type {
            1 => ChatKind::Dialog,
            _ => ChatKind::Group,
        };
        let title = thread.name.clone().unwrap_or_else(|| match kind {
            ChatKind::Dialog => self
                .name_of(thread.thread_key)
                .unwrap_or_else(|| thread.thread_key.to_string()),
            _ => {
                let names: Vec<String> = self
                    .participants
                    .get(&thread.thread_key)
                    .into_iter()
                    .flatten()
                    .filter(|id| **id != self.me)
                    .take(4)
                    .filter_map(|id| {
                        self.contacts
                            .get(id)
                            .and_then(|c| c.first_name.clone().or_else(|| c.name.clone()))
                    })
                    .collect();
                names.join(", ")
            }
        });
        let unread = thread.unread_count.unwrap_or_else(|| {
            i64::from(thread.last_activity_ms > thread.last_read_ms && thread.last_read_ms >= 0)
        });
        Chat {
            id: ChatId::mailbox(thread.thread_key),
            kind,
            title,
            picture_url: thread.picture_url.clone(),
            last_activity_ms: thread.last_activity_ms,
            snippet: thread.snippet.clone().unwrap_or_default(),
            unread,
            muted: thread.mute_expire_ms != 0,
            peer_id: (kind == ChatKind::Dialog).then(|| thread.thread_key.to_string()),
        }
    }

    fn message(&self, row: &MessageRow) -> Message {
        let media = self
            .attachments
            .get(&row.message_id)
            .into_iter()
            .flatten()
            .filter_map(media)
            .collect();
        let reactions = self
            .reactions
            .get(&row.message_id)
            .into_iter()
            .flatten()
            .map(|(actor, emoji)| Reaction {
                emoji: emoji.clone(),
                sender_id: actor.to_string(),
            })
            .collect();
        Message {
            id: row.message_id.clone(),
            chat_id: ChatId::mailbox(row.thread_key),
            sender_id: row.sender_id.to_string(),
            outgoing: row.sender_id == self.me,
            timestamp_ms: row.timestamp_ms,
            text: row.text.clone().unwrap_or_default(),
            media,
            reply_to: row.reply_source_id.clone().map(|id| ReplyTo {
                message_id: id,
                sender_id: row.reply_to_user_id.map(|u| u.to_string()),
                text: row.reply_text.clone().or_else(|| row.reply_snippet.clone()),
            }),
            reactions,
            edited: row.edit_count > 0,
            deleted: row.is_unsent,
            service: row.is_admin_message,
        }
    }

    /// The page and the oldest message the mailbox has for the thread.
    fn page(
        &self,
        thread_key: i64,
        before: Option<&HistoryCursor>,
        limit: usize,
    ) -> (HistoryPage, Option<(i64, String)>) {
        let Some(messages) = self.messages.get(&thread_key) else {
            return (
                HistoryPage {
                    messages: Vec::new(),
                    before: None,
                },
                None,
            );
        };
        let oldest = messages.keys().next().cloned();
        let older = messages.iter().rev().filter(|((ts, id), _)| match before {
            Some(b) => (*ts, id.as_str()) < (b.timestamp_ms, b.message_id.as_str()),
            None => true,
        });
        let rows: Vec<&MessageRow> = older.take(limit).map(|(_, m)| m).collect();
        let more = rows.len() == limit
            || self
                .has_more_before
                .get(&thread_key)
                .copied()
                .unwrap_or(true);
        let before = rows.last().filter(|_| more).map(|m| HistoryCursor {
            timestamp_ms: m.timestamp_ms,
            message_id: m.message_id.clone(),
        });
        (
            HistoryPage {
                messages: rows.into_iter().map(|m| self.message(m)).collect(),
                before,
            },
            oldest,
        )
    }

    /// Applies a program's rows; returns the events they make when live.
    fn apply(&mut self, rows: Vec<Row>, live: bool) -> Vec<Event> {
        let mut events = Vec::new();
        let mut new_messages = Vec::new();
        for row in rows {
            match row {
                Row::Thread(thread) => {
                    if live && shown(&thread) {
                        let chat = self.chat(&thread);
                        events.push(Event::Chat { chat });
                    }
                    self.threads.insert(thread.thread_key, thread);
                }
                Row::Contact(contact) => {
                    let entry = self.contacts.entry(contact.id).or_default();
                    entry.id = contact.id;
                    if contact.name.is_some() {
                        entry.name = contact.name;
                    }
                    if contact.first_name.is_some() {
                        entry.first_name = contact.first_name;
                    }
                    if contact.picture_url.is_some() {
                        entry.picture_url = contact.picture_url;
                    }
                    if contact.username.is_some() {
                        entry.username = contact.username;
                    }
                }
                Row::Participant {
                    thread_key,
                    contact_id,
                } => {
                    self.participants
                        .entry(thread_key)
                        .or_default()
                        .insert(contact_id);
                }
                Row::Message(message) => {
                    let thread = self.messages.entry(message.thread_key).or_default();
                    let newest = thread.keys().next_back().map(|(ts, _)| *ts).unwrap_or(0);
                    let key = (message.timestamp_ms, message.message_id.clone());
                    let known = thread.contains_key(&key);
                    // The server replaces an optimistic copy by its own.
                    if let Some(otid) = &message.offline_threading_id {
                        thread.retain(|(_, id), m| {
                            id == &message.message_id
                                || m.offline_threading_id.as_deref() != Some(otid.as_str())
                        });
                    }
                    if live && !known && message.timestamp_ms >= newest {
                        new_messages.push(message.message_id.clone());
                    }
                    thread.insert(key, message);
                }
                Row::Attachment(attachment) => {
                    let list = self
                        .attachments
                        .entry(attachment.message_id.clone())
                        .or_default();
                    list.retain(|a| a.index != attachment.index);
                    list.push(attachment);
                    list.sort_by_key(|a| a.index);
                }
                Row::Reaction(reaction) => {
                    self.reactions
                        .entry(reaction.message_id.clone())
                        .or_default()
                        .insert(reaction.actor_id, reaction.reaction.clone());
                    if live {
                        events.push(Event::Reaction {
                            chat_id: ChatId::mailbox(reaction.thread_key),
                            message_id: reaction.message_id,
                            sender_id: reaction.actor_id.to_string(),
                            emoji: Some(reaction.reaction),
                        });
                    }
                }
                Row::ReactionRemoved {
                    thread_key,
                    message_id,
                    actor_id,
                } => {
                    if let Some(reactions) = self.reactions.get_mut(&message_id) {
                        reactions.remove(&actor_id);
                    }
                    if live {
                        events.push(Event::Reaction {
                            chat_id: ChatId::mailbox(thread_key),
                            message_id,
                            sender_id: actor_id.to_string(),
                            emoji: None,
                        });
                    }
                }
                Row::MessageDeleted {
                    thread_key,
                    message_id,
                } => {
                    let mut known = false;
                    if let Some(thread) = self.messages.get_mut(&thread_key) {
                        let before = thread.len();
                        thread.retain(|(_, id), _| id != &message_id);
                        known = thread.len() != before;
                    }
                    if live && known {
                        events.push(Event::Deleted {
                            chat_id: ChatId::mailbox(thread_key),
                            message_id,
                        });
                    }
                }
                Row::MessageEdited {
                    message_id,
                    text,
                    edit_count,
                } => {
                    let mut chat = None;
                    for (thread_key, thread) in &mut self.messages {
                        if let Some(message) =
                            thread.values_mut().find(|m| m.message_id == message_id)
                        {
                            message.text = Some(text.clone());
                            message.edit_count = edit_count;
                            chat = Some(*thread_key);
                        }
                    }
                    if let (true, Some(thread_key)) = (live, chat) {
                        events.push(Event::Edited {
                            chat_id: ChatId::mailbox(thread_key),
                            message_id,
                            text,
                        });
                    }
                }
                Row::ReadReceipt {
                    thread_key,
                    contact_id,
                    watermark_ms,
                } => {
                    if live {
                        events.push(Event::Read {
                            chat_id: ChatId::mailbox(thread_key),
                            reader_id: contact_id.to_string(),
                            up_to_ms: watermark_ms,
                        });
                    }
                }
                Row::ThreadRead {
                    thread_key,
                    watermark_ms,
                } => {
                    if let Some(thread) = self.threads.get_mut(&thread_key) {
                        thread.last_read_ms = thread.last_read_ms.max(watermark_ms);
                        thread.unread_count = Some(0);
                    }
                    if live {
                        events.push(Event::Read {
                            chat_id: ChatId::mailbox(thread_key),
                            reader_id: self.me.to_string(),
                            up_to_ms: watermark_ms,
                        });
                    }
                }
                Row::SyncCursor { database, cursor } => {
                    self.cursors.insert(database, cursor);
                }
                Row::MessageRange {
                    thread_key,
                    has_more_before,
                } => {
                    self.has_more_before.insert(thread_key, has_more_before);
                }
            }
        }
        for message_id in new_messages {
            let row = self
                .messages
                .values()
                .flat_map(|m| m.values())
                .find(|m| m.message_id == message_id)
                .cloned();
            if let Some(row) = row {
                events.push(Event::Message {
                    message: self.message(&row),
                });
            }
        }
        events
    }
}

fn media(attachment: &Attachment) -> Option<Media> {
    let url = attachment
        .url
        .clone()
        .or_else(|| attachment.preview_url.clone())?;
    let voice = attachment
        .filename
        .as_deref()
        .is_some_and(|name| name.starts_with("audioclip"));
    let kind = match attachment.kind {
        AttachmentType::Photo => MediaKind::Photo,
        AttachmentType::Video => MediaKind::Video,
        AttachmentType::Animated => MediaKind::Animation,
        AttachmentType::Sticker => MediaKind::Sticker,
        AttachmentType::Audio if voice => MediaKind::Voice,
        AttachmentType::Audio => MediaKind::Audio,
        AttachmentType::File => MediaKind::Document,
        AttachmentType::Other => return None,
    };
    Some(Media {
        kind,
        source: MediaSource::Url { url },
        mime: attachment.mime.clone().unwrap_or_default(),
        name: attachment.filename.clone().unwrap_or_default(),
        size: attachment.filesize.unwrap_or(0),
        width: attachment.width.unwrap_or(0),
        height: attachment.height.unwrap_or(0),
        duration_ms: attachment.duration_ms.unwrap_or(0),
        preview_url: attachment.preview_url.clone(),
    })
}

async fn pump(
    mailbox: Mailbox,
    mut dgw_events: mpsc::UnboundedReceiver<DgwEvent>,
    events: mpsc::UnboundedSender<Event>,
) {
    while let Some(event) = dgw_events.recv().await {
        match event {
            DgwEvent::Data { stream, data } => {
                let response: Response = match serde_json::from_slice(&data) {
                    Ok(response) => response,
                    Err(e) => {
                        tracing::debug!(stream, "not a lightspeed response: {e}");
                        continue;
                    }
                };
                tracing::debug!(stream, request_id = ?response.request_id, sp = ?response.sp, "lightspeed response");
                if !response.payload.starts_with('{') {
                    continue;
                }
                let calls = match program::parse(&response.payload) {
                    Ok(calls) => calls,
                    Err(e) => {
                        tracing::warn!("{e}");
                        continue;
                    }
                };
                let rows = crate::ls::sp::rows(&calls);
                let out = {
                    let mut inner = mailbox.lock();
                    let answered = response
                        .request_id
                        .and_then(|id| inner.pending_syncs.remove(&id));
                    let live = inner.synced.contains(&DB_MAILBOX) && answered.is_none();
                    let out = inner.apply(rows, live);
                    if let Some((database, _)) = answered {
                        inner.synced.insert(database);
                    }
                    (out, answered)
                };
                let (out, answered) = out;
                // A first sync answers with a snapshot and a cursor; the
                // server pushes changes only to a sync resumed from it.
                if let Some((database, false)) = answered {
                    mailbox.sync(database);
                }
                mailbox.changed.notify_waiters();
                for event in out {
                    let _ = events.send(event);
                }
            }
            DgwEvent::Opened { stream, params } => {
                if params != br#"{"code":200}"# {
                    tracing::warn!(
                        stream,
                        "gateway refused a stream: {}",
                        String::from_utf8_lossy(&params)
                    );
                }
            }
            DgwEvent::Ended { .. } => {}
            DgwEvent::Closed { reason, deauth } => {
                let state = if deauth {
                    ConnectionState::LoggedOut { reason }
                } else {
                    ConnectionState::Disconnected { reason }
                };
                let _ = events.send(Event::Connection { state });
                mailbox.changed.notify_waiters();
                break;
            }
        }
    }
}
