//! The mailbox: Messenger's chats over Lightspeed, kept in memory as the
//! server describes them. Groups and older unencrypted chats come with their
//! messages. Of an encrypted chat the server only says that it exists, in a
//! database of its own (`DB_E2EE_METADATA`): its messages go over the
//! encrypted-chat socket (`e2ee`).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crm_chat_core::{Said, Talk, Talked};
use serde::Serialize;
use tokio::sync::{mpsc, Notify};

use crate::bootstrap::PageConfig;
use crate::diag::diag;
use crate::kept::Undo;
use crate::ls::sp::{Attachment, AttachmentType, Contact, MessageRow, Row, Thread};
use crate::ls::{program, Requests, Response, DB_E2EE_METADATA, DB_MAILBOX};
use crate::meta::dgw::{Dgw, DgwEvent, DgwParams};
use crate::meta::http::Http;
use crate::types::{
    Chat, ChatId, ChatKind, ConnectionState, Event, HistoryCursor, HistoryPage, Media, MediaKind,
    MediaSource, Message, Reaction, ReplyTo, Transport,
};
use crate::Error;

pub(crate) const GATEWAY: &str = "wss://gateway.facebook.com/ws/lightspeed";

/// What the mailbox holds, kept while no gateway socket is open: the next
/// one goes on from where it stands.
#[derive(Clone, Default)]
pub struct Shelf(Arc<Mutex<Inner>>);

impl Shelf {
    /// The names this device knew people by. The server tells only of those
    /// in the chats it lists, and an encrypted chat that was deleted and
    /// written in again is not among them. What it says is taken over these.
    pub(crate) fn remember_names(&self, names: HashMap<String, String>) {
        let mut inner = self.0.lock().unwrap_or_else(|poison| poison.into_inner());
        for (id, name) in names {
            let Ok(id) = id.parse() else {
                continue;
            };
            let entry = inner.contacts.entry(id).or_default();
            entry.id = id;
            entry.name.get_or_insert(name);
        }
    }
}

/// The mailbox of one account, live while its gateway socket is open.
#[derive(Clone)]
pub struct Mailbox {
    dgw: Dgw,
    inner: Arc<Mutex<Inner>>,
    changed: Arc<Notify>,
}

/// Someone in a thread, as the mailbox names them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub id: String,
    pub name: Option<String>,
    pub picture: Option<String>,
}

#[derive(Default)]
struct Inner {
    requests: Option<Requests>,
    me: i64,
    threads: HashMap<i64, Thread>,
    /// Per encrypted thread: the other person's id, or the group's.
    encrypted: HashMap<i64, i64>,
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
    /// Texts on their way, by request id, and why the server refused them.
    sends: HashMap<u64, Option<&'static str>>,
    /// Other tasks on their way, by request id: whether they were answered.
    tasks: HashMap<u64, bool>,
    /// Threads marked unread by hand here, until they are read.
    marked_unread: BTreeSet<i64>,
    synced: BTreeSet<i64>,
    /// The database synced on each stream not accepted yet.
    streams: HashMap<u16, i64>,
    /// The connection went on from the cursors of the last one, whose
    /// newest message was this old (ms): what is newer came meanwhile.
    resumed: Option<i64>,
    /// The gateway refused the login on this connection.
    refused: Option<String>,
    /// How many connections in a row went on from the cursors and closed
    /// before they stood.
    closed_early: u32,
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

/// The web client's task that asks who someone is.
#[derive(Serialize)]
struct AskContact {
    contact_id: i64,
}

/// The web client's task for a thread read up to a time.
#[derive(Serialize)]
struct MarkThreadRead {
    thread_id: i64,
    last_read_watermark_ts: i64,
    sync_group: i64,
}

/// The web client's task that sends a text. `otid` is the number this
/// device gives the message; the server sends the message back under it.
#[derive(Serialize)]
struct SendText<'a> {
    thread_id: i64,
    otid: &'a str,
    source: i64,
    send_type: i64,
    sync_group: i64,
    text: &'a str,
    initiating_source: i64,
    skip_url_preview_gen: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    reply_metadata: Option<ReplyMetadata<'a>>,
}

#[derive(Serialize)]
struct ReplyMetadata<'a> {
    reply_source_id: &'a str,
    reply_source_type: i64,
    reply_type: i64,
}

/// What the remove-thread task does (`LSThreadRemoveType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Remove {
    /// Gone from this account's list, with its history.
    Delete = 0,
    Archive = 1,
    /// A message request turned down.
    Ignore = 2,
}

/// The web client's remove-thread task (`LSTaskSerializerRemoveThread`).
#[derive(Serialize)]
struct RemoveThread<'a> {
    thread_key: i64,
    remove_type: i64,
    sync_group: i64,
    offline_threading_id: &'a str,
}

/// A task that names a thread only (`unarchive_thread`).
#[derive(Serialize)]
struct ThreadTask {
    thread_id: i64,
    sync_group: i64,
}

#[derive(Serialize)]
struct MuteThread {
    thread_key: i64,
    mailbox_type: i64,
    mute_expire_time_ms: i64,
    sync_group: i64,
}

#[derive(Serialize)]
struct MarkThreadUnread {
    thread_key: i64,
    last_read_watermark_timestamp_ms: i64,
    sync_group: i64,
}

/// The typing indicator's fire-and-forget task (`LSSendTypingIndicator`).
#[derive(Serialize)]
struct Typing {
    thread_key: i64,
    is_group_thread: bool,
    is_typing: bool,
    attribution: i64,
    sync_group: i64,
    thread_type: i64,
}

#[derive(Serialize)]
struct EditMessage<'a> {
    message_id: &'a str,
    text: &'a str,
}

#[derive(Serialize)]
struct UnsendMessage<'a> {
    message_id: &'a str,
    thread_key: i64,
    sync_group: i64,
}

#[derive(Serialize)]
struct AcceptRequest {
    thread_key: i64,
    sync_group: i64,
}

#[derive(Serialize)]
struct RemoveParticipant {
    thread_id: i64,
    contact_id: i64,
    sync_group: i64,
}

/// How long a task's answer may take.
const TASK_WAIT: Duration = Duration::from_secs(15);

/// How often, and how long after sending, Messenger lets a message be
/// edited (the web client's own checks, `LSOptimisticEditMessage`).
const EDITS: i64 = 5;
const EDIT_WINDOW_MS: i64 = 15 * 60 * 1000;

/// How long the server may take to send a sent message back.
const SENT_WAIT: Duration = Duration::from_secs(20);

/// How long the chat list waits for the encrypted chats after the mailbox;
/// later ones join it as they come.
const ENCRYPTED_WAIT: Duration = Duration::from_secs(10);

/// How many chats the server told of, for the log.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    /// Chats in the list, the encrypted ones too.
    pub listed: usize,
    pub encrypted: usize,
    /// Threads not in the list: requests, spam, other folders, and encrypted
    /// ones without an address.
    pub left_out: usize,
    /// Whether the encrypted chats have been heard of at all.
    pub encrypted_synced: bool,
}

impl Mailbox {
    /// Connects the gateway socket and syncs the mailbox: from its start
    /// with an empty `shelf` (it lives in memory only, so a new start of the
    /// app has one), else from where the last connection left it. What came
    /// between the two is then told as events.
    pub async fn start(
        http: &Http,
        page: &PageConfig,
        gateway: &url::Url,
        device_id: &str,
        shelf: &Shelf,
        events: mpsc::UnboundedSender<Event>,
    ) -> Result<Self, Error> {
        let params = DgwParams {
            endpoint: gateway.clone(),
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
        let mailbox = Self {
            dgw,
            inner: shelf.0.clone(),
            changed: Arc::new(Notify::new()),
        };
        mailbox.lock().connected(page);
        let pumped = tokio::spawn(pump(mailbox.clone(), dgw_events, events));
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
                // What came right before it closed says why.
                let _ = tokio::time::timeout(Duration::from_secs(1), pumped).await;
                return Err(mailbox.lock().closed_early());
            }
            if tokio::time::timeout_at(deadline, notified).await.is_err() {
                mailbox.lock().cursors.clear();
                return Err(Error::Http("the mailbox did not sync in 30 s".to_owned()));
            }
        }
        // Most one-to-one chats are encrypted, and listed by their own
        // database. A chat list without them is better than none.
        let deadline = tokio::time::Instant::now() + ENCRYPTED_WAIT;
        loop {
            let notified = mailbox.changed.notified();
            if mailbox.lock().synced.contains(&DB_E2EE_METADATA) || mailbox.dgw.is_closed() {
                break;
            }
            if tokio::time::timeout_at(deadline, notified).await.is_err() {
                diag!("the encrypted chats' list has not come yet");
                break;
            }
        }
        mailbox.lock().closed_early = 0;
        half_open.done();
        Ok(mailbox)
    }

    /// How many chats there are, and how many are not listed.
    pub fn counts(&self) -> Counts {
        self.lock().counts()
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
        let stream = {
            let mut inner = self.lock();
            let stream = self.dgw.open(b"{}".to_vec());
            inner.streams.insert(stream, database);
            stream
        };
        self.dgw.send(stream, bytes);
    }

    /// The gateway took a stream, or not. A database going on from a cursor
    /// then stands as it is; the server says no more while nothing changed.
    /// One whose cursor is refused starts over.
    fn opened(&self, stream: u16, taken: bool) {
        let again = {
            let mut inner = self.lock();
            let Some(database) = inner.streams.remove(&stream) else {
                return;
            };
            if inner.resumed.is_none() {
                return;
            }
            if taken {
                inner.synced.insert(database);
                None
            } else {
                inner.cursors.remove(&database).map(|_| database)
            }
        };
        if let Some(database) = again {
            self.sync(database);
        }
    }

    /// The chats the mailbox knows, newest first.
    pub fn chats(&self) -> Vec<Chat> {
        self.lock().chats()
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

    /// The message as the server has it now: the addresses of its files
    /// expire, and an answer brings new ones for the messages around it too.
    pub async fn asked_anew(&self, message_id: &str) -> Option<Message> {
        let (thread_key, at, by) = {
            let inner = self.lock();
            let (thread_key, messages, key) = inner.messages.iter().find_map(|(thread, all)| {
                let key = all.keys().find(|(_, id)| id == message_id)?;
                Some((*thread, all, key.clone()))
            })?;
            // The server answers what is before a message: the next one
            // here, or a moment after the newest.
            let after = (
                std::ops::Bound::Excluded(key.clone()),
                std::ops::Bound::Unbounded,
            );
            let next = messages.range(after).next().map(|(next, _)| next.clone());
            let (at, by) = next.unwrap_or((key.0 + 1, key.1));
            (thread_key, at, by)
        };
        let notified = self.changed.notified();
        self.fetch_before(thread_key, at, &by);
        let _ = tokio::time::timeout(Duration::from_secs(15), notified).await;
        // Let the rest of the answer arrive.
        tokio::time::sleep(Duration::from_millis(500)).await;
        self.message(message_id)
    }

    /// Whether this account ever wrote in a thread, or anybody did: from the
    /// messages held, and a few older pages while they do not say. It marks
    /// nothing read.
    pub async fn talk(&self, thread_key: i64) -> Talked {
        for _ in 0..TALK_PAGES {
            let (talked, whole, oldest) = {
                let inner = self.lock();
                let (said, whole) = inner.said(thread_key);
                let held = inner.messages.get(&thread_key);
                let oldest = held.and_then(|held| held.keys().next().cloned());
                let oldest = oldest.or_else(|| {
                    let thread = inner.threads.get(&thread_key)?;
                    Some((thread.last_activity_ms + 1, String::new()))
                });
                (Talked::of(said, whole), whole, oldest)
            };
            let (false, Talk::Unknown, Some((at, id))) = (whole, talked.talk, oldest) else {
                return talked;
            };
            let notified = self.changed.notified();
            self.fetch_before(thread_key, at, &id);
            if tokio::time::timeout(Duration::from_secs(15), notified)
                .await
                .is_err()
            {
                break;
            }
            // Let the rest of the answer arrive.
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        let (said, whole) = self.lock().said(thread_key);
        Talked::of(said, whole)
    }

    /// What is held of who wrote in a thread, without asking; `None` where
    /// the account has no such thread.
    pub fn said(&self, thread_key: i64) -> Option<(Vec<Said>, bool)> {
        let inner = self.lock();
        inner
            .threads
            .contains_key(&thread_key)
            .then(|| inner.said(thread_key))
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

    /// Sends a text, and answers the message as the server has it.
    pub async fn send_text(
        &self,
        thread_key: i64,
        text: &str,
        reply_to: Option<&str>,
    ) -> Result<Message, Error> {
        let otid = new_otid();
        let (request, bytes) = {
            let mut inner = self.lock();
            let requests = inner
                .requests
                .as_mut()
                .ok_or_else(|| Error::Protocol("the mailbox is not open yet".to_owned()))?;
            let task = requests.task(
                "46",
                &thread_key.to_string(),
                &SendText {
                    thread_id: thread_key,
                    otid: &otid,
                    source: 0,
                    send_type: 1,
                    sync_group: 1,
                    text,
                    initiating_source: 1,
                    skip_url_preview_gen: 0,
                    reply_metadata: reply_to.map(|id| ReplyMetadata {
                        reply_source_id: id,
                        reply_source_type: 1,
                        reply_type: 0,
                    }),
                },
            );
            let (request, bytes) = requests.tasks(&[task]);
            inner.sends.insert(request, None);
            (request, bytes)
        };
        let stream = self.dgw.open(b"{}".to_vec());
        self.dgw.send(stream, bytes);
        let sent = async {
            loop {
                let notified = self.changed.notified();
                tokio::pin!(notified);
                notified.as_mut().enable();
                {
                    let inner = self.lock();
                    if let Some(message) = inner.sent(thread_key, &otid) {
                        return Ok(message);
                    }
                    if let Some(Some(why)) = inner.sends.get(&request) {
                        return Err(Error::Refused(why));
                    }
                }
                notified.await;
            }
        };
        // Not tried again: the server may have it all the same.
        let sent = tokio::time::timeout(SENT_WAIT, sent).await;
        self.lock().sends.remove(&request);
        sent.unwrap_or_else(|_| {
            Err(Error::Protocol(
                "Messenger did not say that it has the message".to_owned(),
            ))
        })
    }

    /// Tells the server that a thread was read up to the newest of these
    /// messages; the thread's unread count here falls at once.
    pub fn mark_read(&self, thread_key: i64, message_ids: &[String]) {
        let bytes = {
            let mut inner = self.lock();
            let Some(up_to_ms) = inner.read_up_to(thread_key, message_ids) else {
                return;
            };
            let Some(requests) = inner.requests.as_mut() else {
                return;
            };
            let task = requests.task(
                "21",
                &thread_key.to_string(),
                &MarkThreadRead {
                    thread_id: thread_key,
                    last_read_watermark_ts: up_to_ms,
                    sync_group: 1,
                },
            );
            requests.tasks(&[task]).1
        };
        let stream = self.dgw.open(b"{}".to_vec());
        self.dgw.send(stream, bytes);
    }

    /// The thread a chat of the list is: a mailbox chat's own, or the
    /// thread an encrypted chat has in the encrypted chats' metadata, which
    /// the same tasks act on.
    pub fn thread_of(&self, chat: &ChatId) -> Option<i64> {
        if let Some(key) = chat.thread_key() {
            return Some(key);
        }
        let (other, kind) = match chat.encrypted_user() {
            Some(user) => (user, Thread::ENCRYPTED_DIALOG),
            None => (chat.0.strip_prefix("eg:")?, Thread::ENCRYPTED_GROUP),
        };
        let other: i64 = other.parse().ok()?;
        let inner = self.lock();
        inner
            .threads
            .values()
            .filter(|thread| thread.thread_type == kind)
            .find(|thread| inner.encrypted_chat(thread) == Some(other))
            .map(|thread| thread.thread_key)
    }

    /// Runs one task and waits for the server's answer to it.
    async fn run(&self, label: &str, queue: &str, payload: &impl Serialize) -> Result<(), Error> {
        let (request, bytes) = {
            let mut inner = self.lock();
            let requests = inner
                .requests
                .as_mut()
                .ok_or_else(|| Error::Protocol("the mailbox is not open yet".to_owned()))?;
            let task = requests.task(label, queue, payload);
            let (request, bytes) = requests.tasks(&[task]);
            inner.tasks.insert(request, false);
            (request, bytes)
        };
        let stream = self.dgw.open(b"{}".to_vec());
        self.dgw.send(stream, bytes);
        let answered = async {
            loop {
                let notified = self.changed.notified();
                tokio::pin!(notified);
                notified.as_mut().enable();
                if self.lock().tasks.get(&request) == Some(&true) || self.dgw.is_closed() {
                    return;
                }
                notified.await;
            }
        };
        let answered = tokio::time::timeout(TASK_WAIT, answered).await.is_ok();
        let done = self.lock().tasks.remove(&request) == Some(true);
        if done {
            Ok(())
        } else if answered {
            Err(Error::Http("the connection to Messenger closed".to_owned()))
        } else {
            Err(Error::Protocol("Messenger did not answer".to_owned()))
        }
    }

    /// The sync group of a thread's tasks: the encrypted chats' metadata
    /// for an encrypted one, else the mailbox.
    fn sync_group(&self, thread_key: i64) -> i64 {
        match self.lock().threads.get(&thread_key) {
            Some(thread) if thread.is_encrypted() => DB_E2EE_METADATA,
            _ => DB_MAILBOX,
        }
    }

    /// Deletes a thread from this account's list, archives it, or turns a
    /// message request down (the web client's remove-thread task); the
    /// list here follows at once.
    pub async fn remove_thread(&self, thread_key: i64, how: Remove) -> Result<(), Error> {
        let sync_group = self.sync_group(thread_key);
        self.run(
            "146",
            &thread_key.to_string(),
            &RemoveThread {
                thread_key,
                remove_type: how as i64,
                sync_group,
                offline_threading_id: "",
            },
        )
        .await?;
        let mut inner = self.lock();
        match how {
            Remove::Archive => {
                if let Some(thread) = inner.threads.get_mut(&thread_key) {
                    thread.folder = Some("archived".to_owned());
                }
            }
            Remove::Delete | Remove::Ignore => inner.forget_thread(thread_key),
        }
        Ok(())
    }

    /// Brings an archived thread back to the inbox.
    pub async fn unarchive(&self, thread_key: i64) -> Result<(), Error> {
        let sync_group = self.sync_group(thread_key);
        self.run(
            "242",
            "unarchive_thread",
            &ThreadTask {
                thread_id: thread_key,
                sync_group,
            },
        )
        .await?;
        if let Some(thread) = self.lock().threads.get_mut(&thread_key) {
            thread.folder = Some("inbox".to_owned());
        }
        Ok(())
    }

    /// Mutes a thread's notifications until this time (ms), for good with
    /// -1, or unmutes it with 0.
    pub async fn mute(&self, thread_key: i64, until_ms: i64) -> Result<(), Error> {
        let sync_group = self.sync_group(thread_key);
        self.run(
            "144",
            &thread_key.to_string(),
            &MuteThread {
                thread_key,
                mailbox_type: 0,
                mute_expire_time_ms: until_ms,
                sync_group,
            },
        )
        .await?;
        if let Some(thread) = self.lock().threads.get_mut(&thread_key) {
            thread.mute_expire_ms = until_ms;
        }
        Ok(())
    }

    /// Marks a thread unread ("Mark as unread"): read up to just before its
    /// newest message.
    pub async fn mark_unread(&self, thread_key: i64) -> Result<(), Error> {
        let sync_group = self.sync_group(thread_key);
        let watermark = {
            let inner = self.lock();
            let newest = inner
                .messages
                .get(&thread_key)
                .and_then(|messages| messages.keys().next_back())
                .map(|(at, _)| *at);
            let thread = inner
                .threads
                .get(&thread_key)
                .ok_or_else(|| Error::Protocol(format!("no thread {thread_key}")))?;
            newest.unwrap_or(thread.last_activity_ms) - 1
        };
        self.run(
            "49",
            &thread_key.to_string(),
            &MarkThreadUnread {
                thread_key,
                last_read_watermark_timestamp_ms: watermark,
                sync_group,
            },
        )
        .await?;
        let mut inner = self.lock();
        inner.marked_unread.insert(thread_key);
        if let Some(thread) = inner.threads.get_mut(&thread_key) {
            thread.last_read_ms = watermark;
            thread.unread_count = Some(thread.unread_count.unwrap_or(0).max(1));
        }
        Ok(())
    }

    /// Marks a whole thread read, up to its newest message.
    pub async fn mark_all_read(&self, thread_key: i64) -> Result<(), Error> {
        let sync_group = self.sync_group(thread_key);
        let up_to = {
            let inner = self.lock();
            let newest = inner
                .messages
                .get(&thread_key)
                .and_then(|messages| messages.keys().next_back())
                .map(|(at, _)| *at);
            let thread = inner
                .threads
                .get(&thread_key)
                .ok_or_else(|| Error::Protocol(format!("no thread {thread_key}")))?;
            newest.unwrap_or(0).max(thread.last_activity_ms)
        };
        self.run(
            "21",
            &thread_key.to_string(),
            &MarkThreadRead {
                thread_id: thread_key,
                last_read_watermark_ts: up_to,
                sync_group,
            },
        )
        .await?;
        self.unmark(thread_key);
        if let Some(thread) = self.lock().threads.get_mut(&thread_key) {
            thread.last_read_ms = thread.last_read_ms.max(up_to);
            thread.unread_count = Some(0);
        }
        Ok(())
    }

    /// The thread is read here: no longer marked unread.
    pub fn unmark(&self, thread_key: i64) {
        self.lock().marked_unread.remove(&thread_key);
    }

    /// Tells the thread this account is typing, or stopped. Nothing waits
    /// for an answer: the server gives none.
    pub fn typing(&self, thread_key: i64, typing: bool) -> Result<(), Error> {
        let bytes = {
            let mut inner = self.lock();
            let thread = inner
                .threads
                .get(&thread_key)
                .ok_or_else(|| Error::Protocol(format!("no thread {thread_key}")))?;
            let payload = Typing {
                thread_key,
                is_group_thread: thread.thread_type != 1,
                is_typing: typing,
                attribution: 0,
                sync_group: if thread.is_encrypted() {
                    DB_E2EE_METADATA
                } else {
                    DB_MAILBOX
                },
                thread_type: thread.thread_type,
            };
            let requests = inner
                .requests
                .as_mut()
                .ok_or_else(|| Error::Protocol("the mailbox is not open yet".to_owned()))?;
            requests.fire_and_forget("3", &payload).1
        };
        let stream = self.dgw.open(b"{}".to_vec());
        self.dgw.send(stream, bytes);
        Ok(())
    }

    /// Replaces the text of one of this account's messages. Messenger takes
    /// five edits within fifteen minutes of the sending.
    pub async fn edit(&self, message_id: &str, text: &str) -> Result<Message, Error> {
        let row = {
            let inner = self.lock();
            let row = inner
                .messages
                .values()
                .flat_map(|m| m.values())
                .find(|m| m.message_id == message_id)
                .cloned()
                .ok_or_else(|| Error::Protocol(format!("no message {message_id}")))?;
            if row.sender_id != inner.me {
                return Err(Error::Refused("Only your own messages can be edited"));
            }
            row
        };
        let now = crate::meta::cookies::unix_now() * 1000;
        if row.edit_count >= EDITS || now > row.timestamp_ms + EDIT_WINDOW_MS {
            return Err(Error::Refused(
                "Messenger edits a message five times, within 15 minutes of sending it",
            ));
        }
        self.run("742", "edit_message", &EditMessage { message_id, text })
            .await?;
        let mut inner = self.lock();
        let mut edited = None;
        if let Some(thread) = inner.messages.get_mut(&row.thread_key) {
            if let Some(message) = thread.values_mut().find(|m| m.message_id == message_id) {
                message.text = Some(text.to_owned());
                message.edit_count = message.edit_count.max(row.edit_count + 1);
                edited = Some(message.clone());
            }
        }
        Ok(inner.message(&edited.unwrap_or(row)))
    }

    /// Unsends one of this account's messages, for everyone.
    pub async fn unsend(&self, thread_key: i64, message_id: &str) -> Result<(), Error> {
        let sync_group = self.sync_group(thread_key);
        self.run(
            "33",
            "unsend_message",
            &UnsendMessage {
                message_id,
                thread_key,
                sync_group,
            },
        )
        .await?;
        if let Some(thread) = self.lock().messages.get_mut(&thread_key) {
            if let Some(message) = thread.values_mut().find(|m| m.message_id == message_id) {
                message.is_unsent = true;
                message.text = None;
            }
        }
        Ok(())
    }

    /// Accepts a message request: the thread moves to the inbox.
    pub async fn accept_request(&self, thread_key: i64) -> Result<(), Error> {
        let sync_group = self.sync_group(thread_key);
        self.run(
            "66",
            "message_request",
            &AcceptRequest {
                thread_key,
                sync_group,
            },
        )
        .await?;
        if let Some(thread) = self.lock().threads.get_mut(&thread_key) {
            thread.folder = Some("inbox".to_owned());
        }
        Ok(())
    }

    /// The threads among the message requests, newest first.
    pub fn requests(&self) -> Vec<Chat> {
        let inner = self.lock();
        let mut chats: Vec<Chat> = inner
            .threads
            .values()
            .filter(|thread| is_request(thread))
            .filter_map(|thread| inner.chat(thread))
            .collect();
        chats.sort_by_key(|c| std::cmp::Reverse(c.last_activity_ms));
        chats
    }

    /// Takes this account out of a group: it leaves it.
    pub async fn leave_group(&self, thread_key: i64) -> Result<(), Error> {
        let (sync_group, me) = (self.sync_group(thread_key), self.lock().me);
        self.run(
            "140",
            "remove_participant_v2",
            &RemoveParticipant {
                thread_id: thread_key,
                contact_id: me,
                sync_group,
            },
        )
        .await?;
        self.lock().forget_thread(thread_key);
        Ok(())
    }

    pub fn close(&self) {
        self.dgw.close();
    }

    /// A person's name, when the mailbox knows them.
    pub fn contact_name(&self, user_id: &str) -> Option<String> {
        let id: i64 = user_id.parse().ok()?;
        self.lock().name_of(id)
    }

    /// Asks the server who someone is, whom none of its chats told of; the
    /// mailbox knows their name after it.
    pub async fn ask_contact(&self, user_id: &str) -> Result<(), Error> {
        let contact_id = user_id
            .parse()
            .map_err(|_| Error::Protocol("not a person's number".to_owned()))?;
        self.run("207", "cpq_v2", &AskContact { contact_id }).await
    }

    /// Who is in a chat: their ids, names and pictures.
    pub fn members(&self, chat: &ChatId) -> Vec<Member> {
        let Some(thread) = self.thread_of(chat) else {
            return Vec::new();
        };
        self.lock().members(thread)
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

/// Pages of older messages asked for to find out what was said in a chat.
const TALK_PAGES: usize = 3;

/// A text without the characters of Unicode's private-use areas, which only
/// Messenger's own font draws and others show as an empty square. The one of
/// its Like button is a thumb.
fn readable(text: &str) -> String {
    const LIKE: char = '\u{f0000}';
    text.chars()
        .filter_map(|one| match one {
            LIKE => Some('👍'),
            '\u{e000}'..='\u{f8ff}' | '\u{f0000}'..='\u{ffffd}' | '\u{100000}'..='\u{10fffd}' => {
                None
            }
            one => Some(one),
        })
        .collect()
}

/// Threads the page lists: the inbox and the archive, not message
/// requests or spam.
fn shown(thread: &Thread) -> bool {
    matches!(
        thread.folder.as_deref(),
        Some("inbox") | Some("archived") | None
    )
}

/// Threads among the message requests: Messenger's "pending" folder, and
/// "other" for those it filtered.
fn is_request(thread: &Thread) -> bool {
    matches!(thread.folder.as_deref(), Some("pending") | Some("other"))
}

impl Inner {
    /// Forgets a thread that left this account's list.
    fn forget_thread(&mut self, thread_key: i64) {
        self.threads.remove(&thread_key);
        self.messages.remove(&thread_key);
        self.encrypted.remove(&thread_key);
        self.participants.remove(&thread_key);
        self.has_more_before.remove(&thread_key);
    }

    /// A new gateway socket is open for `page`.
    fn connected(&mut self, page: &PageConfig) {
        self.me = page.user_id.parse().unwrap_or(0);
        self.requests.get_or_insert_with(|| {
            Requests::new(page.app_id.clone(), page.ls_version, page.locale.clone())
        });
        self.pending_syncs.clear();
        self.streams.clear();
        self.synced.clear();
        self.refused = None;
        self.resumed = self.cursors.contains_key(&DB_MAILBOX).then(|| {
            let newest = self.messages.values().filter_map(|m| m.keys().next_back());
            newest.map(|(at, _)| *at).max().unwrap_or(0)
        });
    }

    /// Why a connection that closed before the mailbox synced did so. One
    /// that went on from the cursors and does it again starts over.
    fn closed_early(&mut self) -> Error {
        if let Some(reason) = self.refused.take() {
            return Error::LoggedOut(reason);
        }
        self.closed_early += 1;
        if self.closed_early > 1 {
            self.cursors.clear();
        }
        Error::Http("the gateway closed before the mailbox synced".to_owned())
    }

    fn name_of(&self, id: i64) -> Option<String> {
        self.contacts.get(&id).and_then(|c| c.name.clone())
    }

    fn chats(&self) -> Vec<Chat> {
        let mut chats: Vec<Chat> = self
            .threads
            .values()
            .filter(|t| shown(t))
            .filter_map(|t| self.chat(t))
            .collect();
        chats.sort_by_key(|c| std::cmp::Reverse(c.last_activity_ms));
        chats
    }

    fn counts(&self) -> Counts {
        let chats = self.chats();
        let encrypted = chats
            .iter()
            .filter(|c| c.id.transport() == Transport::Encrypted)
            .count();
        Counts {
            listed: chats.len(),
            encrypted,
            left_out: self.threads.len() - chats.len(),
            encrypted_synced: self.synced.contains(&DB_E2EE_METADATA),
        }
    }

    fn members(&self, thread_key: i64) -> Vec<Member> {
        let people = self.participants.get(&thread_key).into_iter().flatten();
        let member = |id: &i64| Member {
            id: id.to_string(),
            name: self.name_of(*id),
            picture: self
                .contacts
                .get(id)
                .and_then(|contact| contact.picture_url.clone()),
        };
        people.map(member).collect()
    }

    /// The other person's id of an encrypted dialog, or an encrypted group's.
    fn encrypted_chat(&self, thread: &Thread) -> Option<i64> {
        let known = self.encrypted.get(&thread.thread_key).copied();
        if known.is_some() || thread.thread_type != Thread::ENCRYPTED_DIALOG {
            return known;
        }
        let mut others = self
            .participants
            .get(&thread.thread_key)?
            .iter()
            .filter(|id| **id != self.me);
        others.next().copied().filter(|_| others.next().is_none())
    }

    /// A thread's row of the chat list; none for an encrypted one whose
    /// address the server has not said.
    fn chat(&self, thread: &Thread) -> Option<Chat> {
        let (id, kind, peer) = if thread.is_encrypted() {
            let chat = self.encrypted_chat(thread)?;
            if thread.thread_type == Thread::ENCRYPTED_DIALOG {
                let id = ChatId::encrypted_dialog(&chat.to_string());
                (id, ChatKind::Dialog, chat)
            } else {
                let id = ChatId::encrypted_group(&chat.to_string());
                (id, ChatKind::Group, chat)
            }
        } else {
            let kind = match thread.thread_type {
                1 => ChatKind::Dialog,
                _ => ChatKind::Group,
            };
            (ChatId::mailbox(thread.thread_key), kind, thread.thread_key)
        };
        let title = thread.name.clone().unwrap_or_else(|| match kind {
            ChatKind::Dialog => self.name_of(peer).unwrap_or_else(|| peer.to_string()),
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
                if names.is_empty() {
                    "Group".to_owned()
                } else {
                    names.join(", ")
                }
            }
        });
        let newest = self
            .messages
            .get(&thread.thread_key)
            .and_then(|messages| messages.values().next_back());
        let (snippet, label) = self.snippet(thread, newest);
        let unread = thread.unread_count.unwrap_or_else(|| {
            i64::from(thread.last_activity_ms > thread.last_read_ms && thread.last_read_ms >= 0)
        });
        Some(Chat {
            id,
            kind,
            title,
            // A dialog has the person's.
            picture_url: thread.picture_url.clone().or_else(|| {
                let person = self.contacts.get(&peer)?;
                (kind == ChatKind::Dialog)
                    .then(|| person.picture_url.clone())
                    .flatten()
            }),
            last_activity_ms: thread.last_activity_ms,
            snippet,
            label,
            service_line: newest.map_or(thread.snippet_is_admin, |row| self.is_line(row)),
            shared: newest.is_some_and(|row| row.sender_id != self.me && self.is_shared(row)),
            unread,
            muted: thread.mute_expire_ms != 0,
            peer_id: (kind == ChatKind::Dialog).then(|| peer.to_string()),
            last_outgoing: thread.snippet_sender == Some(self.me),
            last_by: thread
                .snippet_sender
                .and_then(|sender| self.contacts.get(&sender)?.name.clone())
                .unwrap_or_default(),
            last_by_id: thread
                .snippet_sender
                .map(|sender| sender.to_string())
                .unwrap_or_default(),
            archived: thread.folder.as_deref() == Some("archived"),
            marked_unread: self.marked_unread.contains(&thread.thread_key),
        })
    }

    /// What the row says of the newest message, and whether that is this
    /// app's own word: what is left of a snippet without the characters only
    /// Messenger's font has, or what the message holds.
    fn snippet(&self, thread: &Thread, newest: Option<&MessageRow>) -> (String, bool) {
        let given = thread.snippet.clone().unwrap_or_default();
        let shown = readable(&given);
        if !shown.is_empty() || given.is_empty() {
            return (shown, false);
        }
        let kind = newest
            .and_then(|row| {
                self.attachments
                    .get(&row.message_id)?
                    .iter()
                    .find_map(media)
            })
            .map(|media| media.kind);
        let word = match kind {
            Some(MediaKind::Photo) => "Photo",
            Some(MediaKind::Video) => "Video",
            Some(MediaKind::Animation) => "GIF",
            Some(MediaKind::Sticker) => "Sticker",
            Some(MediaKind::Voice) => "Voice message",
            Some(MediaKind::Audio) => "Audio",
            Some(MediaKind::Document) => "File",
            None if newest.is_some_and(|row| self.is_shared(row)) => "Shared post",
            None => "New message",
        };
        (word.to_owned(), true)
    }

    /// Whether a message is only Messenger's own line. One with something
    /// attached is more than that: a call with its button.
    fn is_line(&self, row: &MessageRow) -> bool {
        row.is_admin_message && !self.attachments.contains_key(&row.message_id)
    }

    /// Whether a message only passes something on: a card with an address (a
    /// post, a reel, a story, a link) or another chat's message, without a
    /// word of the sender's own. A card without one may be anything.
    fn is_shared(&self, row: &MessageRow) -> bool {
        let text = readable(row.text.as_deref().unwrap_or_default());
        let attachments = self.attachments.get(&row.message_id);
        let card = attachments
            .into_iter()
            .flatten()
            .any(|one| one.kind == AttachmentType::Other && one.url.is_some());
        !row.is_admin_message
            && !row.is_unsent
            && (row.is_forwarded
                || (card && text.trim().is_empty())
                || crm_chat_core::only_links(&text))
    }

    /// Everything known of who wrote in a thread, newest first, and whether that is all
    /// there ever was.
    fn said(&self, thread_key: i64) -> (Vec<Said>, bool) {
        let rows = self.messages.get(&thread_key);
        let said = rows
            .into_iter()
            .flat_map(|rows| rows.values().rev())
            .map(|row| {
                let reacted = self.reactions.get(&row.message_id);
                if self.is_line(row) {
                    Said::Service
                } else if row.sender_id == self.me
                    || reacted.is_some_and(|by| by.contains_key(&self.me))
                {
                    Said::Ours
                } else if self.is_shared(row) {
                    Said::Shared
                } else {
                    Said::Theirs
                }
            });
        let whole = self.has_more_before.get(&thread_key) == Some(&false);
        (said.collect(), whole)
    }

    /// The message this device sent under a number of its own, once the
    /// server has sent it back.
    fn sent(&self, thread_key: i64, otid: &str) -> Option<Message> {
        self.messages
            .get(&thread_key)?
            .values()
            .rev()
            .find(|row| row.offline_threading_id.as_deref() == Some(otid))
            .map(|row| self.message(row))
    }

    /// The server's answer to a request, by the names of its calls. A
    /// refused text is not sent back: this is the only word on it.
    fn send_answered<'a>(&mut self, request: u64, calls: impl Iterator<Item = &'a str> + Clone) {
        let Some(refused) = self.sends.get_mut(&request) else {
            return;
        };
        let has = |name| calls.clone().any(|call| call == name);
        if has("markOptimisticMessageFailed") {
            *refused = Some(if has("cutoverHandleInvalidSendToOpen") {
                "Messenger moved this chat to an end-to-end encrypted one. Write to the person there"
            } else {
                "Messenger did not take the message"
            });
        }
    }

    /// Marks a thread read up to the newest of these messages, and gives
    /// that message's time. `None`: none of them is known here.
    fn read_up_to(&mut self, thread_key: i64, message_ids: &[String]) -> Option<i64> {
        let messages = self.messages.get(&thread_key)?;
        let up_to = messages
            .keys()
            .rev()
            .find(|(_, id)| message_ids.contains(id))
            .map(|(timestamp_ms, _)| *timestamp_ms)?;
        // Read here up to an older message: the newer ones still count.
        let left = messages
            .iter()
            .filter(|((timestamp_ms, _), row)| *timestamp_ms > up_to && row.sender_id != self.me)
            .count();
        self.marked_unread.remove(&thread_key);
        let thread = self.threads.get_mut(&thread_key)?;
        thread.last_read_ms = thread.last_read_ms.max(up_to);
        thread.unread_count = Some(i64::try_from(left).unwrap_or(i64::MAX));
        Some(up_to)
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
            text: readable(row.text.as_deref().unwrap_or_default()),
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
            shared: self.is_shared(row),
            unreadable: false,
            location: None,
            contacts: Vec::new(),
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
    /// `listed` once a chat list has been given out: a chat that comes or
    /// changes after that is an event, whatever it came with.
    fn apply(&mut self, rows: Vec<Row>, live: bool, listed: bool) -> Vec<Event> {
        let mut events = Vec::new();
        let mut changed = BTreeSet::new();
        let mut new_messages = Vec::new();
        for row in rows {
            match row {
                Row::Thread(mut thread) => {
                    changed.insert(thread.thread_key);
                    if thread.is_encrypted() {
                        // An update of the row leaves out what it keeps.
                        if let Some(old) = self.threads.remove(&thread.thread_key) {
                            thread.name = thread.name.or(old.name);
                            thread.picture_url = thread.picture_url.or(old.picture_url);
                        }
                    }
                    self.threads.insert(thread.thread_key, thread);
                }
                Row::EncryptedChat { thread_key, chat } => {
                    self.encrypted.insert(thread_key, chat);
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
                Row::ParticipantGone {
                    thread_key,
                    contact_id,
                } => {
                    if let Some(people) = self.participants.get_mut(&thread_key) {
                        people.remove(&contact_id);
                    }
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
                    let missed = self.resumed.is_none_or(|at| message.timestamp_ms > at);
                    if live && !known && message.timestamp_ms >= newest && missed {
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
                Row::Typing {
                    thread_key,
                    contact_id,
                    typing,
                } => {
                    if live && contact_id != self.me {
                        events.push(Event::Typing {
                            chat_id: ChatId::mailbox(thread_key),
                            sender_id: contact_id.to_string(),
                            typing,
                        });
                    }
                }
                Row::ThreadRead {
                    thread_key,
                    watermark_ms,
                } => {
                    self.marked_unread.remove(&thread_key);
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
        if listed {
            // Told once every row is in: who the chat is with may follow it.
            let chats = changed
                .iter()
                .filter_map(|key| self.threads.get(key))
                .filter(|thread| shown(thread))
                .filter_map(|thread| self.chat(thread));
            events.extend(chats.map(|chat| Event::Chat { chat }));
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

/// A number for a message this device sends, as the web client makes them:
/// the time in milliseconds above 22 random bits.
fn new_otid() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |now| u64::try_from(now.as_millis()).unwrap_or_default());
    ((now << 22) | u64::from(rand::random::<u32>() >> 10)).to_string()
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
                        diag!("an answer was not read: {}", e.reason());
                        continue;
                    }
                };
                let rows = crate::ls::sp::rows(&calls);
                let out = {
                    let mut inner = mailbox.lock();
                    if let Some(id) = response.request_id {
                        inner.send_answered(id, calls.iter().map(|call| call.name.as_str()));
                        if let Some(answered) = inner.tasks.get_mut(&id) {
                            *answered = true;
                        }
                    }
                    let answered = response
                        .request_id
                        .and_then(|id| inner.pending_syncs.remove(&id));
                    // The answer to a sync that went on is what came
                    // meanwhile; to the first one, the list itself.
                    let resumed = inner.resumed.is_some();
                    let listed = resumed || inner.synced.contains(&DB_MAILBOX);
                    let out = inner.apply(rows, listed && (resumed || answered.is_none()), listed);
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
                let taken = params == br#"{"code":200}"#;
                mailbox.opened(stream, taken);
                mailbox.changed.notify_waiters();
                if !taken {
                    diag!("the gateway refused a stream");
                    tracing::warn!(
                        stream,
                        "gateway refused a stream: {}",
                        String::from_utf8_lossy(&params)
                    );
                }
            }
            DgwEvent::Ended { .. } => {}
            DgwEvent::Closed { reason, deauth } => {
                if deauth {
                    mailbox.lock().refused = Some(reason.clone());
                }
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

#[cfg(test)]
mod tests {
    use super::*;

    const ME: i64 = 9;
    const BOB: i64 = 7;

    /// A call: its name, how many arguments, and those that are set.
    type Named<'a> = (&'a str, usize, &'a [(usize, &'a str)]);

    fn program(calls: &[Named]) -> Vec<Row> {
        let calls: Vec<String> = calls
            .iter()
            .map(|(name, len, set)| {
                let mut args = vec!["[9]".to_owned(); *len];
                for (index, value) in *set {
                    args[*index] = match value.parse::<i64>() {
                        Ok(_) => format!(r#"[19,"{value}"]"#),
                        Err(_) => format!(r#""{value}""#),
                    };
                }
                format!(r#"[5,"{name}",{}]"#, args.join(","))
            })
            .collect();
        let text = format!(r#"{{"name":null,"step":[1,{}]}}"#, calls.join(","));
        crate::ls::sp::rows(&program::parse(&text).expect("a program"))
    }

    /// The two answers to a first sync of an account whose only chat is an
    /// encrypted dialog: calls and argument positions as the server sent
    /// them to a test account (2026-12-17), with made-up values.
    fn mailbox_answer() -> Vec<Row> {
        program(&[
            ("truncateTablesForSyncGroup", 1, &[(0, "1")]),
            ("updateThreadsRangesV2", 5, &[(0, "inbox"), (1, "0")]),
            ("upsertInboxThreadsRange", 5, &[(0, "1"), (1, "1")]),
        ])
    }

    fn encrypted_answer(kind: &str) -> Vec<Row> {
        program(&[
            ("hybridThreadDelete", 1, &[(0, "500")]),
            (
                "updateOrInsertThread",
                113,
                &[
                    (0, "1700000002000"),
                    (1, "1700000001000"),
                    (7, "500"),
                    (9, kind),
                    (10, "inbox"),
                    (14, "0"),
                    (21, "9"),
                    (83, "95"),
                ],
            ),
            ("addParticipantIdToGroupThread", 15, &[(0, "500"), (1, "9")]),
            ("addParticipantIdToGroupThread", 15, &[(0, "500"), (1, "7")]),
            (
                "verifyContactRowExists",
                20,
                &[(0, "7"), (1, "1"), (3, "Bob Test")],
            ),
            (
                "verifyHybridThreadExists",
                13,
                &[(0, "500"), (1, "7"), (2, kind)],
            ),
            (
                "updateThreadAuthorityAndMappingWithOTIDFromJID",
                2,
                &[(0, "7"), (1, "500")],
            ),
        ])
    }

    fn inner() -> Inner {
        Inner {
            me: ME,
            ..Inner::default()
        }
    }

    fn said_by(sender: i64, at: i64, text: &str) -> MessageRow {
        MessageRow {
            thread_key: 7,
            message_id: format!("m{at}"),
            timestamp_ms: at,
            sender_id: sender,
            text: (!text.is_empty()).then(|| text.to_owned()),
            ..MessageRow::default()
        }
    }

    /// A mailbox whose thread with Bob has these messages.
    fn holding(rows: impl IntoIterator<Item = MessageRow>, whole: bool) -> Inner {
        let mut inner = inner();
        let thread = Thread {
            thread_key: BOB,
            thread_type: 1,
            ..Thread::default()
        };
        inner.threads.insert(BOB, thread);
        let held = inner.messages.entry(BOB).or_default();
        for row in rows {
            held.insert((row.timestamp_ms, row.message_id.clone()), row);
        }
        inner.has_more_before.insert(BOB, !whole);
        inner
    }

    fn card(message_id: &str, url: Option<&str>) -> Attachment {
        Attachment {
            message_id: message_id.to_owned(),
            url: url.map(str::to_owned),
            ..Attachment::default()
        }
    }

    #[test]
    fn a_chat_with_only_messengers_line_is_known_by_its_flag() {
        let line = || MessageRow {
            is_admin_message: true,
            // Whoever accepted counts as its writer, in any language.
            ..said_by(ME, 1, "Ви тепер друзі")
        };
        let talked = |inner: &Inner| {
            let (said, whole) = inner.said(BOB);
            Talked::of(said, whole).talk
        };
        assert_eq!(talked(&holding([line()], true)), Talk::Service);
        assert_eq!(talked(&holding([line()], false)), Talk::Unknown);
        let wrote = [line(), said_by(BOB, 2, "You are now friends")];
        assert_eq!(talked(&holding(wrote, true)), Talk::Unanswered);
        let answered = [line(), said_by(BOB, 2, "hi"), said_by(ME, 3, "hello")];
        assert_eq!(talked(&holding(answered, false)), Talk::Answered);
        let mut liked = holding([said_by(BOB, 2, "hi")], true);
        let mine = BTreeMap::from([(ME, "👍".to_owned())]);
        liked.reactions.insert("m2".to_owned(), mine);
        assert_eq!(talked(&liked), Talk::Answered);
    }

    #[test]
    fn a_card_without_words_is_something_shared() {
        let shared = |row: MessageRow, url: Option<&str>| {
            let mut inner = holding([row.clone()], true);
            let id = row.message_id.clone();
            let attached = vec![card(&id, url)];
            inner.attachments.insert(id, attached);
            inner.is_shared(&row)
        };
        let post = Some("https://www.facebook.com/reel/1");
        assert!(shared(said_by(BOB, 1, ""), post));
        assert!(!shared(said_by(BOB, 1, "look at this"), post));
        // It may be anything.
        assert!(!shared(said_by(BOB, 1, ""), None));
        let sent_on = MessageRow {
            is_forwarded: true,
            ..said_by(BOB, 1, "another's words")
        };
        assert!(holding([], true).is_shared(&sent_on));
        assert!(holding([], true).is_shared(&said_by(BOB, 1, "https://example.com/a")));
        assert!(!holding([], true).is_shared(&said_by(BOB, 1, "hello")));
    }

    #[test]
    fn a_row_says_what_a_message_is_and_shows_no_empty_square() {
        assert_eq!(readable("\u{f0000}"), "👍");
        assert_eq!(readable("hi \u{e001}there"), "hi there");
        assert_eq!(readable("Привіт 👋"), "Привіт 👋");
        let mut inner = holding([said_by(BOB, 1, "")], true);
        let thread = Thread {
            snippet: Some("\u{e123}".to_owned()),
            ..inner.threads[&BOB].clone()
        };
        let newest = said_by(BOB, 1, "");
        let says = |inner: &Inner| inner.snippet(&thread, Some(&newest)).0;
        assert_eq!(says(&inner), "New message");
        let sticker = Attachment {
            kind: AttachmentType::Sticker,
            ..card("m1", Some("https://cdn.example/s"))
        };
        inner.attachments.insert("m1".to_owned(), vec![sticker]);
        assert_eq!(says(&inner), "Sticker");
        let post = card("m1", Some("https://www.facebook.com/1"));
        inner.attachments.insert("m1".to_owned(), vec![post]);
        assert_eq!(says(&inner), "Shared post");
    }

    #[test]
    fn who_is_in_a_group_follows_who_comes_and_goes() {
        let mut inner = inner();
        inner.apply(encrypted_answer("16"), false, false);
        let ids = |inner: &Inner| -> Vec<String> {
            let members = inner.members(500);
            members.into_iter().map(|member| member.id).collect()
        };
        assert_eq!(ids(&inner), ["7", "9"]);
        assert_eq!(inner.members(500)[0].name.as_deref(), Some("Bob Test"));
        let gone = (
            "removeParticipantFromThread",
            2,
            &[(0, "500"), (1, "7")][..],
        );
        inner.apply(program(&[gone]), false, true);
        assert_eq!(ids(&inner), ["9"]);
        assert!(inner.members(501).is_empty());
    }

    #[test]
    fn a_new_login_lists_the_encrypted_dialogs_it_has_no_messages_of() {
        let mut inner = inner();
        inner.apply(mailbox_answer(), false, false);
        assert!(inner.chats().is_empty());
        inner.synced.insert(DB_MAILBOX);
        // They come after the list was given out: an event each.
        let events = inner.apply(encrypted_answer("15"), false, true);
        let chats = inner.chats();
        assert_eq!(chats.len(), 1);
        let chat = &chats[0];
        assert_eq!(chat.id, ChatId::encrypted_dialog(&BOB.to_string()));
        assert_eq!(
            (chat.kind, chat.title.as_str()),
            (ChatKind::Dialog, "Bob Test")
        );
        assert_eq!(chat.last_activity_ms, 1_700_000_002_000);
        assert_eq!(events, [Event::Chat { chat: chat.clone() }]);
        assert_eq!((inner.counts().listed, inner.counts().encrypted), (1, 1));
        // Its newest message on this device joins the row, not a second one.
        let last = Message {
            id: "m1".into(),
            chat_id: chat.id.clone(),
            sender_id: BOB.to_string(),
            outgoing: false,
            timestamp_ms: 1_700_000_003_000,
            text: "hello".into(),
            media: Vec::new(),
            reply_to: None,
            reactions: Vec::new(),
            edited: false,
            deleted: false,
            service: false,
            unreadable: false,
            shared: false,
            location: None,
            contacts: Vec::new(),
        };
        let recent = crate::e2ee::history::Recent {
            chat: chat.id.clone(),
            last,
            unread: 1,
        };
        let list = crate::kept::chat_list(chats.clone(), vec![recent], |_| None);
        assert_eq!(list.len(), 1);
        assert_eq!(
            (list[0].title.as_str(), list[0].snippet.as_str()),
            ("Bob Test", "hello")
        );
        assert_eq!(list[0].last_activity_ms, 1_700_000_003_000);
        assert_eq!(list[0].unread, 1, "as this device counts it");
    }

    #[test]
    fn a_sent_message_is_known_by_its_own_number() {
        let otid = new_otid();
        assert_eq!(
            otid.parse::<u64>().map(|n| n >> 63),
            Ok(0),
            "a signed number"
        );
        let mut inner = inner();
        assert!(inner.sent(500, &otid).is_none());
        let row = MessageRow {
            thread_key: 500,
            message_id: "mid.1".into(),
            offline_threading_id: Some(otid.clone()),
            timestamp_ms: 10,
            sender_id: ME,
            text: Some("hi".into()),
            ..MessageRow::default()
        };
        inner.apply(vec![Row::Message(row)], true, true);
        let sent = inner.sent(500, &otid).expect("it came back");
        assert_eq!((sent.id.as_str(), sent.outgoing), ("mid.1", true));
        assert!(inner.sent(500, "1").is_none());
    }

    #[test]
    fn a_refused_text_says_why() {
        let mut inner = inner();
        inner.sends.insert(5, None);
        inner.sends.insert(6, None);
        inner.send_answered(4, ["markOptimisticMessageFailed"].into_iter());
        inner.send_answered(6, ["taskExists", "removeTask"].into_iter());
        assert!(inner.sends.values().all(Option::is_none));
        inner.send_answered(6, ["markOptimisticMessageFailed"].into_iter());
        assert_eq!(inner.sends[&6], Some("Messenger did not take the message"));
        // As the server answered on 2026-12-21.
        let moved = [
            "taskExists",
            "markOptimisticMessageFailed",
            "cutoverHandleInvalidSendToOpen",
            "removeTask",
        ];
        inner.send_answered(5, moved.into_iter());
        assert!(inner.sends[&5].is_some_and(|why| why.contains("end-to-end encrypted")));
    }

    #[test]
    fn reading_a_thread_counts_only_what_came_after() {
        let row = |id: &str, timestamp_ms, sender_id| {
            let row = MessageRow {
                thread_key: 500,
                message_id: id.into(),
                timestamp_ms,
                sender_id,
                ..MessageRow::default()
            };
            ((timestamp_ms, id.to_owned()), row)
        };
        let mut inner = inner();
        inner.threads.insert(
            500,
            Thread {
                thread_key: 500,
                thread_type: 1,
                last_activity_ms: 40,
                unread_count: Some(3),
                ..Thread::default()
            },
        );
        let rows = [
            row("a", 10, BOB),
            row("b", 20, BOB),
            row("c", 30, ME),
            row("d", 40, BOB),
        ];
        inner.messages.insert(500, rows.into_iter().collect());
        let unread = |inner: &Inner| inner.threads[&500].unread_count;
        assert_eq!(inner.read_up_to(500, &["z".into()]), None);
        assert_eq!(unread(&inner), Some(3), "nothing known was read");
        assert_eq!(inner.read_up_to(500, &["a".into(), "b".into()]), Some(20));
        assert_eq!(unread(&inner), Some(1), "one came after");
        assert_eq!(inner.read_up_to(500, &["d".into(), "a".into()]), Some(40));
        assert_eq!(unread(&inner), Some(0));
        assert_eq!(inner.threads[&500].last_read_ms, 40);
    }

    #[test]
    fn an_encrypted_group_is_listed_and_says_it_cannot_be_read() {
        let mut inner = inner();
        inner.apply(encrypted_answer("16"), false, false);
        let chats = inner.chats();
        assert_eq!(chats[0].id, ChatId::encrypted_group("7"));
        assert_eq!(chats[0].kind, ChatKind::Group);
        assert!(crate::kept::readable(&chats[0].id).is_err());
    }

    #[test]
    fn an_encrypted_thread_without_an_address_is_counted_not_listed() {
        let mut inner = inner();
        let thread = &[(7, "500"), (9, "15"), (10, "inbox")];
        inner.apply(
            program(&[("updateOrInsertThread", 113, thread)]),
            false,
            false,
        );
        assert!(inner.chats().is_empty());
        assert_eq!(inner.counts().left_out, 1);
    }
}
