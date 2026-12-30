//! WhatsApp accounts as the page sees them: the page model in `crm-chat-core`,
//! for the desktop and Android shells' `whatsapp_*` commands
//! (`desktop/src/whatsapp.rs`, contract in `desktop/src/networks.rs`).
//!
//! Each account lives in its own directory under the root the shell gives
//! (`<app data>/whatsapp/<account id>/`), named by the id the page chose
//! when it began the login. Chat ids are namespaced by the account
//! (`<account id>:<WhatsApp chat JID>`), so every account's chats share
//! the one chat list. Media is named by a number (`file_id`) this store
//! hands out per message.
//!
//! Message ids are WhatsApp's own (`3EB0…`), not numbers: the page reads a
//! chat's `readOutbox` as a time (Unix seconds) for such ids, the moment up
//! to which the other side has read this account's messages.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine;
use crm_chat_core as core;
use crm_chat_network::renewal;
use crm_chat_network::{news::News, Ghosts};
use tokio::sync::{mpsc, Notify};

use crate::model::{self, ChatKind, Connection, LoginStep, MediaKind, Update};
use crate::{Moving, Options, Showing, WhatsApp};
use whatsapp_rust::waproto::whatsapp as wa;

/// How long `updates` waits for something to happen.
const POLL_WAIT: Duration = Duration::from_secs(25);
/// How long `begin_login` waits for WhatsApp's first QR code.
const FIRST_QR_WAIT: Duration = Duration::from_secs(30);
/// The newest messages a chat opens with, and an older page's size, as
/// Telegram's (`crates/telegram`).
const HISTORY_LIMIT: usize = 40;
const OLDER_PAGE: usize = 100;
/// The most `file` hands the page at once, as base64.
const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
/// The most a file to send may be. WhatsApp allows more; the page streams
/// it in pieces, and sending reads it whole.
pub(crate) const MAX_UPLOAD_BYTES: u64 = 100 * 1024 * 1024;
/// The most one piece of a streamed file may carry, decoded.
const MAX_PIECE_BYTES: usize = 8 * 1024 * 1024;
/// Where an account keeps its downloaded media, and the pieces of files the
/// page streams before sending them.
pub(crate) const FILES: &str = "files";
const PARTS: &str = "crm-chat-parts";
/// How long a lost network stays lost before it comes back (a test hook).
#[cfg(feature = "testing")]
const LOST_NETWORK: Duration = Duration::from_secs(5);

/// Every WhatsApp account this device keeps.
pub struct Accounts {
    root: PathBuf,
    pub(crate) open: tokio::sync::Mutex<HashMap<String, Arc<Live>>>,
    /// The logins that renewed an account here (`renewal`), by the id each
    /// had. Held while one does.
    renewed: tokio::sync::Mutex<HashMap<String, String>>,
    /// The app is in the background (`set_hidden`).
    hidden: AtomicBool,
    /// Counts what happened in any account (`news`).
    news: Arc<News>,
    /// Where ghost mode is on (`Network::ghosts`).
    pub(crate) ghosts: Ghosts,
}

/// One open account: the client, and what the page has not fetched yet.
pub(crate) struct Live {
    pub(crate) id: String,
    pub(crate) whatsapp: WhatsApp,
    events: Mutex<Vec<core::LiveEvent>>,
    notify: Notify,
    /// The accounts' count of what happened, one up with every event.
    news: Arc<News>,
    login: Mutex<Login>,
    connection: Mutex<core::Connection>,
    pump: Mutex<Option<tokio::task::JoinHandle<()>>>,
}

/// Where linking stands.
#[derive(Debug, Default)]
struct Login {
    /// The current QR code's text.
    link: Option<String>,
    /// Linked by a code typed on the phone, not by the QR code, which
    /// WhatsApp sends all the same.
    by_code: bool,
    /// That code, once WhatsApp gave it.
    code: Option<String>,
    /// WhatsApp gave out its last QR code: new ones need a reconnect.
    expired: bool,
    linked: bool,
    failed: Option<String>,
}

impl Login {
    /// The code the person needs now, the one to scan or the one to type.
    fn shown(&self, id: &str) -> Option<core::AuthStep> {
        let id = id.to_owned();
        if self.by_code {
            let code = self.code.clone()?;
            return Some(core::AuthStep::PairCode { id, code });
        }
        let link = self.link.clone()?;
        Some(core::AuthStep::Qr { id, link })
    }
}

/// A phone number as WhatsApp links by it: its digits alone, the country's
/// code first.
fn whole_number(phone: &str) -> Result<String, String> {
    let digits: String = phone.chars().filter(char::is_ascii_digit).collect();
    if !(8..=15).contains(&digits.len()) || digits.starts_with('0') {
        return Err("Enter the whole phone number, with the country's code".into());
    }
    Ok(digits)
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poison| poison.into_inner())
}

/// An account id as the page makes them (a UUID): letters, digits, `-` and
/// `_`, so it names one directory and nothing else.
fn valid_id(id: &str) -> Result<(), String> {
    let ok = !id.is_empty()
        && id.len() <= 80
        && id.chars().all(|character| {
            character.is_ascii_alphanumeric() || character == '-' || character == '_'
        });
    if ok {
        Ok(())
    } else {
        Err("account id is not a local identifier".into())
    }
}

pub(crate) fn namespaced(account: &str, chat: &str) -> String {
    format!("{account}:{chat}")
}

/// A page chat id's WhatsApp part, when it is this account's.
pub(crate) fn local<'a>(account: &str, chat_id: &'a str) -> Result<&'a str, String> {
    chat_id
        .strip_prefix(account)
        .and_then(|rest| rest.strip_prefix(':'))
        .filter(|rest| !rest.is_empty())
        .ok_or_else(|| "chat is not this account's".to_owned())
}

pub(crate) fn base64_encode(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

pub(crate) fn base64_decode(text: &str) -> Option<Vec<u8>> {
    base64::engine::general_purpose::STANDARD.decode(text).ok()
}

/// `sample` of 0–`from` as one of 0–`to`.
fn scaled(sample: u8, from: u8, to: u8) -> u8 {
    let [sample, from, to] = [sample.min(from), from, to].map(u32::from);
    u8::try_from((sample * to + from / 2) / from).unwrap_or(u8::MAX)
}

/// How many samples WhatsApp's apps send with a voice message.
const VOICE_SAMPLES: usize = 64;

/// The page's waveform (`Upload::waveform`) as WhatsApp's apps send one: 64
/// samples of 0–100, each the loudest of its slice. None when the page sent
/// none.
fn voice_samples(packed: &str) -> Vec<u8> {
    let samples = core::waveform_samples(&base64_decode(packed).unwrap_or_default());
    if samples.is_empty() {
        return Vec::new();
    }
    (0..VOICE_SAMPLES)
        .map(|at| {
            let from = at * samples.len() / VOICE_SAMPLES;
            let to = ((at + 1) * samples.len() / VOICE_SAMPLES).max(from + 1);
            let loudest = samples[from..to].iter().copied().max().unwrap_or(0);
            scaled(loudest, 31, 100)
        })
        .collect()
}

/// What a message has besides text and media.
fn extras_of(message: &model::Message) -> Option<Box<core::Extras>> {
    core::Extras {
        starred: message.starred,
        card: message.about.clone(),
        buttons: message.buttons.clone(),
        ..core::Extras::default()
    }
    .found()
}

fn clamp(value: i64) -> i32 {
    i32::try_from(value.clamp(i64::from(i32::MIN), i64::from(i32::MAX))).unwrap_or_default()
}

fn kind(kind: ChatKind) -> core::ChatKind {
    match kind {
        ChatKind::Dialog => core::ChatKind::Dialog,
        ChatKind::Group => core::ChatKind::Group,
        ChatKind::Channel => core::ChatKind::Channel,
        ChatKind::Saved => core::ChatKind::Saved,
    }
}

fn media_kind(kind: MediaKind) -> core::MediaKind {
    match kind {
        MediaKind::Photo => core::MediaKind::Photo,
        MediaKind::Video => core::MediaKind::Video,
        MediaKind::Animation => core::MediaKind::Animation,
        MediaKind::Sticker => core::MediaKind::Sticker,
        MediaKind::Voice => core::MediaKind::Voice,
        MediaKind::VideoNote => core::MediaKind::VideoNote,
        MediaKind::Audio => core::MediaKind::Audio,
        MediaKind::Document => core::MediaKind::Document,
    }
}

/// A person's presence as the page shows it: one who hides their last
/// seen was seen recently.
fn presence(online: bool, last_seen: Option<i64>) -> core::Presence {
    match (online, last_seen) {
        (true, _) => core::Presence::Online,
        (false, Some(at)) => core::Presence::Offline {
            was_online: clamp(at),
        },
        (false, None) => core::Presence::Recently,
    }
}

/// These messages were played.
fn opened<'a>(
    account: &'a str,
    chat_id: &'a str,
    message_ids: Vec<String>,
) -> impl Iterator<Item = core::LiveEvent> + 'a {
    message_ids
        .into_iter()
        .map(move |message_id| core::LiveEvent::Opened {
            chat_id: namespaced(account, chat_id),
            message_id,
        })
}

/// WhatsApp's ticks as the page draws them: a played voice message is read.
fn receipt(receipt: model::Receipt) -> core::Receipt {
    match receipt {
        model::Receipt::Pending | model::Receipt::None => core::Receipt::None,
        model::Receipt::Sent => core::Receipt::Sent,
        model::Receipt::Delivered => core::Receipt::Delivered,
        model::Receipt::Read | model::Receipt::Played => core::Receipt::Read,
    }
}

/// A chat-list row.
pub(crate) fn preview(account: &str, chat: &model::Chat) -> core::ChatPreview {
    // The sort key: newest activity first. Pinned chats come first by
    // their own flag.
    let order = chat.date.max(0).to_string();
    core::ChatPreview {
        id: namespaced(account, &chat.id),
        text: chat.text.clone(),
        label: chat.label,
        by: core::ChatPreview::by(&kind(chat.kind), chat.last_outgoing, || {
            chat.last_by.clone()
        }),
        by_id: core::ChatPreview::by_id(&kind(chat.kind), chat.last_outgoing, || {
            chat.last_by_id.clone()
        }),
        date: clamp(chat.date),
        unread: i32::try_from(chat.unread).unwrap_or(i32::MAX),
        unread_at_least: false,
        receipt: receipt(chat.receipt),
        draft: chat.draft.clone(),
        photo: chat.photo.and_then(|file| i32::try_from(file).ok()),
        mini: None,
        title: chat.title.clone(),
        kind: kind(chat.kind),
        pinned: chat.pinned,
        archived: chat.archived,
        order,
        muted: chat.muted,
        folders: chat.folders.clone(),
        marked_unread: chat.marked_unread,
        read_outbox: chat.read_outbox.to_string(),
        auto_delete: i32::try_from(chat.auto_delete).unwrap_or(i32::MAX),
        can_delete_for_all: false,
        forum: false,
        thread: None,
        scheduled: false,
        mentions: i32::try_from(chat.mentions).unwrap_or(i32::MAX),
        carriage: None,
        read_inbox: String::new(),
        reactions: 0,
        closed: chat.closed,
        badge: None,
        sim: None,
        encrypted: false,
        bot: false,
        mute_for_good: crate::channels::is(&chat.id),
        // Its lines are about groups, calls and timers: none stands for a
        // chat nobody wrote in, and what is older is on the phone.
        service_line: false,
        shared: chat.last_shared,
        thread_name: None,
        one: match chat.kind {
            model::ChatKind::Group | model::ChatKind::Channel => core::One::group(&chat.id),
            // An id of WhatsApp's own (a LID) is not the number an account is
            // known by: such a chat stays apart until its number is known.
            model::ChatKind::Dialog => core::One::with(&chat.id),
            model::ChatKind::Saved => None,
        },
    }
}

pub(crate) fn account_of(id: &str, whatsapp: &WhatsApp) -> Option<core::Account> {
    let account = whatsapp.account()?;
    let chats = whatsapp
        .chats()
        .unwrap_or_default()
        .into_iter()
        .filter(model::Chat::listed)
        .map(|chat| core::Chat {
            id: namespaced(id, &chat.id),
            title: chat.title,
            kind: kind(chat.kind),
        })
        .collect();
    Some(core::Account {
        id: id.to_owned(),
        user: account.id,
        handle: account.phone.clone(),
        reach: core::Reach::default().with_number(&account.phone),
        added: renewal::added(&whatsapp.inner.dir),
        title: if account.name.is_empty() {
            account.phone
        } else {
            account.name
        },
        network: core::Network::WhatsApp,
        chats,
    })
}

fn sticker_item(sticker: crate::stickers::Listed, set: &str) -> Option<core::StickerItem> {
    Some(core::StickerItem {
        file_id: i32::try_from(sticker.file_id).ok()?,
        thumb_file_id: None,
        emoji: sticker.emoji,
        name: String::new(),
        mime: sticker.mime,
        width: i32::try_from(sticker.width).unwrap_or(512),
        height: i32::try_from(sticker.height).unwrap_or(512),
        set_id: set.to_owned(),
    })
}

fn sticker_pack(pack: crate::packs::Pack) -> core::StickerPack {
    let item = |sticker| sticker_item(sticker, &pack.id);
    core::StickerPack {
        count: i32::try_from(pack.count).unwrap_or(i32::MAX),
        cover: pack.cover.and_then(item),
        stickers: pack.stickers.into_iter().filter_map(item).collect(),
        title: pack.title,
        official: !pack.name.is_empty(),
        name: pack.name,
        installed: pack.added,
        archived: false,
        id: pack.id.clone(),
    }
}

impl Live {
    fn new(id: &str, whatsapp: WhatsApp, news: Arc<News>) -> Self {
        let linked = whatsapp.account().is_some();
        let connection = if whatsapp.logged_out() {
            core::Connection::LoggedOut
        } else {
            core::Connection::Connecting
        };
        Self {
            id: id.to_owned(),
            whatsapp,
            events: Mutex::new(Vec::new()),
            notify: Notify::new(),
            news,
            login: Mutex::new(Login {
                linked,
                ..Login::default()
            }),
            connection: Mutex::new(connection),
            pump: Mutex::new(None),
        }
    }

    /// Disconnects, and ends passing updates on.
    pub(crate) async fn end(&self) {
        self.whatsapp.close().await;
        if let Some(pump) = lock(&self.pump).take() {
            pump.abort();
        }
    }

    fn push(&self, events: impl IntoIterator<Item = core::LiveEvent>) {
        let mut queue = lock(&self.events);
        let before = queue.len();
        queue.extend(events);
        if queue.len() > before {
            let news = queue[before..].iter().any(crm_chat_network::news::is_news);
            drop(queue);
            self.notify.notify_one();
            if news {
                self.news.raise();
            }
        }
    }

    /// A message as the page draws it, its media numbered.
    pub(crate) fn message(&self, message: &model::Message) -> Result<core::Message, String> {
        let media = match &message.media {
            Some(media) => {
                let file_id = self
                    .whatsapp
                    .inner
                    .store
                    .write(|db| db.file_id(&message.chat_id, &message.id))
                    .map_err(|error| error.to_string())?;
                Some(core::Media {
                    kind: media_kind(media.kind),
                    file_id: i32::try_from(file_id).map_err(|_| "too many files".to_owned())?,
                    thumb_file_id: None,
                    mini: media.thumbnail.as_deref().map(base64_encode),
                    width: i32::try_from(media.width).unwrap_or(0),
                    height: i32::try_from(media.height).unwrap_or(0),
                    duration: i32::try_from(media.duration).unwrap_or(0),
                    name: media.name.clone(),
                    mime: media.mime.clone(),
                    size: i64::try_from(media.size).unwrap_or(i64::MAX),
                    caption: message.text.clone(),
                    secret: media.view_once,
                    spoiler: false,
                    destruct: None,
                    kept: false,
                    // WhatsApp's 0–100 as the page's 0–31.
                    waveform: media
                        .waveform
                        .iter()
                        .map(|&sample| scaled(sample, 100, 31))
                        .collect(),
                    destroyed: false,
                    set_id: media.set.clone(),
                    listened: message.receipt == model::Receipt::Played,
                })
            }
            None => None,
        };
        let link_preview = match &message.card {
            Some(card) => {
                let file = match card.picture {
                    Some(_) => Some(
                        self.whatsapp
                            .inner
                            .store
                            .write(|db| {
                                let chat = format!("{}{}", crate::cards::CARD, message.chat_id);
                                db.file_id(&chat, &message.id)
                            })
                            .map_err(|error| error.to_string())?,
                    ),
                    None => None,
                };
                let file = file.and_then(|file| i32::try_from(file).ok());
                Some(crate::cards::shown(card, file))
            }
            None => None,
        };
        // What this client cannot draw yet still says what it was.
        let text = match (&message.unsupported, message.text.is_empty(), &media) {
            (Some(kind), true, None) if kind == "viewOnce" => {
                crm_chat_network::vocabulary::VIEW_ONCE_ON_PHONE.to_owned()
            }
            (Some(kind), true, None) => format!("{}: not supported here yet", label(kind)),
            _ => message.text.clone(),
        };
        // What it says of itself is the app's own words.
        let label = message.service.is_some() || (message.text.is_empty() && !text.is_empty());
        Ok(core::Message {
            id: message.id.clone(),
            text,
            label,
            entities: message.entities.clone(),
            service: message.service.clone(),
            pinned: message.pinned,
            extras: extras_of(message),
            outgoing: message.outgoing,
            date: clamp(message.date),
            media,
            sender: message.sender.as_ref().map(|sender| core::Sender {
                id: sender.id.clone(),
                name: sender.name.clone(),
            }),
            reply: message.reply.as_ref().map(|reply| core::Reply {
                message_id: reply.message_id.clone(),
                chat_id: String::new(),
                sender: reply.sender.clone(),
                sender_id: reply.sender_id.clone(),
                text: reply.text.clone(),
                label: reply.label,
                quoted: false,
            }),
            // WhatsApp says that it was forwarded, and not whose it was.
            forward: message.forwarded.then(core::Forward::default),
            album: message.album.clone(),
            edited: message.edited,
            earlier: message.earlier.clone(),
            reactions: reactions(&message.reactions),
            views: message
                .views
                .map(|views| i32::try_from(views).unwrap_or(i32::MAX)),
            poll: message.poll.clone(),
            location: message.location.clone(),
            link_preview,
            contacts: message.contacts.clone(),
            deleted: message.deleted,
            expired: message.expired,
            expires: message.expires.map(clamp),
            sending: (message.receipt == model::Receipt::Pending).then_some(core::Sending::Pending),
            ..core::Message::default()
        })
    }

    fn preview_of(&self, chat_id: &str) -> Option<core::LiveEvent> {
        let chat = self.whatsapp.chat(chat_id).ok()?;
        chat.listed().then(|| core::LiveEvent::Preview {
            preview: preview(&self.id, &chat),
        })
    }

    /// One of the client's updates, as the page's live events.
    fn apply(&self, update: Update) -> Vec<core::LiveEvent> {
        let id = &self.id;
        match update {
            Update::Login(step) => {
                let mut login = lock(&self.login);
                match step {
                    LoginStep::Qr { link, .. } => {
                        login.link = Some(link);
                        login.expired = false;
                    }
                    LoginStep::QrExpired => login.expired = true,
                    LoginStep::LoggedIn { .. } => login.linked = true,
                    LoginStep::Failed { error } => login.failed = Some(error),
                    LoginStep::PairCode { code, .. } => login.code = Some(code),
                }
                Vec::new()
            }
            Update::Connection(connection) => {
                let state = match connection {
                    Connection::Ready => core::Connection::Ready,
                    // The connection is gone and whatsapp-rust waits out its
                    // back-off before it dials again: as Telegram says while
                    // its network is away. `Connecting` is only the first
                    // connection after opening, which has no event of its own.
                    Connection::Reconnecting => core::Connection::WaitingForNetwork,
                    Connection::LoggedOut { .. } => core::Connection::LoggedOut,
                    Connection::Replaced => core::Connection::Replaced,
                    Connection::Banned { .. } => core::Connection::Banned,
                    Connection::Outdated => core::Connection::Outdated,
                    Connection::Refused { .. } => core::Connection::Refused,
                    Connection::Closed => core::Connection::WaitingForNetwork,
                };
                *lock(&self.connection) = state;
                vec![core::LiveEvent::Connection { state }]
            }
            Update::Notice { text } => vec![core::LiveEvent::Trouble { text, page: None }],
            Update::Message { message } => match self.message(&message) {
                Ok(page) => vec![core::LiveEvent::Message {
                    chat_id: namespaced(id, &message.chat_id),
                    message: page,
                }],
                Err(error) => {
                    log::warn!("whatsapp page: {error}");
                    Vec::new()
                }
            },
            Update::Sent { message } => match self.message(&message) {
                Ok(page) => vec![core::LiveEvent::Sent {
                    chat_id: namespaced(id, &message.chat_id),
                    old_id: message.id.clone(),
                    message: page,
                }],
                Err(error) => {
                    log::warn!("whatsapp page: {error}");
                    Vec::new()
                }
            },
            Update::Media { message } => match self.message(&message) {
                Ok(page) => vec![core::LiveEvent::Edited {
                    chat_id: namespaced(id, &message.chat_id),
                    message_id: message.id,
                    text: message.text,
                    entities: message.entities,
                    media: page.media,
                    poll: None,
                    link_preview: None,
                }],
                Err(error) => {
                    log::warn!("whatsapp page: {error}");
                    Vec::new()
                }
            },
            Update::Edited {
                chat_id,
                message_id,
                text,
                entities,
            } => vec![core::LiveEvent::Edited {
                chat_id: namespaced(id, &chat_id),
                message_id,
                text,
                entities,
                media: None,
                poll: None,
                link_preview: None,
            }],
            Update::Rules { chat_id } => vec![core::LiveEvent::Rules {
                chat_id: namespaced(id, &chat_id),
            }],
            Update::Pinned {
                chat_id,
                message_id,
                pinned,
            } => vec![core::LiveEvent::Pinned {
                chat_id: namespaced(id, &chat_id),
                message_id,
                pinned,
            }],
            Update::Extras { message } => vec![core::LiveEvent::Extras {
                chat_id: namespaced(id, &message.chat_id),
                extras: extras_of(&message),
                message_id: message.id,
            }],
            Update::Poll {
                chat_id,
                message_id,
                poll,
            } => vec![core::LiveEvent::Edited {
                chat_id: namespaced(id, &chat_id),
                message_id,
                text: poll.question.clone(),
                entities: Vec::new(),
                media: None,
                poll: Some(*poll),
                link_preview: None,
            }],
            Update::Deleted {
                chat_id,
                message_ids,
                kept,
            } => vec![core::LiveEvent::Deleted {
                chat_id: namespaced(id, &chat_id),
                // What others deleted this client keeps, marked deleted.
                kept: if kept {
                    message_ids.clone()
                } else {
                    Vec::new()
                },
                message_ids,
                expired: Vec::new(),
            }],
            Update::Expired {
                chat_id,
                message_ids,
            } => vec![core::LiveEvent::Deleted {
                chat_id: namespaced(id, &chat_id),
                message_ids: message_ids.clone(),
                kept: message_ids.clone(),
                expired: message_ids,
            }],
            Update::Presence {
                chat_id,
                online,
                last_seen,
            } => vec![core::LiveEvent::Status {
                chat_id: namespaced(id, &chat_id),
                status: presence(online, last_seen),
            }],
            Update::Activity {
                chat_id,
                sender,
                name,
                activity,
            } => vec![core::LiveEvent::Activity(core::ChatActivity {
                chat_id: namespaced(id, &chat_id),
                sender_id: sender,
                name,
                action: match activity {
                    model::Activity::Typing => core::Activity::Typing,
                    model::Activity::Recording => core::Activity::RecordingVoice,
                    model::Activity::Idle => core::Activity::Cancel,
                },
            })],
            Update::Reactions {
                chat_id,
                message_id,
                reactions: list,
            } => vec![core::LiveEvent::Reactions {
                chat_id: namespaced(id, &chat_id),
                message_id,
                reactions: reactions(&list),
                comments: None,
            }],
            Update::Views {
                chat_id,
                message_id,
                views,
            } => vec![core::LiveEvent::Views {
                chat_id: namespaced(id, &chat_id),
                message_id,
                views: i32::try_from(views).unwrap_or(i32::MAX),
            }],
            // Ticks follow the chat's `readOutbox`; the other side playing a
            // voice message shows on the message itself.
            Update::Receipt {
                chat_id,
                message_ids,
                receipt,
            } => {
                let played = receipt == model::Receipt::Played;
                self.preview_of(&chat_id)
                    .into_iter()
                    .chain(opened(id, &chat_id, message_ids).filter(|_| played))
                    .collect()
            }
            Update::Played {
                chat_id,
                message_ids,
            } => opened(id, &chat_id, message_ids).collect(),
            Update::Chat { chat } => {
                if chat.listed() {
                    vec![core::LiveEvent::Preview {
                        preview: preview(id, &chat),
                    }]
                } else {
                    Vec::new()
                }
            }
            Update::ChatRemoved { .. } => Vec::new(),
            Update::Statuses => vec![core::LiveEvent::Stories],
            Update::Folders { folders } => vec![core::LiveEvent::Folders { folders }],
            // A history chunk may touch any chat: every row again.
            Update::Progress {
                file_id,
                done,
                total,
                upload,
            } => match i32::try_from(file_id) {
                Ok(file_id) => vec![core::LiveEvent::Progress {
                    file_id,
                    done: i64::try_from(done).unwrap_or(i64::MAX),
                    total: i64::try_from(total).unwrap_or(i64::MAX),
                    upload,
                    complete: total > 0 && done >= total,
                }],
                Err(_) => Vec::new(),
            },
            Update::History { .. } => self
                .whatsapp
                .chats()
                .unwrap_or_default()
                .iter()
                .filter(|chat| chat.listed())
                .map(|chat| core::LiveEvent::Preview {
                    preview: preview(id, chat),
                })
                .collect(),
        }
    }
}

fn reactions(list: &[model::Reaction]) -> Vec<core::Reaction> {
    list.iter()
        .map(|reaction| core::Reaction {
            emoji: reaction.emoji.clone(),
            count: i32::try_from(reaction.count).unwrap_or(i32::MAX),
            chosen: reaction.chosen,
            custom: None,
        })
        .collect()
}

/// What an unsupported message was, in words.
fn label(kind: &str) -> &'static str {
    match kind {
        "location" | "liveLocation" => "Location",
        "contact" | "contacts" => "Contact",
        "poll" => "Poll",
        "event" => "Event",
        "groupInvite" => "Group invite",
        "call" => "Call",
        _ => "Message",
    }
}

async fn pump(live: std::sync::Weak<Live>, mut updates: mpsc::UnboundedReceiver<Update>) {
    while let Some(update) = updates.recv().await {
        let Some(live) = live.upgrade() else {
            break;
        };
        let events = live.apply(update);
        live.push(events);
    }
}

fn fresh_part_name() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    format!("{nanos}-{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

/// Part `name` of an account, when it is a name `fresh_part_name` makes.
pub(crate) fn part_path(account: &Path, name: &str) -> Result<PathBuf, String> {
    let valid = !name.is_empty()
        && name.len() <= 48
        && name
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b'-');
    if valid {
        Ok(account.join(PARTS).join(name))
    } else {
        Err("FILE_INVALID".into())
    }
}

impl Accounts {
    /// The accounts under `root`; none is opened until `restore` or
    /// `begin_login`.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            open: tokio::sync::Mutex::new(HashMap::new()),
            renewed: tokio::sync::Mutex::new(HashMap::new()),
            hidden: AtomicBool::new(false),
            news: Arc::default(),
            ghosts: Ghosts::default(),
        }
    }

    /// Waits up to `wait` for something to happen in any account since
    /// `seen`, an earlier answer (0 before the first), and answers what to
    /// pass next. Takes nothing from the page's `updates`: Android's
    /// background connection looks what is unread then.
    pub async fn news(&self, seen: u64, wait: Duration) -> u64 {
        let _ = tokio::time::timeout(wait, self.news.past(seen)).await;
        self.news.count()
    }

    pub(crate) fn dir(&self, id: &str) -> PathBuf {
        self.root.join(id)
    }

    /// Account `id`'s directory, when `id` is one.
    pub(crate) fn account_dir(&self, id: &str) -> Result<PathBuf, String> {
        valid_id(id)?;
        Ok(self.dir(id))
    }

    /// Account `id`'s client, when it is open and logged in to WhatsApp's
    /// servers (connected).
    pub(crate) async fn connected_client(
        &self,
        id: &str,
    ) -> Option<Arc<whatsapp_rust::prelude::Client>> {
        let live = self.live(id).await.ok()?;
        let client = live.whatsapp.inner.client().ok()?;
        client.is_logged_in().then_some(client)
    }

    pub(crate) async fn live(&self, id: &str) -> Result<Arc<Live>, String> {
        valid_id(id)?;
        self.open
            .lock()
            .await
            .get(id)
            .cloned()
            .ok_or_else(|| "WhatsApp account is not open".to_owned())
    }

    /// Opens an account's client (connecting it) and starts passing its
    /// updates on.
    pub(crate) async fn start(&self, id: &str) -> Result<Arc<Live>, String> {
        self.start_with(id, Options::default()).await
    }

    async fn start_with(&self, id: &str, options: Options) -> Result<Arc<Live>, String> {
        valid_id(id)?;
        let mut open = self.open.lock().await;
        if let Some(live) = open.get(id) {
            return Ok(live.clone());
        }
        if let Err(error) = crm_chat_network::whole::clear_leftovers(&self.dir(id)) {
            log::warn!("what a save left could not be removed: {error}");
        }
        let (whatsapp, updates) = WhatsApp::open(self.dir(id), options)
            .await
            .map_err(|error| error.to_string())?;
        whatsapp
            .inner
            .presence
            .hide(self.hidden.load(Ordering::SeqCst));
        let live = Arc::new(Live::new(id, whatsapp, self.news.clone()));
        *lock(&live.pump) = Some(tokio::spawn(pump(Arc::downgrade(&live), updates)));
        tokio::spawn(crate::timers::watch(
            Arc::downgrade(&live),
            |live| &live.whatsapp,
            self.dir(id).join(FILES),
        ));
        open.insert(id.to_owned(), live.clone());
        Ok(live)
    }

    /// The accounts this device keeps, connecting: every directory under the
    /// root holding a linked session. One WhatsApp logged out stays, readable
    /// and not connecting, for the person to remove.
    pub async fn restore(&self) -> Result<Vec<core::Account>, String> {
        // Not in the middle of a renewal (a page reload).
        let _none = self.renewed.lock().await;
        let entries = match std::fs::read_dir(&self.root) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error.to_string()),
        };
        let mut ids: Vec<String> = entries
            .flatten()
            .inspect(|entry| {
                if let Err(error) = crate::renewal::put_back(&entry.path()) {
                    log::warn!("whatsapp: a login cut short: {error}");
                }
            })
            .filter(|entry| entry.path().join(crate::session::SESSION_DB).is_file())
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|id| valid_id(id).is_ok())
            .collect();
        ids.sort();
        let mut accounts = Vec::new();
        for id in ids {
            match self.start(&id).await {
                Ok(live) => match account_of(&id, &live.whatsapp) {
                    Some(account) => {
                        accounts.push(account);
                        crate::renewal::unlink_replaced(&self.dir(&id));
                    }
                    // Never linked (a login given up): nothing to keep.
                    None => {
                        let _ = self.forget(&id).await;
                    }
                },
                Err(error) => log::warn!("whatsapp: restore {id}: {error}"),
            }
        }
        Ok(accounts)
    }

    /// Starts linking a new account `id`: WhatsApp's first QR code, to scan
    /// with the phone (Settings → Linked devices → Link a device).
    pub async fn begin_login(&self, id: &str) -> Result<core::AuthStep, String> {
        let live = self.start(id).await?;
        self.first_step(&live).await
    }

    /// The same with a code the person types on the phone with the number
    /// `phone` (Linked devices → Link with phone number instead): WhatsApp
    /// tells that phone to ask for it.
    pub async fn begin_login_by_code(
        &self,
        id: &str,
        phone: &str,
    ) -> Result<core::AuthStep, String> {
        let options = Options {
            pair_phone: Some(whole_number(phone)?),
        };
        let live = self.start_with(id, options).await?;
        lock(&live.login).by_code = true;
        self.first_step(&live).await
    }

    async fn first_step(&self, live: &Live) -> Result<core::AuthStep, String> {
        let deadline = tokio::time::Instant::now() + FIRST_QR_WAIT;
        loop {
            if let Some(step) = self.login_step(live)? {
                return Ok(step);
            }
            if tokio::time::Instant::now() >= deadline {
                return Err("WhatsApp sent no code".into());
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// Where linking stands, at once: the current QR code, or the account
    /// once the phone linked it. When the phone's WhatsApp account is already
    /// here, that account, renewed (`renewal`): once WhatsApp has let the new
    /// device in, the code until then.
    pub async fn poll(&self, id: &str) -> Result<core::AuthStep, String> {
        let mut renewed = self.renewed.lock().await;
        if let Some(account) = renewed.get(id) {
            let live = self.live(account).await?;
            return crate::renewal::authorized(&live);
        }
        let live = self.live(id).await?;
        if let Some(account) = self.renews(&live).await {
            if *lock(&live.connection) == core::Connection::Ready {
                drop(live);
                let live = self.renew(id, &account).await?;
                renewed.insert(id.to_owned(), account);
                return crate::renewal::authorized(&live);
            }
            let login = lock(&live.login);
            return Ok(login.shown(id).unwrap_or_else(|| core::AuthStep::Qr {
                id: id.to_owned(),
                link: String::new(),
            }));
        }
        drop(renewed);
        let expired = std::mem::take(&mut lock(&live.login).expired);
        if expired {
            // WhatsApp Web's "Click to reload the QR code", done for the
            // person while they look at the code.
            let whatsapp = live.whatsapp.clone();
            tokio::spawn(async move {
                if let Err(error) = whatsapp.login_again().await {
                    log::warn!("whatsapp: new QR codes: {error}");
                }
            });
        }
        self.login_step(&live)?
            .ok_or_else(|| "WhatsApp sent no code".to_owned())
    }

    fn login_step(&self, live: &Live) -> Result<Option<core::AuthStep>, String> {
        let login = lock(&live.login);
        if let Some(error) = &login.failed {
            return Err(error.clone());
        }
        if login.linked {
            drop(login);
            return Ok(account_of(&live.id, &live.whatsapp)
                .map(|account| core::AuthStep::Authorized { account }));
        }
        Ok(login.shown(&live.id))
    }

    /// Unlinks the account from the phone (or gives up linking it) and
    /// forgets everything this device kept of it.
    pub async fn logout(&self, id: &str) -> Result<(), String> {
        valid_id(id)?;
        let live = self.open.lock().await.remove(id);
        if let Some(live) = live {
            if live.whatsapp.account().is_some() {
                if let Err(error) = live.whatsapp.logout().await {
                    log::warn!("whatsapp: logout: {error}");
                }
            }
            live.end().await;
        }
        self.forget(id).await
    }

    /// Disconnects every open account, letting each write what it still
    /// holds (Signal sessions, app state) before the process ends. Sessions
    /// stay linked.
    pub async fn close(&self) {
        let open: Vec<Arc<Live>> = self
            .open
            .lock()
            .await
            .drain()
            .map(|(_, live)| live)
            .collect();
        for live in open {
            live.end().await;
        }
    }

    async fn forget(&self, id: &str) -> Result<(), String> {
        valid_id(id)?;
        if let Some(live) = self.open.lock().await.remove(id) {
            live.end().await;
        }
        match tokio::fs::remove_dir_all(self.dir(id)).await {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.to_string()),
        }
    }

    pub async fn load_account(&self, id: &str) -> Result<core::Account, String> {
        let live = self.live(id).await?;
        account_of(id, &live.whatsapp).ok_or_else(|| "WhatsApp account is not linked".into())
    }

    /// The chat with oneself: WhatsApp's "Message yourself".
    pub async fn saved_messages(&self, id: &str) -> Result<core::Chat, String> {
        let live = self.live(id).await?;
        let chat = live
            .whatsapp
            .saved_chat()
            .map_err(|error| error.to_string())?;
        Ok(core::Chat {
            id: namespaced(id, &chat.id),
            title: chat.title,
            kind: kind(chat.kind),
        })
    }

    /// The account's own JID (`<number>@s.whatsapp.net`), as another
    /// account names it among a group's members.
    pub async fn own_user_id(&self, id: &str) -> Result<String, String> {
        let live = self.live(id).await?;
        live.whatsapp
            .account()
            .map(|account| account.id)
            .ok_or_else(|| "WhatsApp account is not linked".into())
    }

    /// Makes a group of the account and `members` (JIDs).
    pub async fn create_group(
        &self,
        id: &str,
        title: &str,
        members: &[String],
    ) -> Result<core::Chat, String> {
        let live = self.live(id).await?;
        let members: Vec<String> = members
            .iter()
            .map(|member| {
                local(id, member)
                    .map(str::to_owned)
                    .unwrap_or(member.clone())
            })
            .collect();
        let chat = live
            .whatsapp
            .create_group(title, &members)
            .await
            .map_err(|error| error.to_string())?;
        Ok(core::Chat {
            id: namespaced(id, &chat.id),
            title: chat.title,
            kind: kind(chat.kind),
        })
    }

    pub async fn leave_group(&self, id: &str, chat_id: &str) -> Result<(), String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        live.whatsapp
            .leave_group(chat)
            .await
            .map_err(|error| error.to_string())
    }

    /// Removes every other member, then leaves: WhatsApp has no deleting a
    /// group.
    pub async fn delete_group(&self, id: &str, chat_id: &str) -> Result<(), String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        live.whatsapp
            .delete_group(chat)
            .await
            .map_err(|error| error.to_string())
    }

    pub async fn chat_previews(&self, id: &str) -> Result<Vec<core::ChatPreview>, String> {
        let live = self.live(id).await?;
        Ok(live
            .whatsapp
            .chats()
            .map_err(|error| error.to_string())?
            .iter()
            .filter(|chat| chat.listed())
            .map(|chat| preview(id, chat))
            .collect())
    }

    /// A chat's newest messages, or up to a page older than `before`,
    /// oldest first.
    pub async fn messages(
        &self,
        id: &str,
        chat_id: &str,
        before: Option<&str>,
    ) -> Result<Vec<core::Message>, String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        if before.is_none() && crate::channels::is(chat) {
            live.whatsapp.open_channel(chat).await;
        }
        let limit = if before.is_some() {
            OLDER_PAGE
        } else {
            HISTORY_LIMIT
        };
        let mut page = live
            .whatsapp
            .history(chat, before, limit)
            .map_err(|error| error.to_string())?;
        page.reverse();
        page.iter().map(|message| live.message(message)).collect()
    }

    /// Where account `id`'s connection stands, without taking any of its
    /// events (Android's push handling waits for `Ready`).
    pub async fn connection(&self, id: &str) -> Result<core::Connection, String> {
        let live = self.live(id).await?;
        let state = *lock(&live.connection);
        Ok(state)
    }

    /// The device's network may have changed: drops the connection and
    /// dials again at once, without waiting out a back-off. Nothing to do
    /// for an account that is not connecting (logged out, or closed).
    pub async fn network_changed(&self, id: &str) -> Result<(), String> {
        let live = self.live(id).await?;
        if let Ok(client) = live.whatsapp.inner.client() {
            // A paused client (a lost network, below) may dial again.
            client.resume();
            client.reconnect_immediately().await;
        }
        Ok(())
    }

    /// Loses the account's network for a while ([`LOST_NETWORK`]), as a
    /// phone's does: the connection goes, the page hears that it waits
    /// for the network, and the client comes back by itself. whatsapp-rust
    /// can neither cut its socket from outside nor report a drop it made
    /// itself (a pause or a reconnect is expected, so no
    /// `Event::Disconnected`): the page is told what a real drop tells it.
    /// An account not connected is left as it is.
    #[cfg(feature = "testing")]
    pub(crate) async fn lose_network(&self, id: &str) -> Result<(), String> {
        let live = self.live(id).await?;
        let Some(client) = self.connected_client(id).await else {
            return Ok(());
        };
        client.pause().await;
        live.whatsapp
            .inner
            .emit(Update::Connection(Connection::Reconnecting));
        tokio::spawn(async move {
            tokio::time::sleep(LOST_NETWORK).await;
            client.resume();
        });
        Ok(())
    }

    /// The account's live events: waits up to 25 s for one, then returns
    /// everything queued. The page's first poll gets the connection state at
    /// once.
    pub async fn updates(&self, id: &str, first: bool) -> Result<Vec<core::LiveEvent>, String> {
        let live = self.live(id).await?;
        if first {
            let state = *lock(&live.connection);
            let mut events = vec![core::LiveEvent::Connection { state }];
            let text = live.whatsapp.notice();
            if !text.is_empty() {
                events.push(core::LiveEvent::Trouble { text, page: None });
            }
            let folders = live.whatsapp.folders();
            let folders = folders.map_err(|error| error.to_string())?;
            if !folders.is_empty() {
                events.push(core::LiveEvent::Folders { folders });
            }
            events.append(&mut lock(&live.events));
            return Ok(events);
        }
        let notified = live.notify.notified();
        if lock(&live.events).is_empty() {
            let _ = tokio::time::timeout(POLL_WAIT, notified).await;
        }
        let events = std::mem::take(&mut *lock(&live.events));
        Ok(events)
    }

    pub async fn send_message(
        &self,
        id: &str,
        chat_id: &str,
        text: &str,
        reply_to: Option<&str>,
        link: Option<&core::LinkCard>,
    ) -> Result<core::Message, String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        let sent = live
            .whatsapp
            .send_text(chat, text, reply_to, link)
            .await
            .map_err(|error| error.to_string())?;
        live.message(&sent)
    }

    pub async fn send_poll(
        &self,
        id: &str,
        chat_id: &str,
        poll: &core::NewPoll,
    ) -> Result<core::Message, String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        let sent = live
            .whatsapp
            .send_poll(chat, poll)
            .await
            .map_err(|error| error.to_string())?;
        live.message(&sent)
    }

    pub async fn vote(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        options: &[i32],
    ) -> Result<(), String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        live.whatsapp
            .vote(chat, message, options)
            .await
            .map_err(|error| error.to_string())
    }

    pub async fn poll_voters(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        option: i32,
    ) -> Result<Vec<String>, String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        live.whatsapp
            .poll_voters(chat, message, option)
            .map_err(|error| error.to_string())
    }

    pub async fn send_location(
        &self,
        id: &str,
        chat_id: &str,
        location: &core::NewLocation,
    ) -> Result<core::Message, String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        let sent = live
            .whatsapp
            .send_location(chat, location)
            .await
            .map_err(|error| error.to_string())?;
        live.message(&sent)
    }

    pub async fn send_contact(
        &self,
        id: &str,
        chat_id: &str,
        contact: &core::Contact,
    ) -> Result<core::Message, String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        let sent = live
            .whatsapp
            .send_contact(chat, contact)
            .await
            .map_err(|error| error.to_string())?;
        live.message(&sent)
    }

    /// The account's address book, as its phone synced it.
    pub async fn contacts(&self, id: &str) -> Result<Vec<core::Contact>, String> {
        let live = self.live(id).await?;
        live.whatsapp.contacts().map_err(|error| error.to_string())
    }

    /// The dialog with a contact; `None` when it has no WhatsApp account.
    pub async fn contact_chat(
        &self,
        id: &str,
        contact: &core::Contact,
    ) -> Result<Option<core::ChatPreview>, String> {
        let live = self.live(id).await?;
        let chat = live
            .whatsapp
            .contact_chat(contact)
            .await
            .map_err(|error| error.to_string())?;
        Ok(chat.map(|chat| preview(id, &chat)))
    }

    pub async fn mark_read(
        &self,
        id: &str,
        chat_id: &str,
        message_ids: &[String],
    ) -> Result<(), String> {
        let telling = self.read_now(id, chat_id, message_ids);
        self.ghosts
            .during(id, chat_id, telling)
            .await
            .unwrap_or(Ok(()))
    }

    async fn read_now(
        &self,
        id: &str,
        chat_id: &str,
        message_ids: &[String],
    ) -> Result<(), String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        live.whatsapp
            .mark_read(chat, message_ids)
            .await
            .map_err(|error| error.to_string())
    }

    pub async fn set_draft(&self, id: &str, chat_id: &str, text: &str) -> Result<(), String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        live.whatsapp
            .set_draft(chat, text)
            .map_err(|error| error.to_string())
    }

    /// Mutes a chat (for ever, as the page offers it) or unmutes it, on
    /// every device of the account.
    pub async fn set_muted(&self, id: &str, chat_id: &str, muted: bool) -> Result<(), String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        live.whatsapp
            .set_muted(chat, muted)
            .await
            .map_err(|error| error.to_string())
    }

    /// Whether the person of a dialog is online; `Hidden` for a group, or
    /// before they said.
    pub async fn presence(&self, id: &str, chat_id: &str) -> Result<core::Presence, String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        Ok(match live.whatsapp.presence(chat) {
            Some((online, last_seen)) => presence(online, last_seen),
            None => core::Presence::Hidden,
        })
    }

    /// Shows this account online to its contacts, or not.
    pub async fn set_online(&self, id: &str, online: bool) -> Result<(), String> {
        let live = self.live(id).await?;
        live.whatsapp
            .set_online(online)
            .await
            .map_err(|error| error.to_string())
    }

    /// The app went to the background, or came back: while it is there no
    /// account shows online, whatever the page last asked for. For a shell
    /// whose page may not hear of it (Android's). WhatsApp hears it from
    /// [`tell_hidden`](Self::tell_hidden).
    pub fn set_hidden(&self, hidden: bool) {
        self.hidden.store(hidden, Ordering::SeqCst);
    }

    /// Tells WhatsApp what [`set_hidden`](Self::set_hidden) changed.
    pub async fn tell_hidden(&self) {
        let open: Vec<Arc<Live>> = self.open.lock().await.values().cloned().collect();
        for live in open {
            if live.whatsapp.logged_out() {
                continue;
            }
            let hidden = self.hidden.load(Ordering::SeqCst);
            if let Err(error) = live.whatsapp.set_hidden(hidden).await {
                log::warn!("whatsapp: presence: {error}");
            }
        }
    }

    /// Tells a chat what this account is doing: typing, recording a voice
    /// or round video message (WhatsApp has one recording state), or
    /// stopped. Anything else is said as stopped.
    pub async fn chat_action(
        &self,
        id: &str,
        chat_id: &str,
        action: core::Activity,
    ) -> Result<(), String> {
        let telling = self.type_now(id, chat_id, action);
        self.ghosts
            .during(id, chat_id, telling)
            .await
            .unwrap_or(Ok(()))
    }

    async fn type_now(
        &self,
        id: &str,
        chat_id: &str,
        action: core::Activity,
    ) -> Result<(), String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        let activity = match action {
            core::Activity::Typing => model::Activity::Typing,
            core::Activity::RecordingVoice | core::Activity::RecordingVideoNote => {
                model::Activity::Recording
            }
            _ => model::Activity::Idle,
        };
        live.whatsapp
            .set_activity(chat, activity)
            .await
            .map_err(|error| error.to_string())
    }

    /// Pins a chat to the top of the list, or unpins it.
    pub async fn set_pinned(&self, id: &str, chat_id: &str, pinned: bool) -> Result<(), String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        live.whatsapp
            .set_pinned(chat, pinned)
            .await
            .map_err(|error| error.to_string())
    }

    /// Moves a chat to the Archive, or back.
    pub async fn set_archived(
        &self,
        id: &str,
        chat_id: &str,
        archived: bool,
    ) -> Result<(), String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        live.whatsapp
            .set_archived(chat, archived)
            .await
            .map_err(|error| error.to_string())
    }

    /// Marks a whole chat read, or unread.
    pub async fn set_chat_read(&self, id: &str, chat_id: &str, read: bool) -> Result<(), String> {
        let telling = self.chat_read_now(id, chat_id, read);
        self.ghosts
            .during(id, chat_id, telling)
            .await
            .unwrap_or(Ok(()))
    }

    /// Reads a chat on this device alone; nobody is told.
    pub async fn read_privately(&self, id: &str, chat_id: &str) -> Result<(), String> {
        let live = self.live(id).await?;
        live.whatsapp
            .read_privately(local(id, chat_id)?)
            .map_err(|error| error.to_string())
    }

    async fn chat_read_now(&self, id: &str, chat_id: &str, read: bool) -> Result<(), String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        live.whatsapp
            .set_chat_read(chat, read)
            .await
            .map_err(|error| error.to_string())
    }

    /// What the person can do with a message.
    pub async fn message_actions(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
    ) -> Result<core::MessageActions, String> {
        let live = self.live(id).await?;
        live.whatsapp
            .message_actions(local(id, chat_id)?, message_id)
            .map_err(|error| error.to_string())
    }

    pub async fn read_by(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
    ) -> Result<core::ReadBy, String> {
        let live = self.live(id).await?;
        let people = live.whatsapp.read_by(local(id, chat_id)?, message_id);
        Ok(core::ReadBy {
            people: people.map_err(|error| error.to_string())?,
            refusal: String::new(),
        })
    }

    /// Tells the sender that their voice or round video message was played.
    pub async fn open_content(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
    ) -> Result<(), String> {
        let telling = self.played_now(id, chat_id, message_id);
        self.ghosts
            .during(id, chat_id, telling)
            .await
            .unwrap_or(Ok(()))
    }

    async fn played_now(&self, id: &str, chat_id: &str, message_id: &str) -> Result<(), String> {
        let live = self.live(id).await?;
        live.whatsapp
            .mark_played(local(id, chat_id)?, message_id)
            .await
            .map_err(|error| error.to_string())
    }

    /// How long new messages of a chat stay, in seconds; 0: for ever.
    pub async fn set_auto_delete(
        &self,
        id: &str,
        chat_id: &str,
        seconds: i32,
    ) -> Result<(), String> {
        let live = self.live(id).await?;
        live.whatsapp
            .set_chat_timer(local(id, chat_id)?, seconds)
            .await
            .map_err(|error| error.to_string())
    }

    /// The chat's pinned messages, the newest pin first.
    pub async fn pinned_messages(
        &self,
        id: &str,
        chat_id: &str,
    ) -> Result<Vec<core::Message>, String> {
        let live = self.live(id).await?;
        let pinned = live
            .whatsapp
            .pinned_messages(local(id, chat_id)?)
            .map_err(|error| error.to_string())?;
        pinned.iter().map(|message| live.message(message)).collect()
    }

    /// Pins a message for everyone in its chat, or takes its pin off.
    pub async fn set_message_pinned(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
        pinned: bool,
    ) -> Result<(), String> {
        let live = self.live(id).await?;
        live.whatsapp
            .set_message_pinned(local(id, chat_id)?, message_id, pinned)
            .await
            .map_err(|error| error.to_string())
    }

    /// Replaces the text of one of this account's messages.
    pub async fn edit_message(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
        text: &str,
    ) -> Result<core::Message, String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        let edited = live
            .whatsapp
            .edit_text(chat, message_id, text)
            .await
            .map_err(|error| error.to_string())?;
        live.message(&edited)
    }

    /// Forwards messages of one chat to another, in order.
    pub async fn forward_messages(
        &self,
        id: &str,
        from: &str,
        message_ids: &[String],
        to: &str,
    ) -> Result<Vec<core::Message>, String> {
        let live = self.live(id).await?;
        let (from, to) = (local(id, from)?, local(id, to)?);
        let mut sent = Vec::new();
        for message in message_ids {
            let forwarded = live
                .whatsapp
                .forward(from, message, to)
                .await
                .map_err(|error| error.to_string())?;
            sent.push(live.message(&forwarded)?);
        }
        Ok(sent)
    }

    /// Sends a kept sticker file again.
    pub async fn send_sticker_file(
        &self,
        id: &str,
        chat_id: &str,
        path: &Path,
        reply_to: Option<&str>,
    ) -> Result<core::Message, String> {
        let live = self.live(id).await?;
        let sent = live
            .whatsapp
            .send_sticker(local(id, chat_id)?, path, reply_to)
            .await
            .map_err(|error| error.to_string())?;
        live.message(&sent)
    }

    /// Whether a message may leave its chat.
    pub async fn forwardable(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
    ) -> Result<bool, String> {
        let live = self.live(id).await?;
        live.whatsapp
            .forwardable(local(id, chat_id)?, message_id)
            .map_err(|error| error.to_string())
    }

    /// The favourite stickers, or those this account was sent.
    pub async fn sticker_list(
        &self,
        id: &str,
        favorite: bool,
    ) -> Result<core::StickerPack, String> {
        let live = self.live(id).await?;
        let whatsapp = live.whatsapp.clone();
        let listed = tokio::task::spawn_blocking(move || whatsapp.sticker_list(favorite))
            .await
            .map_err(|error| error.to_string())?
            .map_err(|error| error.to_string())?;
        let (set, title) = if favorite {
            crate::stickers::FAVORITES
        } else {
            crate::stickers::RECEIVED
        };
        let stickers: Vec<core::StickerItem> = listed
            .into_iter()
            .filter_map(|sticker| sticker_item(sticker, set))
            .collect();
        Ok(core::StickerPack {
            id: set.to_owned(),
            title: title.to_owned(),
            name: String::new(),
            installed: true,
            archived: false,
            official: false,
            count: i32::try_from(stickers.len()).unwrap_or(i32::MAX),
            cover: stickers.first().cloned(),
            stickers,
        })
    }

    /// The sticker packs added on this device.
    pub async fn added_packs(&self, id: &str) -> Result<Vec<core::StickerPack>, String> {
        let live = self.live(id).await?;
        let packs = live.whatsapp.added_packs();
        let packs = packs.map_err(|error| error.to_string())?;
        Ok(packs.into_iter().map(sticker_pack).collect())
    }

    /// A pack by its id, or by its name.
    pub async fn open_pack(
        &self,
        id: &str,
        set: &str,
        by_name: bool,
    ) -> Result<core::StickerPack, String> {
        let live = self.live(id).await?;
        let pack = if by_name {
            live.whatsapp.pack_named(set).await
        } else {
            live.whatsapp.pack(set).await
        };
        pack.map(sticker_pack).map_err(|error| error.to_string())
    }

    /// Adds a pack to this device's, or takes it off them.
    pub async fn set_pack_added(&self, id: &str, set: &str, added: bool) -> Result<(), String> {
        let live = self.live(id).await?;
        live.whatsapp
            .set_pack_added(set, added, &self.dir(id).join(FILES))
            .await
            .map_err(|error| error.to_string())
    }

    /// Deletes messages, for everyone with `revoke`.
    pub async fn delete_messages(
        &self,
        id: &str,
        chat_id: &str,
        message_ids: &[String],
        revoke: bool,
    ) -> Result<(), String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        live.whatsapp
            .delete_messages(chat, message_ids, revoke)
            .await
            .map_err(|error| error.to_string())
    }

    /// The messages of a chat kept after others deleted them, newest first.
    pub async fn deleted_messages(
        &self,
        id: &str,
        chat_id: &str,
    ) -> Result<Vec<core::Message>, String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        live.whatsapp
            .deleted_messages(chat)
            .map_err(|error| error.to_string())?
            .iter()
            .map(|message| live.message(message))
            .collect()
    }

    /// Forgets the kept deleted messages of a chat; answers how many went.
    pub async fn clear_deleted(&self, id: &str, chat_id: &str) -> Result<usize, String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        live.whatsapp
            .forget_deleted(chat)
            .map_err(|error| error.to_string())
    }

    /// Puts (`add`) or takes back this account's reaction on a message. A
    /// WhatsApp account has one reaction per message: a new one replaces
    /// the old.
    pub async fn react(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
        emoji: &str,
        add: bool,
    ) -> Result<(), String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        live.whatsapp
            .react(chat, message_id, if add { emoji } else { "" })
            .await
            .map_err(|error| error.to_string())
    }

    /// Where a message's media is on this device, downloading it first.
    pub async fn file_path(&self, id: &str, file_id: i32) -> Result<String, String> {
        let live = self.live(id).await?;
        let (chat, message) = live
            .whatsapp
            .inner
            .store
            .read(|db| db.file(i64::from(file_id)))
            .map_err(|error| error.to_string())?
            .ok_or("FILE_NOT_FOUND")?;
        if let Some(key) = chat.strip_prefix(crate::pictures::PHOTO) {
            return self.picture_path(id, key, &message).await;
        }
        if let Some(chat) = chat.strip_prefix(crate::cards::CARD) {
            return self
                .card_path(id, chat, &message, &self.dir(id).join(FILES))
                .await;
        }
        // The page shows how far it is, under the file's id.
        let reporting = live.clone();
        let progress = move |done: u64, total: u64| {
            reporting.push([core::LiveEvent::Progress {
                file_id,
                done: i64::try_from(done).unwrap_or(i64::MAX),
                total: i64::try_from(total).unwrap_or(i64::MAX),
                upload: false,
                complete: total > 0 && done >= total,
            }]);
        };
        let path = live
            .whatsapp
            .download_reporting(&chat, &message, &self.dir(id).join(FILES), progress)
            .await
            .map_err(|error| error.to_string())?;
        Ok(path.to_string_lossy().into_owned())
    }

    /// A message's media as base64, up to 64 MB.
    pub async fn file(&self, id: &str, file_id: i32) -> Result<String, String> {
        let path = self.file_path(id, file_id).await?;
        let size = tokio::fs::metadata(&path)
            .await
            .map_err(|error| error.to_string())?
            .len();
        if size > MAX_FILE_BYTES {
            return Err("FILE_TOO_LARGE".into());
        }
        let bytes = tokio::fs::read(&path)
            .await
            .map_err(|error| error.to_string())?;
        Ok(base64_encode(&bytes))
    }

    /// Writes one piece of a file the page streams before sending it (base64
    /// `data` at `offset`; a new part when `part` is None). Returns the
    /// part's name.
    pub async fn upload_part(
        &self,
        id: &str,
        part: Option<&str>,
        offset: u64,
        data: &str,
    ) -> Result<String, String> {
        self.live(id).await?;
        let bytes = base64_decode(data).ok_or("FILE_INVALID")?;
        if bytes.len() > MAX_PIECE_BYTES {
            return Err("FILE_INVALID".into());
        }
        let name = match part {
            Some(name) => name.to_owned(),
            None => fresh_part_name(),
        };
        let account = self.dir(id);
        let path = part_path(&account, &name)?;
        let result = tokio::task::spawn_blocking(move || -> Result<(), String> {
            use std::io::Write;
            if let Some(parent) = path.parent() {
                crm_chat_network::whole::make_inside(&account, parent)
                    .map_err(|error| error.to_string())?;
            }
            let length = std::fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0);
            if length != offset {
                let _ = std::fs::remove_file(&path);
                return Err("FILE_INVALID".into());
            }
            if offset + bytes.len() as u64 > MAX_UPLOAD_BYTES {
                let _ = std::fs::remove_file(&path);
                return Err("FILE_TOO_LARGE".into());
            }
            let mut file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path)
                .map_err(|error| error.to_string())?;
            file.write_all(&bytes).map_err(|error| error.to_string())
        })
        .await
        .map_err(|error| error.to_string())?;
        result.map(|()| name)
    }

    /// Removes a part the page gave up on.
    pub async fn upload_abort(&self, id: &str, part: &str) -> Result<(), String> {
        valid_id(id)?;
        let path = part_path(&self.dir(id), part)?;
        match tokio::fs::remove_file(path).await {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.to_string()),
        }
    }

    /// Sends a photo, a video or GIF (MP4), a voice message (Ogg Opus), music
    /// or any other file. What WhatsApp would not take as its kind (a photo
    /// not JPEG or PNG, a video not MP4, music with a caption) goes as a
    /// file.
    pub async fn send_media(
        &self,
        id: &str,
        chat_id: &str,
        upload: core::Upload,
    ) -> Result<core::Message, String> {
        self.send_upload(id, chat_id, upload, None).await
    }

    /// [`send_media`](Self::send_media), for a picture of an album too.
    pub(crate) async fn send_upload(
        &self,
        id: &str,
        chat_id: &str,
        upload: core::Upload,
        album: Option<&wa::MessageKey>,
    ) -> Result<core::Message, String> {
        let once = match (upload.self_destruct, upload.kind) {
            (None, _) => false,
            (Some(0), core::MediaKind::Photo | core::MediaKind::Video) => true,
            _ => return Err("WhatsApp has photos and videos to be seen once, no timer".into()),
        };
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        let staged = self.staging(id);
        let result = async {
            let path = self.stage(id, &upload, &staged).await?;
            let reply = upload.reply_to.as_deref();
            let known = |number: i32| u32::try_from(number).unwrap_or(0);
            let still = upload.thumbnail.as_ref();
            let showing = Showing {
                caption: &upload.caption,
                reply_to: reply,
                once,
                album,
                still: still.and_then(|still| base64_decode(&still.data)),
                width: known(upload.width),
                height: known(upload.height),
                seconds: known(upload.duration),
            };
            // As a file it could be seen for ever, and outside its album.
            let plain = !once && album.is_none();
            let sent = match upload.kind {
                core::MediaKind::Photo => {
                    match live.whatsapp.send_photo(chat, &path, &showing).await {
                        Err(crate::Error::Unsupported(_)) if plain => {
                            live.whatsapp
                                .send_file(chat, &path, &upload.caption, reply)
                                .await
                        }
                        other => other,
                    }
                }
                core::MediaKind::Sticker => live.whatsapp.send_sticker(chat, &path, reply).await,
                core::MediaKind::Voice => {
                    let samples = voice_samples(&upload.waveform);
                    live.whatsapp.send_voice(chat, &path, samples, reply).await
                }
                core::MediaKind::Video
                | core::MediaKind::Animation
                | core::MediaKind::VideoNote => match live
                    .whatsapp
                    .send_video(
                        chat,
                        &path,
                        &showing,
                        match upload.kind {
                            core::MediaKind::Animation => Moving::Gif,
                            core::MediaKind::VideoNote => Moving::Round,
                            _ => Moving::Video,
                        },
                    )
                    .await
                {
                    Err(crate::Error::Unsupported(_)) if plain => {
                        live.whatsapp
                            .send_file(chat, &path, &upload.caption, reply)
                            .await
                    }
                    other => other,
                },
                // WhatsApp's audio has no caption: with one, it goes as a file.
                core::MediaKind::Audio if upload.caption.is_empty() => {
                    let seconds = u32::try_from(upload.duration).unwrap_or(0);
                    match live.whatsapp.send_audio(chat, &path, seconds, reply).await {
                        Err(crate::Error::Unsupported(_)) => {
                            live.whatsapp
                                .send_file(chat, &path, &upload.caption, reply)
                                .await
                        }
                        other => other,
                    }
                }
                _ => {
                    live.whatsapp
                        .send_file(chat, &path, &upload.caption, reply)
                        .await
                }
            }
            .map_err(|error| error.to_string())?;
            live.message(&sent)
        }
        .await;
        self.unstage(id, &upload, &staged, result.is_err()).await;
        result
    }

    /// A folder of its own for one file on its way out.
    pub(crate) fn staging(&self, id: &str) -> std::path::PathBuf {
        self.dir(id)
            .join(PARTS)
            .join(format!("send-{}", fresh_part_name()))
    }

    /// Puts an upload's file in `staged`, under its own name, so a document
    /// keeps it.
    pub(crate) async fn stage(
        &self,
        id: &str,
        upload: &core::Upload,
        staged: &std::path::Path,
    ) -> Result<std::path::PathBuf, String> {
        tokio::fs::create_dir_all(staged)
            .await
            .map_err(|error| error.to_string())?;
        let name = std::path::Path::new(&upload.name)
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .filter(|name| !name.is_empty() && !name.starts_with('.'))
            .unwrap_or_else(|| "file".to_owned());
        let path = staged.join(name);
        match &upload.part {
            Some(part) => tokio::fs::rename(part_path(&self.dir(id), part)?, &path)
                .await
                .map_err(|error| error.to_string())?,
            None => {
                let bytes = base64_decode(&upload.data).ok_or("FILE_INVALID")?;
                tokio::fs::write(&path, bytes)
                    .await
                    .map_err(|error| error.to_string())?;
            }
        }
        Ok(path)
    }

    /// Removes what [`stage`](Self::stage) made; the page's part too when
    /// the send failed before it was taken.
    pub(crate) async fn unstage(
        &self,
        id: &str,
        upload: &core::Upload,
        staged: &std::path::Path,
        failed: bool,
    ) {
        let _ = tokio::fs::remove_dir_all(staged).await;
        if let Some(part) = upload.part.as_ref().filter(|_| failed) {
            if let Ok(path) = part_path(&self.dir(id), part) {
                let _ = tokio::fs::remove_file(path).await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_login_shows_the_code_it_was_begun_with() {
        assert_eq!(whole_number("+1 (555) 000-1111"), Ok("15550001111".into()));
        for wrong in ["", "+", "0555 000 1111", "5551", "+1234567890123456"] {
            assert!(whole_number(wrong).is_err(), "{wrong}");
        }
        let mut login = Login {
            link: Some("2@ref".into()),
            ..Login::default()
        };
        assert!(matches!(
            login.shown("n"),
            Some(core::AuthStep::Qr { link, .. }) if link == "2@ref"
        ));
        // WhatsApp's QR codes come all the same, and are not shown.
        login.by_code = true;
        assert_eq!(login.shown("n"), None);
        login.code = Some("ABCD2345".into());
        assert!(matches!(
            login.shown("n"),
            Some(core::AuthStep::PairCode { code, .. }) if code == "ABCD2345"
        ));
    }

    #[test]
    fn ids_and_chat_names() {
        assert!(valid_id("0b9c3c5e-7d1a-4c55-9f41-0d5f3f2a9b1e").is_ok());
        assert!(valid_id("../etc").is_err());
        assert!(valid_id("").is_err());
        assert_eq!(
            namespaced("acc", "1@s.whatsapp.net"),
            "acc:1@s.whatsapp.net"
        );
        assert_eq!(local("acc", "acc:1@s.whatsapp.net"), Ok("1@s.whatsapp.net"));
        assert!(local("acc", "other:1@s.whatsapp.net").is_err());
        assert!(local("acc", "acc:").is_err());
        assert!(part_path(Path::new("/x"), "123-4").is_ok());
        assert!(part_path(Path::new("/x"), "../../a").is_err());
    }

    #[test]
    fn a_chat_row() {
        let chat = model::Chat {
            label: false,
            photo: Some(7),
            closed: None,
            folders: Vec::new(),
            mentions: 0,
            auto_delete: 0,
            id: "15552223333@s.whatsapp.net".into(),
            title: "Sam".into(),
            kind: ChatKind::Dialog,
            text: "hi".into(),
            last_by: String::new(),
            last_by_id: String::new(),
            last_outgoing: false,
            last_shared: false,
            date: 1_700_000_000,
            unread: 2,
            marked_unread: false,
            pinned: true,
            archived: false,
            muted: false,
            community: None,
            hidden: false,
            draft: "soon".into(),
            read_outbox: 1_699_999_000,
            receipt: model::Receipt::Delivered,
        };
        let row = preview("acc", &chat);
        assert_eq!(row.receipt, core::Receipt::Delivered);
        assert_eq!(row.id, "acc:15552223333@s.whatsapp.net");
        assert_eq!((row.unread, row.date), (2, 1_700_000_000));
        assert_eq!(row.photo, Some(7));
        assert_eq!(row.read_outbox, "1699999000");
        assert_eq!(row.draft, "soon");
        assert_eq!(row.order, "1700000000");
        assert_eq!(row.kind, core::ChatKind::Dialog);
        assert!(!row.mute_for_good);
        let channel = model::Chat {
            id: "120363000000000001@newsletter".into(),
            kind: ChatKind::Channel,
            ..chat
        };
        assert!(preview("acc", &channel).mute_for_good);
    }

    // The end of a connection, from whatsapp-rust's own events: no test here
    // connects.

    use crate::session::{Inner, MESSAGES_DB, SESSION_DB};
    use crate::store::MessageRow;
    use whatsapp_rust::prelude::Event;
    use whatsapp_rust::wacore::net::DisconnectReason;
    use whatsapp_rust::wacore::types::events::{
        ClientOutdated, ConnectFailure, ConnectFailureReason, Disconnected, LoggedOut,
        StreamReplaced, TempBanReason, TemporaryBan,
    };

    const SAM: &str = "15552223333@s.whatsapp.net";

    #[tokio::test]
    async fn a_voice_message_keeps_its_loudness_both_ways() {
        let root = root();
        let live = linked(&root, &Arc::default());
        let mut message = live
            .whatsapp
            .history(SAM, None, 1)
            .expect("reads")
            .remove(0);
        message.media = Some(model::Media {
            kind: MediaKind::Voice,
            mime: "audio/ogg; codecs=opus".into(),
            size: 0,
            width: 0,
            height: 0,
            duration: 3,
            name: String::new(),
            thumbnail: None,
            waveform: vec![0, 50, 100],
            view_once: false,
            set: None,
        });
        let shown = live.message(&message).expect("shown");
        assert_eq!(shown.media.expect("media").waveform, [0, 16, 31]);
        std::fs::remove_dir_all(root).ok();

        // The page's samples 0, 31 and 0, five bits each: a third of the
        // message each.
        let sent = voice_samples(&base64_encode(&[0b1110_0000, 0b0000_0011]));
        assert_eq!(sent.len(), 64);
        assert_eq!((sent[0], sent[40]), (0, 100));
        assert_eq!(voice_samples(""), Vec::<u8>::new());
    }

    fn root() -> PathBuf {
        let name = format!(
            "crm-chat-whatsapp-{}-{}",
            std::process::id(),
            fresh_part_name()
        );
        std::env::temp_dir().join(name)
    }

    /// A linked account of a past run, with one chat, open but not connected.
    fn linked(root: &Path, news: &Arc<News>) -> Arc<Live> {
        let dir = root.join("a");
        std::fs::create_dir_all(&dir).expect("a directory");
        std::fs::write(dir.join(SESSION_DB), b"").expect("a session");
        let (updates, receiver) = mpsc::unbounded_channel();
        let inner = Inner::new(dir, Options::default(), updates).expect("opens");
        inner.link_for_test("15551112222@s.whatsapp.net", "Ann");
        inner
            .store
            .write(|db| {
                db.ensure_chat(SAM, ChatKind::Dialog)?;
                db.insert_message(&MessageRow {
                    chat: SAM.into(),
                    id: "m1".into(),
                    sender: String::new(),
                    from_me: false,
                    ts: 1_700_000_000,
                    receipt: model::Receipt::None,
                    edited_text: None,
                    deleted: false,
                    server_id: None,
                    body: Vec::new(),
                })
            })
            .expect("a message");
        let whatsapp = WhatsApp {
            inner: Arc::new(inner),
        };
        let live = Arc::new(Live::new("a", whatsapp, news.clone()));
        *lock(&live.pump) = Some(tokio::spawn(pump(Arc::downgrade(&live), receiver)));
        live
    }

    /// What the page hears of `event`.
    async fn after(accounts: &Accounts, live: &Live, event: Event) -> Vec<core::LiveEvent> {
        live.whatsapp.inner.on_connection(&event).expect("applies");
        accounts.updates("a", false).await.expect("updates")
    }

    async fn open(root: &Path) -> (Accounts, Arc<Live>) {
        let accounts = Accounts::new(root);
        let live = linked(root, &accounts.news);
        accounts.open.lock().await.insert("a".into(), live.clone());
        (accounts, live)
    }

    fn state(state: core::Connection) -> Vec<core::LiveEvent> {
        vec![core::LiveEvent::Connection { state }]
    }

    /// A photo that is on the disk needs no connection; one that is not does.
    #[tokio::test]
    async fn a_photo_downloaded_before_shows_without_a_connection() {
        let root = root();
        let (accounts, live) = open(&root).await;
        let mut image = whatsapp_rust::waproto::whatsapp::message::ImageMessage::default();
        image.mimetype = Some("image/jpeg".into());
        image.file_length = Some(5);
        let mut body = whatsapp_rust::waproto::whatsapp::Message::default();
        body.image_message = whatsapp_rust::waproto::protobuf::MessageField::some(image);
        let store = &live.whatsapp.inner.store;
        let stored = store.write(|db| {
            for id in ["here", "not"] {
                db.insert_message(&MessageRow {
                    chat: SAM.into(),
                    id: id.into(),
                    sender: String::new(),
                    from_me: false,
                    ts: 1_700_000_000,
                    receipt: model::Receipt::None,
                    edited_text: None,
                    deleted: false,
                    server_id: None,
                    body: crate::codec::message_to_vec(&body),
                })?;
            }
            Ok(())
        });
        stored.expect("messages");
        let files = root.join("a").join(FILES);
        std::fs::create_dir_all(&files).expect("a folder");
        std::fs::write(files.join("here.jpg"), b"photo").expect("a photo");
        let path = live.whatsapp.download(SAM, "here", &files).await;
        assert_eq!(path.expect("the photo"), files.join("here.jpg"));
        let none = live.whatsapp.download(SAM, "not", &files).await;
        assert!(matches!(none, Err(crate::Error::NotLoggedIn)), "{none:?}");
        accounts.close().await;
        drop(live);
        std::fs::remove_dir_all(root).expect("cleans up");
    }

    /// Whatever tells the other side something waits for the account first,
    /// and is over once ghost mode comes on; without that each goes on to
    /// WhatsApp, which is not connected here.
    #[tokio::test]
    async fn what_waits_to_be_told_goes_by_ghost_mode() {
        let root = root();
        let (accounts, live) = open(&root).await;
        let chat = "a:15552223333@s.whatsapp.net";
        let read = ["m1".to_owned()];
        for on in [false, true] {
            accounts.ghosts.set("a", Arc::new(|_| false));
            let held = accounts.open.lock().await;
            let turned = async {
                tokio::time::sleep(Duration::from_millis(100)).await;
                accounts.ghosts.set("a", Arc::new(move |_| on));
                tokio::task::yield_now().await;
                drop(held);
            };
            let told = tokio::join!(
                accounts.mark_read("a", chat, &read),
                accounts.chat_action("a", chat, core::Activity::Typing),
                accounts.open_content("a", chat, "m1"),
                accounts.set_chat_read("a", chat, true),
                turned,
            );
            let told = [told.0, told.1, told.2, told.3];
            assert!(told.iter().all(|one| one.is_ok() == on), "{told:?}");
        }
        accounts.close().await;
        drop(live);
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn a_login_whatsapp_ended_shows_logged_out_and_is_not_tried_again() {
        let root = root();
        let (accounts, live) = open(&root).await;
        let ended = LoggedOut::builder()
            .on_connect(true)
            .reason(ConnectFailureReason::LoggedOut)
            .build();
        let heard = after(&accounts, &live, Event::LoggedOut(Box::new(ended))).await;
        assert_eq!(heard, state(core::Connection::LoggedOut));
        accounts.close().await;
        drop(live);

        // The app starts again.
        let accounts = Accounts::new(&root);
        let restored = accounts.restore().await.expect("restores");
        assert_eq!(restored.len(), 1);
        assert_eq!(restored[0].title, "Ann");
        assert_eq!(restored[0].chats.len(), 1);
        let first = accounts.updates("a", true).await.expect("updates");
        assert_eq!(first[0], state(core::Connection::LoggedOut)[0]);
        let chat = format!("a:{SAM}");
        let messages = accounts.messages("a", &chat, None).await.expect("messages");
        assert_eq!(messages[0].id, "m1");
        let sent = accounts.send_message("a", &chat, "hi", None, None).await;
        assert!(sent
            .expect_err("not sent")
            .contains("logged this account out"));
        // whatsapp-rust, which would connect, never opened its session.
        let session = std::fs::metadata(root.join("a").join(SESSION_DB)).expect("a session");
        assert_eq!(session.len(), 0);

        // Removing it leaves nothing behind.
        accounts.logout("a").await.expect("removes");
        assert!(!root.join("a").exists());
        std::fs::remove_dir_all(root).expect("cleans up");
    }

    /// The background connection hears of a message without taking it from
    /// the page.
    #[tokio::test]
    async fn news_wakes_a_waiter_and_leaves_the_event_to_the_page() {
        let root = root();
        let (accounts, live) = open(&root).await;
        let seen = accounts.news(0, Duration::ZERO).await;
        assert_eq!(
            accounts.news(seen, Duration::from_millis(20)).await,
            seen,
            "nothing happened"
        );
        let event = core::LiveEvent::Connection {
            state: core::Connection::Ready,
        };
        let (count, ()) = tokio::join!(accounts.news(seen, Duration::from_secs(5)), async {
            tokio::time::sleep(Duration::from_millis(20)).await;
            live.push([event.clone()]);
        });
        assert_ne!(count, seen);
        assert_eq!(accounts.updates("a", false).await.unwrap(), [event]);
        // Who is online changes no notification.
        live.push([core::LiveEvent::Status {
            chat_id: "a:1".into(),
            status: core::Presence::Recently,
        }]);
        assert_eq!(accounts.news(count, Duration::ZERO).await, count);
        accounts.close().await;
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// WhatsApp marks what was forwarded, and does not say from whom.
    #[tokio::test]
    async fn a_forwarded_message_shows_that_it_was() {
        use whatsapp_rust::proto_helpers::{MessageBuilderExt, MessageExt};
        use whatsapp_rust::waproto::{codec, whatsapp as wa};
        let root = root();
        let (accounts, live) = open(&root).await;
        let text = wa::Message::text("again");
        live.whatsapp
            .inner
            .store
            .write(|db| {
                for (id, ts, message) in [
                    ("m2", 1_700_000_001, text.clone()),
                    ("m3", 1_700_000_002, text.prepare_for_forward()),
                ] {
                    db.insert_message(&MessageRow {
                        chat: SAM.into(),
                        id: id.into(),
                        sender: String::new(),
                        from_me: false,
                        ts,
                        receipt: model::Receipt::None,
                        edited_text: None,
                        deleted: false,
                        server_id: None,
                        body: codec::message_to_vec(&message),
                    })?;
                }
                Ok(())
            })
            .expect("messages");
        let messages = accounts
            .messages("a", &format!("a:{SAM}"), None)
            .await
            .expect("messages");
        let forward = |id: &str| {
            let found = messages.iter().find(|message| message.id == id);
            found.expect("it is there").forward.clone()
        };
        assert_eq!(forward("m2"), None);
        assert_eq!(forward("m3"), Some(core::Forward::default()));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Search looks through what this device has, and opens the chat there.
    #[tokio::test]
    async fn a_message_is_found_on_this_device_and_opened() {
        use whatsapp_rust::proto_helpers::MessageBuilderExt;
        use whatsapp_rust::waproto::{codec, whatsapp as wa};
        const TEAM: &str = "120363000000000001@g.us";
        let root = root();
        let (accounts, live) = open(&root).await;
        let put = |chat: &str, id: &str, sender: &str, ts: i64, text: &str| MessageRow {
            chat: chat.into(),
            id: id.into(),
            sender: sender.into(),
            from_me: sender.is_empty() && chat == TEAM,
            ts,
            receipt: model::Receipt::None,
            edited_text: None,
            deleted: false,
            server_id: None,
            body: codec::message_to_vec(&wa::Message::text(text)),
        };
        live.whatsapp
            .inner
            .store
            .write(|db| {
                db.ensure_chat(TEAM, ChatKind::Group)?;
                for n in 0..2_500 {
                    let ts = 1_700_000_100 + n;
                    db.insert_message(&put(SAM, &format!("n{n}"), "", ts, "noise"))?;
                }
                db.insert_message(&put(SAM, "s1", "", 1_700_000_050, "Рахунок за каву"))?;
                db.insert_message(&put(TEAM, "t1", SAM, 1_700_000_060, "РАХУНОК?"))?;
                db.insert_message(&put(TEAM, "t2", "", 1_700_000_070, "рахунок тут"))?;
                db.insert_message(&put(TEAM, "t3", SAM, 1_700_000_080, "рахунок назад"))?;
                db.edit_message(SAM, "n9", "a new bill")?;
                db.mark_deleted(TEAM, &["t3".to_owned()])?;
                Ok(())
            })
            .expect("messages");
        let ids = |found: &[core::FoundMessage]| {
            let ids = found.iter().map(|found| found.message.id.clone());
            ids.collect::<Vec<_>>()
        };
        let (sam, team) = (format!("a:{SAM}"), format!("a:{TEAM}"));
        let everywhere = accounts.search_messages("a", " рахунок ").await.unwrap();
        assert_eq!(ids(&everywhere), ["t2", "t1", "s1"]);
        assert_eq!(everywhere[2].chat_id, sam);
        let edited = accounts.search_messages("a", "NEW bill").await.unwrap();
        assert_eq!(ids(&edited), ["n9"]);
        assert!(accounts.search_messages("a", " ").await.unwrap().is_empty());
        let from = async |sender: &str| {
            let found = accounts
                .search_chat_from("a", &team, "", Some(sender))
                .await
                .unwrap();
            found.into_iter().map(|m| m.id).collect::<Vec<_>>()
        };
        assert_eq!(from(SAM).await, ["t1"]);
        assert_eq!(from("me").await, ["t2"]);
        assert_eq!(from("15551112222@s.whatsapp.net").await, ["t2"]);

        let around = accounts.messages_around("a", &sam, "s1").await.unwrap();
        assert_eq!(around[0].id, "m1");
        assert_eq!(around[1].id, "s1");
        assert_eq!(around.len(), 42);
        let next = accounts
            .messages_after("a", &sam, &around[41].id)
            .await
            .unwrap();
        assert_eq!(next[0].id, "n40");
        assert!(accounts.messages_around("a", &sam, "x").await.is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn a_temporary_failure_is_not_a_logout() {
        let root = root();
        let (accounts, live) = open(&root).await;
        let dropped = Disconnected::builder()
            .reason(DisconnectReason::StreamEnded)
            .build();
        let heard = after(&accounts, &live, Event::Disconnected(dropped)).await;
        assert_eq!(heard, state(core::Connection::WaitingForNetwork));
        let ban = TemporaryBan::builder()
            .code(TempBanReason::from(101))
            .expire(Duration::from_secs(3600))
            .build();
        let heard = after(&accounts, &live, Event::TemporaryBan(Box::new(ban))).await;
        assert_eq!(heard, state(core::Connection::Banned));
        let outdated = ClientOutdated::builder().build();
        let heard = after(&accounts, &live, Event::ClientOutdated(outdated)).await;
        assert_eq!(heard, state(core::Connection::Outdated));
        let replaced = StreamReplaced::builder().build();
        let heard = after(&accounts, &live, Event::StreamReplaced(replaced)).await;
        assert_eq!(heard, state(core::Connection::Replaced));
        let refused = |reason| {
            let failure = ConnectFailure::builder().reason(reason).build();
            Event::ConnectFailure(failure)
        };
        let unknown = refused(ConnectFailureReason::Unknown(0));
        let heard = after(&accounts, &live, unknown).await;
        assert_eq!(heard, state(core::Connection::Refused));
        // A busy server is tried again: what it said before stands until the
        // connection itself ends.
        let busy = refused(ConnectFailureReason::ServiceUnavailable);
        live.whatsapp.inner.on_connection(&busy).expect("applies");
        assert_eq!(*lock(&live.connection), core::Connection::Refused);
        accounts.close().await;
        drop(live);
        // The next start connects: nothing marks the login as ended.
        assert!(root.join("a").join(MESSAGES_DB).is_file());
        let (updates, _receiver) = mpsc::unbounded_channel();
        let inner = Inner::new(root.join("a"), Options::default(), updates).expect("opens");
        assert!(!inner.logged_out());
        drop(inner);
        std::fs::remove_dir_all(root).expect("cleans up");
    }

    #[tokio::test]
    async fn linking_again_takes_the_logout_back() {
        let root = root();
        let (accounts, live) = open(&root).await;
        let ended = LoggedOut::builder()
            .on_connect(false)
            .reason(ConnectFailureReason::AccountLocked)
            .build();
        after(&accounts, &live, Event::LoggedOut(Box::new(ended))).await;
        let inner = &live.whatsapp.inner;
        assert!(inner.logged_out());
        inner.forget_session().expect("forgets");
        assert!(!inner.logged_out());
        assert!(live.whatsapp.account().is_none());
        accounts.close().await;
        drop(live);
        std::fs::remove_dir_all(root).expect("cleans up");
    }
}
