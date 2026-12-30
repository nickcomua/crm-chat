//! [`MockNetwork`]: the world behind `crm_chat_network::Network`, with
//! every capability.

use std::collections::BTreeSet;
use std::io::{Seek, SeekFrom, Write};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU16, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use base64::Engine;
use crm_chat_core::{
    Account, Activity, AuthStep, BackupCheck, BackupMethod, BackupState, Chat, ChatKind,
    ChatPreview, ChatProfile, CommentThread, Connection, CustomEmoji, Destruct, DetailsFile,
    DetailsPeer, EmojiPack, ForumTopic, Forward, ForwardHow, ForwardTarget, FoundChat,
    FoundMessage, FoundPage, InviteInfo, Joined, LinkTarget, LiveEvent, Location, MediaKind,
    Membership, Message, MessageActions, MessageDetails, NewPoll, NoticeGroup, NoticeLevel,
    OwnStatus, PackEmoji, PeoplePage, Presence, PushAddress, SavedTopic, Schedule, SearchQuery,
    SendOptions, Sender, ServiceEvent, SharedCount, SharedKind, SharedPage, StatusKind,
    StickerItem, StickerPack, StickerSpec, TopicInfo, TopicKind, TopicPage, Translation, Upload,
};
use crm_chat_network::capabilities::*;
use crm_chat_network::paste::{self, Wanted};
use crm_chat_network::vocabulary as v;
use crm_chat_network::{
    notices, DialogKind, Error, Keys, LoginInput, LoginKind, LoginMethod, LoginPage, Network,
    PrivateReading, Result, WindowLogin,
};
use tokio::sync::Notify;

use crate::format;
use crate::poses;
use crate::samples;
use crate::world::{
    mid, name_of, notes_key, ChatData, Content, PollData, PushPayload, RequiredAction, State, Who,
    A, B,
};

/// The shared state of one mock: the world, and who waits on it.
pub(crate) struct Inner {
    pub state: Mutex<State>,
    /// Woken on every change, for `updates` and the control port's waits.
    pub changed: Notify,
    /// Counts the changes, for `news`.
    pub changes: AtomicU64,
    pub pose: crm_chat_core::Network,
    /// Where ghost mode is on, for a read mark that waits.
    pub ghosts: crm_chat_network::Ghosts,
    /// What it sends, as that network does.
    pub sendable: &'static [MediaKind],
    pub control_port: AtomicU16,
    pub shutdown: Notify,
}

/// The mock network: one in-memory world (A, B, "A elsewhere", C), kept as
/// JSON under its root. Cloning shares the world. See the crate
/// documentation.
#[derive(Clone)]
pub struct MockNetwork {
    pub(crate) inner: Arc<Inner>,
}

/// The mock's name, for logs and reports.
pub const NAME: &str = "mock";

/// How long a read mark waits for a lost network before it fails: 15 to 60 s
/// on the real ones.
const READ_WAITS: std::time::Duration = std::time::Duration::from_secs(15);

/// The FCM sender the mock says it sends from.
pub const MOCK_FCM_SENDER: &str = "mock";

const DIALOGS: &[DialogKind] = &[DialogKind::Plain, DialogKind::Encrypted];

/// Above this size a file's download and upload take a while and report
/// progress, as a real network's do: `TRANSFER_STEP` bytes every
/// `TRANSFER_TICK` (16 MiB a second), four steps at least, so the page's
/// ring shows on its way and a restart can come in the middle.
const PROGRESS_FROM: i64 = 1024 * 1024;
const TRANSFER_STEP: i64 = 4 * 1024 * 1024;
const TRANSFER_TICK: Duration = Duration::from_millis(250);
/// The most bytes `file` answers, as crates/telegram's `MAX_FILE_BYTES`:
/// past it the shell plays the file from `file_path`'s copy.
const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
/// How long a page of history takes when `first_message` goes back
/// through a chat, so the page's progress popup can be seen.
const HISTORY_TICK: Duration = Duration::from_millis(400);

/// How long a send takes to reach the network and be answered.
const ANSWERS_AFTER: Duration = Duration::from_millis(60);

fn without_scheme(url: &str) -> &str {
    let rest = url.strip_prefix("https://");
    rest.or_else(|| url.strip_prefix("http://")).unwrap_or(url)
}

fn bad(text: impl Into<String>) -> Error {
    Error::new(text)
}

impl MockNetwork {
    /// A pasted session of A's: `mock_session` (`ended`: one the network
    /// refuses) and `mock_user`, or for Discord a token whose first part is
    /// the session. The other cookies are dropped, as a real network's are.
    fn paste_login(&self, id: &str, keys: &Keys) -> Result<AuthStep> {
        let pose = self.inner.pose;
        let session = if pose == crm_chat_core::Network::Discord {
            let (token, _) = paste::token(keys, "discord.com")
                .ok_or_else(|| bad("This is not a Discord token."))?;
            token.split('.').next().unwrap_or_default().to_owned()
        } else {
            let wanted = Wanted {
                name: "The test network",
                page: "https://mock.example/".into(),
                site: "mock.example".into(),
                needed: &["mock_session", "mock_user"],
                also: &[],
                host_only: &[],
            };
            let login = wanted.login(keys)?;
            let session = login.cookies.iter().find(|c| c.name == "mock_session");
            session.map(|c| c.value.clone()).unwrap_or_default()
        };
        if session == "ended" {
            return Err(paste::refused("The test network"));
        }
        self.write(|state| {
            Ok(match state.finish_login(id) {
                AuthStep::Authorized { mut account } => {
                    account.network = pose;
                    AuthStep::Authorized { account }
                }
                other => other,
            })
        })
    }
}

impl MockNetwork {
    /// The mock whose world is kept under `root` (made if missing; an
    /// existing world is loaded, every session closed). It answers
    /// `crm_chat_core::Network::Telegram` as its network; see
    /// [`posing_as`](Self::posing_as).
    pub fn new(root: PathBuf) -> Self {
        Self::posing_as(root, crm_chat_core::Network::Telegram)
    }

    /// The mock answering `network` from [`Network::network`] and in its
    /// accounts: the page's model has no "mock" network, so the mock
    /// stands in for one.
    pub fn posing_as(root: PathBuf, network: crm_chat_core::Network) -> Self {
        let _ = std::fs::create_dir_all(&root);
        let state = State::load(&root, network);
        state.save();
        let mut sendable = poses::sendable(network);
        if matches!(
            network,
            crm_chat_core::Network::Telegram | crm_chat_core::Network::WhatsApp
        ) {
            sendable.push(MediaKind::Sticker);
        }
        // Once a process, or a test: never freed.
        let sendable: &'static [MediaKind] = Vec::leak(sendable);
        Self {
            inner: Arc::new(Inner {
                state: Mutex::new(state),
                changed: Notify::new(),
                changes: AtomicU64::new(1),
                pose: network,
                ghosts: crm_chat_network::Ghosts::default(),
                sendable,
                control_port: AtomicU16::new(0),
                shutdown: Notify::new(),
            }),
        }
    }

    /// A second mock beside another one, as another network: its world's
    /// account is `account`, for the page tells accounts apart by their ids.
    pub fn beside(root: PathBuf, network: crm_chat_core::Network, account: &str) -> Self {
        let known = root.join("world.json").exists();
        let mock = Self::posing_as(root, network);
        if !known {
            mock.reset(&crate::Setup {
                account: Some(account.to_owned()),
                ..crate::Setup::default()
            });
        }
        mock
    }

    /// Whether the network it poses as has the capability (`poses`).
    pub(crate) fn has(&self, name: &str) -> bool {
        poses::has(self.inner.pose, name)
    }

    /// The invite link of a chat, in the shape of the network it poses as.
    pub(crate) fn invite_to(&self, key: &str) -> String {
        let at = crate::manners::invites_at(self.inner.pose);
        format!("https://{at}mock-{key}")
    }

    pub(crate) fn lock(&self) -> MutexGuard<'_, State> {
        self.inner
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Looks at the world (after what is due happened).
    pub(crate) fn read<T>(&self, look: impl FnOnce(&State) -> T) -> T {
        let mut state = self.lock();
        if state.tick() {
            state.save();
            drop(state);
            self.after_change();
            state = self.lock();
        }
        look(&state)
    }

    /// Changes the world: saves it and wakes whoever waits.
    pub(crate) fn write<T>(&self, change: impl FnOnce(&mut State) -> Result<T>) -> Result<T> {
        let mut state = self.lock();
        state.tick();
        let answer = change(&mut state);
        // A heavy world is written when asked only (`crate::heavy`).
        if !state.world.heavy {
            state.save();
        }
        drop(state);
        self.after_change();
        answer
    }

    fn after_change(&self) {
        let deliveries = std::mem::take(&mut self.lock().rt.deliveries);
        if !deliveries.is_empty() {
            if let Ok(handle) = tokio::runtime::Handle::try_current() {
                for (endpoint, payload) in deliveries {
                    handle.spawn(async move {
                        let _ = crate::control::http_post(&endpoint, &payload).await;
                    });
                }
            }
        }
        // Sends the network answers in a moment.
        let going = std::mem::take(&mut self.lock().rt.going);
        if let (false, Ok(handle)) = (going.is_empty(), tokio::runtime::Handle::try_current()) {
            let network = self.clone();
            handle.spawn(async move {
                tokio::time::sleep(ANSWERS_AFTER).await;
                let _ = network.write(|state| {
                    for (account, key, id) in going {
                        state.finish_upload(&account, &key, id);
                    }
                    Ok(())
                });
            });
        }
        self.inner.changes.fetch_add(1, Ordering::SeqCst);
        self.inner.changed.notify_waiters();
    }

    /// A send from A's device: where the page hears of it before the answer
    /// (`Sends::tells_first`), the answer waits a moment, so it does.
    pub(crate) async fn send<T>(&self, change: impl FnOnce(&mut State) -> Result<T>) -> Result<T> {
        let slow = self.write(|state| Ok(state.rt.slow_sends.pop_front()))?;
        if let Some(slow) = slow {
            tokio::time::sleep(slow).await;
        }
        let answer = self.write(change);
        if crate::manners::Sends::of(self.inner.pose).tells_first() {
            tokio::time::sleep(ANSWERS_AFTER).await;
        }
        answer
    }

    /// The control port's address once [`start_control`](Self::start_control) ran.
    pub fn control_port(&self) -> Option<u16> {
        match self.inner.control_port.load(Ordering::SeqCst) {
            0 => None,
            port => Some(port),
        }
    }

    /// Starts the test-only control server on `127.0.0.1`: the port in
    /// `CRM_CHAT_MOCK_PORT`, or any free one. Prints `mock-network: control
    /// on 127.0.0.1:PORT` to stderr. Needs a tokio runtime.
    pub async fn start_control(&self) -> std::io::Result<SocketAddr> {
        let port = std::env::var("CRM_CHAT_MOCK_PORT")
            .ok()
            .and_then(|p| p.parse().ok())
            .unwrap_or(0);
        self.start_control_on(port).await
    }

    /// Starts the control server on `127.0.0.1:port` (0: any free port).
    pub async fn start_control_on(&self, port: u16) -> std::io::Result<SocketAddr> {
        let address = crate::control::serve(self.clone(), port).await?;
        self.inner
            .control_port
            .store(address.port(), Ordering::SeqCst);
        eprintln!("mock-network: control on {address}");
        Ok(address)
    }

    /// Waits until the control port's `/world/shutdown` is called.
    pub async fn shutdown_requested(&self) {
        self.inner.shutdown.notified().await;
    }

    /// B, the other person.
    pub fn peer_b(&self) -> crate::MockPeer {
        crate::MockPeer::new(self.clone(), B, "B")
    }

    /// A on another device ("A elsewhere").
    pub fn elsewhere(&self) -> crate::MockPeer {
        crate::MockPeer::new(self.clone(), A, "A elsewhere")
    }

    /// C, the third account (a stranger to A until it writes).
    pub fn third(&self) -> crate::MockPeer {
        crate::MockPeer::new(self.clone(), crate::world::C, "C")
    }

    /// A new world (see [`Setup`](crate::Setup)); every session closed.
    pub fn reset(&self, setup: &crate::Setup) {
        let _ = self.write(|state| {
            state.reset(setup);
            Ok(())
        });
    }

    /// The pushes made so far (after sequence number `after`).
    pub fn pushes(&self, after: u64) -> Vec<crate::world::PushRecord> {
        self.read(|state| {
            state
                .rt
                .pushes
                .iter()
                .filter(|p| p.seq > after)
                .cloned()
                .collect()
        })
    }

    /// Cuts account `id`'s connections (or every account's) until
    /// [`network_back`](Self::network_back).
    pub fn lose_network(&self, id: Option<&str>) {
        let _ = self.write(|state| {
            for (account, rt) in state.rt.sessions.iter_mut() {
                if id.is_none_or(|id| id == account) {
                    rt.dropped = true;
                }
            }
            Ok(())
        });
    }

    /// Waits for a lost network as the real clients do before they tell a
    /// read mark ([`READ_WAITS`]), then gives up.
    async fn network_there(&self, id: &str) -> Result<()> {
        let lost = |state: &State| {
            let session = state.rt.sessions.get(id);
            session.is_some_and(|session| session.dropped)
        };
        let waits = async {
            while self.read(lost) {
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
            Ok(())
        };
        tokio::time::timeout(READ_WAITS, waits)
            .await
            .unwrap_or_else(|_| Err(bad("There is no connection")))
    }

    /// Lets account `id` (or every account) connect again.
    pub fn network_back(&self, id: Option<&str>) {
        let _ = self.write(|state| {
            if state.behind_dead_proxy() {
                return Ok(());
            }
            let accounts: Vec<String> = state
                .rt
                .sessions
                .iter()
                .filter(|(account, rt)| rt.dropped && id.is_none_or(|id| id == account.as_str()))
                .map(|(account, _)| account.clone())
                .collect();
            for account in accounts {
                if let Some(rt) = state.rt.sessions.get_mut(&account) {
                    rt.dropped = false;
                    rt.opened_at = Instant::now();
                }
                state.flush_pending(&account);
            }
            Ok(())
        });
    }

    /// The network wants the person to do something at `page` before it
    /// serves account `id` (or every account) again; `text` tells them.
    pub fn require_action(&self, id: Option<&str>, text: &str, page: &str) {
        let _ = self.write(|state| {
            for (account, rt) in state.rt.sessions.iter_mut() {
                if id.is_none_or(|id| id == account) {
                    rt.action = Some(RequiredAction {
                        text: text.to_owned(),
                        page: page.to_owned(),
                        done: false,
                    });
                    rt.action_news = true;
                }
            }
            Ok(())
        });
    }

    /// The person did what account `id` (or every account) was asked for.
    /// The app hears of it when it looks: [`Network::try_again`].
    pub fn action_done(&self, id: Option<&str>) {
        let _ = self.write(|state| {
            for (account, rt) in state.rt.sessions.iter_mut() {
                if id.is_none_or(|id| id == account) {
                    if let Some(action) = &mut rt.action {
                        action.done = true;
                    }
                }
            }
            Ok(())
        });
    }

    fn connect_time(state: &State) -> Duration {
        Duration::from_millis(state.world.settings.connect_ms)
    }

    /// A logged-in session's chat: its key and thread.
    pub(crate) fn chat(&self, id: &str, chat_id: &str) -> Result<(String, Option<String>)> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            state.parse_chat(id, chat_id)
        })
    }

    pub(crate) fn signed_in(state: &State, id: &str) -> Result<()> {
        let session = state.session(id)?;
        if session.logged_out {
            return Err(bad("This session was ended: log in again"));
        }
        Ok(())
    }

    pub(crate) fn message_in(
        state: &State,
        id: &str,
        key: &str,
        message_id: u64,
    ) -> Result<Message> {
        let chat = state.chat(key)?;
        let m = chat
            .msg(message_id)
            .ok_or_else(|| bad(format!("No message {message_id}")))?;
        Ok(state.view_message(chat, m, Who::device(id)))
    }

    fn content(
        &self,
        text: &str,
        reply_to: Option<&str>,
        options: &SendOptions,
    ) -> Result<Content> {
        let mut content = Content::written(self.inner.pose, text);
        content.reply_to = reply_to.map(mid).transpose()?;
        content.silent = options.silent;
        content.schedule = options.schedule;
        Ok(content)
    }

    /// Stores an upload's file (inline or from its part); answers the
    /// message content for it.
    pub(crate) fn upload_content(state: &mut State, upload: &Upload) -> Result<Content> {
        let mime = samples::mime_of(&upload.name, upload.kind);
        let file_id = match &upload.part {
            Some(part) => state.store_part(part, &upload.name, &mime)?,
            None => {
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(&upload.data)
                    .map_err(|e| bad(format!("The file is not base64: {e}")))?;
                state.store_bytes(&upload.name, &mime, &bytes)
            }
        };
        let mut media = state.media_for(upload.kind, file_id);
        media.width = upload.width;
        media.height = upload.height;
        media.duration = upload.duration;
        media.waveform = base64::engine::general_purpose::STANDARD
            .decode(&upload.waveform)
            .map(|packed| crm_chat_core::waveform_samples(&packed))
            .unwrap_or_default();
        // The still a client sends with a video, kept as Telegram keeps it.
        if let Some(thumb) = &upload.thumbnail {
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(&thumb.data)
                .map_err(|e| bad(format!("The thumbnail is not base64: {e}")))?;
            media.thumb_file_id = Some(state.store_bytes("thumb.jpg", "image/jpeg", &bytes));
            if media.width == 0 || media.height == 0 {
                media.width = thumb.width;
                media.height = thumb.height;
            }
        }
        media.spoiler = upload.spoiler;
        media.secret = upload.self_destruct.is_some();
        media.destruct = upload
            .self_destruct
            .map(|after| Destruct { after, left: 0 });
        let mut content = Content::written(state.pose, &upload.caption);
        media.caption = content.text.clone();
        content.media = Some(media);
        content.reply_to = upload.reply_to.as_deref().map(mid).transpose()?;
        content.silent = upload.options.silent;
        content.schedule = upload.options.schedule;
        content.extras.effect = upload.options.effect.clone();
        Ok(content)
    }

    /// A file's size, when it is big enough to move with progress.
    fn big(state: &State, file_id: i32) -> Option<i64> {
        let total = state.world.files.get(&file_id).map_or(0, |f| f.size as i64);
        (total >= PROGRESS_FROM).then_some(total)
    }

    /// What the network answers instead of the file while
    /// `State::rt.file_fault` says so: an error, or a file of broken bytes.
    fn faulty(state: &mut State, file_id: i32) -> Result<Option<String>> {
        let Some(fault) = state.rt.file_fault.as_mut() else {
            return Ok(None);
        };
        if !fault.strikes(file_id) {
            return Ok(None);
        }
        if let Some(error) = &fault.error {
            return Err(bad(error.clone()));
        }
        let path = state.root.join("files").join("broken");
        std::fs::write(&path, b"no picture").map_err(|e| bad(e.to_string()))?;
        Ok(Some(path.to_string_lossy().into_owned()))
    }

    /// Downloads a file to account `id`: a big one over time, with
    /// progress, unless this device has it whole already. Answers its path.
    async fn download(&self, id: &str, file_id: i32) -> Result<String> {
        let (path, big) = self.read(|state| -> Result<_> {
            Self::signed_in(state, id)?;
            let path = state.file_path(file_id)?;
            let here = state
                .world
                .sessions
                .get(id)
                .is_some_and(|s| s.downloaded.contains(&file_id));
            Ok((
                path.to_string_lossy().into_owned(),
                Self::big(state, file_id).filter(|_| !here),
            ))
        })?;
        self.write(|state| {
            state.comes_back(id, file_id);
            Ok(())
        })?;
        if let Some(broken) = self.write(|state| Self::faulty(state, file_id))? {
            return Ok(broken);
        }
        if let Some(total) = big {
            self.transfer(id, file_id, total, false).await;
            self.write(|state| {
                if let Some(session) = state.world.sessions.get_mut(id) {
                    session.downloaded.insert(file_id);
                }
                Ok(())
            })?;
        }
        Ok(path)
    }

    /// Moves a big file to or from account `id` over time, with a
    /// `Progress` event for each step.
    async fn transfer(&self, id: &str, file_id: i32, total: i64, upload: bool) {
        let steps = (total / TRANSFER_STEP).clamp(4, 64);
        for step in 1..=steps {
            tokio::time::sleep(TRANSFER_TICK).await;
            let _ = self.write(|state| {
                if let Some(rt) = state.rt.sessions.get_mut(id) {
                    rt.queue.push_back(LiveEvent::Progress {
                        file_id,
                        done: total * step / steps,
                        total,
                        upload,
                        complete: step == steps,
                    });
                }
                Ok(())
            });
        }
    }

    fn sticker_item(state: &State, pack: &crate::world::PackData, index: usize) -> StickerItem {
        let (file_id, emoji) = pack.stickers[index].clone();
        let _ = state;
        StickerItem {
            file_id,
            thumb_file_id: None,
            emoji,
            name: format!("{} {}", pack.title, index + 1),
            mime: "image/png".into(),
            width: 128,
            height: 128,
            set_id: pack.id.clone(),
        }
    }

    fn pack(state: &State, pack: &crate::world::PackData, full: bool) -> StickerPack {
        let stickers: Vec<StickerItem> = (0..pack.stickers.len())
            .map(|i| Self::sticker_item(state, pack, i))
            .collect();
        StickerPack {
            id: pack.id.clone(),
            title: pack.title.clone(),
            name: pack.name.clone(),
            installed: state.world.installed.contains(&pack.id),
            archived: false,
            official: false,
            count: stickers.len() as i32,
            cover: stickers.first().cloned(),
            stickers: if full { stickers } else { Vec::new() },
        }
    }

    /// The chat key behind a link (`https://t.me/<username>[/<post>]`,
    /// `https://t.me/+mock-<key>`, or as the posed network has them).
    fn resolve_link(state: &State, url: &str) -> Option<(String, Option<u64>, bool)> {
        let at = without_scheme(url);
        if let Some(invite) = at.strip_prefix(crate::manners::invites_at(state.pose)) {
            return state.invited_to(invite).map(|key| (key, None, true));
        }
        let rest = at.strip_prefix(crate::manners::channels_at(state.pose))?;
        let (name, post) = match rest.split_once('/') {
            Some((name, post)) => (name, post.parse().ok()),
            None => (rest, None),
        };
        state
            .world
            .chats
            .values()
            .find(|c| !c.username.is_empty() && c.username == name)
            .map(|c| c.key.clone())
            // Somebody's own name: their private chat, one's own the notes.
            .or_else(|| {
                if name == A {
                    return Some(crate::world::notes_key(A));
                }
                crate::people::dialog_key(state, A, name)
            })
            .map(|key| (key, post, false))
    }

    fn membership(chat: &ChatData) -> Membership {
        let member = chat.members.iter().any(|m| m == A);
        Membership {
            member,
            can_join: !member && chat.kind != ChatKind::Dialog,
            request: false,
            // A channel: only its admins post (crates/telegram has
            // `is_channel || join_to_send_messages`). The mock's groups let
            // only members write.
            join_to_send: true,
        }
    }

    pub(crate) fn topic(
        state: &State,
        id: &str,
        chat: &ChatData,
        topic: i32,
        name: &str,
    ) -> ForumTopic {
        let who = Who::device(id);
        let thread = format!("t{topic}");
        let messages = state
            .visible_messages(&chat.key, Some(&thread), who)
            .unwrap_or_default();
        let mark = state.topic_mark(chat, who, &thread);
        let own_marks = state.reads_topics(chat);
        let member = chat.users.get(who.user);
        let server_muted = member.is_some_and(|member| member.muted);
        let unread = messages
            .iter()
            .filter(|m| !m.outgoing && !m.deleted && mid(&m.id).unwrap_or(0) > mark)
            .count() as i32;
        let (unread, unread_at_least) = State::told_unread(chat, who, unread);
        let kept = chat.room.topics.get(&topic).cloned().unwrap_or_default();
        let groups = chat.room.groups.iter();
        let group = groups.filter(|group| group.id == kept.group);
        let group = group.map(|group| group.name.clone()).collect();
        ForumTopic {
            info: TopicInfo {
                id: topic,
                name: name.into(),
                color: 0x6f_b9_f0,
                emoji: kept.emoji,
                general: topic == 1,
                closed: kept.closed,
                hidden: false,
                posts: kept.kind == TopicKind::Posts,
                voice: kept.kind == TopicKind::Voice,
                group,
            },
            pinned: kept.pinned,
            unread,
            unread_at_least,
            mentions: 0,
            order: messages.last().map_or(0, |m| m.date).to_string(),
            last: messages.last().cloned(),
            read_inbox: state.inbox_mark(chat, mark),
            read_outbox: String::new(),
            draft: String::new(),
            // On Discord a server's mute is each channel's too, on Telegram the
            // topic says that it goes by its forum.
            muted: kept.muted || (!own_marks && server_muted),
            follows_mute: own_marks && !kept.own_mute,
            uncounted: false,
        }
    }

    fn shared_kind(kind: SharedKind, m: &Message) -> bool {
        let media = m.media.as_ref().map(|media| media.kind);
        match kind {
            SharedKind::Media => matches!(media, Some(MediaKind::Photo | MediaKind::Video)),
            SharedKind::Files => media == Some(MediaKind::Document),
            SharedKind::Links => m.text.contains("http://") || m.text.contains("https://"),
            SharedKind::Music => media == Some(MediaKind::Audio),
            SharedKind::Voice => matches!(media, Some(MediaKind::Voice | MediaKind::VideoNote)),
            SharedKind::Gifs => media == Some(MediaKind::Animation),
        }
    }

    pub(crate) fn new_chat_key(state: &mut State, prefix: &str) -> String {
        state.world.next_chat += 1;
        format!("{prefix}{}", state.world.next_chat)
    }
}

#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
impl Network for MockNetwork {
    fn network(&self) -> crm_chat_core::Network {
        self.inner.pose
    }

    async fn restore(&self) -> Result<Vec<Account>> {
        let pose = self.inner.pose;
        self.write(|state| {
            let ids: Vec<String> = state.world.sessions.keys().cloned().collect();
            for id in &ids {
                state.open_session(id);
                state.finish_uploads(id);
            }
            Ok(ids
                .iter()
                .map(|id| {
                    let mut account = state.account(id);
                    account.network = pose;
                    account
                })
                .collect())
        })
    }

    async fn close(&self) {
        let _ = self.write(|state| {
            state.close_sessions();
            Ok(())
        });
    }

    async fn logout(&self, id: &str) -> Result<()> {
        self.write(|state| {
            state.world.sessions.remove(id);
            state.world.logins.remove(id);
            state.rt.sessions.remove(id);
            Ok(())
        })
    }

    async fn load_account(&self, id: &str) -> Result<Account> {
        let pose = self.inner.pose;
        self.read(|state| {
            state.session(id)?;
            let mut account = state.account(id);
            account.network = pose;
            Ok(account)
        })
    }

    fn login_kinds(&self) -> &'static [LoginKind] {
        poses::logins(self.inner.pose)
    }

    async fn begin_login(&self, id: &str, method: LoginMethod) -> Result<AuthStep> {
        if let LoginMethod::Keys { keys } = &method {
            return self.paste_login(id, keys);
        }
        // Kept for the tests: what the form made of the number typed.
        let number = match &method {
            LoginMethod::Phone { phone } => phone.clone(),
            _ => String::new(),
        };
        self.write(|state| {
            let step = match method {
                LoginMethod::Qr => state.begin_login(id, "qr"),
                LoginMethod::Phone { .. } if self.has(v::LOGIN_PAIR_CODE) => {
                    state.begin_login(id, "pair")
                }
                LoginMethod::Phone { .. } if state.world.settings.email => {
                    state.begin_login(id, "email")
                }
                LoginMethod::Phone { .. } => state.begin_login(id, "code"),
                LoginMethod::Window => state.begin_login(id, "window"),
                LoginMethod::Keys { .. } => return Err(Error::unsupported("loginKeys")),
            };
            if let Some(login) = state.world.logins.get_mut(id) {
                login.phone = number;
            }
            Ok(step)
        })
    }

    async fn submit(&self, id: &str, input: LoginInput) -> Result<AuthStep> {
        let pose = self.inner.pose;
        self.write(|state| {
            let step = state
                .world
                .logins
                .get(id)
                .map(|l| l.step.clone())
                .ok_or_else(|| bad("No login under way"))?;
            let answer = match (step.as_str(), input) {
                ("email", LoginInput::Email { address }) => {
                    // As Telegram refuses it, and shows it back.
                    let Some((name, domain)) = address
                        .trim()
                        .split_once('@')
                        .filter(|(name, _)| !name.is_empty())
                    else {
                        return Err(bad("EMAIL_INVALID"));
                    };
                    let shown: String = name.chars().take(1).collect();
                    let shown = format!("{shown}***@{domain}");
                    if let Some(login) = state.world.logins.get_mut(id) {
                        login.step = "emailCode".into();
                        login.address.clone_from(&shown);
                    }
                    AuthStep::EmailCode {
                        id: id.into(),
                        address: shown,
                    }
                }
                ("code" | "emailCode", LoginInput::Code { code }) => {
                    if code.trim() != state.world.settings.code {
                        return Err(bad("The code is wrong. Try again."));
                    }
                    if state.world.settings.password.is_some() {
                        if let Some(login) = state.world.logins.get_mut(id) {
                            login.step = "password".into();
                        }
                        AuthStep::Password {
                            id: id.into(),
                            hint: String::new(),
                        }
                    } else {
                        state.finish_login(id)
                    }
                }
                ("password", LoginInput::Password { password }) => {
                    if Some(&password) != state.world.settings.password.as_ref() {
                        return Err(bad("The password is wrong. Try again."));
                    }
                    state.finish_login(id)
                }
                (step, _) => {
                    return Err(bad(format!("The login wants no such answer now ({step})")))
                }
            };
            Ok(match answer {
                AuthStep::Authorized { mut account } => {
                    account.network = pose;
                    AuthStep::Authorized { account }
                }
                other => other,
            })
        })
    }

    async fn poll(&self, id: &str) -> Result<AuthStep> {
        let pose = self.inner.pose;
        self.write(|state| {
            Ok(match state.poll_login(id)? {
                AuthStep::Authorized { mut account } => {
                    account.network = pose;
                    AuthStep::Authorized { account }
                }
                other => other,
            })
        })
    }

    fn login_page(&self) -> Option<LoginPage> {
        let port = self.inner.control_port.load(Ordering::SeqCst);
        Some(LoginPage {
            url: format!("http://127.0.0.1:{port}/login"),
            cookie_sites: vec!["127.0.0.1".into()],
            storage: Vec::new(),
        })
    }

    async fn finish_window(&self, id: &str, login: WindowLogin) -> Result<Option<AuthStep>> {
        let pose = self.inner.pose;
        let done = login.url.contains("/logged-in")
            || login.cookies.iter().any(|c| c.name == "mock_session");
        if !done {
            return Ok(None);
        }
        self.write(|state| {
            Ok(Some(match state.finish_login(id) {
                AuthStep::Authorized { mut account } => {
                    account.network = pose;
                    AuthStep::Authorized { account }
                }
                other => other,
            }))
        })
    }

    async fn connection(&self, id: &str) -> Result<Connection> {
        self.read(|state| state.connection(id, Self::connect_time(state)))
    }

    async fn network_changed(&self, id: &str) -> Result<()> {
        self.write(|state| {
            state.session(id)?;
            let cut = state.behind_dead_proxy();
            if let Some(rt) = state.rt.sessions.get_mut(id) {
                if rt.open {
                    rt.dropped = cut;
                    rt.opened_at = Instant::now();
                }
            }
            state.flush_pending(id);
            Ok(())
        })
    }

    async fn try_again(&self, id: &str) -> Result<()> {
        self.write(|state| {
            state.session(id)?;
            if let Some(rt) = state.rt.sessions.get_mut(id) {
                if rt.action.as_ref().is_some_and(|action| action.done) {
                    rt.action = None;
                    rt.action_news = true;
                    rt.opened_at = Instant::now();
                }
            }
            state.flush_pending(id);
            Ok(())
        })
    }

    async fn chat_previews(&self, id: &str) -> Result<Vec<ChatPreview>> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            Ok(state.previews(Who::device(id)))
        })
    }

    async fn messages(
        &self,
        id: &str,
        chat_id: &str,
        before: Option<&str>,
    ) -> Result<Vec<Message>> {
        let (key, thread) = self.chat(id, chat_id)?;
        let before = before.map(mid).transpose()?;
        self.read(|state| state.page(&key, thread.as_deref(), Who::device(id), before))
    }

    async fn talk(&self, id: &str, chat_id: &str) -> Result<crm_chat_core::Talked> {
        let (key, _) = self.chat(id, chat_id)?;
        self.read(|state| crate::shown::talk(state, &key, Who::device(id)))
    }

    async fn updates(&self, id: &str, first: bool) -> Result<Vec<LiveEvent>> {
        let started = Instant::now();
        let mut first = first;
        let mut asked_of = None;
        loop {
            let notified = self.inner.changed.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            let wait = {
                let mut state = self.lock();
                if state.tick() {
                    state.save();
                }
                let folders = crate::rooms::folders(state.session(id)?);
                let connect = Self::connect_time(&state);
                let connection = state.connection(id, connect)?;
                let limit = Duration::from_millis(state.world.settings.poll_ms);
                let Some(rt) = state.rt.sessions.get_mut(id) else {
                    return Ok(Vec::new());
                };
                // A poll from before a renewal was asked of the old session: it
                // must not take what the new one has to say.
                if !rt.open || *asked_of.get_or_insert(rt.opened_at) != rt.opened_at {
                    return Ok(Vec::new());
                }
                let mut out = Vec::new();
                if std::mem::take(&mut rt.action_news) || (first && rt.action.is_some()) {
                    let action = rt.action.as_ref();
                    out.push(LiveEvent::Trouble {
                        text: action.map_or_else(String::new, |action| action.text.clone()),
                        page: action.map(|action| action.page.clone()),
                    });
                }
                if first || rt.last_conn != Some(connection) {
                    out.push(LiveEvent::Connection { state: connection });
                    rt.last_conn = Some(connection);
                    if first && !folders.is_empty() {
                        out.push(LiveEvent::Folders { folders });
                    }
                    first = false;
                }
                if !rt.cut() {
                    out.extend(rt.queue.drain(..));
                }
                if !out.is_empty() {
                    return Ok(out);
                }
                let left = limit.saturating_sub(started.elapsed());
                if left.is_zero() {
                    return Ok(Vec::new());
                }
                if connection == Connection::Connecting {
                    left.min(
                        connect
                            .saturating_sub(rt.opened_at.elapsed())
                            .max(Duration::from_millis(10)),
                    )
                } else {
                    left
                }
            };
            let _ = tokio::time::timeout(wait, notified).await;
        }
    }

    async fn send_message(
        &self,
        id: &str,
        chat_id: &str,
        text: &str,
        reply_to: Option<&str>,
        options: &SendOptions,
    ) -> Result<Message> {
        let (key, thread) = self.chat(id, chat_id)?;
        let mut content = self.content(text, reply_to, options)?;
        self.answer_in(id, &mut content, options)?;
        self.send(|state| {
            state.dress_content(&mut content, options);
            let message_id = state.post(Who::device(id), &key, thread, content)?;
            Self::message_in(state, id, &key, message_id)
        })
        .await
    }

    async fn mark_read(&self, id: &str, chat_id: &str, message_ids: &[String]) -> Result<()> {
        let (key, thread) = self.chat(id, chat_id)?;
        // A story is never marked read: `mid` refuses one loudly.
        message_ids
            .iter()
            .filter(|m| m.starts_with("story:"))
            .try_for_each(|m| mid(m).map(drop))?;
        let upto = message_ids.iter().filter_map(|m| mid(m).ok()).max();
        let Some(upto) = upto else {
            return Ok(());
        };
        // A reaction is seen with its message, one read long before too.
        let ids: Vec<u64> = message_ids.iter().filter_map(|m| mid(m).ok()).collect();
        let telling = async {
            self.network_there(id).await?;
            self.write(|state| {
                state.see_reactions(&key, Some(&ids))?;
                state.read_in(Who::device(id), &key, thread.as_deref(), upto)
            })
        };
        let told = self.inner.ghosts.during(id, chat_id, telling).await;
        told.unwrap_or(Ok(()))
    }

    fn ghosts(&self) -> Option<&crm_chat_network::Ghosts> {
        Some(&self.inner.ghosts)
    }

    async fn react(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
        emoji: &str,
        add: bool,
    ) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        let message_id = mid(message_id)?;
        self.write(|state| {
            state.refuse("react")?;
            state.react(Who::device(id), &key, message_id, emoji, add)
        })
    }

    async fn set_draft(&self, id: &str, chat_id: &str, text: &str) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        self.write(|state| {
            state.set_member(Who::device(id).user, &key, |m, _| m.draft = text.to_owned())
        })
    }

    /// What A may do to one message, as Telegram allows it: edit A's own
    /// (not a sticker or a poll), delete for everyone A's own or anything
    /// in a private chat or a chat A owns, reply and pin where A may write,
    /// translate others' text; and Telegram's default reactions.
    async fn message_actions(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
    ) -> Result<MessageActions> {
        let (key, _) = self.chat(id, chat_id)?;
        let message = mid(message_id)?;
        self.read(|state| {
            let chat = state.chat(&key)?;
            let m = chat
                .msg(message)
                .ok_or_else(|| bad(format!("No message {message}")))?;
            let mine = m.from == Who::device(id).user;
            let sticker = m
                .media
                .as_ref()
                .is_some_and(|media| matches!(media.kind, MediaKind::Sticker));
            let reader = chat.kind == ChatKind::Channel && chat.owner != Who::device(id).user;
            let deletes = poses::Deletes::of(self.inner.pose);
            let theirs = chat.kind == ChatKind::Dialog || chat.owner == Who::device(id).user;
            Ok(MessageActions {
                // TDLib's `can_be_edited`: also an own poll, which is
                // what stopPoll asks for.
                can_edit: self.has(v::EDIT) && mine && !sticker,
                can_delete_for_all: self.has(v::DELETE) && deletes.for_all(mine, theirs),
                can_delete_for_self: self.has(v::DELETE) && deletes.for_self(),
                can_reply: !reader,
                can_translate: self.has(v::TRANSLATE) && !mine && !m.text.is_empty(),
                can_pin: self.has(v::PIN_MESSAGES) && !reader,
                goes_with: Vec::new(),
                reactions: [
                    "👍", "❤", "🔥", "🥰", "👏", "😁", "🤔", "😢", "🎉", "🤩", "🙏", "👎", "😱",
                    "💯", "🤣", "⚡", "🏆", "💔", "🤨", "😐",
                ]
                .into_iter()
                .map(String::from)
                .collect(),
                can_replace: self.has(v::REPLACE_MEDIA) && Self::replaceable(m),
                only_listed_reactions: false,
                can_see_readers: self.has(v::READ_BY)
                    && mine
                    && matches!(chat.kind, ChatKind::Dialog | ChatKind::Group),
            })
        })
    }

    /// As crates/telegram's: downloaded first (a big file with progress),
    /// then its bytes, or `FILE_TOO_LARGE` past the byte limit.
    async fn file(&self, id: &str, file_id: i32) -> Result<String> {
        let path = self.download(id, file_id).await?;
        let size = std::fs::metadata(&path)
            .map_err(|e| bad(e.to_string()))?
            .len();
        if size > MAX_FILE_BYTES {
            return Err(bad("FILE_TOO_LARGE"));
        }
        let bytes = std::fs::read(&path).map_err(|e| bad(e.to_string()))?;
        Ok(base64::engine::general_purpose::STANDARD.encode(bytes))
    }

    async fn file_path(&self, id: &str, file_id: i32) -> Result<String> {
        self.download(id, file_id).await
    }

    async fn upload_part(
        &self,
        id: &str,
        part: Option<&str>,
        offset: u64,
        data: &str,
    ) -> Result<String> {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(data)
            .map_err(|e| bad(format!("The part is not base64: {e}")))?;
        self.write(|state| {
            Self::signed_in(state, id)?;
            let name = match part {
                Some(part) => part.to_owned(),
                None => {
                    state.world.next_upload += 1;
                    format!("part-{}", state.world.next_upload)
                }
            };
            let dir = state.root.join("uploads");
            std::fs::create_dir_all(&dir).map_err(|e| bad(e.to_string()))?;
            let mut file = std::fs::OpenOptions::new()
                .create(true)
                .truncate(false)
                .write(true)
                .open(dir.join(&name))
                .map_err(|e| bad(e.to_string()))?;
            file.seek(SeekFrom::Start(offset))
                .and_then(|_| file.write_all(&bytes))
                .map_err(|e| bad(e.to_string()))?;
            let size = state.world.uploads.entry(name.clone()).or_default();
            *size = (*size).max(offset + bytes.len() as u64);
            Ok(name)
        })
    }

    async fn upload_abort(&self, _id: &str, part: &str) -> Result<()> {
        self.write(|state| {
            state.world.uploads.remove(part);
            let _ = std::fs::remove_file(state.root.join("uploads").join(part));
            Ok(())
        })
    }

    async fn send_media(&self, id: &str, chat_id: &str, upload: Upload) -> Result<Message> {
        let (key, thread) = self.chat(id, chat_id)?;
        let extra = {
            let mut answer = self.content("", upload.reply_to.as_deref(), &upload.options)?;
            self.answer_in(id, &mut answer, &upload.options)?;
            answer.extra
        };
        if crate::manners::Sends::of(self.inner.pose).uploads_first() {
            let (content, file_id, big) = self.write(|state| {
                let mut content = Self::upload_content(state, &upload)?;
                if extra.reply_from.is_some() {
                    content.reply_to = None;
                }
                content.extra = extra;
                let file_id = content.media.as_ref().map_or(0, |m| m.file_id);
                Ok((content, file_id, Self::big(state, file_id)))
            })?;
            if let Some(total) = big {
                self.transfer(id, file_id, total, true).await;
            }
            return self
                .send(|state| {
                    let message_id = state.post(Who::device(id), &key, thread, content)?;
                    Self::message_in(state, id, &key, message_id)
                })
                .await;
        }
        let (message, big) = self
            .send(|state| {
                let mut content = Self::upload_content(state, &upload)?;
                if extra.reply_from.is_some() {
                    content.reply_to = None;
                }
                content.extra = extra;
                let file_id = content.media.as_ref().map_or(0, |m| m.file_id);
                let big = Self::big(state, file_id);
                // A big file goes up over time: the message stays sending,
                // seen by nobody else, until its upload ends.
                content.uploading = big.is_some();
                let message_id = state.post(Who::device(id), &key, thread, content)?;
                let message = Self::message_in(state, id, &key, message_id)?;
                Ok((message, big.map(|total| (file_id, total, message_id))))
            })
            .await?;
        if let Some((file_id, total, message_id)) = big {
            let network = self.clone();
            let account = id.to_owned();
            tokio::spawn(async move {
                network.transfer(&account, file_id, total, true).await;
                let _ = network.write(|state| {
                    state.finish_upload(&account, &key, message_id);
                    Ok(())
                });
            });
        }
        Ok(message)
    }

    fn sendable(&self) -> &'static [MediaKind] {
        self.inner.sendable
    }

    fn sticker_picture(&self) -> StickerSpec {
        match self.inner.pose {
            crm_chat_core::Network::Instagram => StickerSpec::STILL_PICTURE,
            _ => StickerSpec::PICTURE,
        }
    }

    fn sticker_spec(&self) -> Option<StickerSpec> {
        match self.inner.pose {
            crm_chat_core::Network::Telegram => Some(StickerSpec::TELEGRAM),
            crm_chat_core::Network::WhatsApp => Some(StickerSpec::WHATSAPP),
            _ => None,
        }
    }

    fn markup(&self) -> crm_chat_network::Markup {
        crate::format::markup_of(self.inner.pose)
    }

    async fn set_push_address(&self, id: &str, address: Option<PushAddress>) -> Result<()> {
        self.write(|state| {
            let session = state
                .world
                .sessions
                .get_mut(id)
                .ok_or_else(|| bad(format!("No account {id}")))?;
            session.push = address;
            Ok(())
        })
    }

    async fn pushed(&self, id: &str, payload: &str) -> Result<Vec<NoticeGroup>> {
        let Ok(payload) = serde_json::from_str::<PushPayload>(payload) else {
            return Ok(Vec::new());
        };
        if payload.account != id || payload.kind == "wake" {
            return Ok(Vec::new());
        }
        Ok(payload.groups.into_iter().map(NoticeGroup::from).collect())
    }

    async fn notices(&self, id: &str) -> Result<Vec<NoticeGroup>> {
        if !self.read(|state| state.logged_in(id)) {
            return Ok(Vec::new());
        }
        notices::from_chats(self, id).await
    }

    fn catch_up_grace(&self) -> Duration {
        Duration::from_millis(200)
    }

    async fn news(&self, seen: u64, wait: Duration) -> Option<u64> {
        if !self.has_news() {
            return None;
        }
        let end = Instant::now() + wait;
        loop {
            let notified = self.inner.changed.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            let now = self.inner.changes.load(Ordering::SeqCst);
            let left = end.saturating_duration_since(Instant::now());
            if now != seen || left.is_zero() {
                return Some(now);
            }
            let _ = tokio::time::timeout(left, notified).await;
        }
    }

    fn has_news(&self) -> bool {
        self.has(v::NEWS)
    }

    fn pushes(&self) -> bool {
        self.has(v::PUSH)
    }
    /// Takes an FCM token for sender `mock` as well; its pushes are
    /// recorded (`fcm:<token>`), not delivered.
    fn fcm_sender(&self) -> Option<String> {
        self.has(v::NATIVE_PUSH).then(|| MOCK_FCM_SENDER.to_owned())
    }
    fn push_content(&self) -> bool {
        self.has(v::PUSH_CONTENT)
    }
    fn read_push(&self) -> bool {
        self.has(v::READ_PUSH)
    }
    fn sends_silently(&self) -> bool {
        self.has(v::SILENT)
    }
    fn tells_service(&self) -> bool {
        self.has(v::SERVICE_LINES)
    }
    fn proves_talk(&self) -> bool {
        self.has(v::TALK)
    }
    fn ghost(&self) -> bool {
        self.has(v::GHOST)
    }

    async fn stay_hidden(&self, id: &str, hidden: bool) -> Result<()> {
        self.write(|state| {
            let session = state
                .world
                .sessions
                .get_mut(id)
                .ok_or_else(|| bad(format!("No account {id}")))?;
            session.hidden = hidden;
            Ok(())
        })
    }

    async fn set_ghost(&self, id: &str, on: bool) -> Result<()> {
        self.ghost_rules(id, Arc::new(move |_| on));
        self.write(|state| {
            let session = state
                .world
                .sessions
                .get_mut(id)
                .ok_or_else(|| bad(format!("No account {id}")))?;
            session.ghost = on;
            session.hidden = on;
            Ok(())
        })
    }

    fn read_receipts(&self) -> bool {
        self.has(v::READ_RECEIPTS)
    }
    fn delivery_receipts(&self) -> bool {
        self.has(v::DELIVERY_RECEIPTS)
    }
    fn recording_status(&self) -> bool {
        self.has(v::RECORDING_STATUS)
    }
    fn groups(&self) -> bool {
        self.has(v::GROUPS)
    }
    fn mentions(&self) -> bool {
        self.has(v::MENTIONS)
    }
    fn pictures_as_files(&self) -> bool {
        self.has(v::PICTURE_FILES)
    }
    fn formatting(&self) -> bool {
        self.has(v::FORMATTING)
    }
    fn draft_sync(&self) -> bool {
        self.has(v::DRAFT_SYNC)
    }
    fn upload_limit(&self) -> Option<u64> {
        Some(if self.has(v::LARGE_FILES) {
            4 * 1000 * 1000 * 1000
        } else {
            100 * 1000 * 1000
        })
    }
    fn dialog_kinds(&self) -> &'static [DialogKind] {
        DIALOGS
    }

    async fn drop_connections(&self, id: &str) -> Result<()> {
        self.read(|state| state.session(id).map(|_| ()))?;
        self.lose_network(Some(id));
        Ok(())
    }

    fn edits(&self) -> Option<&dyn Edits> {
        self.has(v::EDIT).then_some(self as _)
    }
    fn deletes(&self) -> Option<&dyn Deletes> {
        self.has(v::DELETE).then_some(self as _)
    }
    fn delete_chats(&self) -> Option<&dyn DeleteChats> {
        self.has(v::DELETE_CHAT).then_some(self as _)
    }
    fn forwards(&self) -> Option<&dyn Forwards> {
        self.has(v::FORWARD).then_some(self as _)
    }
    fn resending(&self) -> Option<&dyn Resend> {
        self.has(v::RESEND).then_some(self as _)
    }
    fn albums(&self) -> Option<&dyn Albums> {
        self.has(v::ALBUMS).then_some(self as _)
    }
    fn typing(&self) -> Option<&dyn Typing> {
        self.has(v::TYPING).then_some(self as _)
    }
    fn online_status(&self) -> Option<&dyn OnlineStatus> {
        self.has(v::PRESENCE).then_some(self as _)
    }
    fn message_pins(&self) -> Option<&dyn MessagePins> {
        self.has(v::PIN_MESSAGES).then_some(self as _)
    }
    fn pin_chats(&self) -> Option<&dyn PinChats> {
        self.has(v::PIN_CHATS).then_some(self as _)
    }
    fn archive(&self) -> Option<&dyn Archive> {
        self.has(v::ARCHIVE).then_some(self as _)
    }
    fn mute(&self) -> Option<&dyn Mute> {
        self.has(v::MUTE).then_some(self as _)
    }
    fn mark_unread(&self) -> Option<&dyn MarkUnread> {
        self.has(v::MARK_UNREAD).then_some(self as _)
    }
    fn private_reading(&self) -> Option<&dyn PrivateReading> {
        self.has(v::PRIVATE_READING).then_some(self as _)
    }
    fn auto_delete(&self) -> Option<&dyn AutoDelete> {
        self.has(v::AUTO_DELETE).then_some(self as _)
    }
    fn search(&self) -> Option<&dyn Search> {
        self.has(v::SEARCH).then_some(self as _)
    }
    fn jump(&self) -> Option<&dyn Jump> {
        self.has(v::JUMP).then_some(self as _)
    }
    fn polls(&self) -> Option<&dyn Polls> {
        self.has(v::POLLS).then_some(self as _)
    }
    fn locations(&self) -> Option<&dyn Locations> {
        self.has(v::LOCATIONS).then_some(self as _)
    }
    fn live_locations(&self) -> Option<&dyn LiveLocations> {
        self.has(v::LIVE_LOCATIONS).then_some(self as _)
    }
    fn contacts(&self) -> Option<&dyn Contacts> {
        self.has(v::CONTACTS).then_some(self as _)
    }
    fn scheduling(&self) -> Option<&dyn Scheduling> {
        self.has(v::SCHEDULED).then_some(self as _)
    }
    fn stickers(&self) -> Option<&dyn Stickers> {
        self.has(v::STICKERS).then_some(self as _)
    }
    fn custom_emojis(&self) -> Option<&dyn CustomEmojis> {
        self.has(v::CUSTOM_EMOJI).then_some(self as _)
    }
    fn forums(&self) -> Option<&dyn Forums> {
        self.has(v::FORUMS).then_some(self as _)
    }
    fn comments(&self) -> Option<&dyn Comments> {
        self.has(v::COMMENTS).then_some(self as _)
    }
    fn group_admin(&self) -> Option<&dyn GroupAdmin> {
        self.has(v::GROUP_ADMIN).then_some(self as _)
    }
    /// `own_photos.rs`.
    fn own_photos(&self) -> Option<&dyn crm_chat_network::OwnPhotos> {
        self.has(v::OWN_PHOTOS).then_some(self as _)
    }
    /// `chat_view.rs`, as all of these.
    fn unseen_marks(&self) -> Option<&dyn crm_chat_network::Unseen> {
        (self.has(v::UNSEEN_MENTIONS) || self.has(v::UNSEEN_REACTIONS)).then_some(self as _)
    }
    fn name_people(&self) -> Option<&dyn crm_chat_network::NamePeople> {
        self.has(v::SUGGEST_MENTIONS).then_some(self as _)
    }
    fn known_hashtags(&self) -> Option<&dyn crm_chat_network::Hashtags> {
        self.has(v::HASHTAGS).then_some(self as _)
    }
    fn reactors(&self) -> Option<&dyn crm_chat_network::WhoReacted> {
        self.has(v::WHO_REACTED).then_some(self as _)
    }
    fn quick_react(&self) -> Option<&dyn crm_chat_network::QuickReaction> {
        self.has(v::QUICK_REACTION).then_some(self as _)
    }
    fn streaming(&self) -> Option<&dyn crm_chat_network::Streaming> {
        self.has(v::STREAMING).then_some(self as _)
    }
    /// `inbox.rs`, as the next three.
    fn mentions_inbox(&self) -> Option<&dyn crm_chat_network::MentionsInbox> {
        self.has(v::MENTIONS_INBOX).then_some(self as _)
    }
    fn kept(&self) -> Option<&dyn crm_chat_network::KeptMessages> {
        self.has(v::KEEP_MESSAGES).then_some(self as _)
    }
    fn person_notes(&self) -> Option<&dyn crm_chat_network::PersonNotes> {
        self.has(v::PERSON_NOTES).then_some(self as _)
    }
    fn events(&self) -> Option<&dyn crm_chat_network::GroupEvents> {
        self.has(v::GROUP_EVENTS).then_some(self as _)
    }
    fn communities(&self) -> Option<&dyn crm_chat_network::Communities> {
        self.has(v::COMMUNITIES).then_some(self as _)
    }
    fn keeps_replies(&self) -> Option<&dyn crm_chat_network::QuickReplies> {
        self.has(v::QUICK_REPLIES).then_some(self as _)
    }
    fn gifs(&self) -> Option<&dyn crm_chat_network::Gifs> {
        self.has(v::GIFS).then_some(self as _)
    }
    fn any_reaction(&self) -> bool {
        self.has(v::ANY_REACTION)
    }
    fn quotes_parts(&self) -> bool {
        self.has(v::QUOTE_REPLIES)
    }
    fn replies_elsewhere(&self) -> bool {
        self.has(v::REPLY_ELSEWHERE)
    }
    /// `people.rs`.
    fn member_lists(&self) -> Option<&dyn crm_chat_network::GroupMembers> {
        self.has(v::GROUP_MEMBERS).then_some(self as _)
    }
    /// `bio.rs`.
    fn bio(&self) -> Option<&dyn crm_chat_network::OwnBio> {
        self.has(v::OWN_BIO).then_some(self as _)
    }
    /// `speech.rs`.
    fn speech(&self) -> Option<&dyn crm_chat_network::SpeechToText> {
        self.has(v::SPEECH_TO_TEXT).then_some(self as _)
    }
    /// `carriage.rs`.
    fn carrier_text(&self) -> Option<&dyn crm_chat_network::CarrierTexts> {
        self.has(v::CARRIER_TEXTS).then_some(self as _)
    }
    /// `people.rs`.
    fn top_people_of(&self) -> Option<&dyn crm_chat_network::TopPeople> {
        self.has(v::TOP_PEOPLE).then_some(self as _)
    }
    /// `phone_book.rs`.
    fn address_book(&self) -> Option<&dyn crm_chat_network::PhoneBook> {
        self.has(v::PHONE_BOOK).then_some(self as _)
    }
    /// `sims.rs`.
    fn sims(&self) -> Option<&dyn crm_chat_network::SimCards> {
        self.has(v::SIM_CARDS).then_some(self as _)
    }
    /// `groups.rs`.
    /// `inbox.rs`.
    fn own_names(&self) -> Option<&dyn crm_chat_network::OwnNames> {
        self.has(v::OWN_NAMES).then_some(self as _)
    }
    fn write_rules(&self) -> Option<&dyn crm_chat_network::WriteRules> {
        self.has(v::WRITE_RULES).then_some(self as _)
    }
    fn moderation(&self) -> Option<&dyn crm_chat_network::Moderation> {
        self.has(v::MODERATION).then_some(self as _)
    }
    // `settings.rs`.
    fn device_list(&self) -> Option<&dyn crm_chat_network::Devices> {
        self.has(v::DEVICES).then_some(self as _)
    }
    fn own_profile(&self) -> Option<&dyn crm_chat_network::OwnProfile> {
        self.has(v::OWN_DETAILS).then_some(self as _)
    }
    fn privacy_rules(&self) -> Option<&dyn crm_chat_network::Privacy> {
        self.has(v::PRIVACY).then_some(self as _)
    }
    fn blocked_list(&self) -> Option<&dyn crm_chat_network::BlockedList> {
        self.has(v::BLOCKED_LIST).then_some(self as _)
    }
    fn spam_reports(&self) -> Option<&dyn crm_chat_network::SpamReports> {
        self.has(v::REPORT_SPAM).then_some(self as _)
    }
    fn storage_use(&self) -> Option<&dyn crm_chat_network::Storage> {
        self.has(v::STORAGE).then_some(self as _)
    }
    fn secret_chats(&self) -> Option<&dyn crm_chat_network::SecretChats> {
        self.has(v::SECRET_CHATS).then_some(self as _)
    }
    fn chat_keys(&self) -> Option<&dyn crm_chat_network::ChatKeys> {
        self.has(v::CHAT_KEYS).then_some(self as _)
    }
    fn through_proxies(&self) -> Option<&dyn crm_chat_network::Proxies> {
        self.has(v::PROXY).then_some(self as _)
    }
    fn account_password(&self) -> Option<&dyn crm_chat_network::AccountPassword> {
        self.has(v::ACCOUNT_PASSWORD).then_some(self as _)
    }
    fn passkey_list(&self) -> Option<&dyn crm_chat_network::Passkeys> {
        self.has(v::PASSKEYS).then_some(self as _)
    }
    fn chat_looks(&self) -> Option<&dyn crm_chat_network::ChatThemes> {
        self.has(v::CHAT_THEMES).then_some(self as _)
    }
    fn members_of(&self) -> Option<&dyn crm_chat_network::Members> {
        self.has(v::MEMBERS).then_some(self as _)
    }
    fn edit_chat(&self) -> Option<&dyn crm_chat_network::EditChat> {
        self.has(v::EDIT_CHAT).then_some(self as _)
    }
    fn run_forums(&self) -> Option<&dyn crm_chat_network::RunForums> {
        self.has(v::RUN_FORUMS).then_some(self as _)
    }
    fn invites(&self) -> Option<&dyn crm_chat_network::InviteLinks> {
        self.has(v::INVITE_LINKS).then_some(self as _)
    }
    fn clears_history(&self) -> Option<&dyn crm_chat_network::ClearHistory> {
        self.has(v::CLEAR_HISTORY).then_some(self as _)
    }
    fn edit_folders(&self) -> Option<&dyn crm_chat_network::EditFolders> {
        self.has(v::EDIT_FOLDERS).then_some(self as _)
    }
    fn related(&self) -> Option<&dyn crm_chat_network::Related> {
        self.has(v::RELATED).then_some(self as _)
    }
    fn joining(&self) -> Option<&dyn Joining> {
        (self.has(v::JOIN) || self.has(v::INVITES)).then_some(self as _)
    }
    fn profiles(&self) -> Option<&dyn Profiles> {
        self.has(v::PROFILE).then_some(self as _)
    }
    fn saved(&self) -> Option<&dyn SavedMessages> {
        self.has(v::SAVED_MESSAGES).then_some(self as _)
    }
    fn saved_topic_list(&self) -> Option<&dyn SavedTopics> {
        self.has(v::SAVED_TOPICS).then_some(self as _)
    }
    fn link_downloads(&self) -> Option<&dyn LinkDownloads> {
        self.has(v::LINK_MEDIA).then_some(self as _)
    }
    fn backups(&self) -> Option<&dyn Backup> {
        self.has(v::BACKUP).then_some(self as _)
    }
    fn backfill(&self) -> Option<&dyn Backfill> {
        self.has(v::FIRST_MESSAGE).then_some(self as _)
    }
    fn translation(&self) -> Option<&dyn Translate> {
        self.has(v::TRANSLATE).then_some(self as _)
    }
    fn details(&self) -> Option<&dyn Details> {
        self.has(v::DETAILS).then_some(self as _)
    }
    fn kept_deletes(&self) -> Option<&dyn DeletedMessages> {
        self.has(v::KEPT).then_some(self as _)
    }
    fn secret_media(&self) -> Option<&dyn SecretMedia> {
        self.has(v::SECRET_MEDIA).then_some(self as _)
    }
    fn listened(&self) -> Option<&dyn Listened> {
        self.has(v::LISTENED).then_some(self as _)
    }
    fn clone_logins(&self) -> Option<&dyn CloneLogin> {
        self.has(v::CLONE_LOGIN).then_some(self as _)
    }
    fn bots(&self) -> Option<&dyn crm_chat_network::Bots> {
        self.has(v::BOTS).then_some(self as _)
    }
    fn readers(&self) -> Option<&dyn crm_chat_network::Readers> {
        self.has(v::READ_BY).then_some(self as _)
    }
    fn stars(&self) -> Option<&dyn crm_chat_network::Stars> {
        self.has(v::STAR_MESSAGES).then_some(self as _)
    }
    fn link_cards(&self) -> Option<&dyn crm_chat_network::LinkCards> {
        self.has(v::LINK_CARD).then_some(self as _)
    }
    fn checklists(&self) -> Option<&dyn crm_chat_network::Checklists> {
        self.has(v::CHECKLISTS).then_some(self as _)
    }
    fn effects(&self) -> Option<&dyn crm_chat_network::Effects> {
        self.has(v::MESSAGE_EFFECTS).then_some(self as _)
    }
    fn articles(&self) -> Option<&dyn crm_chat_network::Articles> {
        self.has(v::ARTICLES).then_some(self as _)
    }
    fn covers_media(&self) -> bool {
        self.has(v::MEDIA_COVER)
    }
    fn view_once(&self) -> bool {
        self.has(v::VIEW_ONCE)
    }
    fn media_timer(&self) -> bool {
        self.has(v::MEDIA_TIMER)
    }
    fn dice(&self) -> &'static [&'static str] {
        if self.has(v::DICE) {
            crate::extras::DICE_EMOJI
        } else {
            &[]
        }
    }
    fn approve_login(&self) -> Option<&dyn ApproveLogin> {
        self.has(v::APPROVE_LOGIN).then_some(self as _)
    }
    fn requests(&self) -> Option<&dyn Requests> {
        self.has(v::REQUESTS).then_some(self as _)
    }
    fn people(&self) -> Option<&dyn crm_chat_network::People> {
        self.has(v::PEOPLE).then_some(self as _)
    }
    fn match_contact(&self) -> Option<&dyn crm_chat_network::MatchContacts> {
        self.has(v::MATCH_CONTACTS).then_some(self as _)
    }
    fn photos_of(&self) -> Option<&dyn crm_chat_network::ProfilePhotos> {
        self.has(v::PROFILE_PHOTOS).then_some(self as _)
    }
    fn own_stories(&self) -> Option<&dyn crm_chat_network::OwnStories> {
        self.has(v::POST_STORIES).then_some(self as _)
    }
    fn story_feed(&self) -> Option<&dyn crm_chat_network::Stories> {
        self.has(v::STORIES).then_some(self as _)
    }
    fn posts_of(&self) -> Option<&dyn crm_chat_network::Posts> {
        self.has(v::POSTS).then_some(self as _)
    }
}

#[async_trait]
impl Edits for MockNetwork {
    async fn edit_message(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        text: &str,
    ) -> Result<Message> {
        let (key, _) = self.chat(id, chat_id)?;
        let message = mid(message)?;
        self.write(|state| {
            state.refuse("edit")?;
            state.edit(Who::device(id), &key, message, text)
        })
    }

    async fn replace_media(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        upload: Upload,
    ) -> Result<Message> {
        self.replaced(id, chat_id, message, &upload)
    }

    fn captions(&self) -> bool {
        self.has(v::EDIT_CAPTION)
    }

    fn replaces_media(&self) -> bool {
        self.has(v::REPLACE_MEDIA)
    }
}

#[async_trait]
impl Deletes for MockNetwork {
    async fn delete_messages(
        &self,
        id: &str,
        chat_id: &str,
        message_ids: &[String],
        revoke: bool,
    ) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        let ids = message_ids
            .iter()
            .map(|m| mid(m))
            .collect::<Result<Vec<_>>>()?;
        self.write(|state| {
            state.refuse("delete")?;
            // As the posed network's client refuses it.
            let chat = state.chat(&key)?;
            let deletes = poses::Deletes::of(self.inner.pose);
            let theirs = chat.kind == ChatKind::Dialog || chat.owner == Who::device(id).user;
            let allowed = ids.iter().filter_map(|id| chat.msg(*id)).all(|m| {
                // One that never went out is only here.
                if m.pending || m.failed.is_some() {
                    true
                } else if revoke {
                    deletes.for_all(m.from == Who::device(id).user, theirs)
                } else {
                    deletes.for_self()
                }
            });
            if !allowed {
                return Err(bad(if revoke {
                    "This message cannot be deleted for everyone"
                } else {
                    "A message is deleted for everyone here, not for you alone"
                }));
            }
            state.delete(Who::device(id), &key, &ids, revoke)
        })
    }

    fn for_all(&self) -> bool {
        poses::Deletes::of(self.inner.pose).for_all(true, true)
    }
}

#[async_trait]
impl DeleteChats for MockNetwork {
    async fn delete_chat(&self, id: &str, chat_id: &str, revoke: bool) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        self.write(|state| {
            let chat = state.chat(&key)?;
            let (kind, owner) = (chat.kind, chat.owner == Who::device(id).user);
            // As the chat's row says (`can_delete_for_all`).
            if revoke && kind != ChatKind::Dialog && !owner {
                return Err(bad("Only the owner can delete this chat for everyone"));
            }
            if matches!(kind, ChatKind::Group | ChatKind::Channel) {
                // The owner's "for everyone" takes the group down.
                if revoke {
                    drop_member_event(state, id, &key);
                    state.world.chats.remove(&key);
                    return Ok(());
                }
                let chat = state.chat_mut(&key)?;
                chat.members.retain(|m| m != Who::device(id).user);
                drop_member_event(state, id, &key);
                return Ok(());
            }
            let ids: Vec<u64> = state.chat(&key)?.messages.iter().map(|m| m.id).collect();
            state.delete(Who::device(id), &key, &ids, revoke)?;
            // A private chat leaves the list until its next message; Saved
            // Messages stay, empty.
            if kind == ChatKind::Dialog {
                state
                    .chat_mut(&key)?
                    .users
                    .entry(Who::device(id).user.into())
                    .or_default()
                    .hidden = true;
                drop_member_event(state, id, &key);
            }
            Ok(())
        })
    }
}

/// A left a chat: its row goes from the page's list (a preview with no
/// place in any list).
pub(crate) fn drop_member_event(state: &mut State, id: &str, key: &str) {
    let mut preview = match state.chat(key) {
        Ok(chat) => state.preview(chat, Who::device(id)),
        Err(_) => return,
    };
    preview.order = "0".into();
    state.tell_a(|_, account| {
        (account == id).then(|| LiveEvent::Preview {
            preview: preview.clone(),
        })
    });
}

#[async_trait]
impl Forwards for MockNetwork {
    async fn forward_messages(
        &self,
        id: &str,
        from_chat_id: &str,
        message_ids: &[String],
        to_chat_id: &str,
    ) -> Result<Vec<Message>> {
        self.forward_how(
            id,
            from_chat_id,
            message_ids,
            to_chat_id,
            &ForwardHow::default(),
        )
        .await
    }

    fn hides_sender(&self) -> bool {
        self.has(v::HIDE_FORWARD_SENDER)
    }

    fn hides_caption(&self) -> bool {
        self.has(v::HIDE_FORWARD_CAPTION)
    }

    async fn forward_how(
        &self,
        id: &str,
        from_chat_id: &str,
        message_ids: &[String],
        to_chat_id: &str,
        how: &ForwardHow,
    ) -> Result<Vec<Message>> {
        if how.hide_caption && !how.hide_sender {
            return Err(bad("Only a copy can go without its caption"));
        }
        let (from, _) = self.chat(id, from_chat_id)?;
        let (to, thread) = self.chat(id, to_chat_id)?;
        let ids = message_ids
            .iter()
            .map(|m| mid(m))
            .collect::<Result<Vec<_>>>()?;
        self.send(|state| {
            let mut copies = Vec::new();
            for message_id in ids {
                let mut content = forward_content(state, &from, message_id, &to, A)?;
                content.silent = how.silent;
                if how.hide_sender {
                    content.forward = None;
                }
                if let Some(media) = content.media.as_mut().filter(|_| how.hide_caption) {
                    media.caption.clear();
                    content.text.clear();
                    content.entities.clear();
                }
                let new = state.post(Who::device(id), &to, thread.clone(), content)?;
                copies.push(Self::message_in(state, id, &to, new)?);
            }
            Ok(copies)
        })
        .await
    }

    /// As Telegram: not out of a chat that protects its content, nor what
    /// was sent to be seen once.
    async fn forwards_itself(&self, id: &str, chat_id: &str, message_id: &str) -> Result<bool> {
        let (key, _) = self.chat(id, chat_id)?;
        let message = mid(message_id)?;
        self.read(|state| {
            let chat = state.chat(&key)?;
            Ok(!chat.protected
                && chat
                    .msg(message)
                    .is_some_and(|m| !m.media.as_ref().is_some_and(|media| media.secret)))
        })
    }

    fn names_origin(&self) -> bool {
        crate::manners::names_origin(self.inner.pose)
    }

    async fn forward_target(&self, id: &str, forward: &Forward) -> Result<ForwardTarget> {
        // Telegram's words (crates/telegram's `HIDDEN_ACCOUNT`).
        if forward.origin == crm_chat_core::ForwardOrigin::Hidden {
            return Ok(ForwardTarget::Notice {
                reason: "The account was hidden by the user".into(),
            });
        }
        self.read(|state| {
            let Ok(chat) = state.chat(&forward.chat_id) else {
                return Ok(ForwardTarget::Notice {
                    reason: "The message is not available".into(),
                });
            };
            let preview = state.preview(chat, Who::device(id));
            Ok(if forward.message_id.is_empty() {
                ForwardTarget::Chat { chat: preview }
            } else {
                ForwardTarget::Message {
                    chat: preview,
                    message_id: forward.message_id.clone(),
                }
            })
        })
    }
}

/// The content of a forwarded copy of message `message_id` of `from` in
/// `to`, by `user`.
pub(crate) fn forward_content(
    state: &State,
    from: &str,
    message_id: u64,
    to: &str,
    user: &str,
) -> Result<Content> {
    let chat = state.chat(from)?;
    let m = chat
        .msg(message_id)
        .ok_or_else(|| bad(format!("No message {message_id}")))?;
    let saved = notes_key(user) == to;
    Ok(Content {
        text: m.text.clone(),
        entities: m.entities.clone(),
        media: m.media.clone(),
        forward: Some(state.forward_of(from, m)),
        poll: m.poll.clone().map(|mut p| {
            p.votes.clear();
            // The copy is a poll of its own, without the original's end.
            p.close_date = 0;
            p
        }),
        // A live location's copy is the point it was at.
        location: m.location.clone().map(|l| Location { live: None, ..l }),
        contacts: m.contacts.clone(),
        link_preview: m.link_preview.clone(),
        extras: crm_chat_core::Extras {
            // A copy has no bot behind it, and comes without its effect.
            buttons: Vec::new(),
            effect: None,
            ..m.extras.clone()
        },
        saved_from: saved.then(|| from.to_owned()),
        ..Content::default()
    })
}

#[async_trait]
impl Resend for MockNetwork {
    async fn resend(&self, id: &str, chat_id: &str, message_ids: &[String]) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        let again = self.write(|state| {
            let mut again = false;
            for message in message_ids {
                again |= state.resend(id, &key, mid(message)?)?;
            }
            Ok(again)
        })?;
        if !again {
            self.network_changed(id).await?;
        }
        Ok(())
    }
}

#[async_trait]
impl Albums for MockNetwork {
    async fn send_album(
        &self,
        id: &str,
        chat_id: &str,
        uploads: Vec<Upload>,
    ) -> Result<Vec<Message>> {
        let (key, thread) = self.chat(id, chat_id)?;
        self.send(|state| {
            state.world.seq += 1;
            let album = format!("album-{}", state.world.seq);
            let mut sent = Vec::new();
            for upload in &uploads {
                let mut content = Self::upload_content(state, upload)?;
                content.album = Some(album.clone());
                let message_id = state.post(Who::device(id), &key, thread.clone(), content)?;
                sent.push(Self::message_in(state, id, &key, message_id)?);
            }
            Ok(sent)
        })
        .await
    }
}

#[async_trait]
impl Typing for MockNetwork {
    async fn chat_action(&self, id: &str, chat_id: &str, action: Activity) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        self.write(|state| state.activity(Who::device(id), &key, action))
    }
}

#[async_trait]
impl OnlineStatus for MockNetwork {
    async fn presence(&self, id: &str, chat_id: &str) -> Result<Presence> {
        let (key, _) = self.chat(id, chat_id)?;
        self.read(|state| {
            let chat = state.chat(&key)?;
            Ok(match chat.kind {
                ChatKind::Dialog => chat
                    .members
                    .iter()
                    .find(|m| m.as_str() != Who::device(id).user)
                    // Who is hidden from is hidden too, as on Telegram.
                    .filter(|other| !state.world.a_hidden_from.contains(*other))
                    .map_or(Presence::Hidden, |other| state.presence_for_a(other)),
                _ => Presence::Hidden,
            })
        })
    }

    async fn set_online(&self, id: &str, online: bool) -> Result<()> {
        self.write(|state| {
            state.session(id)?;
            state.rt.sessions.entry(id.to_owned()).or_default().online = Some(online);
            if !online {
                state.world.a_seen = state.now();
            }
            Ok(())
        })
    }

    fn statuses(&self) -> &'static [StatusKind] {
        if self.has(v::OWN_STATUS) {
            &StatusKind::ALL
        } else {
            &[]
        }
    }

    fn notes(&self) -> bool {
        self.has(v::OWN_NOTE)
    }

    async fn own_status(&self, id: &str) -> Result<OwnStatus> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            Ok(state.world.own_status.clone())
        })
    }

    async fn set_own_status(&self, id: &str, status: &OwnStatus) -> Result<()> {
        self.write(|state| {
            Self::signed_in(state, id)?;
            state.world.own_status = status.clone();
            Ok(())
        })
    }

    fn hides_online(&self) -> bool {
        self.has(v::HIDE_ONLINE)
    }

    async fn hide_online(&self, id: &str, chat_id: &str, hidden: bool) -> Result<bool> {
        let (key, _) = self.chat(id, chat_id)?;
        self.write(|state| {
            let chat = state.chat(&key)?;
            let other = match chat.kind {
                ChatKind::Dialog => chat
                    .members
                    .iter()
                    .find(|m| m.as_str() != Who::device(id).user)
                    .cloned(),
                _ => None,
            }
            .ok_or_else(|| bad("This is no chat with one person"))?;
            let from = &mut state.world.a_hidden_from;
            Ok(if hidden {
                from.insert(other)
            } else {
                from.remove(&other)
            })
        })
    }
}

#[async_trait]
impl MessagePins for MockNetwork {
    async fn pinned_message(&self, id: &str, chat_id: &str) -> Result<Option<Message>> {
        let (key, _) = self.chat(id, chat_id)?;
        self.read(|state| state.pinned_message(&key, Who::device(id)))
    }

    async fn set_message_pinned(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        pinned: bool,
    ) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        let message = mid(message)?;
        self.write(|state| {
            state.refuse("pin")?;
            state.pin_message(Who::device(id), &key, message, pinned)
        })
    }

    async fn pinned_messages(
        &self,
        id: &str,
        chat_id: &str,
        from: Option<&str>,
    ) -> Result<SharedPage> {
        self.pins(id, chat_id, from)
    }

    async fn pin_with_notice(&self, id: &str, chat_id: &str, message: &str) -> Result<()> {
        self.pin_loudly(id, chat_id, message)
    }

    fn many_pins(&self) -> bool {
        self.has(v::MANY_PINS)
    }

    fn pin_notice(&self) -> bool {
        self.has(v::PIN_NOTICE)
    }
}

#[async_trait]
impl PinChats for MockNetwork {
    async fn set_pinned(
        &self,
        id: &str,
        chat_id: &str,
        pinned: bool,
        _archived: bool,
    ) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        self.write(|state| {
            state.set_member(Who::device(id).user, &key, |m, seq| {
                m.pinned = pinned;
                m.pin_seq = seq;
            })
        })
    }

    fn orders(&self) -> bool {
        self.has(v::ORDER_PINS)
    }

    async fn order_pinned(&self, id: &str, chat_ids: &[String], _archived: bool) -> Result<()> {
        self.pins_in_order(id, chat_ids)
    }
}

#[async_trait]
impl Archive for MockNetwork {
    async fn set_archived(&self, id: &str, chat_id: &str, archived: bool) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        self.write(|state| {
            state.refuse("archive")?;
            state.set_member(Who::device(id).user, &key, |m, _| m.archived = archived)
        })
    }
}

#[async_trait]
impl Mute for MockNetwork {
    async fn set_muted(&self, id: &str, chat_id: &str, muted: bool) -> Result<()> {
        self.mute_until(id, chat_id, muted, 0)
    }

    /// `quiet.rs`, as the rest.
    fn for_a_time(&self) -> bool {
        self.has(v::MUTE_FOR)
    }

    async fn mute_for(&self, id: &str, chat_id: &str, seconds: u32) -> Result<()> {
        self.mute_seconds(id, chat_id, seconds)
    }

    fn levels(&self) -> &'static [NoticeLevel] {
        if self.has(v::NOTICE_LEVELS) {
            &NoticeLevel::ALL
        } else {
            &[]
        }
    }

    async fn notice_level(&self, id: &str, chat_id: &str) -> Result<NoticeLevel> {
        self.level_of(id, chat_id)
    }

    async fn set_notice_level(&self, id: &str, chat_id: &str, level: NoticeLevel) -> Result<()> {
        self.set_level(id, chat_id, level)
    }
}

#[async_trait]
impl MarkUnread for MockNetwork {
    async fn set_chat_read(&self, id: &str, chat_id: &str, read: bool) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        self.write(|state| {
            if read {
                state.read_all(Who::device(id), &key)
            } else {
                state.set_member(Who::device(id).user, &key, |m, _| m.marked_unread = true)
            }
        })
    }
}

#[async_trait]
impl PrivateReading for MockNetwork {
    async fn read_privately(&self, id: &str, chat_id: &str, message_ids: &[String]) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        let upto = message_ids.iter().filter_map(|m| mid(m).ok()).max();
        self.write(|state| {
            let upto = match upto {
                Some(upto) => upto,
                None if message_ids.is_empty() => state.newest(&key)?,
                None => return Ok(()),
            };
            state.read_here(id, &key, upto)
        })
    }

    fn syncs(&self) -> bool {
        self.has(v::PRIVATE_READING_SYNC)
    }
}

#[async_trait]
impl AutoDelete for MockNetwork {
    fn new_chats(&self) -> bool {
        self.has(v::NEW_CHAT_TIMER)
    }

    async fn new_chat_timer(&self, id: &str) -> Result<i32> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            Ok(state.world.account_settings.new_chat_timer)
        })
    }

    async fn set_new_chat_timer(&self, id: &str, seconds: i32) -> Result<i32> {
        self.write(|state| {
            Self::signed_in(state, id)?;
            state.world.account_settings.new_chat_timer = seconds.max(0);
            Ok(seconds.max(0))
        })
    }

    fn auto_delete_times(&self) -> &'static [i32] {
        match self.inner.pose {
            crm_chat_core::Network::WhatsApp => &[86_400, 604_800, 7_776_000],
            _ => &[86_400, 604_800, 2_678_400],
        }
    }

    async fn set_auto_delete(&self, id: &str, chat_id: &str, seconds: i32) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        self.write(|state| {
            state.chat_mut(&key)?.auto_delete = seconds.max(0);
            let seconds = seconds.max(0);
            state.tell_line(Who::device(id), &key, ServiceEvent::Timer { seconds })?;
            state.refresh(&key);
            Ok(())
        })
    }
}

#[async_trait]
impl Search for MockNetwork {
    async fn find_messages(&self, id: &str, query: &SearchQuery) -> Result<FoundPage> {
        self.finds(id, query)
    }

    fn search_filters(&self) -> bool {
        self.has(v::SEARCH_FILTERS)
    }

    fn public_posts(&self) -> bool {
        self.has(v::PUBLIC_POSTS)
    }

    fn whole(&self) -> bool {
        self.has(v::WHOLE_SEARCH)
    }

    fn on_enter(&self) -> bool {
        self.has(v::SEARCH_ON_ENTER)
    }

    async fn search_chats(&self, id: &str, query: &str) -> Result<Vec<FoundChat>> {
        let query = query.to_lowercase();
        self.read(|state| {
            Self::signed_in(state, id)?;
            let who = Who::device(id);
            Ok(state
                .world
                .chats
                .values()
                .filter(|chat| {
                    let title = chat.title_for(Who::device(id).user).to_lowercase();
                    (title.contains(&query) || chat.username.contains(&query))
                        && (state.listed(chat, Who::device(id).user) || !chat.username.is_empty())
                        && chat.request_for.as_deref() != Some(Who::device(id).user)
                })
                .map(|chat| FoundChat {
                    row: state.preview(chat, who),
                    global: !chat.members.iter().any(|m| m == Who::device(id).user),
                })
                .collect())
        })
    }

    async fn search_messages(&self, id: &str, query: &str) -> Result<Vec<FoundMessage>> {
        let query = query.to_lowercase();
        self.read(|state| {
            Self::signed_in(state, id)?;
            let who = Who::device(id);
            let mut found = Vec::new();
            for chat in state
                .world
                .chats
                .values()
                .filter(|c| state.listed(c, Who::device(id).user))
            {
                for m in &chat.messages {
                    if !m.deleted
                        && state.visible(chat, m, who, m.thread.as_deref())
                        && m.text.to_lowercase().contains(&query)
                    {
                        found.push((
                            m.date,
                            FoundMessage {
                                chat_id: State::chat_id(who, &chat.key, None),
                                message: state.view_message(chat, m, who),
                            },
                        ));
                    }
                }
            }
            found.sort_by_key(|x| std::cmp::Reverse(x.0));
            Ok(found.into_iter().map(|(_, f)| f).collect())
        })
    }

    async fn search_chat_messages(
        &self,
        id: &str,
        chat_id: &str,
        query: &str,
    ) -> Result<Vec<Message>> {
        self.search_chat_from(id, chat_id, query, None).await
    }

    async fn search_chat_from(
        &self,
        id: &str,
        chat_id: &str,
        query: &str,
        sender: Option<&str>,
    ) -> Result<Vec<Message>> {
        let (key, thread) = self.chat(id, chat_id)?;
        let query = query.to_lowercase();
        self.read(|state| {
            let mut found: Vec<Message> = state
                .visible_messages(&key, thread.as_deref(), Who::device(id))?
                .into_iter()
                .filter(|m| !m.deleted && m.text.to_lowercase().contains(&query))
                .filter(|m| sender.is_none_or(|s| m.sender.as_ref().is_some_and(|x| x.id == s)))
                .collect();
            found.reverse();
            Ok(found)
        })
    }

    async fn chat_members(&self, id: &str, chat_id: &str, query: &str) -> Result<Vec<Sender>> {
        let (key, _) = self.chat(id, chat_id)?;
        let query = query.to_lowercase();
        self.read(|state| {
            Ok(state
                .chat(&key)?
                .members
                .iter()
                .filter(|m| name_of(m).to_lowercase().contains(&query))
                .map(|m| Sender {
                    id: format!("user:{m}"),
                    name: name_of(m).into(),
                })
                .collect())
        })
    }
}

#[async_trait]
impl Jump for MockNetwork {
    async fn message_at(&self, id: &str, chat_id: &str, date: i32) -> Result<Option<String>> {
        self.at_date(id, chat_id, date)
    }

    fn by_date(&self) -> bool {
        self.has(v::JUMP_TO_DATE)
    }

    async fn messages_around(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
    ) -> Result<Vec<Message>> {
        let (key, thread) = self.chat(id, chat_id)?;
        let target = mid(message)?;
        self.read(|state| {
            let all = state.visible_messages(&key, thread.as_deref(), Who::device(id))?;
            let at = all
                .iter()
                .position(|m| mid(&m.id).unwrap_or(0) >= target)
                .unwrap_or(all.len().saturating_sub(1));
            let start = at.saturating_sub(20);
            let end = (at + 21).min(all.len());
            Ok(all[start..end].to_vec())
        })
    }

    async fn messages_after(&self, id: &str, chat_id: &str, after: &str) -> Result<Vec<Message>> {
        let (key, thread) = self.chat(id, chat_id)?;
        let after = mid(after)?;
        self.read(|state| {
            let page = state.world.settings.page;
            Ok(state
                .visible_messages(&key, thread.as_deref(), Who::device(id))?
                .into_iter()
                .filter(|m| mid(&m.id).unwrap_or(0) > after)
                .take(page)
                .collect())
        })
    }
}

#[async_trait]
impl Polls for MockNetwork {
    fn quizzes(&self) -> bool {
        self.has(v::QUIZZES)
    }

    fn explains(&self) -> bool {
        self.has(v::EXPLAIN_QUIZZES)
    }

    fn closes(&self) -> bool {
        self.has(v::CLOSE_POLLS)
    }

    fn open_polls(&self) -> bool {
        self.has(v::OPEN_POLLS)
    }

    fn poll_photos(&self) -> bool {
        self.has(v::POLL_PHOTOS)
    }

    async fn poll_voters_page(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        option_id: i32,
        from: Option<&str>,
    ) -> Result<PeoplePage> {
        self.voters(id, chat_id, message, option_id, from)
    }

    async fn add_poll_option(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        text: &str,
    ) -> Result<()> {
        self.add_option(id, chat_id, message, text)
    }

    async fn send_poll(
        &self,
        id: &str,
        chat_id: &str,
        poll: &NewPoll,
        options: &SendOptions,
    ) -> Result<Message> {
        let (key, thread) = self.chat(id, chat_id)?;
        self.send(|state| {
            let content = poll_content(state, poll, options)?;
            let message_id = state.post(Who::device(id), &key, thread, content)?;
            Self::message_in(state, id, &key, message_id)
        })
        .await
    }

    async fn vote(&self, id: &str, chat_id: &str, message: &str, option_ids: &[i32]) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        let message = mid(message)?;
        self.write(|state| vote(state, Who::device(id), &key, message, option_ids))
    }

    async fn poll_voters(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        option_id: i32,
    ) -> Result<Vec<String>> {
        let (key, _) = self.chat(id, chat_id)?;
        let message = mid(message)?;
        self.read(|state| {
            let m = state
                .chat(&key)?
                .msg(message)
                .ok_or_else(|| bad("No such poll"))?;
            Ok(m.poll
                .as_ref()
                .map(|p| {
                    p.votes
                        .iter()
                        .filter(|(_, v)| v.contains(&option_id))
                        .map(|(u, _)| name_of(u).to_owned())
                        .collect()
                })
                .unwrap_or_default())
        })
    }

    async fn stop_poll(&self, id: &str, chat_id: &str, message: &str) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        let message = mid(message)?;
        self.write(|state| close_poll(state, Who::device(id), &key, message))
    }
}

/// A new poll's message content.
pub(crate) fn poll_content(
    state: &mut State,
    poll: &NewPoll,
    options: &SendOptions,
) -> Result<Content> {
    let mut picture = |upload: &Upload| {
        let content = MockNetwork::upload_content(state, upload)?;
        Ok::<_, Error>(content.media)
    };
    let photo = poll.photo.as_ref().map(&mut picture).transpose()?.flatten();
    let option_photos = poll
        .options
        .iter()
        .zip(poll.option_photos.iter().chain(std::iter::repeat(&None)))
        .filter(|(option, _)| !option.trim().is_empty())
        .map(|(_, upload)| upload.as_ref().map(&mut picture).transpose())
        .map(|media| media.map(Option::flatten))
        .collect::<Result<Vec<_>>>()?;
    // As Telegram's client sends it: options trimmed, the empty ones (the
    // dialog's next, unfilled field) left out, a quiz's right option counted
    // among those left.
    let kept: Vec<String> = poll
        .options
        .iter()
        .map(|option| option.trim().to_owned())
        .filter(|option| !option.is_empty())
        .collect();
    let correct = poll
        .correct
        .and_then(|place| usize::try_from(place).ok())
        .and_then(|place| poll.options.get(place))
        .and_then(|chosen| kept.iter().position(|option| option == chosen.trim()))
        .and_then(|place| i32::try_from(place).ok());
    Ok(Content {
        text: String::new(),
        poll: Some(PollData {
            about: poll.about.trim().to_owned(),
            photo,
            option_photos,
            open: poll.open && !poll.quiz,
            question: poll.question.trim().to_owned(),
            options: kept,
            anonymous: poll.anonymous,
            multiple: poll.multiple && !poll.quiz,
            quiz: poll.quiz,
            correct,
            explanation: poll.explanation.clone(),
            closed: false,
            close_date: poll.duration.max(0),
            ..PollData::default()
        }),
        silent: options.silent,
        schedule: options.schedule,
        ..Content::default()
    })
}

/// `who` votes (no options: takes the vote back).
pub(crate) fn vote(
    state: &mut State,
    who: Who,
    key: &str,
    message: u64,
    options: &[i32],
) -> Result<()> {
    let now = state.now();
    {
        let chat = state.chat_mut(key)?;
        let m = chat
            .messages
            .iter_mut()
            .find(|m| m.id == message)
            .ok_or_else(|| bad("No such poll"))?;
        let poll = m.poll.as_mut().ok_or_else(|| bad("Not a poll"))?;
        if poll.closed || (poll.close_date > 0 && poll.close_date <= now) {
            return Err(bad("The poll is closed"));
        }
        if options.is_empty() {
            if poll.quiz {
                return Err(bad("A quiz answer cannot be taken back"));
            }
            poll.votes.remove(who.user);
        } else {
            if poll.quiz && poll.votes.contains_key(who.user) {
                return Err(bad("The quiz was answered already"));
            }
            if options
                .iter()
                .any(|o| *o < 0 || *o as usize >= poll.options.len())
            {
                return Err(bad("No such option"));
            }
            let chosen: Vec<i32> = if poll.multiple {
                options
                    .iter()
                    .copied()
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect()
            } else {
                options[..1].to_vec()
            };
            poll.votes.insert(who.user.to_owned(), chosen);
            poll.voted_at.insert(who.user.to_owned(), now);
        }
    }
    poll_changed(state, key, message);
    Ok(())
}

pub(crate) fn close_poll(state: &mut State, _who: Who, key: &str, message: u64) -> Result<()> {
    {
        let chat = state.chat_mut(key)?;
        let m = chat
            .messages
            .iter_mut()
            .find(|m| m.id == message)
            .ok_or_else(|| bad("No such poll"))?;
        m.poll.as_mut().ok_or_else(|| bad("Not a poll"))?.closed = true;
    }
    poll_changed(state, key, message);
    Ok(())
}

pub(crate) fn poll_changed(state: &mut State, key: &str, message: u64) {
    state.tell_a(|state, account| {
        let chat = state.world.chats.get(key)?;
        let m = chat.msg(message)?;
        let viewer = Who::device(account);
        let view = state.view_message(chat, m, viewer);
        Some(LiveEvent::Edited {
            chat_id: State::chat_id(viewer, key, None),
            message_id: message.to_string(),
            text: view.text,
            entities: view.entities,
            media: None,
            poll: view.poll,
            link_preview: None,
        })
    });
}

#[async_trait]
impl Scheduling for MockNetwork {
    async fn scheduled_messages(&self, id: &str, chat_id: &str) -> Result<Vec<Message>> {
        let (key, _) = self.chat(id, chat_id)?;
        self.read(|state| {
            let chat = state.chat(&key)?;
            Ok(chat
                .messages
                .iter()
                .filter(|m| m.scheduled.is_some() && m.from == Who::device(id).user)
                .map(|m| state.view_message(chat, m, Who::device(id)))
                .collect())
        })
    }

    async fn reschedule(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        schedule: Option<Schedule>,
    ) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        let message = mid(message)?;
        self.write(|state| {
            {
                let chat = state.chat_mut(&key)?;
                let m = chat
                    .messages
                    .iter_mut()
                    .find(|m| m.id == message && m.scheduled.is_some())
                    .ok_or_else(|| bad("No such scheduled message"))?;
                m.scheduled = Some(schedule.unwrap_or(Schedule::At { date: 0 }));
            }
            state.tick();
            state.refresh(&key);
            Ok(())
        })
    }
}

#[async_trait]
impl Stickers for MockNetwork {
    fn public_packs(&self) -> bool {
        self.has(v::STICKER_PACKS)
    }

    async fn sticker_packs(&self, id: &str) -> Result<Vec<StickerPack>> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            Ok(state
                .world
                .packs
                .iter()
                // Where nothing is added, the packs are the network's own.
                .filter(|p| !self.public_packs() || state.world.installed.contains(&p.id))
                .map(|p| Self::pack(state, p, false))
                .collect())
        })
    }

    async fn sticker_pack(&self, _id: &str, set: &str) -> Result<StickerPack> {
        self.read(|state| {
            state
                .world
                .packs
                .iter()
                .find(|p| p.id == set)
                .map(|p| Self::pack(state, p, true))
                .ok_or_else(|| bad(format!("No sticker pack {set}")))
        })
    }

    async fn sticker_pack_named(&self, _id: &str, name: &str) -> Result<StickerPack> {
        self.read(|state| {
            state
                .world
                .packs
                .iter()
                .find(|p| p.name == name || p.title == name || p.id == name)
                .map(|p| Self::pack(state, p, true))
                .ok_or_else(|| bad(format!("No sticker pack {name:?}")))
        })
    }

    async fn recent_stickers(&self, _id: &str) -> Result<Vec<StickerItem>> {
        self.read(|state| {
            Ok(state
                .world
                .recent_stickers
                .iter()
                .filter_map(|file_id| {
                    state.world.packs.iter().find_map(|p| {
                        p.stickers
                            .iter()
                            .position(|(f, _)| f == file_id)
                            .map(|i| Self::sticker_item(state, p, i))
                    })
                })
                .collect())
        })
    }

    async fn set_sticker_pack_installed(
        &self,
        _id: &str,
        set: &str,
        installed: bool,
    ) -> Result<()> {
        self.write(|state| {
            if !state.world.packs.iter().any(|p| p.id == set) {
                return Err(bad(format!("No sticker pack {set}")));
            }
            if installed {
                state.world.installed.insert(set.to_owned());
            } else {
                state.world.installed.remove(set);
            }
            Ok(())
        })
    }

    async fn send_sticker(
        &self,
        id: &str,
        chat_id: &str,
        sticker: StickerItem,
        reply_to: Option<&str>,
    ) -> Result<Message> {
        let options = SendOptions::default();
        self.send_sticker_as(id, chat_id, sticker, reply_to, &options)
            .await
    }

    async fn send_sticker_as(
        &self,
        id: &str,
        chat_id: &str,
        sticker: StickerItem,
        reply_to: Option<&str>,
        options: &SendOptions,
    ) -> Result<Message> {
        let (key, thread) = self.chat(id, chat_id)?;
        let mut answer = self.content("", reply_to, options)?;
        self.answer_in(id, &mut answer, options)?;
        self.send(|state| {
            let content = Content {
                media: sticker_content(state, &sticker).media,
                ..answer
            };
            state
                .world
                .recent_stickers
                .retain(|f| *f != sticker.file_id);
            state.world.recent_stickers.insert(0, sticker.file_id);
            let message_id = state.post(Who::device(id), &key, thread, content)?;
            Self::message_in(state, id, &key, message_id)
        })
        .await
    }
}

/// A sticker message's content.
pub(crate) fn sticker_content(state: &State, sticker: &StickerItem) -> Content {
    let mut media = state.media_for(MediaKind::Sticker, sticker.file_id);
    media.width = sticker.width;
    media.height = sticker.height;
    media.set_id = Some(sticker.set_id.clone());
    media.mime = sticker.mime.clone();
    Content {
        media: Some(media),
        ..Content::default()
    }
}

#[async_trait]
impl CustomEmojis for MockNetwork {
    async fn custom_emoji(&self, _id: &str, ids: &[String]) -> Result<Vec<CustomEmoji>> {
        self.read(|state| {
            let Some(pack) = state
                .world
                .packs
                .iter()
                .find(|p| p.id == format::CUSTOM_EMOJI.2)
            else {
                return Ok(Vec::new());
            };
            let (file_id, emoji) = pack.stickers[0].clone();
            Ok(ids
                .iter()
                .filter(|id| id.as_str() == format::CUSTOM_EMOJI.1)
                .map(|id| CustomEmoji {
                    id: id.clone(),
                    file_id,
                    mime: "image/png".into(),
                    thumb_file_id: None,
                    emoji: emoji.clone(),
                })
                .collect())
        })
    }

    fn has_packs(&self) -> bool {
        self.has(v::EMOJI_PACKS)
    }

    async fn emoji_packs(&self, id: &str, chat_id: &str) -> Result<Vec<EmojiPack>> {
        self.chat(id, chat_id)?;
        let ids = [format::CUSTOM_EMOJI.1.to_owned()];
        let emoji = self.custom_emoji(id, &ids).await?;
        Ok(vec![EmojiPack {
            id: format::CUSTOM_EMOJI.2.into(),
            title: "Test pack".into(),
            emoji: emoji
                .into_iter()
                .map(|emoji| PackEmoji {
                    emoji,
                    name: format::CUSTOM_EMOJI.0.trim_matches(':').into(),
                    insert: format::CUSTOM_EMOJI.0.into(),
                })
                .collect(),
        }])
    }
}

#[async_trait]
impl Forums for MockNetwork {
    async fn forum_topics(
        &self,
        id: &str,
        chat_id: &str,
        _next: Option<&str>,
    ) -> Result<TopicPage> {
        let (key, thread) = self.chat(id, chat_id)?;
        self.read(|state| {
            let chat = state.chat(&key)?;
            if !chat.forum {
                return Err(bad("Not a forum"));
            }
            let within = Self::holds_posts(state, &key, thread.as_deref());
            let parent = |topic: &i32| chat.room.topics.get(topic).and_then(|kept| kept.parent);
            let topics: Vec<ForumTopic> = chat
                .topics
                .iter()
                .filter(|(topic, _)| parent(topic) == within)
                .map(|(topic, name)| Self::topic(state, id, chat, *topic, name))
                .collect();
            Ok(TopicPage {
                total: topics.len() as i32,
                topics,
                next: None,
            })
        })
    }

    async fn forum_topic(&self, id: &str, chat_id: &str, topic_id: i32) -> Result<ForumTopic> {
        let (key, _) = self.chat(id, chat_id)?;
        self.read(|state| {
            let chat = state.chat(&key)?;
            let name = chat
                .topics
                .get(&topic_id)
                .ok_or_else(|| bad(format!("No topic {topic_id}")))?;
            Ok(Self::topic(state, id, chat, topic_id, name))
        })
    }

    async fn create_forum(&self, id: &str, title: &str) -> Result<String> {
        self.write(|state| {
            Self::signed_in(state, id)?;
            let key = Self::new_chat_key(state, "forum");
            let mut chat = new_chat(&key, ChatKind::Group, title, A);
            chat.forum = true;
            chat.topics.insert(1, "General".into());
            state.world.chats.insert(key.clone(), chat);
            state.refresh(&key);
            Ok(State::chat_id(Who::device(id), &key, None))
        })
    }

    async fn make_forum(&self, id: &str, chat_id: &str) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        self.write(|state| {
            let chat = state.chat_mut(&key)?;
            chat.forum = true;
            chat.topics.entry(1).or_insert_with(|| "General".into());
            state.refresh(&key);
            Ok(())
        })
    }

    async fn create_topic(&self, id: &str, chat_id: &str, name: &str) -> Result<TopicInfo> {
        let (key, _) = self.chat(id, chat_id)?;
        self.write(|state| {
            let chat = state.chat_mut(&key)?;
            if !chat.forum {
                return Err(bad("Not a forum"));
            }
            let topic = chat.topics.keys().max().copied().unwrap_or(1) + 1;
            chat.topics.insert(topic, name.to_owned());
            // Telegram tells of a new topic too.
            state.topic_changed(&key, topic, |_| ())?;
            Ok(Self::topic(state, id, state.chat(&key)?, topic, name).info)
        })
    }

    fn starts_threads(&self) -> bool {
        self.has(v::START_THREADS)
    }

    /// A thread is a topic of its own here.
    async fn start_thread(
        &self,
        id: &str,
        chat_id: &str,
        thread: &crm_chat_core::NewThread,
    ) -> Result<ForumTopic> {
        let (key, within) = self.chat(id, chat_id)?;
        if thread.name.trim().is_empty() {
            return Err(bad("Give the thread a name"));
        }
        let topic = self.create_topic(id, chat_id, thread.name.trim()).await?.id;
        self.write(|state| {
            if let Some(parent) = Self::holds_posts(state, &key, within.as_deref()) {
                state.topic_changed(&key, topic, |kept| kept.parent = Some(parent))?;
            }
            if !thread.text.is_empty() {
                let content = Content::text(&thread.text);
                state.post(Who::device(id), &key, Some(format!("t{topic}")), content)?;
            }
            Ok(Self::topic(
                state,
                id,
                state.chat(&key)?,
                topic,
                thread.name.trim(),
            ))
        })
    }

    fn manages(&self) -> bool {
        self.has(v::MANAGE_TOPICS)
    }

    async fn topic_icons(&self, _id: &str) -> Result<Vec<crm_chat_core::TopicIcon>> {
        Ok(Self::icons())
    }

    async fn edit_topic(
        &self,
        id: &str,
        chat_id: &str,
        topic_id: i32,
        name: &str,
        icon: Option<&str>,
    ) -> Result<()> {
        self.name_topic(id, chat_id, topic_id, name, icon)
    }

    async fn set_topic_closed(
        &self,
        id: &str,
        chat_id: &str,
        topic_id: i32,
        closed: bool,
    ) -> Result<()> {
        self.change_topic(id, chat_id, topic_id, |kept| kept.closed = closed)
    }

    async fn set_topic_pinned(
        &self,
        id: &str,
        chat_id: &str,
        topic_id: i32,
        pinned: bool,
    ) -> Result<()> {
        self.change_topic(id, chat_id, topic_id, |kept| kept.pinned = pinned)
    }

    async fn set_topic_muted(
        &self,
        id: &str,
        chat_id: &str,
        topic_id: i32,
        muted: bool,
    ) -> Result<()> {
        self.mute_topic(id, chat_id, topic_id, muted)
    }
}

/// A chat its owner makes, with nobody else in it.
pub(crate) fn new_chat(key: &str, kind: ChatKind, title: &str, owner: &str) -> ChatData {
    let mut chat: ChatData = serde_json::from_value(serde_json::json!({
        "key": key, "kind": kind, "title": title, "username": "", "description": "",
        "dialog": null, "members": [owner], "owner": owner, "messages": [], "next_id": crate::world::ID_STEP,
        "users": {}, "auto_delete": 0, "forum": false, "topics": {}, "discussion": null,
        "request_for": null, "last_seq": 0
    }))
    .expect("a chat decodes");
    chat.users.insert(owner.to_owned(), Default::default());
    chat
}

#[async_trait]
impl Comments for MockNetwork {
    async fn comment_thread(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
    ) -> Result<CommentThread> {
        let (key, _) = self.chat(id, chat_id)?;
        let post = mid(message)?;
        self.read(|state| {
            let chat = state.chat(&key)?;
            let thread = format!("c{post}");
            let who = Who::device(id);
            let comments = state.visible_messages(&key, Some(&thread), who)?;
            let mark = chat.users.get(Who::device(id).user).map_or(0, |m| m.read);
            Ok(CommentThread {
                chat_id: State::chat_id(who, &key, Some(&thread)),
                title: "Comments".into(),
                count: comments.len() as i32,
                unread: comments
                    .iter()
                    .filter(|m| !m.outgoing && mid(&m.id).unwrap_or(0) > mark)
                    .count() as i32,
            })
        })
    }

    async fn discussion_group(&self, id: &str, chat_id: &str) -> Result<Option<String>> {
        let (key, _) = self.chat(id, chat_id)?;
        self.read(|state| {
            Ok(state
                .chat(&key)?
                .discussion
                .as_deref()
                .map(|group| State::chat_id(Who::device(id), group, None)))
        })
    }

    async fn set_discussion_group(&self, id: &str, channel_id: &str, group_id: &str) -> Result<()> {
        let (channel, _) = self.chat(id, channel_id)?;
        let (group, _) = self.chat(id, group_id)?;
        self.write(|state| {
            state.chat_mut(&channel)?.discussion = Some(group);
            Ok(())
        })
    }
}

#[async_trait]
impl Joining for MockNetwork {
    fn link_hosts(&self) -> &'static [&'static str] {
        crate::manners::link_hosts(self.inner.pose)
    }

    fn public_channels(&self) -> bool {
        self.has(v::JOIN)
    }

    fn channel_invites(&self) -> bool {
        self.has(v::CHANNEL_INVITES)
    }

    fn channel_admins(&self) -> bool {
        self.has(v::CHANNEL_ADMINS)
    }

    fn channel_media(&self) -> bool {
        self.has(v::CHANNEL_MEDIA)
    }

    fn makes_channels(&self) -> bool {
        self.has(v::NEW_CHANNEL)
    }

    async fn membership(&self, id: &str, chat_id: &str) -> Result<Membership> {
        let (key, _) = self.chat(id, chat_id)?;
        self.read(|state| Ok(Self::membership(state.chat(&key)?)))
    }

    async fn open_link(&self, id: &str, url: &str) -> Result<LinkTarget> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            let who = Who::device(id);
            let bot = url.split_once("?start=").and_then(|(at, start)| {
                let (key, _, _) = Self::resolve_link(state, at)?;
                let chat = state.chat(&key).ok().filter(|chat| chat.bot.is_some())?;
                Some((state.preview(chat, who), start.to_owned()))
            });
            if let Some((chat, start)) = bot {
                return Ok(LinkTarget::Bot { chat, start });
            }
            let Some((key, post, invite)) = Self::resolve_link(state, url) else {
                let invites = crate::manners::invites_at(state.pose);
                if without_scheme(url).starts_with(invites) || url.contains("joinchat") {
                    return Ok(LinkTarget::Notice {
                        reason: "This invite link is broken or has expired.".into(),
                    });
                }
                return Ok(LinkTarget::External);
            };
            let chat = state.chat(&key)?;
            let preview = state.preview(chat, who);
            let membership = Self::membership(chat);
            Ok(if invite {
                LinkTarget::Invite {
                    invite: InviteInfo {
                        link: url.into(),
                        title: chat.title_for(A),
                        kind: chat.kind,
                        description: chat.description.clone(),
                        members: chat.members.len() as i32,
                        photo: None,
                        mini: None,
                        request: false,
                        member: membership.member,
                    },
                    chat: Some(preview),
                }
            } else if let Some(post) = post {
                LinkTarget::Message {
                    chat: preview,
                    membership,
                    message_id: crate::manners::shown_id(state.pose, post),
                }
            } else {
                LinkTarget::Chat {
                    chat: preview,
                    membership,
                }
            })
        })
    }

    async fn join_chat(&self, id: &str, chat_id: &str) -> Result<Joined> {
        let (key, _) = self.chat(id, chat_id)?;
        self.write(|state| join(state, id, &key))
    }

    async fn join_by_invite(&self, id: &str, link: &str) -> Result<Joined> {
        self.write(|state| {
            let (key, _, _) = Self::resolve_link(state, link)
                .ok_or_else(|| bad("This invite link is broken or has expired."))?;
            join(state, id, &key)
        })
    }

    async fn invite_link(&self, id: &str, chat_id: &str) -> Result<String> {
        let (key, _) = self.chat(id, chat_id)?;
        self.write(|state| {
            let pose = state.pose;
            Ok(state.chat_mut(&key)?.main_link(pose))
        })
    }

    async fn set_public_name(&self, id: &str, chat_id: &str, name: &str) -> Result<String> {
        let (key, _) = self.chat(id, chat_id)?;
        let name = name.trim().trim_start_matches('@').to_owned();
        self.write(|state| {
            let taken = |chat: &ChatData| chat.key != key && chat.username == name;
            if !name.is_empty() && state.world.chats.values().any(taken) {
                return Err(bad("USERNAME_OCCUPIED"));
            }
            let chat = state.chat_mut(&key)?;
            if chat.owner != A {
                return Err(bad("CHAT_ADMIN_REQUIRED"));
            }
            chat.username.clone_from(&name);
            Ok(if name.is_empty() {
                name
            } else {
                let at = crate::manners::channels_at(self.inner.pose);
                format!("https://{at}{name}")
            })
        })
    }

    async fn create_chat(
        &self,
        id: &str,
        title: &str,
        description: &str,
        channel: bool,
    ) -> Result<ChatPreview> {
        self.write(|state| {
            Self::signed_in(state, id)?;
            let key = Self::new_chat_key(state, if channel { "channel" } else { "group" });
            let kind = if channel {
                ChatKind::Channel
            } else {
                ChatKind::Group
            };
            let mut chat = new_chat(&key, kind, title, A);
            chat.description = description.into();
            state.world.seq += 1;
            chat.last_seq = state.world.seq;
            state.world.chats.insert(key.clone(), chat);
            state.refresh(&key);
            Ok(state.preview(state.chat(&key)?, Who::device(id)))
        })
    }

    async fn add_member(&self, id: &str, chat_id: &str, user_id: &str) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        self.write(|state| {
            state.lets_in(&key, user_of(user_id))?;
            state.put_in(&key, Who::device(id), user_of(user_id))
        })
    }

    fn invites_members(&self) -> bool {
        self.has(v::INVITE_MEMBERS)
    }

    async fn invite_member(&self, id: &str, chat_id: &str, user_id: &str) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        self.send(|state| state.invite(id, &key, user_of(user_id)))
            .await
    }
}

/// A user id as `GroupAdmin` and `Joining::add_member` take it: `b` or
/// `user:b`.
fn user_of(user_id: &str) -> &str {
    user_id.strip_prefix("user:").unwrap_or(user_id)
}

#[async_trait]
impl GroupAdmin for MockNetwork {
    async fn own_user_id(&self, id: &str) -> Result<String> {
        self.read(|state| Self::signed_in(state, id))?;
        Ok(format!("user:{A}"))
    }

    async fn add_to_group(&self, id: &str, chat_id: &str, user: &str) -> Result<()> {
        self.add_member(id, chat_id, user).await
    }

    async fn create_group(&self, id: &str, title: &str, members: &[String]) -> Result<Chat> {
        self.write(|state| {
            Self::signed_in(state, id)?;
            for member in members {
                let user = user_of(member);
                if user == A || !crate::people::is_user(user) {
                    return Err(bad(format!("No user {member}")));
                }
            }
            let key = Self::new_chat_key(state, "group");
            let mut chat = new_chat(&key, ChatKind::Group, title, A);
            chat.auto_delete = state.world.account_settings.new_chat_timer;
            for member in members {
                let user = user_of(member).to_owned();
                if !chat.members.contains(&user) {
                    chat.members.push(user.clone());
                    chat.users.entry(user).or_default();
                }
            }
            state.world.seq += 1;
            chat.last_seq = state.world.seq;
            state.world.chats.insert(key.clone(), chat);
            state.refresh(&key);
            Ok(Chat {
                id: State::chat_id(Who::device(id), &key, None),
                title: title.to_owned(),
                kind: ChatKind::Group,
            })
        })
    }

    async fn leave_group(&self, id: &str, chat_id: &str) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        self.write(|state| {
            let chat = state.chat(&key)?;
            if chat.kind != ChatKind::Group {
                return Err(bad(format!("{chat_id} is not a group")));
            }
            if !chat.members.iter().any(|m| m == Who::device(id).user) {
                return Err(bad("A is not in this group"));
            }
            if chat.forum && chat.owner == Who::device(id).user && crate::forums::runs(self) {
                return Err(bad("This server is your own: delete it instead"));
            }
            state
                .chat_mut(&key)?
                .members
                .retain(|m| m != Who::device(id).user);
            drop_member_event(state, id, &key);
            Ok(())
        })
    }

    async fn delete_group(&self, id: &str, chat_id: &str) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        self.write(|state| {
            let chat = state.chat(&key)?;
            if chat.kind != ChatKind::Group {
                return Err(bad(format!("{chat_id} is not a group")));
            }
            if chat.owner != Who::device(id).user {
                return Err(bad("Only the group's owner can delete it"));
            }
            // Gone for everyone: A's row goes, then the chat itself.
            drop_member_event(state, id, &key);
            state.world.chats.remove(&key);
            Ok(())
        })
    }
}

/// A joins a chat (or accepts its message request).
pub(crate) fn join(state: &mut State, id: &str, key: &str) -> Result<Joined> {
    {
        let chat = state.chat_mut(key)?;
        if chat.request_for.as_deref() == Some(Who::device(id).user) {
            chat.request_for = None;
        }
        if !chat.members.iter().any(|m| m == Who::device(id).user) {
            chat.members.push(Who::device(id).user.into());
        }
        let last = chat.next_id.saturating_sub(crate::world::ID_STEP);
        let member = chat.users.entry(Who::device(id).user.into()).or_default();
        member.read = member.read.max(last);
    }
    state.world.seq += 1;
    let seq = state.world.seq;
    state.chat_mut(key)?.last_seq = seq;
    state.refresh(key);
    let preview = state.preview(state.chat(key)?, Who::device(id));
    Ok(Joined::Joined {
        chat: Box::new(preview),
    })
}

#[async_trait]
impl Profiles for MockNetwork {
    async fn chat_profile(&self, id: &str, chat_id: &str) -> Result<ChatProfile> {
        let (key, _) = self.chat(id, chat_id)?;
        self.read(|state| {
            let chat = state.chat(&key)?;
            Ok(ChatProfile {
                username: chat.username.clone(),
                phone: if chat.kind == ChatKind::Dialog {
                    "+999 66 000 0002".into()
                } else {
                    String::new()
                },
                // The other's own, as Telegram's profile of a private chat
                // has it too: the page shows it once.
                bio: match chat
                    .members
                    .iter()
                    .find(|m| m.as_str() != A)
                    .filter(|_| chat.kind == ChatKind::Dialog)
                {
                    Some(user) => state.bio_of(user),
                    None => chat.description.clone(),
                },
                members: chat.members.len() as i32,
                online: if chat.kind == ChatKind::Group {
                    state.online_in(chat)
                } else {
                    0
                },
                badge: chat.room.badge,
                birthday: chat.room.birthday,
                common: crate::rooms::common_count(state, id, chat),
                shop: chat.room.shop.clone(),
            })
        })
    }

    async fn set_description(&self, id: &str, chat_id: &str, text: &str) -> Result<()> {
        self.describe(id, chat_id, text)
    }

    async fn shared_media(
        &self,
        id: &str,
        chat_id: &str,
        kind: SharedKind,
        _from: Option<&str>,
        _topic: Option<&str>,
    ) -> Result<SharedPage> {
        let (key, thread) = self.chat(id, chat_id)?;
        self.read(|state| {
            let mut messages: Vec<Message> = state
                .visible_messages(&key, thread.as_deref(), Who::device(id))?
                .into_iter()
                .filter(|m| !m.deleted && Self::shared_kind(kind, m))
                .collect();
            messages.reverse();
            Ok(SharedPage {
                messages,
                next: None,
            })
        })
    }

    async fn shared_counts(
        &self,
        id: &str,
        chat_id: &str,
        _topic: Option<&str>,
    ) -> Result<Vec<SharedCount>> {
        let (key, thread) = self.chat(id, chat_id)?;
        self.read(|state| {
            let messages = state.visible_messages(&key, thread.as_deref(), Who::device(id))?;
            Ok(SharedKind::ALL
                .into_iter()
                .map(|kind| SharedCount {
                    kind,
                    count: messages
                        .iter()
                        .filter(|m| !m.deleted && Self::shared_kind(kind, m))
                        .count() as i32,
                })
                .collect())
        })
    }
}

#[async_trait]
impl SavedMessages for MockNetwork {
    async fn saved_messages(&self, id: &str) -> Result<Chat> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            Ok(Chat {
                id: State::chat_id(Who::device(id), &notes_key(Who::device(id).user), None),
                title: "Saved Messages".into(),
                kind: ChatKind::Saved,
            })
        })
    }
}

#[async_trait]
impl SavedTopics for MockNetwork {
    async fn saved_topics(&self, id: &str) -> Result<Vec<SavedTopic>> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            let notes = state.chat(&notes_key(Who::device(id).user))?;
            let mut topics: Vec<SavedTopic> = Vec::new();
            for m in notes.messages.iter().filter(|m| !m.deleted) {
                let source = m.saved_from.clone().unwrap_or_else(|| "me".into());
                let title = match state.world.chats.get(&source) {
                    Some(chat) => chat.title_for(Who::device(id).user),
                    None => "My notes".into(),
                };
                let kind = state
                    .world
                    .chats
                    .get(&source)
                    .map_or("saved", |c| match c.kind {
                        ChatKind::Dialog => "dialog",
                        ChatKind::Group => "group",
                        ChatKind::Channel => "channel",
                        ChatKind::Saved => "saved",
                    });
                topics.retain(|t| t.id != source);
                topics.insert(
                    0,
                    SavedTopic {
                        id: source,
                        title,
                        kind: kind.into(),
                        photo: None,
                        text: m.text.clone(),
                        date: m.date,
                        pinned: false,
                        order: m.id.to_string(),
                    },
                );
            }
            Ok(topics)
        })
    }

    async fn saved_topic_messages(
        &self,
        id: &str,
        topic: &str,
        _from: Option<&str>,
    ) -> Result<SharedPage> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            let key = notes_key(A);
            let notes = state.chat(&key)?;
            let who = Who::device(id);
            let mut messages: Vec<Message> = notes
                .messages
                .iter()
                .filter(|m| !m.deleted && m.saved_from.as_deref().unwrap_or("me") == topic)
                .map(|m| state.view_message(notes, m, who))
                .collect();
            messages.reverse();
            Ok(SharedPage {
                messages,
                next: None,
            })
        })
    }
}

/// Where a link's media downloads to, for one message.
struct MockSlot {
    network: MockNetwork,
    account: String,
    key: String,
    message: u64,
    staging: PathBuf,
}

#[async_trait]
impl LinkSlot for MockSlot {
    fn file(&self, index: usize) -> Result<(i32, PathBuf)> {
        // Negative, as the networks' own: apart from their files.
        self.network.write(|state| {
            let id = state.world.next_file.max(1);
            state.world.next_file = id + 1;
            let path = format!("link-{}-{index}-{id}", self.message);
            let dir = state.root.join("files");
            std::fs::create_dir_all(&dir).map_err(|e| bad(e.to_string()))?;
            let place = dir.join(&path);
            state.world.files.insert(
                -id,
                crate::world::FileData {
                    name: path.clone(),
                    mime: String::new(),
                    size: 0,
                    path,
                    sha256: String::new(),
                },
            );
            Ok((-id, place))
        })
    }

    fn staging(&self) -> PathBuf {
        self.staging.clone()
    }

    fn progress(&self, file_id: i32, done: i64, total: i64, complete: bool) {
        let mut state = self.network.lock();
        if let Some(rt) = state.rt.sessions.get_mut(&self.account) {
            rt.queue.push_back(LiveEvent::Progress {
                file_id,
                done,
                total,
                upload: false,
                complete,
            });
        }
        drop(state);
        self.network.inner.changes.fetch_add(1, Ordering::SeqCst);
        self.network.inner.changed.notify_waiters();
    }

    async fn kept(&self, url: &str) -> Result<Option<Message>> {
        self.network.read(|state| {
            let chat = state.chat(&self.key)?;
            Ok(chat
                .msg(self.message)
                .filter(|m| m.link_media.as_ref().is_some_and(|l| l.url == url))
                .map(|m| state.view_message(chat, m, Who::device(&self.account))))
        })
    }

    async fn keep(&self, media: crm_chat_core::LinkMedia) -> Result<Message> {
        self.network.write(|state| {
            state
                .chat_mut(&self.key)?
                .messages
                .iter_mut()
                .find(|m| m.id == self.message)
                .ok_or_else(|| bad("No such message"))?
                .link_media = Some(media);
            MockNetwork::message_in(state, &self.account, &self.key, self.message)
        })
    }
}

#[async_trait]
impl LinkDownloads for MockNetwork {
    async fn link_target(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
    ) -> Result<Box<dyn LinkSlot>> {
        let (key, _) = self.chat(id, chat_id)?;
        let message = mid(message_id)?;
        let staging = self.read(|state| state.root.join("links"));
        std::fs::create_dir_all(&staging).map_err(|e| bad(e.to_string()))?;
        Ok(Box::new(MockSlot {
            network: self.clone(),
            account: id.into(),
            key,
            message,
            staging,
        }))
    }
}

#[async_trait]
impl Backup for MockNetwork {
    async fn backup(&self, _id: &str, _chat_id: &str) -> Result<BackupState> {
        Ok(BackupState::Off)
    }

    async fn backup_check(&self, _id: &str) -> Result<BackupCheck> {
        Ok(BackupCheck {
            pin: false,
            attempts: None,
            refusal: None,
        })
    }

    async fn backup_restore(
        &self,
        _id: &str,
        _method: BackupMethod,
        _secret: Option<String>,
    ) -> Result<()> {
        Ok(())
    }
}

#[async_trait]
impl Backfill for MockNetwork {
    /// As TDLib's apps find it: a page of history at a time, back to the
    /// first, with a `HistoryProgress` after each page.
    async fn first_message(&self, id: &str, chat_id: &str) -> Result<Option<String>> {
        let (key, thread) = self.chat(id, chat_id)?;
        let fetched = format!("{key}/{}", thread.as_deref().unwrap_or(""));
        let (first, total, page, chat_id, known) = self.read(|state| -> Result<_> {
            let all = state.visible_messages(&key, thread.as_deref(), Who::device(id))?;
            Ok((
                all.first().map(|m| m.id.clone()),
                all.len() as u64,
                state.world.settings.page.max(1) as u64,
                State::chat_id(Who::device(id), &key, thread.as_deref()),
                state
                    .world
                    .sessions
                    .get(id)
                    .is_some_and(|s| s.fetched.contains(&fetched)),
            ))
        })?;
        // Fetched before: on this device already, no pages to wait for.
        if known {
            return Ok(first);
        }
        let mut loaded = 0;
        loop {
            loaded = (loaded + page).min(total);
            self.write(|state| {
                if let Some(rt) = state.rt.sessions.get_mut(id) {
                    rt.queue.push_back(LiveEvent::HistoryProgress {
                        chat_id: chat_id.clone(),
                        loaded,
                        total,
                        wait: 0,
                    });
                }
                Ok(())
            })?;
            if loaded >= total {
                break;
            }
            tokio::time::sleep(HISTORY_TICK).await;
        }
        self.write(|state| {
            if let Some(session) = state.world.sessions.get_mut(id) {
                session.fetched.insert(fetched);
            }
            Ok(())
        })?;
        Ok(first)
    }

    async fn cancel_first_message(&self, _id: &str, _chat_id: &str) -> Result<()> {
        Ok(())
    }

    async fn set_background_download(&self, id: &str, on: bool) -> Result<()> {
        let was = self.write(|state| {
            Self::signed_in(state, id)?;
            let was = state.world.background;
            state.world.background = on;
            Ok(was)
        })?;
        if on && !was {
            let network = self.clone();
            let account = id.to_owned();
            tokio::spawn(async move {
                loop {
                    tokio::time::sleep(Duration::from_millis(400)).await;
                    let going = network.write(|state| {
                        if !state.world.background {
                            return Ok(false);
                        }
                        let total = state
                            .world
                            .chats
                            .values()
                            .filter(|c| state.listed(c, A))
                            .count() as u32;
                        state.world.backfill_done += 1;
                        let done = state.world.backfill_done % (total.max(1) + 1);
                        if let Some(rt) = state.rt.sessions.get_mut(&account) {
                            rt.queue.push_back(LiveEvent::Backfill {
                                done,
                                total,
                                current: String::new(),
                                wait: 0,
                                finished: done == total,
                            });
                        }
                        Ok(true)
                    });
                    if !matches!(going, Ok(true)) {
                        break;
                    }
                }
            });
        }
        Ok(())
    }
}

#[async_trait]
impl Translate for MockNetwork {
    async fn translate(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        language: &str,
    ) -> Result<Translation> {
        let (key, _) = self.chat(id, chat_id)?;
        let message = mid(message)?;
        self.read(|state| {
            let m = state
                .chat(&key)?
                .msg(message)
                .ok_or_else(|| bad("No such message"))?;
            Ok(Translation {
                text: format::translate(&m.text, language),
            })
        })
    }
}

#[async_trait]
impl Details for MockNetwork {
    async fn message_details(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
    ) -> Result<MessageDetails> {
        let (key, _) = self.chat(id, chat_id)?;
        let message = mid(message_id)?;
        self.read(|state| {
            let chat = state.chat(&key)?;
            let m = chat.msg(message).ok_or_else(|| bad("No such message"))?;
            let linkable = !chat.username.is_empty()
                && matches!(chat.kind, ChatKind::Group | ChatKind::Channel);
            let peer = |user: &str| DetailsPeer {
                id: format!("user:{user}"),
                number: String::new(),
                name: name_of(user).into(),
                username: user.into(),
            };
            Ok(MessageDetails {
                id: message_id.into(),
                message_id: message_id.into(),
                chat_id: chat_id.into(),
                date: m.date,
                edit_date: if m.edited { m.date } else { 0 },
                sender: Some(peer(&m.from)),
                signature: String::new(),
                forward: None,
                views: 0,
                forwards: 0,
                replies: 0,
                self_destruct: m
                    .media
                    .as_ref()
                    .and_then(|x| x.destruct.as_ref())
                    .map(|d| d.after),
                auto_delete_in: m.expires.map_or(0, |e| (e - state.now()).max(0)),
                file: m.media.as_ref().map(|media| DetailsFile {
                    name: media.name.clone(),
                    size: media.size,
                    mime: media.mime.clone(),
                    width: media.width,
                    height: media.height,
                    duration: media.duration,
                    downloaded: true,
                }),
                // Telegram links only to messages of groups and channels
                // (getMessageLink): a dialog's other member's username
                // gives none.
                link: if linkable {
                    let at = crate::manners::channels_at(state.pose);
                    format!("https://{at}{}/{}", chat.username, m.id)
                } else {
                    String::new()
                },
                link_public: linkable,
            })
        })
    }
}

#[async_trait]
impl DeletedMessages for MockNetwork {
    async fn deleted_messages(&self, id: &str, chat_id: &str) -> Result<Vec<Message>> {
        let (key, _) = self.chat(id, chat_id)?;
        self.read(|state| {
            Ok(state
                .visible_messages(&key, None, Who::device(id))?
                .into_iter()
                .filter(|m| m.deleted)
                .collect())
        })
    }

    async fn clear_deleted(&self, id: &str, chat_id: &str) -> Result<usize> {
        let (key, _) = self.chat(id, chat_id)?;
        self.write(|state| {
            let ids: Vec<String> = state
                .visible_messages(&key, None, Who::device(id))?
                .into_iter()
                .filter(|m| m.deleted)
                .map(|m| m.id)
                .collect();
            let session = state
                .world
                .sessions
                .get_mut(id)
                .ok_or_else(|| bad("No such account"))?;
            for message in &ids {
                session.cleared.insert(format!("{key}/{message}"));
            }
            Ok(ids.len())
        })
    }
}

#[async_trait]
impl SecretMedia for MockNetwork {
    async fn open_secret(&self, id: &str, chat_id: &str, message_id: &str) -> Result<Message> {
        let (key, _) = self.chat(id, chat_id)?;
        let message = mid(message_id)?;
        self.write(|state| state.open_secret(Who::device(id), &key, message))
    }

    async fn keep(&self, id: &str, chat_id: &str, message_id: &str) -> Result<Message> {
        let (key, _) = self.chat(id, chat_id)?;
        let message = mid(message_id)?;
        self.read(|state| {
            let mut kept = Self::message_in(state, id, &key, message)?;
            if let Some(media) = kept.media.as_mut() {
                media.kept = true;
            }
            Ok(kept)
        })
    }
}

#[async_trait]
impl Listened for MockNetwork {
    async fn open_content(&self, id: &str, chat_id: &str, message_id: &str) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        let message = mid(message_id)?;
        self.write(|state| {
            let secret = state
                .chat(&key)?
                .msg(message)
                .and_then(|m| m.media.as_ref())
                .is_some_and(|m| m.secret);
            if secret {
                state
                    .open_secret(Who::device(id), &key, message)
                    .map(|_| ())
            } else {
                state.listen(Who::device(id), &key, message)
            }
        })
    }
}

/// A new session approved by the account's own: it asks for the account's
/// password when it has one, then takes the old one's place.
#[async_trait]
impl CloneLogin for MockNetwork {
    async fn clone_wanted(&self, id: &str) -> Result<bool> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            Ok(!state.world.cloned.contains(id))
        })
    }

    async fn clone_login(&self, id: &str) -> Result<AuthStep> {
        let pose = self.inner.pose;
        self.write(|state| {
            Self::signed_in(state, id)?;
            // The same walk as a login elsewhere, under a name of its own.
            let new = format!("{id}.clone");
            let AuthStep::Qr { link, .. } = state.begin_login(&new, "qr") else {
                return Err(bad("No QR code"));
            };
            state.approve_qr(Some(&link))?;
            if state.world.settings.password.is_some() {
                return Ok(AuthStep::Password {
                    id: id.into(),
                    hint: String::new(),
                });
            }
            Ok(state.finish_clone(id, &new, pose))
        })
    }

    async fn clone_password(&self, id: &str, password: &str) -> Result<AuthStep> {
        let pose = self.inner.pose;
        self.write(|state| {
            let new = format!("{id}.clone");
            if !state.world.logins.contains_key(&new) {
                return Err(bad("No new session waits for a password"));
            }
            if Some(password) != state.world.settings.password.as_deref() {
                return Err(bad("The password is wrong. Try again."));
            }
            Ok(state.finish_clone(id, &new, pose))
        })
    }

    async fn clone_cancel(&self, id: &str) -> Result<()> {
        self.write(|state| {
            state.world.logins.remove(&format!("{id}.clone"));
            Ok(())
        })
    }
}

#[async_trait]
impl ApproveLogin for MockNetwork {
    async fn confirm_qr(&self, _id: &str, link: &str) -> Result<()> {
        self.write(|state| state.approve_qr(Some(link)))
    }
}

#[async_trait]
impl Requests for MockNetwork {
    async fn message_requests(&self, id: &str) -> Result<Vec<ChatPreview>> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            Ok(state
                .world
                .chats
                .values()
                .filter(|c| {
                    c.request_for.as_deref() == Some(A) && !c.users.get(A).is_some_and(|m| m.hidden)
                })
                .map(|c| state.preview(c, Who::device(id)))
                .collect())
        })
    }

    /// Accepting joins the chat as `join_chat` does; turning it down hides
    /// it and its messages from A, its sender not told: a new message
    /// brings it back among the requests.
    async fn answer_request(&self, id: &str, chat_id: &str, accept: bool) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        self.write(|state| {
            if state.chat(&key)?.request_for.as_deref() != Some(A) {
                return Err(bad(format!("{chat_id} is no message request")));
            }
            if accept {
                return join(state, id, &key).map(|_| ());
            }
            let chat = state.chat_mut(&key)?;
            for m in &mut chat.messages {
                m.hidden_for.insert(A.into());
            }
            chat.users.entry(A.into()).or_default().hidden = true;
            Ok(())
        })
    }
}
